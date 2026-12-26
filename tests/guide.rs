//! The guide in a real (pseudo) terminal of 80x24, with stand-ins for all tools.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod lab;

use lab::{has, has_not, put, same, Lab};
use std::fs;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::process::CommandExt;
use std::process::Child;
use std::time::{Duration, Instant};

struct Term {
    side: fs::File,
    screen: fs::File,
    child: Child,
    all: String,
    /// Up to here, `see` has looked.
    at: usize,
}

impl Drop for Term {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Term {
    fn open(l: &Lab, args: &[&str], columns: u16) -> Term {
        let (mut a, mut b) = (0, 0);
        let null = std::ptr::null_mut();
        let size = libc::winsize { ws_row: 24, ws_col: columns, ws_xpixel: 0, ws_ypixel: 0 };
        assert_eq!(unsafe { libc::openpty(&mut a, &mut b, null, null.cast(), &raw const size as *mut _) }, 0);
        let (screen, side) = unsafe { (fs::File::from_raw_fd(a), fs::File::from_raw_fd(b)) };
        for f in [&screen, &side] {
            unsafe { libc::fcntl(f.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) };
        }
        let mut c = l.command(args);
        if !l.env.iter().any(|(n, _)| n == "TERM") {
            c.env("TERM", "dumb");
        }
        c.stdin(side.try_clone().unwrap()).stdout(side.try_clone().unwrap()).stderr(side.try_clone().unwrap());
        unsafe {
            c.pre_exec(|| {
                libc::setsid();
                libc::ioctl(0, libc::TIOCSCTTY, 0);
                Ok(())
            });
        }
        let child = c.spawn().unwrap();
        unsafe { libc::fcntl(screen.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) };
        Term { side, screen, child, all: String::new(), at: 0 }
    }

    fn read(&mut self) {
        let mut b = [0; 8192];
        while let Ok(n @ 1..) = self.screen.read(&mut b) {
            self.all += &String::from_utf8_lossy(&b[..n]);
        }
    }

    /// Waits for a text after the last one that was seen.
    #[track_caller]
    fn see(&mut self, text: &str) {
        let begin = Instant::now();
        loop {
            self.read();
            if let Some(i) = self.all[self.at..].find(text) {
                self.at += i + text.len();
                return;
            }
            assert!(begin.elapsed() < Duration::from_secs(60), "no {text:?} after:\n{}", &self.all[self.at..]);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn send(&mut self, text: &str) {
        self.screen.write_all(text.as_bytes()).unwrap();
    }

    /// Waits for the question and answers it.
    #[track_caller]
    fn answer(&mut self, question: &str, text: &str) {
        self.see(question);
        self.see(": ");
        self.send(&format!("{text}\n"));
    }

    #[track_caller]
    fn end(&mut self) -> i32 {
        let begin = Instant::now();
        loop {
            self.read();
            if let Some(s) = self.child.try_wait().unwrap() {
                self.read();
                return s.code().unwrap_or(-1);
            }
            assert!(begin.elapsed() < Duration::from_secs(60), "it does not end:\n{}", self.all);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn echoes(&self) -> bool {
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            assert_eq!(libc::tcgetattr(self.side.as_raw_fd(), &mut t), 0);
            t.c_lflag & libc::ECHO != 0
        }
    }

    /// No line of homebase is wider than the terminal; paths and commands stay whole.
    fn fits(&self, columns: usize) {
        for l in self.all.lines().filter(|l| !l.contains('/') && !l.starts_with("    ")) {
            assert!(l.trim_end().chars().count() <= columns, "{} columns: {l}", l.chars().count());
        }
    }
}

#[test]
fn from_an_empty_home_to_running_workers() {
    let l = Lab::new("guide-full");
    let repo = l.repo();
    let mut t = Term::open(&l, &[], 80);
    t.see("What do you want to do?");
    t.see("1) Set up this machine  (recommended)");
    t.answer("Number", "");
    t.answer("Numbers", "");
    t.answer("Threads for all builds together", "2");
    t.answer("Builds at the same time", "1");
    t.answer("Repository", "not a repository");
    t.see("is no repository");
    t.answer("Repository", &repo);
    t.answer("New workers", "2");
    // Back, and the answer before counts.
    t.answer("Names", "b");
    t.answer("New workers", "2");
    t.answer("Names", "anna ../ben");
    t.see("small letters");
    t.answer("Names", "anna ben");
    t.answer("The same kind of agent for all of them", "");
    t.see("1) Claude Code with a login  (recommended)");
    t.answer("Number", "");
    t.answer("Remote control on", "");
    t.answer("Make a coordinator", "");
    t.see("This will be done");
    for part in ["install coor", "sccache.service", "enable --now sccache", "Enter = more"] {
        t.see(part);
    }
    assert!(!l.has(".local/bin"), "nothing before the yes");
    t.send("\n");
    t.see("start roost, one look at the sessions each minute: roost install");
    t.answer("Do it", "");
    t.see("The broker");
    t.answer("Number", "");
    t.answer("OWNER/NAME", "team/project");
    t.see("    coor join team/project --interactive");
    t.answer("Number", ""); // run it here
    t.see("type ABCD");
    t.see("That worked.");
    for w in ["anna", "ben"] {
        t.see(&format!("First start of {w}"));
        t.see(&format!("    roost run {w}"));
        t.answer("Number", "");
        t.see("? for shortcuts");
        t.send("/exit\n");
        t.see("That worked.");
    }
    t.answer("Shall roost look after them", "");
    t.see("tmux attach -t main");
    t.see("2 workers");
    t.answer("Number", "q");
    assert_eq!(t.end(), 0, "{}", t.all);
    t.fits(80);
    has_not(&t.all, "\x1b");
    let c = l.read(".config/roost/config.toml");
    for part in ["remote_control = true", "name = \"anna\"\nprofile = \"claude\"", &format!("repo = \"{repo}\"")] {
        has(&c, part);
    }
    has(&l.read(".config/buildq/config"), "threads = 2\n");
    has(&l.read("agent-starts"), "agents/ben/tmp");
    assert!(l.has("agents/ben/coor/credentials") && l.has(".standin-systemd/roost.timer"));
    let before = l.snapshot();
    has(&l.expect(0, &["install"]), "Nothing changed.");
    same(&before, &l.snapshot());
}

#[test]
fn a_no_changes_nothing() {
    let l = Lab::new("guide-no");
    let before = l.snapshot();
    let mut t = Term::open(&l, &[], 80);
    t.answer("Number", "");
    t.answer("Numbers", "3");
    t.answer("Threads", "b"); // back to the tools
    t.answer("Numbers", "2 3");
    t.answer("Threads", "\x1b[A"); // an arrow key is no answer: the default
    t.answer("Builds", "");
    t.answer("Do it", "no");
    t.see("Nothing was changed.");
    t.answer("Number", "8"); // Stop
    assert_eq!(t.end(), 0);
    same(&before, &l.snapshot());
    // The same for a command in a terminal.
    let mut t = Term::open(&l, &["install", "buildq"], 80);
    t.answer("Do it", "n");
    assert_eq!(t.end(), 1);
    same(&before, &l.snapshot());
    let mut t = Term::open(&l, &["install", "buildq", "--yes"], 80);
    assert_eq!(t.end(), 0, "{}", t.all);
    has_not(&t.all, "Do it");
}

#[test]
fn stop_in_the_middle_and_go_on_later() {
    let l = Lab::new("guide-stop");
    l.write("join-fails", "");
    let mut t = Term::open(&l, &["setup", "--tools", "coor,roost", "--workers", "none", "--yes"], 80);
    assert_eq!(t.end(), 0, "{}", t.all);
    let mut t = Term::open(&l, &[], 80);
    t.see("Go on with what is left: connect to the broker");
    t.answer("Number", "3"); // add a worker
    t.answer("Name", "anna");
    t.answer("Repository of anna", &l.repo());
    t.answer("Number", "3"); // codex
    t.answer("Do it", "");
    t.see("The broker");
    t.answer("Number", "");
    t.answer("OWNER/NAME", "team/project");
    t.answer("Number", "");
    t.see("It is not there yet.");
    t.see("Number");
    t.send("\x03"); // Ctrl-C at a question
    assert_eq!(t.end(), 130);
    t.see("start homebase again to go on");
    has(&l.read(".config/roost/config.toml"), "\"anna\"");
    assert!(!l.has("agents/anna"));
    assert!(fs::read_dir(l.path(".cache/homebase")).unwrap().next().is_none(), "no work folder stays");
    // The answers are in the settings of roost, so nothing is asked again.
    fs::remove_file(l.path("join-fails")).unwrap();
    has(&l.expect(1, &["login"]), "folder and login of anna");
    let mut t = Term::open(&l, &[], 80);
    t.see("folder and login of anna");
    t.answer("Number", "");
    t.see("The broker");
    t.answer("Number", "");
    t.answer("OWNER/NAME", "team/project");
    t.answer("Number", "");
    t.see("That worked.");
    t.see("Folders and logins");
    t.answer("Do it", "");
    t.see("First start of anna");
    t.answer("Number", "3"); // later
    t.see("What do you want to do?");
    t.see("first start of anna");
    t.see("Number");
    t.child.stdin.take();
    t.send("\x04"); // the input ends
    assert_eq!(t.end(), 0);
    assert!(l.has("agents/anna/project/.git") && l.has("agents/anna/coor/credentials"));
}

#[test]
fn the_key_is_typed_hidden_and_goes_only_into_its_file() {
    let l = Lab::new("guide-key");
    l.expect(0, &["install", "roost"]);
    // A phone: 40 columns.
    let mut t = Term::open(&l, &["worker", "add", "anna", "--no-coor", "--repo", "none"], 40);
    t.answer("Number", "2");
    t.answer("Its address", "http://m.example:8000/");
    t.answer("as the server", "org/model-1");
    t.see("Key (it does not show): ");
    assert!(!t.echoes());
    t.send("SECRET bad\n");
    t.see("This is no key");
    t.see("Key (it does not show): ");
    t.send("SECRET-key-1\n");
    t.see("This will be done");
    assert!(t.echoes());
    t.answer("Do it", "");
    assert_eq!(t.end(), 0, "{}", t.all);
    t.fits(40);
    has_not(&t.all, "SECRET");
    has(&l.read(".config/roost/claude-local.env"), "ANTHROPIC_AUTH_TOKEN=SECRET-key-1\n");
    assert_eq!(l.mode(".config/roost/claude-local.env"), 0o600);
    has_not(&l.read(".config/roost/config.toml"), "SECRET");
    has_not(&l.read("calls"), "SECRET");
    // Ctrl-C while it is hidden: the terminal shows again what is typed.
    let mut t = Term::open(&l, &[], 80);
    t.answer("Number", "4"); // change a worker
    t.see("Which worker?");
    t.answer("Number", "1");
    t.see("Address, model or key");
    t.answer("Number", "3");
    t.see("[http://m.example:8000]");
    t.send("\n");
    t.see("[org/model-1]");
    t.send("model-2\n");
    t.see("stays as it is");
    t.see("Key (it does not show): ");
    t.send("\x03");
    assert_eq!(t.end(), 130);
    assert!(t.echoes());
    has_not(&l.read(".config/roost/config.toml"), "model-2");
}

#[test]
fn a_new_broker_and_the_admin_login() {
    let mut l = Lab::new("guide-broker");
    l.set("TERM", "xterm");
    l.expect(0, &["install", "coor", "roost"]);
    let mut t = Term::open(&l, &["login"], 80);
    t.answer("Number", "2");
    t.see("https://dash.cloudflare.com");
    t.answer("Number", "1");
    t.see("It is not there yet.");
    put(&l.path(".coor/cloudflare.json"), "[{\"api_token\": \"SECRET-cf\"}]", 0o600);
    t.answer("Number", "1");
    t.see("That worked.");
    t.see("    coor admin cloudflare init --account broker");
    t.answer("Number", "");
    t.see("    coor install --account broker --release v0.1.25");
    t.answer("Number", "");
    // Stopped after the deploy: it goes on with the last part.
    t.answer("The address that coor printed", "q");
    assert_eq!(t.end(), 0);
    let mut t = Term::open(&l, &["login"], 80);
    t.answer("Number [2]", "");
    t.see("3 of 3");
    t.answer("The address that coor printed", "https://coor-broker.x.workers.dev");
    t.answer("OWNER/NAME", "team/project");
    t.answer("Do it", "");
    t.see("--revoke-bootstrap");
    assert_eq!(t.end(), 0, "{}", t.all);
    has_not(&t.all, "SECRET");
    has(&t.all, "\x1b[1m"); // this terminal can do bold
    assert_eq!(l.mode(".coor/broker-admin/credentials"), 0o600);
    assert_eq!(l.mode(".coor/broker-admin"), 0o700);
    has(&l.read(".coor/broker-admin/config.toml"), "channel = \"team/project\"");
    // The guide offers the admin login for the tokens; a coordinator comes back always.
    l.set("NO_COLOR", "1");
    let mut t = Term::open(&l, &[], 80);
    t.see("4) Coordinator");
    t.answer("Number", "4");
    t.answer("Its name", "lead");
    t.answer("Number", "1");
    t.answer("Remote control on", "no");
    t.answer("Use the admin login", "");
    t.see("~/.coor/broker-admin");
    t.answer("Do it", "no");
    t.answer("Number", "q");
    assert_eq!(t.end(), 0);
    has_not(&t.all, "\x1b");
}

#[test]
fn settings_of_the_user_are_changed_only_with_a_yes() {
    let l = Lab::new("guide-mine");
    l.expect(0, &["install", "roost"]);
    let mine = "# mine\n[[session]]\nname = \"old\"\ndir = \"~/work\"\ncommand = \"claude -n old\"\n";
    l.write(".config/roost/config.toml", mine);
    l.write(".claude/.credentials.json", "{}");
    l.write(".codex/auth.json", "{}");
    l.write("work/mine", "");
    l.expect(0, &["install", "roost"]); // the timer
    for (yes, back) in [("no", false), ("yes", true)] {
        let mut t = Term::open(&l, &[], 80);
        t.see("3) Change a worker");
        t.see("5) Check everything  (recommended)");
        t.answer("Number", "3");
        t.see("1) old (claude)");
        t.answer("Number", "1");
        t.answer("Number", "1"); // another kind
        t.see("Codex");
        t.answer("Number", "3");
        t.see("Settings that are yours");
        if back {
            t.answer("Add the lines", "b");
            t.see("Which worker?");
            t.answer("Number", "1");
            t.answer("Number", "1");
            t.see("Codex");
            t.answer("Number", "3");
        }
        t.answer("Add the lines", yes);
        if yes == "yes" {
            t.see("which is yours");
            t.see("(old: profile codex)");
            t.answer("Do it", "");
            t.see("roost restart old");
        } else {
            t.see("Nothing has to change.");
            t.see("[profile.codex]");
        }
        t.see("What do you want to do?");
        t.answer("Number", "q");
        assert_eq!(t.end(), 0);
        if yes == "no" {
            assert_eq!(l.read(".config/roost/config.toml"), mine);
        }
    }
    let c = l.read(".config/roost/config.toml");
    has(&c, "name = \"old\"\ndir = \"~/work\"\nprofile = \"codex\"");
}

#[test]
fn the_names_that_a_model_server_lists() {
    let l = Lab::new("guide-models");
    l.expect(0, &["install", "roost"]);
    l.write("models", "{\"data\":[{\"id\":\"listed-1\"},{\"id\":\"listed-2\"}]}");
    for (name, answer, model, waits) in [("anna", "2", "listed-2", true), ("ben", "", "typed", false)] {
        let mut t = Term::open(&l, &["worker", "add", name, "--no-coor", "--repo", "none"], 80);
        t.see("What kind of agent");
        if name == "ben" {
            t.answer("Number", "3"); // a second model server
            t.answer("A name for this kind", "");
        } else {
            t.answer("Number", "2");
        }
        t.answer("Its address", "http://m.example:8000");
        t.answer("as the server", "typed");
        t.answer("Key", "SECRET-k");
        t.see("typed is not in its list");
        t.see("3) keep typed");
        t.answer("Number", answer);
        t.answer("Do it", "");
        assert_eq!(t.end(), 0, "{}", t.all);
        let c = l.read(".config/roost/config.toml");
        let profile = c.rsplit("[profile.claude-local").nth(1).unwrap(); // before its [...env]
        has(profile, &format!("model = \"{model}\""));
        assert_eq!(profile.contains("server = {}"), waits, "{c}");
    }
    has_not(&l.read("calls"), "SECRET");
}
