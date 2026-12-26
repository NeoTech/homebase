//! What only a person can do: logins and packages. homebase shows what to type, waits, and looks
//! if it worked. What is left is read from the machine each time, so it can stop at any point.

use std::path::PathBuf;
use std::process::Command;

use crate::ctx::{Ctx, Secret};
use crate::roost::{good_url, Session, Settings};
use crate::tools::{coor_connected, in_front, needs, start_roost};
use crate::ui::{ask_for, menu, tell, title, yes_no, Reply};
use crate::util::{fault, quote, run, say, Res};
use crate::workers::{lacks, Access, Lack};

const BROKER_GUIDE: &str = "https://github.com/NeoTech/homebase/blob/main/docs/broker.md";

/// One thing that is left, as text and as a command.
pub struct Left {
    pub text: String,
    pub command: String,
}

fn started(c: &Ctx, s: &Session) -> bool {
    // Claude Code keeps the conversations of a folder under its path with '-' for all signs.
    let Some(dir) = s.dir.as_ref().and_then(|d| d.canonicalize().ok()).filter(|_| s.program == "claude") else {
        return s.program != "claude";
    };
    let name: String =
        dir.display().to_string().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let base = std::env::var_os("CLAUDE_CONFIG_DIR").map_or_else(|| c.home.join(".claude"), PathBuf::from);
    base.join("projects").join(name).is_dir()
}

/// Started by hand once, with a login. A session that roost looks after counts too.
fn ready(c: &Ctx, s: &Session) -> bool {
    !lacks(c, s).iter().any(|l| matches!(l, Lack::Program(_))) && (started(c, s) || c.sys.enabled(c, "roost.timer"))
}

fn sessions(c: &Ctx) -> Vec<Session> {
    let all = Settings::load(c).map(|s| s.sessions(&c.home)).unwrap_or_default();
    all.into_iter().filter(|s| !s.other).collect()
}

/// The workers that are in the settings, but have no folder or no login on the broker.
pub fn half_made(c: &Ctx) -> Vec<Session> {
    let half = |s: &Session| lacks(c, s).iter().any(|l| matches!(l, Lack::Folder | Lack::Broker));
    sessions(c).into_iter().filter(half).collect()
}

fn key_missing(c: &Ctx, s: &Session) -> bool {
    lacks(c, s).iter().any(|l| matches!(l, Lack::Key(_)))
}

pub fn left(c: &Ctx) -> Vec<Left> {
    let mut all = Vec::new();
    let mut add = |text: String, command: String| all.push(Left { text, command });
    let work = c.which("coor").is_some() || c.which("roost").is_some();
    if c.which("coor").is_some() && !coor_connected(c) {
        add("connect to the broker".into(), "coor join OWNER/REPOSITORY --interactive".into());
    }
    if !work {
        return all;
    }
    for s in half_made(c) {
        add(format!("folder and login of {}", s.name), format!("homebase worker add {}", s.name));
    }
    for s in sessions(c).iter().filter(|s| key_missing(c, s)) {
        let p = s.profile.clone().unwrap_or_default();
        add(format!("address and key of the model server for {}", s.name), format!("homebase profile set {p}"));
    }
    for s in sessions(c).iter().filter(|s| !ready(c, s)) {
        add(format!("first start of {}", s.name), format!("roost run {}", s.name));
    }
    if crate::roost::file(c).exists() && c.which("roost").is_some() && !c.sys.enabled(c, "roost.timer") {
        add("let roost look after the sessions".into(), "homebase install roost".into());
    }
    all
}

/// Shows a command, runs it here if the person wants that, and looks if it worked.
fn step(c: &Ctx, what: &str, line: &str, cmd: Option<Command>, good: impl Fn(&Ctx) -> bool) -> Res<bool> {
    let mut cmd = cmd;
    loop {
        tell(what);
        say(&format!("\n    {line}\n"));
        let mut items = vec!["I did it somewhere else: look now".to_string(), "Later".into()];
        if cmd.is_some() {
            items.insert(0, "Run it here now".into());
        }
        let at = match menu(&items, 0)? {
            Reply::Back => return Ok(false),
            Reply::Got(i) => i + usize::from(cmd.is_none()),
        };
        if at == 2 {
            return Ok(false);
        }
        let ran = match (&mut cmd, at) {
            (Some(cmd), 0) => in_front(cmd)?,
            _ => false,
        };
        say("");
        if good(c) || ran && at == 0 {
            tell("That worked.");
            return Ok(true);
        }
        tell("It is not there yet.");
    }
}

/// Packages of the system. homebase never asks for root; it shows the line.
pub fn packages(c: &Ctx, tools: &[&str]) -> Res {
    let wanted = |n: &str| match n {
        "tmux" => tools.contains(&"roost"),
        "sccache" => tools.contains(&"sccache"),
        "cargo" => {
            (tools.contains(&"buildq") && c.which("buildq").is_none())
                || (tools.contains(&"roost") && c.which("roost").is_none())
        }
        "curl" => tools.contains(&"coor"),
        _ => true,
    };
    let missing: Vec<_> = needs(c).into_iter().filter(|(n, _)| wanted(n) && c.which(n).is_none()).collect();
    if missing.is_empty() {
        return Ok(());
    }
    title("Programs that are missing");
    let rust = missing.iter().any(|(n, _)| *n == "cargo");
    let names: Vec<&str> = missing.iter().map(|(n, _)| *n).filter(|n| *n != "cargo").collect();
    if rust {
        step(
            c,
            "Rust builds the tools. Open https://rustup.rs and do what it says. In another terminal:",
            "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh",
            None,
            |c| c.which("cargo").is_some(),
        )?;
    }
    if !names.is_empty() {
        let line = c.sys.packages(&names.join(" "));
        step(
            c,
            "This needs the administrator of the machine, so homebase does not run it. In another terminal:",
            &line,
            None,
            |c| names.iter().all(|n| c.which(n).is_some()),
        )?;
    }
    Ok(())
}

/// The connection of this account to the broker.
pub fn broker(c: &mut Ctx) -> Res<bool> {
    if coor_connected(c) || c.which("coor").is_none() {
        return Ok(true);
    }
    title("The broker");
    tell("The agents talk over a broker. One team has one broker, for all its machines. This account is not connected to one yet.");
    let begun = c.home.join(".coor/cloudflare.json").exists() || c.home.join(".coor/credentials-admin").exists();
    let items = [
        "My team has a broker: connect to it".into(),
        "Make a new broker (in your own Cloudflare account, about 15 minutes)".into(),
        "Later".to_string(),
    ];
    match menu(&items, usize::from(begun))? {
        Reply::Got(0) => join(c),
        Reply::Got(1) => new_broker(c),
        _ => Ok(false),
    }
}

fn join(c: &mut Ctx) -> Res<bool> {
    let base = Settings::load(c).ok().and_then(|s| s.base_repo()).and_then(|r| crate::roost::github_name(&r));
    let Some(repo) = ask_channel(base.as_deref())? else { return Ok(false) };
    let mut cmd = c.command("coor");
    cmd.args(["join", &repo, "--interactive"]);
    let what = "coor shows an address and a code. Open the address in a browser, on any device, and type the code.";
    let good = |c: &Ctx| {
        coor_connected(c) && run(c.command("coor").arg("doctor"), crate::util::SHORT * 2).is_ok_and(|d| d.ok())
    };
    step(c, what, &format!("coor join {repo} --interactive"), Some(cmd), good)
}

fn ask_channel(default: Option<&str>) -> Res<Option<String>> {
    let good = |t: &str| {
        crate::roost::good_repo(t)
            .ok()
            .and_then(|r| crate::roost::github_name(&r))
            .ok_or("Write it as OWNER/NAME.".to_string())
    };
    Ok(match ask_for("The repository of the team on GitHub (OWNER/NAME)", default, good)? {
        Reply::Got(r) => Some(r),
        Reply::Back => None,
    })
}

fn private(p: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata().is_ok_and(|m| m.len() > 0 && m.permissions().mode() & 0o077 == 0)
}

/// The steps of docs/broker.md. Each one is skipped when its result is there.
fn new_broker(c: &mut Ctx) -> Res<bool> {
    let dir = c.home.join(".coor");
    let (first, secret, admin) = (dir.join("cloudflare.json"), dir.join("credentials-admin"), dir.join("broker-admin"));
    if !secret.is_file() {
        title("A new broker, 1 of 3: Cloudflare");
        if !private(&first) {
            tell(&format!("1. Sign up at https://dash.cloudflare.com, open Workers & Pages once, and copy the Account ID.\n2. My Profile > API Tokens > Create Token: the template Create Additional Tokens. Let it end tomorrow.\n3. In another terminal, make a private file and open it:\n\n    umask 077; mkdir -p ~/.coor; nano ~/.coor/cloudflare.json\n\n4. Write into it:\n\n    [{{\"name\": \"broker\", \"kind\": \"bootstrap\",\n      \"account_id\": \"<account ID>\", \"api_token\": \"<token>\"}}]\n\nThe token goes only into this file. All steps with their reasons: {BROKER_GUIDE}"));
            if !step(
                c,
                "Is the file there, and private? If others can read it:",
                "chmod 700 ~/.coor; chmod 600 ~/.coor/cloudflare.json",
                None,
                move |_| private(&first),
            )? {
                return Ok(false);
            }
        }
        title("A new broker, 2 of 3: the deploy");
        let mut cmd = c.command("coor");
        cmd.args(["admin", "cloudflare", "init", "--account", "broker"]);
        if !step(
            c,
            "coor makes a smaller token for itself, which can only write Workers:",
            "coor admin cloudflare init --account broker",
            Some(cmd),
            |_| true,
        )? {
            return Ok(false);
        }
        let release = crate::tools::version(c, "coor").map(|[a, b, d]| format!("v{a}.{b}.{d}"));
        let release = release.unwrap_or_else(|| crate::tools::pinned("COOR_TAG"));
        let mut cmd = c.command("coor");
        cmd.args(["install", "--account", "broker", "--release", &release]);
        let line = format!("coor install --account broker --release {release}");
        let s = secret.clone();
        if !step(
            c,
            "coor puts the broker into your account. Note the address that it prints.",
            &line,
            Some(cmd),
            move |_| private(&s),
        )? {
            return Ok(false);
        }
    }
    title("A new broker, 3 of 3: the logins");
    let Reply::Got(url) =
        ask_for("The address that coor printed (https://coor-broker.<name>.workers.dev)", None, |t| {
            good_url(t)
                .and_then(|u| if u.starts_with("https://") { Ok(u) } else { Err("It begins with https://.".into()) })
        })?
    else {
        return Ok(false);
    };
    let Some(repo) = ask_channel(None)? else { return Ok(false) };
    let text = format!("worker_url = \"{url}\"\nchannel = \"{repo}\"\n");
    let key = std::fs::read_to_string(&secret)
        .map(Secret::new)
        .map_err(|e| format!("cannot read {}: {e}", secret.display()))?;
    let write = |c: &mut Ctx| {
        c.put_private(&admin.join("credentials"), "a copy of the admin login", &key)?;
        c.put_private(&admin.join("config.toml"), "the address for the admin login", &Secret::new(text.clone()))?;
        c.put_private(&dir.join("config.toml"), "the address for the agents", &Secret::new(text.clone()))
    };
    if !crate::guide::confirm(c, &write)? {
        return Ok(false);
    }
    write(c)?;
    use std::os::unix::fs::PermissionsExt;
    for d in [&dir, &admin] {
        std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("cannot make {} private: {e}", d.display()))?;
    }
    tell(&format!("Keep a safe copy of ~/.coor/credentials-admin.\nIf people should get their logins themselves with GitHub, do step 5 of {BROKER_GUIDE}.\nLast, end the first token:\n\n    coor admin cloudflare init --account broker --revoke-bootstrap\n"));
    Ok(true)
}

/// The first start of each new agent, by hand.
pub fn first_starts(c: &mut Ctx, only: &[String]) -> Res<bool> {
    let mut good = true;
    for s in sessions(c) {
        if !only.is_empty() && !only.contains(&s.name)
            || ready(c, &s)
            || half_made(c).contains(&s)
            || key_missing(c, &s)
        {
            continue;
        }
        title(&format!("First start of {}", s.name));
        let program = if s.env_file.is_some() {
            "It asks if you trust its folder"
        } else {
            "It shows how to log in, and asks if you trust its folder"
        };
        let end = if s.program == "codex" { "/quit" } else { "/exit" };
        let mut cmd = c.command("roost");
        cmd.arg("run").arg(&s.name);
        good &= step(
            c,
            &format!("{program}. Answer it, and then type {end} to come back here."),
            &format!("roost run {}", s.name),
            Some(cmd),
            |c| ready(c, &s),
        )?;
    }
    Ok(good)
}

/// Does everything that is left, as far as the person wants.
pub fn finish(c: &mut Ctx, access: &Access, only: &[String]) -> Res {
    broker(c)?;
    let half: Vec<Session> = half_made(c).into_iter().filter(|s| only.is_empty() || only.contains(&s.name)).collect();
    if !half.is_empty() && (coor_connected(c) || half.iter().all(|s| s.home.is_none())) {
        title("Folders and logins");
        let access = Access { admin: access.admin.clone().or_else(|| crate::job::admin_folder(c)), ..access.clone() };
        let make = |c: &mut Ctx| {
            for s in &half {
                c.head(&s.name);
                c.step(|c| crate::workers::make(c, &s.name, &access))?;
            }
            Ok(())
        };
        if crate::guide::confirm(c, &make)? {
            make(c)?;
        }
    }
    let started = first_starts(c, only)?;
    if !started || !half_made(c).is_empty() || !crate::roost::file(c).exists() || c.which("roost").is_none() {
        return Ok(());
    }
    if !c.sys.enabled(c, "roost.timer") {
        title("roost");
        match yes_no("All workers are ready. Shall roost look after them from now on", true)? {
            Reply::Got(true) => {
                c.step(start_roost)?;
            }
            _ => tell("Later: homebase install roost"),
        }
    }
    Ok(())
}

/// Without a terminal: the list, and an error when there is something.
pub fn show_left(c: &Ctx) -> Res {
    let all = left(c);
    if all.is_empty() {
        say("Nothing is left to do.");
        return Ok(());
    }
    for l in &all {
        say(&format!("TO DO   {}: {}", l.text, l.command));
    }
    fault("a person does these steps in a terminal; `homebase` there shows them one after the other")
}

/// For the line that shows how to look at a session.
pub fn look_hint(c: &Ctx) -> Option<String> {
    let text = std::fs::read_to_string(crate::roost::file(c)).ok()?;
    let doc = text.parse::<toml_edit::DocumentMut>().ok()?;
    let name = doc.get("tmux_session").and_then(|n| n.as_str()).unwrap_or("main").to_string();
    c.sys.enabled(c, "roost.timer").then(|| format!("tmux attach -t {}", quote(&name)))
}
