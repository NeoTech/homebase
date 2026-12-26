//! What is there: tools, versions, services and workers. It only looks.

use std::time::Duration;

use crate::ctx::Ctx;
use crate::roost::Settings;
use crate::sys::measure;
use crate::tools::{coor_connected, needs, other_pin, pinned, port_open, sccache_answers, version, wrapper_set};
use crate::ui::paint;
use crate::util::{json, run, say, version_of, SHORT};
use crate::workers::{lacks, Lack};

#[derive(Clone, Copy, PartialEq)]
pub enum State {
    Ok,
    Note,
    Missing,
    Old,
    Wrong,
}

impl State {
    fn word(self) -> &'static str {
        match self {
            State::Ok => "ok",
            State::Note => "note",
            State::Missing => "missing",
            State::Old => "old",
            State::Wrong => "wrong",
        }
    }

    fn painted(self) -> String {
        let code = match self {
            State::Ok => "32",
            State::Note | State::Old => "33",
            State::Missing | State::Wrong => "31",
        };
        paint(code, &format!("{:<7}", self.word()))
    }
}

impl Row {
    pub fn word(&self) -> &'static str {
        self.state.word()
    }
}

pub struct Row {
    pub state: State,
    pub part: String,
    pub text: String,
    /// Without this, the set up does not work.
    pub fix: bool,
}

#[derive(Default)]
pub struct Report(pub Vec<Row>);

impl Report {
    fn add(&mut self, state: State, part: &str, text: impl Into<String>, fix: bool) {
        self.0.push(Row { state, part: part.into(), text: text.into(), fix });
    }
    fn ok(&mut self, part: &str, text: impl Into<String>) {
        self.add(State::Ok, part, text, false);
    }
    fn note(&mut self, part: &str, text: impl Into<String>) {
        self.add(State::Note, part, text, false);
    }
    fn wrong(&mut self, part: &str, text: impl Into<String>) {
        self.add(State::Wrong, part, text, true);
    }
    /// A tool that you can leave out.
    fn absent(&mut self, tool: &str) {
        self.add(
            State::Missing,
            tool,
            format!("not installed; you can leave it out, or: homebase install {tool}"),
            false,
        );
    }

    pub fn faults(&self) -> usize {
        self.0.iter().filter(|r| r.fix).count()
    }

    pub fn show(&self) {
        show(self.0.iter());
    }

    pub fn json(&self) -> String {
        let row = |r: &Row| {
            let (s, p, t) = (json(r.state.word()), json(&r.part), json(&r.text));
            format!("    {{\"state\": {s}, \"part\": {p}, \"text\": {t}, \"fix\": {}}}", r.fix)
        };
        let rows: Vec<String> = self.0.iter().map(row).collect();
        let (v, ok) = (json(env!("CARGO_PKG_VERSION")), self.faults() == 0);
        format!("{{\n  \"homebase\": {v},\n  \"ok\": {ok},\n  \"rows\": [\n{}\n  ]\n}}", rows.join(",\n"))
    }
}

/// One line for each row.
pub fn show<'a>(rows: impl Iterator<Item = &'a Row>) {
    for r in rows {
        let mark = format!("{:<7} {:<9} ", r.state.word(), r.part);
        let text = crate::ui::wrap(&format!("{mark}{}", r.text), crate::ui::columns(), 18);
        say(&text.replacen(&format!("{:<7}", r.state.word()), &r.state.painted(), 1));
    }
}

/// `check` also names the programs that must be there before an install; `doctor` leaves them out.
pub fn look(c: &Ctx, with_needs: bool) -> Report {
    let mut r = Report::default();
    machine(c, &mut r);
    if with_needs {
        for (name, how) in needs(c) {
            match c.which(name) {
                Some(p) => r.ok(name, c.short(&p)),
                None => r.add(State::Missing, name, how, true),
            }
        }
        match c.which("gh") {
            Some(p) => r.ok("gh", c.short(&p)),
            None => r.note("gh", format!("missing. Agents that work with GitHub want it: {}", c.sys.packages("gh"))),
        }
    }
    coor(c, &mut r);
    sccache(c, &mut r);
    buildq(c, &mut r);
    roost(c, &mut r);
    workers(c, &mut r);
    r
}

fn machine(c: &Ctx, r: &mut Report) {
    let m = measure(c);
    if m.disk < 20 {
        r.wrong(
            "machine",
            format!("only {} GB free disk. One Rust project can need 10 to 50 GB for its build files", m.disk),
        );
    } else {
        r.ok("machine", format!("{} processors, {} GB memory, {} GB free disk", m.cpus, m.memory, m.disk));
    }
    if c.sys.name() == "Linux" {
        match c.sys.services(c) {
            Ok(()) => r.ok("systemd", "your user has a systemd session"),
            Err(why) => r.wrong("systemd", why),
        }
        if c.sys.at_boot(c) == Some(true) {
            r.ok("linger", "your services start with the machine");
        } else {
            let how = c.sys.at_boot_words();
            r.note(
                "linger",
                format!("your services run only while you are logged in: {how} (or with sudo, and your user name)"),
            );
        }
    } else if let Err(why) = c.sys.services(c) {
        r.note("services", why);
    }
    if c.on_path {
        r.ok("PATH", "~/.local/bin is in it");
    } else {
        r.wrong("PATH", "add this line to ~/.profile and log in again: export PATH=\"$HOME/.local/bin:$PATH\"");
    }
    let tmp = std::env::temp_dir();
    if c.sys.in_memory(&tmp) {
        let t = tmp.display();
        r.note("tmp", format!("{t} is in memory. Large files there can fill it; the agents get a TMPDIR on the disk"));
    }
    for (part, text) in c.sys.advice(c) {
        r.note(part, text);
    }
}

fn shown(v: Option<[u64; 3]>) -> String {
    v.map_or("no known version".into(), |[a, b, d]| format!("version {a}.{b}.{d}"))
}

/// A program: its version, and if there is a newer one.
fn program(c: &Ctx, r: &mut Report, tool: &str, lowest: Option<&str>) -> bool {
    let Some(path) = c.which(tool) else {
        r.absent(tool);
        return false;
    };
    let v = version(c, tool);
    let text = format!("{}, {}", shown(v), c.short(&path));
    let old = lowest.and_then(version_of).is_some_and(|low| v.is_some_and(|v| v < low));
    if other_pin(c, tool) {
        r.add(State::Old, tool, format!("{text}: homebase update {tool}"), false);
    } else if old {
        let how = format!("cargo install --locked --git {}", pinned(&format!("{}_URL", tool.to_uppercase())));
        let how = if tool == "coor" { "coor self-update" } else { &how };
        r.add(State::Old, tool, format!("{text}; homebase knows {}: {how}", lowest.unwrap_or_default()), false);
    } else {
        r.ok(tool, text);
    }
    true
}

fn coor(c: &Ctx, r: &mut Report) {
    if program(c, r, "coor", Some(&pinned("COOR_TAG"))) && !coor_connected(c) {
        r.note("coor", "your own login is not there: homebase login");
    }
}

fn sccache(c: &Ctx, r: &mut Report) {
    if c.which("sccache").is_none() {
        // `check` has it in the list of what homebase needs.
        if !r.0.iter().any(|x| x.part == "sccache") {
            r.absent("sccache");
        }
        return;
    }
    let unit = c.sys.sccache_service(c, std::path::Path::new("sccache"), 0);
    let ours = unit.is_none_or(|(file, _)| file.exists());
    if !port_open() {
        if ours && c.sys.services(c).is_ok() {
            r.wrong("sccache", "no server runs: homebase install sccache");
        } else {
            r.note("sccache", "not set up: homebase install sccache");
        }
    } else if !sccache_answers(c) {
        r.wrong(
            "sccache",
            format!(
                "the server hangs, and builds stand still: {}",
                c.sys.restart_words("sccache").rsplit("&& ").next().unwrap_or_default()
            ),
        );
    } else if !c.sys.active(c, "sccache") && c.sys.services(c).is_ok() {
        r.wrong("sccache", "the server is not from systemd, so a build may have started it. When no build runs: sccache --stop-server, then homebase install sccache");
    } else {
        r.ok("sccache", "the server runs and answers");
    }
    if wrapper_set(c) {
        r.ok("sccache", "cargo uses it");
    } else if ours {
        r.wrong("sccache", "cargo does not use it: homebase install sccache");
    }
}

fn buildq(c: &Ctx, r: &mut Report) {
    if !program(c, r, "buildq", None) {
        return;
    }
    match run(c.command("buildq").arg("--status"), SHORT) {
        Ok(d) if d.ok() => r.ok("buildq", d.out.lines().next().unwrap_or("it answers")),
        _ => r.wrong("buildq", "see: buildq --status"),
    }
}

fn roost(c: &Ctx, r: &mut Report) {
    if !program(c, r, "roost", Some(&pinned("ROOST_MIN"))) {
        return;
    }
    if !crate::roost::file(c).exists() {
        r.note("roost", "it knows no session yet: homebase worker add NAME");
        return;
    }
    match run(c.command("roost").arg("doctor"), Duration::from_secs(120)) {
        Ok(d) if d.ok() => r.ok("roost", "all sessions can start"),
        _ => r.wrong("roost", "see: roost doctor"),
    }
    if c.sys.active(c, "roost.timer") {
        r.ok("roost", "one look each minute");
    } else {
        r.wrong("roost", "the timer does not run: homebase install roost");
    }
}

fn workers(c: &Ctx, r: &mut Report) {
    let sessions = match Settings::load(c) {
        Ok(s) => s.sessions(&c.home),
        Err(crate::util::Stop::Fault(t)) => {
            r.wrong("roost", t);
            return;
        }
        Err(_) => return,
    };
    let coor = c.which("coor").is_some();
    let answers = |home: &std::path::Path| {
        run(c.command("coor").arg("doctor").arg("--home").arg(home), Duration::from_secs(60)).is_ok_and(|d| d.ok())
    };
    for s in sessions.iter().filter(|s| !s.other) {
        let who = format!("{} ({})", s.name, s.profile.as_deref().unwrap_or(&s.program));
        let what = lacks(c, s);
        for l in &what {
            let text = match l {
                Lack::Folder => "no folder yet",
                Lack::Broker => "no login on the broker yet",
                Lack::Program(p) => {
                    // Some use a key in the environment instead, so this is no fault.
                    let t = format!("{who}: {p} has no login here yet: homebase login {}", s.name);
                    r.add(State::Missing, "worker", t, false);
                    continue;
                }
                Lack::Key(f) if f.exists() => {
                    let f = c.short(f);
                    r.wrong("worker", format!("{who}: others can read {f}: chmod 600 {f}"));
                    continue;
                }
                Lack::Key(_) => {
                    r.add(
                        State::Missing,
                        "worker",
                        format!(
                            "{who}: no file with its model server: homebase profile set {}",
                            s.profile.as_deref().unwrap_or("NAME")
                        ),
                        true,
                    );
                    continue;
                }
            };
            r.add(State::Missing, "worker", format!("{who}: {text}: homebase login {}", s.name), true);
        }
        match &s.home {
            Some(h) if coor && !what.contains(&Lack::Broker) && !answers(h) => {
                r.wrong(
                    "worker",
                    format!("{who}: the broker does not take its login: coor doctor --home {}", c.short(h)),
                );
            }
            _ if what.is_empty() => r.ok("worker", who),
            _ => {}
        }
    }
    // Agents that roost does not know, for example when it is not installed.
    let mut others: Vec<_> =
        std::fs::read_dir(c.home.join("agents")).into_iter().flatten().flatten().map(|e| e.path()).collect();
    others.sort();
    for h in others.iter().map(|p| p.join("coor")).filter(|h| h.is_dir()) {
        if sessions.iter().any(|s| s.home.as_deref() == Some(&h)) || !coor {
            continue;
        }
        let name = h.parent().and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy().into_owned();
        if !answers(&h) {
            r.wrong(
                "worker",
                format!("{name}: the broker does not take its login: coor doctor --home {}", c.short(&h)),
            );
        } else if c.which("roost").is_some() {
            r.note("worker", format!("{name}: roost does not know it: homebase worker add {name}"));
        } else {
            r.ok("worker", name);
        }
    }
}
