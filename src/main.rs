//! homebase: makes one server ready for several coding agents. Without arguments it asks; each
//! step can also be given on the command line. See README.md.

mod check;
mod ctx;
mod guide;
mod job;
mod models;
mod os;
mod person;
mod release;
mod roost;
mod sys;
mod tools;
mod ui;
mod util;
mod workers;

use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;

use ctx::{Ctx, Secret};
use job::{worker, Job, Wish};
use roost::{good_key, good_model, good_name, good_repo, good_url, Kind, Server};
use util::{complain, fault, say, usage, Res, Stop};
use workers::{Access, Repo};

const HELP: &str = "\
Makes one server ready for several coding agents.

  homebase                          asks, and does it with you (in a terminal)
  homebase check [--json]           what is there and what is missing
  homebase doctor [--json]          the same without the programs that an install needs
  homebase setup                    tools and workers in one go:
      --tools coor,sccache,buildq,roost   (default: all)
      --repo REPO                   the repository that all agents work on
      --workers anna,ben            new workers, or none
      --coordinator NAME            and one coordinator
      and the options of install and of worker add
  homebase install [TOOL...]        coor, sccache, buildq, roost; without a name: all
      --threads N --builds N        for buildq (default: from this machine)
  homebase worker add NAME...       a session, a folder and a login for each agent
      --profile P                   claude, claude-local, codex, coordinator, or your own
      --repo REPO                   OWNER/NAME, an address, a path or none
                                    (default: the repository of the machine)
      --role worker|sender|reader   what it may do on the broker (default: worker)
      --admin-home FOLDER           make the tokens with this admin login of coor;
                                    without it, coor asks you to sign in with GitHub
      --no-coor                     without the broker
      and the options of profile set, for a new profile
  homebase worker change NAME [--profile P] [--repo REPO]
  homebase worker remove NAME       only from the settings; its folder and login stay
  homebase worker list
  homebase profile set P            a kind of agent; new, or change it
      --kind claude|claude-local|codex
      --remote-control              for claude with a login at claude.ai
      --url ADDRESS --model NAME    for claude-local: your model server
      --key-file FILE, --key-stdin  its key; never on the command line
      --always                      comes back also after a normal end
  homebase profile list
  homebase login [NAME...]          the steps that only a person can do, one by one
  homebase update [TOOL...]         the versions that this homebase knows
  homebase update --back TOOL       the version before
  homebase self-update [--check]    the newest release of homebase itself
  homebase remove [TOOL...]         takes out what homebase put in, and nothing else

  --dry-run    only say what would change (also: --check)
  --yes        do not ask before the changes
  --edit-mine  add lines also to settings that are yours; a dated copy stays
  --help, --version

`workers` is the same as `worker add`, `uninstall` as `remove`. Without a terminal, homebase
never asks: it does what the command says, or names what is missing. The exit code is 0 when all
is done, 1 when something is left to do, 2 for a wrong command.

HOMEBASE_SRC_COOR, HOMEBASE_SRC_BUILDQ and HOMEBASE_SRC_ROOST name a local folder with the
source, or with the finished program, to use in place of the known address.
";

/// The words of the command line. Each option is taken by the command that knows it.
struct Args {
    words: Vec<String>,
    options: Vec<(String, Option<String>)>,
}

const WITH_VALUE: [&str; 16] = [
    "tools",
    "repo",
    "workers",
    "coordinator",
    "threads",
    "builds",
    "profile",
    "role",
    "admin-home",
    "kind",
    "url",
    "model",
    "key-file",
    "tool",
    "key",
    "token",
];

impl Args {
    fn parse(all: Vec<String>) -> Res<Args> {
        let mut a = Args { words: Vec::new(), options: Vec::new() };
        let mut all = all.into_iter();
        while let Some(w) = all.next() {
            let name = match w.as_str() {
                "-y" => "yes",
                "-h" => "help",
                "-V" => "version",
                _ => match w.strip_prefix("--") {
                    Some(n) => n,
                    None if w.starts_with('-') => return usage(format!("there is no option {w}")),
                    None => {
                        a.words.push(w);
                        continue;
                    }
                },
            };
            let (name, mut value) = match name.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (name, None),
            };
            if WITH_VALUE.contains(&name) && value.is_none() {
                value = Some(
                    all.next()
                        .filter(|v| !v.starts_with("--"))
                        .ok_or(Stop::Usage(format!("--{name} needs a value")))?,
                );
            }
            a.options.push((name.into(), value));
        }
        Ok(a)
    }

    fn flag(&mut self, name: &str) -> Res<bool> {
        let n = self.options.len();
        if self.options.iter().any(|(k, v)| k == name && v.is_some()) {
            return usage(format!("--{name} has no value"));
        }
        self.options.retain(|(k, _)| k != name);
        Ok(self.options.len() < n)
    }

    fn value(&mut self, name: &str) -> Option<String> {
        let found = self.options.iter().rev().find(|(k, _)| k == name).and_then(|(_, v)| v.clone());
        self.options.retain(|(k, _)| k != name);
        found
    }

    fn number(&mut self, name: &str) -> Res<Option<u64>> {
        self.value(name)
            .map(|v| {
                v.parse()
                    .ok()
                    .filter(|n| (1..=1024).contains(n))
                    .ok_or(Stop::Usage(format!("--{name} needs a number from 1 to 1024")))
            })
            .transpose()
    }

    /// All options are taken now. A wrong one is named without its value: it could be a secret.
    fn end(&self) -> Res {
        match self.options.first().map(|(k, _)| k.as_str()) {
            None => Ok(()),
            Some(k @ ("key" | "token")) => {
                usage(format!("--{k}: a secret never goes on a command line. Use --key-file FILE or --key-stdin"))
            }
            Some(k) => usage(format!("this command has no option --{k}. See: homebase --help")),
        }
    }

    fn no_words(&self, command: &str) -> Res {
        match self.words.first() {
            None => Ok(()),
            Some(_) => usage(format!("{command} takes no names")),
        }
    }
}

/// What goes with every command that changes something.
struct How {
    yes: bool,
}

/// Does it: with `--dry-run` only in words, in a terminal after a question, else at once.
fn go(c: &mut Ctx, how: &How, what: &dyn Fn(&mut Ctx) -> Res) -> Res {
    if !c.dry && !how.yes && ui::is_terminal() {
        let (changes, _) = c.plan(|c| what(c))?;
        if !changes.is_empty() && !guide::confirm(c, what)? {
            return Err(Stop::Told);
        }
    }
    let r = what(c);
    if let Err(Stop::Quit) = r {
        return r;
    }
    if c.changes == 0 {
        say("Nothing changed.");
    } else if c.dry {
        say(&format!("Nothing changed. {} things would change.", c.changes));
    }
    r?;
    if c.incomplete {
        complain("Not complete: see the lines above.");
        return Err(Stop::Told);
    }
    Ok(())
}

fn main() -> ExitCode {
    os::catch_signals();
    let result = real_main();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(Stop::Told) => ExitCode::from(1),
        Err(Stop::Fault(t)) => {
            complain(&format!("homebase: {t}"));
            ExitCode::from(1)
        }
        Err(Stop::Usage(t)) => {
            complain(&format!("homebase: {t}"));
            ExitCode::from(2)
        }
        Err(Stop::Quit) => {
            complain("\nStopped. What is done stays done; start homebase again to go on.");
            ExitCode::from(if util::stopped() { 130 } else { 0 })
        }
    }
}

fn real_main() -> Res {
    let mut a = Args::parse(std::env::args().skip(1).collect())?;
    if a.flag("help")? {
        util::print(HELP);
        return Ok(());
    }
    if a.flag("version")? {
        say(&format!("homebase {}", env!("CARGO_PKG_VERSION")));
        return Ok(());
    }
    if os::is_root() {
        return usage("do not run homebase as root. Use the account in which the agents run");
    }
    let mut c = Ctx::new(sys::this())?;
    c.edit_yours = a.flag("edit-mine")?;
    let how = How { yes: a.flag("yes")? };
    if cfg!(windows) {
        works_on_windows(&a.words)?;
    }
    if a.words.is_empty() {
        a.end()?;
        if !ui::is_terminal() {
            util::print(HELP);
            return usage("without a terminal, name a command, for example: homebase check");
        }
        return guide::run(&mut c);
    }
    let command = a.words.remove(0);
    c.dry = a.flag("dry-run")? | a.flag("check")?;
    let c = &mut c;
    match command.as_str() {
        "check" | "doctor" => {
            a.no_words(&command)?;
            let json = a.flag("json")?;
            a.end()?;
            let r = check::look(c, command == "check");
            if json {
                say(&r.json());
            } else {
                r.show();
                say(&if r.faults() == 0 { "All is well.".into() } else { format!("{} to fix.", r.faults()) });
            }
            if r.faults() > 0 {
                return Err(Stop::Told);
            }
            Ok(())
        }
        "setup" => setup(c, a, &how),
        "install" => {
            let limits = tools::Limits { threads: a.number("threads")?, builds: a.number("builds")? };
            let tools = tools::pick(&a.words)?;
            a.end()?;
            go(c, &how, &|c| {
                for t in &tools {
                    c.head(t);
                    c.step(|c| tools::install(c, t, &limits))?;
                }
                Ok(())
            })
        }
        "worker" => {
            let what = if a.words.is_empty() { String::new() } else { a.words.remove(0) };
            match what.as_str() {
                "add" => add(c, a, &how, false),
                "change" => change(c, a, &how),
                "remove" => {
                    a.end()?;
                    let [name] = a.words.as_slice() else {
                        return usage("name one worker: homebase worker remove anna");
                    };
                    go(c, &how, &|c| c.step(|c| workers::remove(c, name)).map(|_| ()))
                }
                "list" => {
                    a.end()?;
                    a.no_words("worker list")?;
                    workers::list(c)
                }
                _ => usage("worker add, change, remove or list?"),
            }
        }
        "workers" => add(c, a, &how, true),
        "profile" => profile(c, a, &how),
        "login" => {
            a.end()?;
            if let Some(n) = a.words.iter().find(|n| good_name(n).is_err()) {
                return usage(format!("'{n}' is no name of a worker"));
            }
            if c.dry || !ui::is_terminal() {
                return person::show_left(c);
            }
            let access = Access { coor: true, role: "worker".into(), admin: None };
            person::finish(c, &access, &a.words)?;
            person::show_left(c)
        }
        "update" => {
            let back = a.flag("back")?;
            let tools = tools::pick(&a.words)?;
            a.end()?;
            if !back {
                return go(c, &how, &|c| tools.iter().try_for_each(|t| c.step(|c| tools::update(c, t)).map(|_| ())));
            }
            let ([tool], 1) = (tools.as_slice(), a.words.len()) else {
                return usage("name one tool: homebase update --back buildq");
            };
            go(c, &how, &|c| c.step(|c| tools::go_back(c, tool)).map(|_| ()))
        }
        "self-update" => {
            a.no_words("self-update")?;
            a.end()?;
            release::self_update(c)
        }
        "remove" | "uninstall" => {
            let tools = tools::pick(&a.words)?;
            a.end()?;
            go(c, &how, &|c| guide::remove_tools(c, &tools))
        }
        "help" => {
            util::print(HELP);
            Ok(())
        }
        _ => usage(format!("there is no command '{command}'. See: homebase --help")),
    }
}

/// The other commands write logins, or settings for services and sessions, and nothing of that is
/// ready for Windows.
fn works_on_windows(words: &[String]) -> Res {
    const GOOD: [&str; 8] = ["self-update", "check", "doctor", "install", "update", "remove", "uninstall", "help"];
    match words.first() {
        Some(w) if GOOD.contains(&w.as_str()) => Ok(()),
        Some(w) if w == "setup" || w == "login" || w.starts_with("worker") || w == "profile" => usage(format!(
            "'{w}' does not work on Windows yet. Here homebase has check, install, update and remove, for coor, sccache and buildq"
        )),
        Some(_) => Ok(()), // `real_main` says that there is no such command
        None => usage("on Windows, name a command: homebase check, or homebase install coor sccache buildq"),
    }
}

fn repo(text: Option<String>) -> Res<Repo> {
    match text.as_deref() {
        None => Ok(Repo::Base),
        Some("none") => Ok(Repo::None),
        Some(t) => good_repo(t).map(Repo::Own).map_err(Stop::Usage),
    }
}

/// The options that describe a profile.
fn wish(a: &mut Args) -> Res<Wish> {
    let kind = a.value("kind").map(|k| Kind::parse(&k)).transpose().map_err(Stop::Usage)?;
    let url = a.value("url").map(|u| good_url(&u)).transpose().map_err(Stop::Usage)?;
    let model = a.value("model").map(|m| good_model(&m)).transpose().map_err(Stop::Usage)?;
    let (file, stdin) = (a.value("key-file"), a.flag("key-stdin")?);
    let key = match (file, stdin) {
        (Some(_), true) => return usage("--key-file or --key-stdin, not both"),
        (Some(f), false) => Some(std::fs::read_to_string(&f).map_err(|e| format!("cannot read {f}: {e}"))?),
        (None, true) if ui::is_terminal() || std::io::IsTerminal::is_terminal(&std::io::stdin()) => {
            return usage("--key-stdin reads from a pipe. In a terminal, `homebase` asks for the key");
        }
        (None, true) => {
            let mut t = String::new();
            std::io::stdin().take(64 << 10).read_to_string(&mut t).map_err(|e| format!("cannot read the key: {e}"))?;
            Some(t)
        }
        (None, false) => None,
    };
    let key = key.map(|k| Secret::new(k.trim().to_string()));
    if let Some(k) = &key {
        good_key(k).map_err(Stop::Usage)?;
    }
    let server = match (url, model) {
        (Some(url), Some(model)) => Some(Server { url, model, key, wait: true }),
        (None, None) if key.is_none() => None,
        (None, _) => return usage("--url is missing: the address of the model server"),
        (_, None) => return usage("--model is missing: the name of the model on the server"),
    };
    Ok(Wish { kind, server, remote_control: a.flag("remote-control")?, always: a.flag("always")? })
}

fn access(a: &mut Args) -> Res<Access> {
    let role = a.value("role").unwrap_or_else(|| "worker".into());
    if !workers::ROLES.contains(&role.as_str()) {
        return usage("the role is reader, sender or worker. An admin login is never for an agent");
    }
    let admin = a.value("admin-home").map(PathBuf::from);
    if let Some(f) = admin.as_ref().filter(|f| !f.is_dir()) {
        return usage(format!("{} is not a folder", f.display()));
    }
    let admin = admin.map(|f| f.canonicalize().unwrap_or(f));
    Ok(Access { coor: !a.flag("no-coor")?, role, admin })
}

fn names(words: &[String]) -> Res<Vec<String>> {
    guide::good_names(&words.join(" ")).map_err(Stop::Usage)
}

/// `worker add NAME...`, and `workers NAME... [--tool claude|codex]` of version 0.1.
fn add(c: &mut Ctx, mut a: Args, how: &How, old: bool) -> Res {
    let given = a.value("profile").or_else(|| a.value("tool")).or_else(|| old.then(|| "claude".into()));
    let (wish, access, repo) = (wish(&mut a)?, access(&mut a)?, repo(a.value("repo"))?);
    a.end()?;
    let names = names(&a.words)?;
    let terminal = ui::is_terminal() && !how.yes && !c.dry;
    if names.is_empty() {
        if terminal {
            return guide::add_worker(c);
        }
        return usage("name the workers: homebase worker add anna ben --profile claude");
    }
    if access.coor && !c.have("coor") {
        return fault("coor is missing: homebase install coor, or add --no-coor");
    }
    if !access.coor && !c.have("roost") {
        return fault("roost is missing: homebase install roost");
    }
    let mut job = Job::new(access);
    let known = roost::Settings::load(c)?.sessions(&c.home);
    let all_known = names.iter().all(|n| known.iter().any(|s| s.name == *n));
    let profile = match given {
        Some(p) => p,
        None if all_known => String::new(), // only what is missing
        None if terminal => match guide::ask_missing_profile(c, &mut job, &names.join(", "))? {
            Some(p) => p,
            None => return Ok(()),
        },
        None => {
            let there = roost::Settings::load(c)?.profiles().join(" ");
            let there = if there.is_empty() { String::new() } else { format!(" Profiles that are there: {there}.") };
            return usage(format!("--profile is missing: claude, claude-local, codex or coordinator.{there}"));
        }
    };
    if c.have("roost") && !profile.is_empty() && !all_known && job.profiles.is_empty() {
        job.profiles = guide::wished(c, &profile, &wish)?;
    }
    job.workers = names.iter().map(|n| worker(n, &profile, &repo)).collect();
    go(c, how, &|c| {
        if job.first(c)? && !c.incomplete {
            job.second(c)?;
        }
        Ok(())
    })?;
    if !c.dry {
        next_steps(c);
    }
    Ok(())
}

fn next_steps(c: &Ctx) {
    let left = person::left(c);
    if !left.is_empty() {
        let line = |t: &str, indent| say(&ui::wrap(t, ui::columns(), indent));
        line("Next, a person does this in a terminal (`homebase login` shows it step by step):", 0);
        for l in left {
            line(&format!("  {}: {}", l.text, l.command), 4);
        }
    }
}

fn change(c: &mut Ctx, mut a: Args, how: &How) -> Res {
    let profile = a.value("profile");
    let (wish, access) = (wish(&mut a)?, access(&mut a)?);
    let to = a.value("repo").map(|r| repo(Some(r))).transpose()?;
    a.end()?;
    let [name] = a.words.as_slice() else {
        return usage("name one worker: homebase worker change anna --profile codex");
    };
    if profile.is_none() && to.is_none() {
        return usage("what shall change? --profile P or --repo REPO");
    }
    let new = match &profile {
        Some(p) => guide::wished(c, p, &wish)?,
        None => Vec::new(),
    };
    go(c, how, &|c| c.step(|c| workers::change(c, name, profile.as_deref(), to.as_ref(), &new, &access)).map(|_| ()))
}

fn profile(c: &mut Ctx, mut a: Args, how: &How) -> Res {
    let words: Vec<&str> = a.words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["list"] => {
            a.end()?;
            let s = roost::Settings::load(c)?;
            for p in s.profiles() {
                say(&format!("{p:<20} {}", s.profile_kind(&p).map_or("another program", Kind::name)));
            }
            Ok(())
        }
        ["set", name] => {
            let name = good_name(name).map_err(Stop::Usage)?;
            let wish = wish(&mut a)?;
            a.end()?;
            let mut job = Job::new(Access { coor: false, role: String::new(), admin: None });
            job.profiles = guide::wished(c, &name, &wish)?;
            if job.profiles.is_empty() {
                return usage("what shall change? --kind, --url with --model, --remote-control or --always");
            }
            go(c, how, &|c| job.first(c).map(|_| ()))
        }
        _ => usage("homebase profile set NAME, or homebase profile list"),
    }
}

fn setup(c: &mut Ctx, mut a: Args, how: &How) -> Res {
    a.no_words("setup")?;
    let list = |t: String| t.split([',', ' ']).filter(|w| !w.is_empty()).map(str::to_string).collect::<Vec<_>>();
    let tools = tools::pick(&a.value("tools").map(list).unwrap_or_default())?;
    let limits = tools::Limits { threads: a.number("threads")?, builds: a.number("builds")? };
    let (workers, lead) = (a.value("workers"), a.value("coordinator"));
    let (given, base) = (a.value("profile"), a.value("repo"));
    let (wish, mut access) = (wish(&mut a)?, access(&mut a)?);
    a.end()?;
    access.coor &= tools.contains(&"coor") || c.which("coor").is_some();
    // Only builds: no workers, no more questions.
    let can = tools.contains(&"roost") || tools.contains(&"coor");
    let all = match workers.as_deref() {
        None | Some("none") => Vec::new(),
        Some(w) => names(&[w.replace(',', " ")])?,
    };
    let settings = roost::Settings::load(c)?;
    let mut missing = Vec::new();
    if can && workers.is_none() {
        missing.push("--workers NAMES (or --workers none)");
    }
    if !all.is_empty() && given.is_none() {
        missing.push("--profile claude|claude-local|codex");
    }
    if (!all.is_empty() || lead.is_some()) && base.is_none() && workers::base_repo(c, &settings).is_none() {
        missing.push("--repo REPO (or --repo none)");
    }
    if !missing.is_empty() {
        return usage(format!("these are missing: {}. In a terminal, `homebase` asks for them", missing.join(", ")));
    }
    let own = repo(base)?;
    let mut job = Job { tools, limits, ..Job::new(access) };
    let of = match own {
        Repo::Own(r) => {
            job.base = Some(r);
            Repo::Base
        }
        other => other,
    };
    let profile = given.unwrap_or_else(|| "claude".into());
    if !all.is_empty() || lead.is_some() {
        job.profiles = guide::wished(c, &profile, &wish)?;
    }
    job.workers = all.iter().map(|n| worker(n, &profile, &of)).collect();
    if let Some(name) = lead {
        let name = good_name(&name).map_err(Stop::Usage)?;
        if all.contains(&name) {
            return usage(format!("the name '{name}' is there two times"));
        }
        let kind =
            job.profiles.first().map(|p| p.kind).or_else(|| settings.profile_kind(&profile)).unwrap_or(Kind::Claude);
        job.profiles.push(roost::Profile::coordinator(&profile, kind));
        job.workers.push(worker(&name, "coordinator", &of));
    }
    go(c, how, &|c| job.all(c))?;
    if !c.dry {
        next_steps(c);
    }
    Ok(())
}
