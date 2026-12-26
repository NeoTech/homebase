//! The guide: `homebase` without arguments. It shows what is there, asks one thing after the
//! other, shows the full list of changes, and asks once before it does them.

use crate::check::{look, State};
use crate::ctx::Ctx;
use crate::job::{admin_folder, profiles_for, worker, Job, Wish};
use crate::models::Answer;
use crate::person;
use crate::roost::{file, good_key, good_model, good_name, good_repo, good_url, Kind, Profile, Server, Settings};
use crate::sys::measure;
use crate::tools::{buildq_settings, limits_for, TOOLS};
use crate::ui::{ask, ask_for, hidden, menu, pages, pick, tell, tell_item, title, yes_no, Reply};
use crate::util::{fault, say, Res, Stop};
use crate::workers::{self, base_repo, Access, Repo};

/// Shows all changes and asks once. False: nothing to do, or the person does not want it.
pub fn confirm(c: &mut Ctx, what: &dyn Fn(&mut Ctx) -> Res) -> Res<bool> {
    let (changes, left) = c.plan(|c| what(c))?;
    let list = |lines: Vec<String>, mark: &str| lines.into_iter().map(|l| (mark.to_string(), l)).collect::<Vec<_>>();
    if changes.is_empty() {
        say("");
        tell("Nothing has to change.");
        pages(&list(left, "  - "))?;
        return Ok(false);
    }
    title(&format!("This will be done ({}):", changes.len()));
    let mut lines = list(changes, "  - ");
    if !left.is_empty() {
        lines.push((String::new(), "And this is left for you:".into()));
        lines.extend(list(left, "  - "));
    }
    pages(&lines)?;
    say("");
    Ok(match yes_no("Do it", true)? {
        Reply::Got(true) => true,
        _ => {
            tell("Nothing was changed.");
            false
        }
    })
}

/// Shows, asks, does.
fn do_it(c: &mut Ctx, what: &dyn Fn(&mut Ctx) -> Res) -> Res<bool> {
    if !confirm(c, what)? {
        return Ok(false);
    }
    say("");
    c.incomplete = false;
    what(c)?;
    if c.incomplete {
        say("");
        tell("Not all of it worked: see the lines above. You can do the same again; what is done stays done.");
    }
    Ok(!c.incomplete)
}

/// Few lines: what is good in one, the rest one by one.
fn overview(c: &Ctx) {
    let r = look(c, true);
    let mut good: Vec<&str> =
        r.0.iter().filter(|x| x.state == State::Ok && x.part != "worker").map(|x| x.part.as_str()).collect();
    good.retain(|p| !r.0.iter().any(|x| x.part == *p && x.state != State::Ok));
    good.dedup();
    tell_item("ok      ", &good.join(", "));
    let workers = r.0.iter().filter(|x| x.state == State::Ok && x.part == "worker").count();
    if workers > 0 {
        tell_item("ok      ", &format!("{workers} workers"));
    }
    let absent = |x: &&crate::check::Row| x.state == State::Missing && !x.fix && TOOLS.contains(&x.part.as_str());
    let tools: Vec<&str> = r.0.iter().filter(absent).map(|x| x.part.as_str()).collect();
    if !tools.is_empty() {
        tell_item("missing ", &format!("{}: the set up can put them in", tools.join(", ")));
    }
    let rest: Vec<_> = r.0.iter().filter(|x| x.state != State::Ok && !absent(x)).collect();
    crate::check::show(rest.into_iter());
}

pub fn run(c: &mut Ctx) -> Res {
    title(&format!("homebase {}: one machine for several coding agents", env!("CARGO_PKG_VERSION")));
    tell("Enter takes the answer in [ ]. b goes back, q stops. Nothing changes before you say yes to the list of changes.");
    loop {
        title("This machine");
        overview(c);
        let left = person::left(c);
        title("What do you want to do?");
        let mut items: Vec<String> = Vec::new();
        if !left.is_empty() {
            let what: Vec<&str> = left.iter().take(3).map(|l| l.text.as_str()).collect();
            let more = if left.len() > 3 { ", ..." } else { "" };
            items.push(format!("Go on with what is left: {}{more}", what.join(", ")));
        }
        let shift = 1 - items.len();
        items.extend(
            [
                "Set up this machine",
                "Add a worker",
                "Change a worker",
                "Coordinator",
                "Check everything",
                "Update tools",
                "Remove",
                "Stop",
            ]
            .map(String::from),
        );
        // On a machine where all is done, a look is the best first step.
        let best = if shift == 1 && file(c).exists() { 4 } else { 0 };
        let Reply::Got(i) = menu(&items, best)? else { return Ok(()) };
        let r = match i + shift {
            0 => {
                let a = access(c, true);
                person::finish(c, &a, &[])
            }
            1 => set_up(c),
            2 => add_worker(c),
            3 => change_worker(c),
            4 => coordinator(c),
            5 => {
                pages(
                    &look(c, true)
                        .0
                        .iter()
                        .map(|r| (format!("{:<7} ", r.word()), format!("{}: {}", r.part, r.text)))
                        .collect::<Vec<_>>(),
                )?;
                ask("Enter = back to the menu", None).map(|_| ())
            }
            6 => {
                let done =
                    do_it(c, &|c| TOOLS.iter().try_for_each(|t| c.step(|c| crate::tools::update(c, t)).map(|_| ())));
                tell(&format!("homebase itself: cargo install --locked --git {}", env!("CARGO_PKG_REPOSITORY")));
                done.map(|_| ())
            }
            7 => remove(c),
            _ => return Ok(()),
        };
        match r {
            Ok(()) | Err(Stop::Told) => {}
            Err(Stop::Fault(t) | Stop::Usage(t)) => tell(&format!("That did not work: {t}")),
            Err(e) => return Err(e),
        }
    }
}

fn access(c: &Ctx, coor: bool) -> Access {
    Access { coor, role: "worker".into(), admin: admin_folder(c) }
}

/// Asks questions in a row. A question that does not apply says `Skip`.
enum Step {
    Next,
    Skip,
    Back,
}

type Question<A> = fn(&mut Ctx, &mut A) -> Res<Step>;

/// False: back from the first question.
fn questions<A>(c: &mut Ctx, a: &mut A, all: &[Question<A>]) -> Res<bool> {
    let mut seen: Vec<usize> = Vec::new();
    let mut i = 0;
    while let Some(q) = all.get(i) {
        match q(c, a)? {
            Step::Next => {
                seen.push(i);
                i += 1;
            }
            Step::Skip => i += 1,
            Step::Back => match seen.pop() {
                Some(before) => i = before,
                None => return Ok(false),
            },
        }
    }
    Ok(true)
}

/// Gives the answer to `put`, or goes back.
fn next<T>(r: Reply<T>, put: impl FnOnce(T)) -> Res<Step> {
    match r {
        Reply::Got(v) => {
            put(v);
            Ok(Step::Next)
        }
        Reply::Back => Ok(Step::Back),
    }
}

struct Answers {
    job: Job,
    names: Vec<String>,
    how_many: usize,
    /// The repository for the new workers.
    repo: Repo,
    asked_mine: bool,
}

impl Answers {
    fn new(c: &Ctx) -> Answers {
        let coor = c.which("coor").is_some();
        Answers { job: Job::new(access(c, coor)), names: Vec::new(), how_many: 0, repo: Repo::Base, asked_mine: false }
    }
}

fn set_up(c: &mut Ctx) -> Res {
    let mut a = Answers::new(c);
    let all: [Question<Answers>; 9] =
        [q_tools, q_limits, q_base, q_number, q_names, q_profile, q_coordinator, q_token, q_mine];
    if !questions(c, &mut a, &all)? {
        return Ok(());
    }
    person::packages(c, &a.job.tools)?;
    let job = a.job;
    if !confirm(c, &|c| job.all(c))? {
        return Ok(());
    }
    say("");
    c.incomplete = false;
    job.first(c)?;
    if job.workers.is_empty() && file(c).exists() && job.tools.contains(&"roost") && person::left(c).is_empty() {
        c.step(crate::tools::start_roost)?;
    }
    after(c, &job)
}

/// The logins, and what comes after them.
fn after(c: &mut Ctx, job: &Job) -> Res {
    if c.incomplete {
        say("");
        tell("Not all of it worked: see the lines above. Mend it and start homebase again; what is done stays done.");
        return Ok(());
    }
    if job.access.coor && !person::broker(c)? {
        tell("Without the broker, the workers cannot get their logins. Start homebase again when you want to go on.");
        return Ok(());
    }
    // The list with the workers had its yes already.
    job.second(c)?;
    if c.incomplete {
        tell("Not all of it worked: see the lines above. Mend it and start homebase again; what is done stays done.");
        return Ok(());
    }
    if c.which("roost").is_none() {
        for w in &job.workers {
            tell(&format!("Start it by hand: ~/agents/{}/start.sh", w.name));
        }
        return Ok(());
    }
    person::finish(c, &job.access, &[])?;
    if let Some(line) = person::look_hint(c) {
        tell(&format!("To see the sessions (Ctrl-b w shows them, Ctrl-b d leaves them alone):\n\n    {line}\n"));
    }
    Ok(())
}

fn q_tools(c: &mut Ctx, a: &mut Answers) -> Res<Step> {
    title("Which tools?");
    let about = [
        "messages and queues between the agents, over a broker",
        "keeps compiled Rust code, for all agents together",
        "one queue for all builds, so that they do not fight",
        "brings agent sessions back after a crash or a reboot",
    ];
    for (i, (t, what)) in TOOLS.iter().zip(about).enumerate() {
        let there = if c.which(t).is_some() { " (is there)" } else { "" };
        tell_item(&format!("  {}) ", i + 1), &format!("{t:<8} {what}{there}"));
    }
    let good = |t: &str| {
        let mut on = [false; 4];
        for w in t.split([' ', ',']).filter(|w| !w.is_empty()) {
            let i =
                w.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).or_else(|| TOOLS.iter().position(|t| *t == w));
            match i.and_then(|i| on.get_mut(i)) {
                Some(x) => *x = true,
                None => {
                    return Err("Type the numbers of the tools with spaces between them, for example: 2 3".to_string())
                }
            }
        }
        let tools: Vec<&'static str> = TOOLS.into_iter().zip(on).filter(|(_, on)| *on).map(|(t, _)| t).collect();
        if tools.is_empty() {
            return Err("At least one.".into());
        }
        Ok(tools)
    };
    next(ask_for("Numbers; all of them is best for several agents", Some("1 2 3 4"), good)?, |t| {
        a.job.access.coor = t.contains(&"coor");
        a.job.tools = t;
    })
}

fn q_limits(c: &mut Ctx, a: &mut Answers) -> Res<Step> {
    if !a.job.tools.contains(&"buildq") || buildq_settings(c).exists() {
        return Ok(Step::Skip);
    }
    let m = measure(c);
    let (threads, builds) = limits_for(m);
    title("How much may builds use?");
    tell(&format!(
        "This machine has {} processors, {} GB memory and {} GB free disk. One compiler for each processor, but at most one for each 2 GB of memory. You can change it later: buildq set threads N",
        m.cpus, m.memory, m.disk
    ));
    let number = |max: u64| {
        move |t: &str| {
            t.parse::<u64>().ok().filter(|n| (1..=max).contains(n)).ok_or(format!("Type a number from 1 to {max}."))
        }
    };
    let Reply::Got(t) = ask_for("Threads for all builds together", Some(&threads.to_string()), number(1024))? else {
        return Ok(Step::Back);
    };
    let r = ask_for("Builds at the same time", Some(&builds.min(t).to_string()), number(t))?;
    next(r, |b| a.job.limits = crate::tools::Limits { threads: Some(t), builds: Some(b) })
}

fn wants_workers(a: &Answers) -> bool {
    a.job.tools.contains(&"roost") || a.job.tools.contains(&"coor")
}

const REPO_HELP: &str = "OWNER/NAME of GitHub, an address for git, a full path, or: none";

fn repo_answer(t: &str) -> Result<Option<String>, String> {
    if t.is_empty() || t == "none" {
        Ok(None)
    } else {
        good_repo(t).map(Some)
    }
}

fn q_base(c: &mut Ctx, a: &mut Answers) -> Res<Step> {
    if !wants_workers(a) {
        return Ok(Step::Skip);
    }
    let old = Settings::load(c).ok().and_then(|s| base_repo(c, &s));
    title("Which repository do the agents work on?");
    tell(&format!("Each worker gets a clone of its own. A worker can also have a different repository, or none; that is a question later.\n{REPO_HELP}"));
    next(ask_for("Repository", Some(old.as_deref().unwrap_or("none")), repo_answer)?, |r| {
        a.repo = if r.is_some() { Repo::Base } else { Repo::None };
        a.job.base = r;
    })
}

fn q_number(c: &mut Ctx, a: &mut Answers) -> Res<Step> {
    if !wants_workers(a) {
        return Ok(Step::Skip);
    }
    let there = Settings::load(c).map(|s| s.sessions(&c.home).len()).unwrap_or(0);
    let guess = if there > 0 { 0 } else { (measure(c).memory / 8).clamp(1, 4) };
    title("How many new workers?");
    tell(&format!("A worker is one agent session with its own folder and login. {there} are there. Start with few; you can add more at any time."));
    let good = |t: &str| t.parse::<usize>().ok().filter(|n| *n <= 50).ok_or("Type a number from 0 to 50.".to_string());
    next(ask_for("New workers", Some(&guess.to_string()), good)?, |n| a.how_many = n)
}

/// `HOST-1`, `HOST-2`: agents of two machines on one broker must not have the same name.
fn free_names(c: &Ctx, n: usize) -> Vec<String> {
    let host = std::process::Command::new("uname")
        .arg("-n")
        .output()
        .map(|d| String::from_utf8_lossy(&d.stdout).to_lowercase())
        .unwrap_or_default();
    let host: String = host
        .trim()
        .split('.')
        .next()
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(20)
        .collect();
    let host = host.trim_matches('-');
    let host = if host.is_empty() { "worker" } else { host };
    let used = Settings::load(c).map(|s| s.sessions(&c.home)).unwrap_or_default();
    let free = |name: &String| !used.iter().any(|s| s.name == *name) && !workers::folder(c, name).exists();
    (1..).map(|i| format!("{host}-{i}")).filter(free).take(n).collect()
}

pub fn good_names(t: &str) -> Result<Vec<String>, String> {
    let mut all: Vec<String> = Vec::new();
    for w in t.split([' ', ',']).filter(|w| !w.is_empty()) {
        let n = good_name(w)?;
        if all.contains(&n) {
            return Err(format!("the name '{n}' is there two times"));
        }
        all.push(n);
    }
    Ok(all)
}

fn q_names(c: &mut Ctx, a: &mut Answers) -> Res<Step> {
    if !wants_workers(a) || a.how_many == 0 {
        a.names.clear();
        a.job.workers.clear();
        return Ok(Step::Skip);
    }
    title("Their names");
    tell("Small letters, digits and '-'. A name must be new for the whole team, not only for this machine: two agents with one name get each other's messages.");
    let n = a.how_many;
    let good = |t: &str| {
        good_names(t).and_then(|v| {
            if v.len() == n {
                Ok(v)
            } else {
                Err(format!("Type {n} names with spaces between them."))
            }
        })
    };
    next(ask_for("Names", Some(&free_names(c, n).join(" ")), good)?, |v| a.names = v)
}

fn q_profile(c: &mut Ctx, a: &mut Answers) -> Res<Step> {
    a.job.workers.clear();
    a.job.profiles.clear();
    if a.names.is_empty() {
        return Ok(Step::Skip);
    }
    let same = if let [_] = a.names.as_slice() {
        true
    } else {
        title("The kind of the workers");
        match yes_no("The same kind of agent for all of them", true)? {
            Reply::Got(s) => s,
            Reply::Back => return Ok(Step::Back),
        }
    };
    let (names, repo) = (a.names.clone(), a.repo.clone());
    if same {
        let Reply::Got(p) = choose_profile(c, &mut a.job, &names.join(", "))? else { return Ok(Step::Back) };
        a.job.workers = names.iter().map(|n| worker(n, &p, &repo)).collect();
        return Ok(Step::Next);
    }
    for n in &names {
        let Reply::Got(p) = choose_profile(c, &mut a.job, n)? else { return Ok(Step::Back) };
        let r = match own_repo(&repo, n)? {
            Reply::Got(r) => r,
            Reply::Back => return Ok(Step::Back),
        };
        a.job.workers.push(worker(n, &p, &r));
    }
    Ok(Step::Next)
}

fn own_repo(usual: &Repo, name: &str) -> Res<Reply<Repo>> {
    let d = if *usual == Repo::Base { "the same" } else { "none" };
    tell(REPO_HELP);
    let good = |t: &str| {
        if t == "the same" {
            Ok(Repo::Base)
        } else {
            repo_answer(t).map(|r| r.map_or(Repo::None, Repo::Own))
        }
    };
    ask_for(&format!("Repository of {name}"), Some(d), good)
}

/// One of the profiles that are there or were made in this run, or a new one.
fn choose_profile(c: &Ctx, job: &mut Job, who: &str) -> Res<Reply<String>> {
    loop {
        title(&format!("What kind of agent is {who}?"));
        let s = Settings::load(c).ok();
        let mut known: Vec<(String, String)> = Vec::new();
        for p in s.iter().flat_map(Settings::profiles).filter(|p| p != "coordinator") {
            let kind = s.as_ref().and_then(|s| s.profile_kind(&p)).map_or("another program", |k| k.name());
            known.push((p.clone(), if kind == p { String::new() } else { format!(": {kind}") }));
        }
        known.extend(job.profiles.iter().filter(|p| p.name != "coordinator").map(|p| (p.name.clone(), String::new())));
        let has = |k: Kind| known.iter().any(|(n, _)| n == k.name());
        let mut items: Vec<String> = known.iter().map(|(n, k)| format!("profile {n}{k}")).collect();
        let mut kinds = Vec::new();
        for (k, text) in [
            (Kind::Claude, "Claude Code with a login"),
            (Kind::Local, "Claude Code with your own model server"),
            (Kind::Codex, "Codex with a login"),
        ] {
            if !has(k) || k == Kind::Local {
                items.push(if known.is_empty() { text.into() } else { format!("new: {text}") });
                kinds.push(k);
            }
        }
        let Reply::Got(i) = menu(&items, 0)? else { return Ok(Reply::Back) };
        if let Some((name, _)) = known.get(i) {
            return Ok(Reply::Got(name.clone()));
        }
        let kind = i.checked_sub(known.len()).and_then(|i| kinds.get(i)).copied().unwrap_or(Kind::Claude);
        let mut p = Profile::of(kind);
        let done = match kind {
            Kind::Claude => ask_remote(&mut p)?,
            Kind::Codex => true,
            Kind::Local => (!has(kind) || ask_profile_name(&known, &mut p)?) && ask_server(c, None, &mut p)?,
        };
        if done {
            let name = p.name.clone();
            job.profiles.push(p);
            return Ok(Reply::Got(name));
        }
    }
}

fn ask_remote(p: &mut Profile) -> Res<bool> {
    say("");
    tell("Remote control: you can see and steer these sessions at claude.ai and in the app. It needs a login with a claude.ai account, not an API key.");
    Ok(match yes_no("Remote control on", true)? {
        Reply::Got(on) => {
            p.remote_control = on;
            true
        }
        Reply::Back => false,
    })
}

fn ask_profile_name(known: &[(String, String)], p: &mut Profile) -> Res<bool> {
    let good = |t: &str| {
        good_name(t).and_then(|n| {
            if known.iter().any(|(k, _)| *k == n) {
                Err(format!("'{n}' is there already."))
            } else {
                Ok(n)
            }
        })
    };
    Ok(match ask_for("A name for this kind", Some("claude-local-2"), good)? {
        Reply::Got(n) => {
            p.name = n;
            true
        }
        Reply::Back => false,
    })
}

/// Address, model and key. `old`: what is there now.
fn ask_server(c: &Ctx, old: Option<(Option<String>, Option<String>)>, p: &mut Profile) -> Res<bool> {
    let change = old.is_some();
    let (mut url, mut model) = old.unwrap_or_default();
    let mut i = 0;
    loop {
        match i {
            0 => {
                say("");
                tell("The server must speak the language of the Claude API (POST /v1/messages).");
                match ask_for("Its address", Some(url.as_deref().unwrap_or("http://127.0.0.1:8000")), good_url)? {
                    Reply::Got(u) => url = Some(u),
                    Reply::Back => return Ok(false),
                }
            }
            1 => match ask_for("The name of the model, as the server knows it", model.as_deref(), good_model)? {
                Reply::Got(m) => model = Some(m),
                Reply::Back => {
                    i = 0;
                    continue;
                }
            },
            _ => {
                tell(if change {
                    "The key of the server. Enter = the key stays as it is."
                } else {
                    "The key of the server. Enter = it needs none. It goes only into a private file."
                });
                let key = match hidden("Key")? {
                    Reply::Back => {
                        i = 1;
                        continue;
                    }
                    Reply::Got(k) if k.for_file().is_empty() => None,
                    Reply::Got(k) => {
                        if let Err(why) = good_key(&k) {
                            tell(&why);
                            continue;
                        }
                        Some(k)
                    }
                };
                p.server =
                    Some(Server { url: url.unwrap_or_default(), model: model.unwrap_or_default(), key, wait: true });
                return look_at_server(c, p);
            }
        }
        i += 1;
    }
}

/// Asks the server once. When it does not list the model: another name, or no wait for it.
/// False: back.
fn look_at_server(c: &Ctx, p: &mut Profile) -> Res<bool> {
    let Some(names) = not_listed(c, p) else { return Ok(true) };
    let Some(s) = &mut p.server else { return Ok(true) };
    if names.is_empty() {
        tell(&format!("The server answers, but it gives no list with {}. {NO_WAIT}.", s.model));
        s.wait = false;
        return Ok(true);
    }
    say("");
    tell(&format!(
        "The server answers, but {} is not in its list. Some servers accept a name that they do not list.",
        s.model
    ));
    let shown: Vec<&String> = names.iter().take(20).collect();
    for (i, n) in shown.iter().enumerate() {
        tell_item(&format!("  {}) ", i + 1), n);
    }
    let keep = shown.len();
    tell_item(&format!("  {}) ", keep + 1), &format!("keep {}. {NO_WAIT}", s.model));
    match pick(keep + 1, keep)? {
        Reply::Back => return Ok(false),
        Reply::Got(i) => match shown.get(i) {
            Some(n) => s.model = (*n).clone(),
            None => s.wait = false,
        },
    }
    Ok(true)
}

const NO_WAIT: &str = "Its sessions then start without a look at the server";

/// The names that the server lists, when the model is not one of them. None: it is, or the
/// server gives no answer now; then a session waits for it.
fn not_listed(c: &Ctx, p: &Profile) -> Option<Vec<String>> {
    let s = p.server.as_ref().filter(|s| s.url.starts_with("http://"))?;
    match crate::models::ask(c, &s.url, crate::roost::key_for(c, p).as_ref()) {
        Answer::Models(names) if !names.contains(&s.model) => Some(names),
        Answer::Models(_) => None,
        Answer::RefusesKey => {
            tell("The server refuses the key. Its sessions wait until the key is right.");
            None
        }
        Answer::None => {
            tell("The server gives no answer now. Its sessions wait until it does.");
            None
        }
    }
}

fn q_coordinator(c: &mut Ctx, a: &mut Answers) -> Res<Step> {
    let there = Settings::load(c)
        .is_ok_and(|s| s.sessions(&c.home).iter().any(|s| s.profile.as_deref() == Some("coordinator")));
    let Some(base) = a.job.workers.first().map(|w| w.profile.clone()).filter(|_| !there) else { return Ok(Step::Skip) };
    a.job.workers.retain(|w| w.profile != "coordinator");
    a.job.profiles.retain(|p| p.name != "coordinator");
    title("A coordinator?");
    tell("One more session that gives the others work and keeps the overview. It is useful from about three workers on. roost brings it back also after a normal end.");
    match yes_no("Make a coordinator", a.names.len() >= 3)? {
        Reply::Back => return Ok(Step::Back),
        Reply::Got(false) => return Ok(Step::Next),
        Reply::Got(true) => {}
    }
    let default = coordinator_name(c);
    let taken = a.names.clone();
    let good = |t: &str| {
        good_name(t).and_then(|n| if taken.contains(&n) { Err(format!("'{n}' is a worker.")) } else { Ok(n) })
    };
    let Reply::Got(name) = ask_for("Its name", Some(&default), good)? else { return Ok(Step::Back) };
    add_coordinator(c, &mut a.job, &name, &base, &a.repo);
    Ok(Step::Next)
}

fn coordinator_name(c: &Ctx) -> String {
    let first = free_names(c, 1).pop().unwrap_or_default();
    let host = first.rsplit_once('-').map_or("the", |(h, _)| h).to_string();
    format!("{host}-lead")
}

fn add_coordinator(c: &Ctx, job: &mut Job, name: &str, base: &str, repo: &Repo) {
    let new = job.profiles.iter().find(|p| p.name == base).map(|p| p.kind);
    let kind = new.or_else(|| Settings::load(c).ok()?.profile_kind(base)).unwrap_or(Kind::Claude);
    job.profiles.push(Profile::coordinator(base, kind));
    job.workers.push(worker(name, "coordinator", repo));
}

fn q_token(c: &mut Ctx, a: &mut Answers) -> Res<Step> {
    let Some(admin) = admin_folder(c).filter(|_| a.job.access.coor && !a.job.workers.is_empty()) else {
        return Ok(Step::Skip);
    };
    title("The logins on the broker");
    tell(&format!("There is an admin login in {}. With it, homebase makes one token for each worker, from file to file. Without it, you sign in with GitHub for each.", c.short(&admin)));
    next(yes_no("Use the admin login", true)?, |yes| a.job.access.admin = yes.then_some(admin))
}

/// Settings that are yours: only with a yes to that.
fn q_mine(c: &mut Ctx, a: &mut Answers) -> Res<Step> {
    if a.asked_mine {
        // Back over this question goes to the one before.
        a.asked_mine = false;
    }
    let roost = !a.job.workers.is_empty() && file(c).exists() && !c.unchanged(&file(c));
    let cargo = c.home.join(".cargo/config.toml");
    let cargo =
        a.job.tools.contains(&"sccache") && cargo.exists() && !c.unchanged(&cargo) && !crate::tools::wrapper_set(c);
    c.edit_yours = false;
    if !roost && !cargo {
        return Ok(Step::Skip);
    }
    title("Settings that are yours");
    let what = match (roost, cargo) {
        (true, true) => "~/.config/roost/config.toml and ~/.cargo/config.toml",
        (true, false) => "~/.config/roost/config.toml",
        _ => "~/.cargo/config.toml",
    };
    tell(&format!("You wrote or changed {what}. homebase can add its lines there and keep a dated copy next to it. If not, it shows you the lines."));
    a.asked_mine = true;
    next(yes_no("Add the lines", true)?, |yes| c.edit_yours = yes)
}

/// Workers need coor or roost.
fn can_have_workers(c: &Ctx) -> Res {
    if c.which("roost").is_none() && c.which("coor").is_none() {
        return fault("first set up this machine: a worker needs coor or roost");
    }
    Ok(())
}

pub fn add_worker(c: &mut Ctx) -> Res {
    can_have_workers(c)?;
    let mut a = Answers::new(c);
    a.job.tools = if c.which("roost").is_some() { vec!["roost"] } else { vec!["coor"] };
    a.how_many = 1;
    fn q_one(c: &mut Ctx, a: &mut Answers) -> Res<Step> {
        title("The name of the new worker");
        tell("Small letters, digits and '-', and new for the whole team. For more than one: names with spaces between them.");
        let good = |t: &str| good_names(t).and_then(|v| if v.is_empty() { Err("Type a name.".into()) } else { Ok(v) });
        next(ask_for("Name", Some(&free_names(c, 1).join(" ")), good)?, |v| a.names = v)
    }
    fn q_repo(c: &mut Ctx, a: &mut Answers) -> Res<Step> {
        let base = Settings::load(c).ok().and_then(|s| base_repo(c, &s));
        title("Its repository");
        tell(&match &base {
            Some(b) => format!("The repository of this machine is {b}. A worker can have a different one, or none."),
            None => "This machine has no base repository yet.".into(),
        });
        let who = a.names.join(", ");
        let usual = if base.is_some() { Repo::Base } else { Repo::None };
        next(own_repo(&usual, &who)?, |r| a.repo = r)
    }
    if !questions(c, &mut a, &[q_one, q_repo, q_profile, q_token, q_mine])? {
        return Ok(());
    }
    a.job.tools.clear();
    let job = a.job;
    if !do_first(c, &job)? {
        return Ok(());
    }
    after(c, &job)
}

/// The list of all changes, one yes, and the part that needs no login.
fn do_first(c: &mut Ctx, job: &Job) -> Res<bool> {
    if !confirm(c, &|c| job.all(c))? {
        return Ok(false);
    }
    say("");
    c.incomplete = false;
    job.first(c)?;
    Ok(true)
}

fn choose_worker(c: &Ctx) -> Res<Reply<String>> {
    let all: Vec<_> = Settings::load(c)?.sessions(&c.home).into_iter().filter(|s| !s.other).collect();
    if all.is_empty() {
        return fault("there are no workers yet");
    }
    title("Which worker?");
    for (i, s) in all.iter().enumerate() {
        tell_item(&format!("  {}) ", i + 1), &format!("{} ({})", s.name, s.profile.as_deref().unwrap_or(&s.program)));
    }
    Ok(match pick(all.len(), 0)? {
        Reply::Got(i) => Reply::Got(all.get(i).map(|s| s.name.clone()).unwrap_or_default()),
        Reply::Back => Reply::Back,
    })
}

fn change_worker(c: &mut Ctx) -> Res {
    loop {
        let Reply::Got(name) = choose_worker(c)? else { return Ok(()) };
        let s = Settings::load(c)?;
        let profile = s.session(&c.home, &name).and_then(|w| w.profile);
        let server = profile.clone().filter(|p| s.profile_kind(p) == Some(Kind::Local));
        // A coordinator takes its server from the profile below it.
        let server = server.filter(|p| crate::roost::env_file(&c.home, p).is_file());
        title(&format!("What about {name}?"));
        let mut items = vec!["Another kind of agent or model".to_string(), "Another repository".into()];
        if let Some(p) = &server {
            items.push(format!("Address, model or key of its model server (for all with the profile {p})"));
        }
        let Reply::Got(i) = menu(&items, 0)? else { continue };
        let mut a = Answers::new(c);
        a.names = vec![name.clone()];
        a.job.workers = vec![worker(&name, "", &Repo::Base)]; // so that the settings of roost count
        let (mut to, mut repo) = (None, None);
        match i {
            0 => match choose_profile(c, &mut a.job, &name)? {
                Reply::Got(p) => to = Some(p),
                Reply::Back => continue,
            },
            1 => match own_repo(&Repo::Base, &name)? {
                Reply::Got(r) => repo = Some(r),
                Reply::Back => continue,
            },
            _ => {
                let p = server.unwrap_or_default();
                let mut new = Profile { name: p.clone(), ..Profile::of(Kind::Local) };
                if !ask_server(c, Some(s.server(c, &p)), &mut new)? {
                    continue;
                }
                a.job.profiles.push(new);
            }
        }
        if let Step::Back = q_mine(c, &mut a)? {
            continue;
        }
        a.job.workers.clear();
        let job = a.job;
        let restart = to.is_none() && repo.is_none();
        do_it(c, &|c| {
            if restart {
                job.first(c)?;
                c.todo(&format!("its sessions take this when they start again: roost restart {name}"));
                return Ok(());
            }
            c.step(|c| workers::change(c, &name, to.as_deref(), repo.as_ref(), &job.profiles, &job.access)).map(|_| ())
        })?;
        let access = job.access.clone();
        return person::first_starts(c, &[name]).and_then(|_| {
            if person::half_made(c).is_empty() {
                Ok(())
            } else {
                person::finish(c, &access, &[])
            }
        });
    }
}

fn coordinator(c: &mut Ctx) -> Res {
    can_have_workers(c)?;
    let s = Settings::load(c)?;
    if let Some(w) = s.sessions(&c.home).into_iter().find(|w| w.profile.as_deref() == Some("coordinator")) {
        title("Coordinator");
        tell(&format!(
            "{} is the coordinator. To change what it is: Change a worker. To take it away: Remove.",
            w.name
        ));
        return Ok(());
    }
    if c.which("roost").is_none() {
        return fault("a coordinator comes back always, and that needs roost: homebase install roost");
    }
    let mut a = Answers::new(c);
    fn q_name(c: &mut Ctx, a: &mut Answers) -> Res<Step> {
        title("Coordinator");
        tell("One session that gives the others work and keeps the overview. roost brings it back also after a normal end.");
        next(ask_for("Its name", Some(&coordinator_name(c)), good_name)?, |n| a.names = vec![n])
    }
    fn q_kind(c: &mut Ctx, a: &mut Answers) -> Res<Step> {
        (a.job.workers, a.job.profiles) = (Vec::new(), Vec::new());
        let name = a.names.join("");
        let Reply::Got(base) = choose_profile(c, &mut a.job, &name)? else { return Ok(Step::Back) };
        let repo =
            if Settings::load(c).ok().and_then(|s| base_repo(c, &s)).is_some() { Repo::Base } else { Repo::None };
        add_coordinator(c, &mut a.job, &name, &base, &repo);
        Ok(Step::Next)
    }
    if !questions(c, &mut a, &[q_name, q_kind, q_token, q_mine])? {
        return Ok(());
    }
    let job = a.job;
    if !do_first(c, &job)? {
        return Ok(());
    }
    after(c, &job)
}

fn remove(c: &mut Ctx) -> Res {
    title("Remove");
    tell("Work folders, logins, conversations and sessions that run now always stay.");
    let mut items = vec!["A worker, from the settings of roost".to_string()];
    items.extend(TOOLS.iter().map(|t| format!("{t}, as far as homebase put it in")));
    items.push("All tools and settings from homebase".into());
    let Reply::Got(i) = menu_plain(&items)? else { return Ok(()) };
    if i == 0 {
        let Reply::Got(name) = choose_worker(c)? else { return Ok(()) };
        let mut a = Answers::new(c);
        a.job.workers = vec![worker(&name, "", &Repo::Base)];
        if let Step::Back = q_mine(c, &mut a)? {
            return Ok(());
        }
        return do_it(c, &|c| workers::remove(c, &name)).map(|_| ());
    }
    let tools: Vec<&str> = TOOLS.get(i - 1).map_or(TOOLS.to_vec(), |t| vec![*t]);
    do_it(c, &|c| remove_tools(c, &tools)).map(|_| ())
}

/// A menu where nothing is recommended.
fn menu_plain(items: &[String]) -> Res<Reply<usize>> {
    for (i, item) in items.iter().enumerate() {
        tell_item(&format!("  {}) ", i + 1), item);
    }
    let n = items.len();
    ask_for("Number (Enter = back)", Some("back"), |t| match t.parse::<usize>() {
        Ok(i @ 1..) if i <= n => Ok(Some(i - 1)),
        _ if t == "back" => Ok(None),
        _ => Err(format!("Type a number from 1 to {n}.")),
    })
    .map(|r| match r {
        Reply::Got(Some(i)) => Reply::Got(i),
        _ => Reply::Back,
    })
}

/// Backwards, so that roost goes before the tools that it uses.
pub fn remove_tools(c: &mut Ctx, tools: &[&str]) -> Res {
    for t in tools.iter().rev() {
        c.step(|c| crate::tools::remove(c, t))?;
    }
    crate::tools::after_remove(c);
    Ok(())
}

/// For `worker add` in a terminal without `--profile`.
pub fn ask_missing_profile(c: &Ctx, job: &mut Job, who: &str) -> Res<Option<String>> {
    Ok(match choose_profile(c, job, who)? {
        Reply::Got(p) => Some(p),
        Reply::Back => None,
    })
}

/// The profiles for a name from the command line.
pub fn wished(c: &Ctx, name: &str, wish: &Wish) -> Res<Vec<Profile>> {
    let mut all = profiles_for(&Settings::load(c)?, name, wish).map_err(Stop::Usage)?;
    for p in &mut all {
        let Some(names) = not_listed(c, p) else { continue };
        let Some(s) = &mut p.server else { continue };
        s.wait = false;
        let list =
            if names.is_empty() { "It gives no list.".into() } else { format!("It lists: {}.", names.join(", ")) };
        tell(&format!("The server answers, but it does not list the model {}. {list} {NO_WAIT}.", s.model));
    }
    Ok(all)
}
