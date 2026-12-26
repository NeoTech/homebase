//! Agents: their session in the settings of roost, their folder, their login on the broker.
//! First the settings, then the rest: so a set up that was broken off can go on from there.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::ctx::{Ctx, Mode};
use crate::roost::{file, folder_of, github_name, need_new, write_key, Kind, Profile, Session, Settings};
use crate::tools::in_front;
use crate::util::{fault, quote, run, usage, Res, Stop, LONG, SHORT};

pub const ROLES: [&str; 3] = ["worker", "sender", "reader"];

/// Which repository an agent works on.
#[derive(Clone, PartialEq, Debug)]
pub enum Repo {
    /// The one of the machine.
    Base,
    Own(String),
    None,
}

/// What `coor` needs for a new agent.
#[derive(Clone)]
pub struct Access {
    pub coor: bool,
    pub role: String,
    /// The admin login of the broker makes the token. None: the sign-in with GitHub.
    pub admin: Option<PathBuf>,
}

#[derive(Clone)]
pub struct Worker {
    pub name: String,
    pub profile: String,
    pub repo: Repo,
}

pub fn folder(c: &Ctx, name: &str) -> PathBuf {
    c.home.join("agents").join(name)
}

/// The repository of the machine: from the settings of roost, else the channel of coor.
pub fn base_repo(c: &Ctx, s: &Settings) -> Option<String> {
    s.base_repo().or_else(|| channel(c).map(|r| format!("https://github.com/{r}")))
}

/// The channel of your own coor login, `OWNER/NAME`.
pub fn channel(c: &Ctx) -> Option<String> {
    let text = std::fs::read_to_string(c.home.join(".coor/config.toml")).ok()?;
    let doc = text.parse::<toml_edit::DocumentMut>().ok()?;
    let name = doc.get("channel")?.as_str()?;
    crate::roost::good_repo(name).ok()?;
    Some(name.to_string())
}

/// The name of an agent on the broker. With a sign-in at GitHub it is `gh-NUMBER.NAME`.
fn agent_id(home: &Path, name: &str) -> String {
    let id = || {
        let text = std::fs::read_to_string(home.join("config.toml")).ok()?;
        let id = text.parse::<toml_edit::DocumentMut>().ok()?.get("agent_id")?.as_str()?.to_string();
        (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))).then_some(id)
    };
    id().unwrap_or_else(|| name.into())
}

/// A clone that stands in the folder of an agent already, for example from homebase 0.1.
fn clone_in(folder: &Path) -> Option<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path()).collect();
    all.sort();
    all.into_iter().find(|p| p.join(".git").exists())
}

/// The lines of one session.
fn lines(c: &Ctx, w: &Worker, access: &Access, repo: &str) -> String {
    let q = |t: &str| toml_edit::value(t).to_string().trim().to_string();
    let place = folder(c, &w.name);
    let old = clone_in(&place);
    let dir = old.clone().unwrap_or_else(|| place.join(if repo.is_empty() { "work".into() } else { folder_of(repo) }));
    let mut t =
        format!("[[session]]\nname = {}\nprofile = {}\ndir = {}\n", q(&w.name), q(&w.profile), q(&c.short(&dir)));
    if let (Repo::Own(r), None) = (&w.repo, &old) {
        t += &format!("repo = {}\n", q(r));
    }
    if w.repo == Repo::None && old.is_none() {
        t += "repo = \"\"\n";
    }
    if access.coor {
        t += &format!("home = {}\n", q(&c.short(&place.join("coor"))));
    }
    t
}

/// The address that a worker clones. Empty: none.
fn address(c: &Ctx, s: &Settings, w: &Worker) -> Res<String> {
    match &w.repo {
        Repo::Own(r) => Ok(r.clone()),
        Repo::None => Ok(String::new()),
        Repo::Base => match base_repo(c, s) {
            Some(r) => Ok(r),
            None if clone_in(&folder(c, &w.name)).is_some() => Ok(String::new()),
            None => usage("which repository? Add --repo OWNER/NAME (or an address, or a path), or --repo none"),
        },
    }
}

/// Adds the workers that roost does not know yet to its settings, and the base repository when
/// there is none. Gives the lines and the names that are new.
pub fn add_sessions(c: &Ctx, s: &mut Settings, all: &[Worker], access: &Access) -> Res<(String, Vec<String>)> {
    let known = s.sessions(&c.home);
    let (mut new, mut names) = (String::new(), Vec::new());
    for w in all {
        if known.iter().any(|k| k.name == w.name) {
            c.ok(&format!("roost knows {}", w.name));
            continue;
        }
        if !s.profiles().contains(&w.profile) {
            return usage(format!("there is no profile '{}'. The profiles: {}", w.profile, s.profiles().join(" ")));
        }
        let repo = address(c, s, w)?;
        if w.repo == Repo::Base && s.base_repo().is_none() && !repo.is_empty() {
            s.set_base_repo(&repo)?;
            new += &format!("repo = \"{repo}\"      # above the first [\n\n");
        }
        let l = lines(c, w, access, &repo);
        s.add_session(&l)?;
        new += &format!("{l}\n");
        names.push(w.name.clone());
    }
    Ok((new, names))
}

/// Makes what a session needs and does not have: folder, clone, login on the broker, rules.
pub fn make(c: &mut Ctx, name: &str, access: &Access) -> Res {
    let s = if c.have("roost") { Settings::load(c)?.session(&c.home, name) } else { None };
    let place = folder(c, name);
    let (program, home) = match &s {
        Some(s) => {
            make_folder(c, s)?;
            (s.program.clone(), s.home.clone())
        }
        None => return fault(format!("roost does not know {name}")),
    };
    if let Some(home) = home {
        if home == place.join("coor") {
            let dir = s.as_ref().and_then(|s| s.dir.clone()).unwrap_or_default();
            broker_login(c, name, &program, access, &["--workdir".into(), dir.display().to_string()])?;
        } else if !home.join("credentials").is_file() {
            c.todo(&format!(
                "{name} has its coor folder in {}, and there is no login: coor login --home {}",
                c.short(&home),
                quote(&c.short(&home))
            ));
        }
    }
    rules(c, name, &program)
}

/// Without roost: coor makes the folder and the clone, and `start.sh` starts the agent.
pub fn make_without_roost(c: &mut Ctx, w: &Worker, kind: Kind, access: &Access) -> Res {
    if kind == Kind::Local {
        return usage("an agent with a model server needs roost: homebase install roost");
    }
    let place = folder(c, &w.name);
    let more = match &w.repo {
        Repo::Base => Vec::new(),
        Repo::Own(r) => match github_name(r) {
            Some(n) => vec!["--repo".to_string(), n],
            None => return usage("without roost, the repository is OWNER/NAME on GitHub"),
        },
        Repo::None => {
            let dir = place.join("work");
            make_empty(c, &dir)?;
            vec!["--workdir".into(), dir.display().to_string()]
        }
    };
    broker_login(c, &w.name, kind.program(), access, &more)?;
    rules(c, &w.name, kind.program())
}

fn make_empty(c: &mut Ctx, dir: &Path) -> Res {
    if dir.is_dir() || !c.change(&format!("make the folder {}", dir.display())) {
        return Ok(());
    }
    std::fs::create_dir_all(dir).map_err(|e| Stop::Fault(format!("cannot make {}: {e}", dir.display())))
}

fn make_folder(c: &mut Ctx, s: &Session) -> Res {
    let Some(dir) = &s.dir else { return Ok(()) };
    if dir.is_dir() {
        c.ok(&dir.display().to_string());
        return Ok(());
    }
    if s.repo.is_empty() {
        return make_empty(c, dir);
    }
    if !c.change(&format!("clone {} into {}: roost setup {}", s.repo, dir.display(), s.name)) {
        return Ok(());
    }
    // git may ask for a login, and shows how far it is.
    if show(c.command("roost").arg("setup").arg(&s.name))? && dir.is_dir() {
        return Ok(());
    }
    fault(format!("roost could not make the folder of {}. Mend what it says and run this again", s.name))
}

/// In front in a terminal, and without any input elsewhere.
fn show(cmd: &mut Command) -> Res<bool> {
    if !crate::ui::is_terminal() {
        cmd.stdin(std::process::Stdio::null());
    }
    in_front(cmd)
}

fn broker_login(c: &mut Ctx, name: &str, program: &str, access: &Access, more: &[String]) -> Res {
    let place = folder(c, name);
    let made = place.join("start.sh").is_file();
    if made && run(c.command("coor").args(["agent", "new", name, "--check"]), LONG)?.ok() {
        c.ok(&place.display().to_string());
        return Ok(());
    }
    let mut args: Vec<String> = ["agent", "new", name].map(String::from).to_vec();
    if !made {
        args.extend(["--mode", "wrap", "--tool", program, "--role", &access.role].map(String::from));
        args.extend(more.iter().cloned());
    }
    let has_login = place.join("coor/credentials").metadata().is_ok_and(|m| m.len() > 0);
    let how = match &access.admin {
        _ if has_login => String::new(),
        Some(a) => format!(", with a token from the admin login {}", c.short(a)),
        None => ", with your sign-in at GitHub".into(),
    };
    if !c.change(&format!("make the agent {name} in {}: coor agent new{how}", place.display())) {
        return Ok(());
    }
    if c.which("coor").is_none() {
        return fault("coor is missing: homebase install coor");
    }
    if let (Some(admin), false) = (&access.admin, has_login) {
        // The token goes from file to file: never on the screen or on a command line.
        let token = c.work_folder()?.join(format!("{name}.token"));
        let _ = std::fs::remove_file(&token);
        let mut t = c.command("coor");
        t.args(["token", "issue", name, "--role", &access.role, "--out"]).arg(&token).arg("--home").arg(admin);
        if !run(&mut t, SHORT * 4)?.ok() {
            // Its output is not shown: homebase cannot know that no token is in it.
            return fault(format!("coor made no token for {name}. See: coor doctor --home {}", quote(&c.short(admin))));
        }
        args.extend(["--token-file".into(), token.display().to_string()]);
    }
    if show(c.command("coor").args(&args))? {
        return Ok(());
    }
    if let Some(admin) = access.admin.as_ref().filter(|_| !place.join("coor/credentials").is_file()) {
        let a = quote(&c.short(admin));
        c.todo(&format!(
            "a token was made that nobody has: coor token list --home {a}, then coor token revoke ID --home {a}"
        ));
    }
    fault(format!("coor could not finish {name}. Mend what it says and run this again"))
}

/// Claude Code also reads the CLAUDE.md of the folders above its own.
fn rules(c: &mut Ctx, name: &str, program: &str) -> Res {
    if program == "claude" && c.have("buildq") {
        c.put("buildq", &folder(c, name).join("CLAUDE.md"), Mode::Keep, include_str!("../settings/agent-rules.md"))?;
    }
    Ok(())
}

/// What a session does not have yet.
#[derive(PartialEq, Debug)]
pub enum Lack {
    Folder,
    /// The file with the login of coor.
    Broker,
    /// The private file for the model server, or it is not private.
    Key(PathBuf),
    /// The sign-in of the agent program.
    Program(&'static str),
}

pub fn lacks(c: &Ctx, s: &Session) -> Vec<Lack> {
    let mut all = Vec::new();
    if s.dir.as_ref().is_some_and(|d| !d.is_dir()) {
        all.push(Lack::Folder);
    }
    if s.home.as_ref().is_some_and(|h| !h.join("credentials").is_file()) {
        all.push(Lack::Broker);
    }
    if let Some(f) = &s.env_file {
        use std::os::unix::fs::PermissionsExt;
        if !f.metadata().is_ok_and(|m| m.permissions().mode() & 0o077 == 0) {
            all.push(Lack::Key(f.clone()));
        }
    } else if let Some(p) = program_login(c, &s.program).filter(|_| !s.other) {
        all.push(Lack::Program(p));
    }
    all
}

/// The agent program that has no login on this machine. homebase looks only if the file exists.
fn program_login(c: &Ctx, program: &str) -> Option<&'static str> {
    let given = |v: &str| std::env::var_os(v).filter(|v| !v.is_empty()).map(PathBuf::from);
    let (name, file) = match program {
        "claude" => {
            ("claude", given("CLAUDE_CONFIG_DIR").unwrap_or_else(|| c.home.join(".claude")).join(".credentials.json"))
        }
        "codex" => ("codex", given("CODEX_HOME").unwrap_or_else(|| c.home.join(".codex")).join("auth.json")),
        _ => return None,
    };
    // On a Mac, the login of claude is in the key chain.
    (cfg!(target_os = "linux") && !file.is_file()).then_some(name)
}

/// Another profile or repository for a worker that is there.
pub fn change(
    c: &mut Ctx,
    name: &str,
    profile: Option<&str>,
    repo: Option<&Repo>,
    new: &[Profile],
    access: &Access,
) -> Res {
    need_new(c)?;
    let mut s = Settings::load(c)?;
    let Some(old) = s.session(&c.home, name) else {
        return usage(format!("roost knows no '{name}'. See: homebase worker list"));
    };
    let mut lines = String::new();
    for p in new {
        write_key(c, p)?;
        lines += &format!("{}\n", s.set_profile(p, &c.home)?);
    }
    if let Some(p) = profile {
        if !s.profiles().iter().any(|q| q == p) {
            return usage(format!("there is no profile '{p}'. The profiles: {}", s.profiles().join(" ")));
        }
    }
    let place = match repo {
        None => None,
        Some(r) => {
            let w = Worker { name: name.into(), profile: String::new(), repo: r.clone() };
            let url = address(c, &s, &w)?;
            let dir = folder(c, name).join(if url.is_empty() { "work".into() } else { folder_of(&url) });
            Some((url, c.short(&dir)))
        }
    };
    s.change_session(name, profile, place.as_ref().map(|(a, b)| (a.as_str(), b.as_str())))?;
    let new = s.session(&c.home, name);
    if new.as_ref() == Some(&old) && lines.is_empty() {
        c.ok(&format!("{name} is like that already"));
        return Ok(());
    }
    lines += &format!("# in the [[session]] with name = \"{name}\"\n");
    if let Some(p) = profile {
        lines += &format!("profile = \"{p}\"      # and take out its command\n");
    }
    if let Some((r, d)) = &place {
        lines += &format!("repo = \"{r}\"\ndir = \"{d}\"\n");
    }
    let mut what: Vec<String> = profile.iter().map(|p| format!("profile {p}")).collect();
    what.extend(place.iter().map(|(r, _)| format!("repository {}", if r.is_empty() { "none" } else { r })));
    if !s.save(c, &format!("{name}: {}", what.join(", ")), &lines)? {
        c.incomplete = true;
        return Err(Stop::Told);
    }
    make(c, name, access)?;
    if new.is_some_and(|n| n.program != old.program || n.dir != old.dir) && folder(c, name).join("start.sh").exists() {
        c.info(&format!("to start it by hand: roost run {name} (start.sh is still for what it was before)"));
    }
    c.todo(&format!(
        "{name} takes this when it starts again: roost restart {name} (it waits until the session is not busy)"
    ));
    Ok(())
}

/// Takes a worker out of the settings of roost. Its session, folder and login stay.
pub fn remove(c: &mut Ctx, name: &str) -> Res {
    let mut s = Settings::load(c)?;
    let Some(old) = s.session(&c.home, name) else {
        return usage(format!("roost knows no '{name}'. See: homebase worker list"));
    };
    s.remove_session(name)?;
    if !s.save(c, &format!("without {name}"), &format!("# take out the [[session]] with name = \"{name}\""))? {
        c.incomplete = true;
        return Err(Stop::Told);
    }
    c.info(&format!(
        "Not removed: {}, its login, its conversations, and its session if it runs now.",
        c.short(&folder(c, name))
    ));
    if let Some(home) = &old.home {
        let id = agent_id(home, name);
        c.info(&format!("To end its login on the broker: coor token revoke --agent {id} --home ADMIN-FOLDER"));
    }
    Ok(())
}

pub fn list(c: &Ctx) -> Res {
    let s = Settings::load(c)?;
    for w in s.sessions(&c.home) {
        let dir = w.dir.as_ref().map(|d| c.short(d)).unwrap_or_default();
        crate::util::say(&format!("{:<20} {:<16} {dir}", w.name, w.profile.as_deref().unwrap_or(&w.program)));
    }
    if s.sessions(&c.home).is_empty() {
        crate::util::say(&format!("no workers in {}", c.short(&file(c))));
    }
    Ok(())
}
