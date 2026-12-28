//! The commands without a terminal. The first tests are the cases of `tests/standin.sh` of
//! version 0.1, in its order.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod lab;

use lab::{has, has_not, put, same, Lab};
use std::fs;
use std::path::Path;

// ---- the cases of version 0.1

#[test]
fn tools_are_missing() {
    let mut l = Lab::new("missing");
    for t in ["tmux", "sccache", "loginctl", "systemctl"] {
        l.hide(t);
    }
    let before = l.snapshot();
    let t = l.expect(1, &["check"]);
    for part in ["missing tmux", "missing sccache", "wrong   systemd"] {
        has(&t, part);
    }
    l.expect(1, &["install", "sccache"]);
    same(&before, &l.snapshot());
    l.show("sccache");
    let t = l.expect(1, &["install", "sccache"]);
    has(&t, "no systemd for this user");
    same(&before, &l.snapshot());
    for t in ["tmux", "loginctl", "systemctl"] {
        l.show(t);
    }
    l.expect(2, &["install", "emacs"]);
    l.expect(2, &["instal"]);
    has(&l.expect(1, &["workers", "anna"]), "coor is missing");
    l.set("HOME", "/does/not/exist");
    has(&l.expect(1, &["check"]), "HOME is not a folder");
}

/// One long story, as a machine has it: install, workers, doctor, update, uninstall.
#[test]
fn everything_in_an_empty_home() {
    let mut l = Lab::new("full");
    put(&l.path("admin/credentials"), "admin_secret = \"SECRET-admin\"\n", 0o600);
    fs::set_permissions(l.path("admin"), std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    let empty = l.snapshot();
    let admin = l.path("admin").display().to_string();
    let repo = l.repo();

    let t = l.expect(0, &["install", "--check"]);
    has(&t, "would   install buildq");
    same(&empty, &l.snapshot());
    has(&l.expect(0, &["install"]), "coor join");
    for f in [
        ".local/bin/coor",
        ".local/bin/buildq",
        ".local/bin/roost",
        ".config/sccache/config",
        ".config/buildq/config",
        ".config/systemd/user/sccache.service",
        ".cargo/config.toml",
    ] {
        assert!(!l.read(f).is_empty(), "{f}");
        if !f.contains("bin") {
            assert!(!l.read(f).replace("@cache", "").contains('@'), "{f}: a @NAME@ stays");
        }
    }
    assert!(fs::read_dir(l.path(".cache/homebase")).unwrap().next().is_none(), "the work folder is gone");
    let before = l.snapshot();
    has(&l.expect(0, &["install"]), "Nothing changed.");
    same(&before, &l.snapshot());

    let two = ["workers", "--repo", &repo, "--admin-home", &admin, "anna", "ben"];
    l.expect(0, &[&two[..], &["--check"]].concat());
    same(&before, &l.snapshot());
    l.expect(2, &["workers", "--role", "admin", "anna"]);
    l.expect(2, &["workers", "../x"]);
    let t = l.expect(0, &two);
    has_not(&t, "SECRET");
    has_not(&l.read("calls"), "SECRET");
    has(&l.read("agents/ben/coor/credentials"), "SECRET-ben");
    assert_eq!(l.mode("agents/ben/coor/credentials"), 0o600);
    let secrets = l.snapshot().iter().filter(|(k, v)| !k.starts_with(".local/bin") && v.contains("SECRET-")).count();
    assert_eq!(secrets, 3, "nothing is left of the tokens");
    assert_eq!(l.read(".config/roost/config.toml").matches("\n[[session]]").count(), 2);
    has(&l.read("agents/anna/CLAUDE.md"), "buildq");
    assert!(l.has("agents/anna/project/.git"));
    l.expect(0, &["install", "roost"]);
    assert!(l.has(".standin-systemd/roost.timer"));
    l.expect(0, &["workers", "--repo", &repo, "cara"]); // the GitHub sign-in
    has(&l.read(".config/roost/config.toml"), "\"cara\"");
    let before = l.snapshot();
    l.expect(0, &["workers", "anna", "ben", "cara"]);
    l.expect(0, &["install"]);
    same(&before, &l.snapshot());

    let path = format!("{}:{}", l.path(".local/bin").display(), l.tools.display());
    l.set("PATH", &path);
    has(&l.expect(0, &["doctor"]), "All is well.");
    l.write("sccache-hangs", "");
    let t = l.expect(1, &["doctor"]);
    has(&t, "systemctl --user restart sccache");
    fs::remove_file(l.path("sccache-hangs")).unwrap();
    l.expect(0, &["check"]);
    let now = l.snapshot();
    same(&before, &now);
    l.unset("PATH");

    l.change_source("buildq");
    l.expect(0, &["update", "--check"]);
    same(&before, &l.snapshot());
    l.write("builds", "1"); // a build that runs is no reason to wait: it keeps its old program
    l.expect(0, &["update"]);
    fs::remove_file(l.path("builds")).unwrap();
    has(&l.read(".local/bin/buildq"), "# new");
    l.expect(0, &["update", "--back", "buildq"]);
    has_not(&l.read(".local/bin/buildq"), "# new");
    l.expect(1, &["update", "--back", "roost"]);

    let before = l.snapshot();
    l.expect(0, &["uninstall", "--check"]);
    same(&before, &l.snapshot());
    l.expect(0, &["uninstall", "buildq"]);
    assert!(!l.has(".local/bin/buildq") && l.has(".local/bin/roost"));
    l.expect(0, &["uninstall"]);
    assert!(!l.has(".standin-systemd/roost.timer") && !l.has(".standin-systemd/sccache"));
    assert!(l.has("agents/anna/coor/credentials") && l.has("agents/anna/project/.git"));
    fs::remove_dir_all(l.path("agents")).unwrap();
    fs::remove_file(l.path(".standin-linger")).unwrap();
    let (mut empty, mut now) = (empty, l.snapshot());
    for m in [&mut empty, &mut now] {
        m.retain(|k, _| k != "admin"); // nothing in it changed: see its file
    }
    same(&empty, &now);
}

#[test]
fn files_of_the_user_are_there_already() {
    let l = Lab::new("own");
    let mine = [
        (".cargo/config.toml", "[net]\n"),
        (".config/buildq/config", "threads = 2\n"),
        (".config/sccache/config", "# mine\n"),
        (".config/roost/config.toml", "# mine\n"),
    ];
    for (f, t) in mine {
        l.write(f, t);
    }
    fs::create_dir_all(l.path(".local/bin")).unwrap();
    fs::copy(l.base.join("src/roost/roost"), l.path(".local/bin/roost")).unwrap();
    let files = |l: &Lab| {
        let mut s = l.snapshot();
        s.retain(|k, _| mine.iter().any(|(f, _)| k == f) || k == ".local/bin/roost");
        s
    };
    let before = files(&l);
    assert_eq!(before.len(), 5);
    // `install` with roost: it knows no session, so its doctor is not content.
    let t = l.expect(1, &["install"]);
    has(&t, "rustc-wrapper = \"sccache\"");
    // Changed since 0.1: the settings come first, so this ends with 1 until the lines are there.
    let t = l.expect(1, &["workers", "--repo", &l.repo(), "anna"]);
    has(&t, "name = \"anna\"");
    let unit = ".config/systemd/user/sccache.service";
    l.write(unit, &(l.read(unit) + "max_runs = 1\n"));
    has(&l.expect(0, &["install", "coor", "sccache", "buildq"]), "sccache.service was changed by you");
    l.expect(0, &["update"]);
    l.expect(0, &["uninstall"]);
    assert!(l.has(unit), "a changed file stays");
    same(&before, &files(&l));
}

/// The programs come from a release, with their checksum. A tool that updated itself is no change by
/// the user.
#[test]
fn programs_of_a_release() {
    let mut l = Lab::new("release");
    l.unset("HOMEBASE_SRC_BUILDQ");
    l.hide("cargo");
    let file = l.base.join("versions");
    let know = |tag: &str| {
        let url = "https://github.com/NeoTech/buildq";
        fs::write(&file, format!("BUILDQ_URL={url}\nBUILDQ_COMMIT=commit-of-{tag}\nBUILDQ_TAG={tag}\n")).unwrap();
    };
    l.set("HOMEBASE_TEST_VERSIONS", &file.display().to_string());
    let one = l.release("buildq", "v1.0.0");
    let two = l.release("buildq", "v1.1.0");
    let three = l.release("buildq", "v1.2.0");

    know("v1.0.0");
    let sums = l.base.join("releases/buildq/v1.0.0/SHA256SUMS");
    let right = fs::read_to_string(&sums).unwrap();
    fs::write(&sums, right.replace(&right[..64], &"0".repeat(64))).unwrap();
    has(&l.expect(1, &["install", "buildq"]), "sha256");
    assert!(!l.has(".local/bin/buildq"), "a file with another checksum stays out");
    fs::write(&sums, right).unwrap();
    l.expect(0, &["install", "buildq"]);
    assert_eq!(l.read(".local/bin/buildq"), one);

    // buildq updates itself: later than homebase knows, so it stays.
    put(&l.path(".local/bin/buildq"), &two, 0o755);
    let before = l.snapshot();
    has(&l.expect(0, &["update", "--dry-run"]), "buildq is up to date");
    same(&before, &l.snapshot());
    has(&l.expect(0, &["update"]), "buildq is up to date");
    assert_eq!(l.read(".local/bin/buildq"), two);
    // Then homebase knows a later one.
    know("v1.2.0");
    l.expect(0, &["update"]);
    assert_eq!(l.read(".local/bin/buildq"), three);
    l.expect(0, &["update", "--back", "buildq"]);
    assert_eq!(l.read(".local/bin/buildq"), two);

    // A program that no release has is a change by the user.
    let own = two + "# mine\n";
    put(&l.path(".local/bin/buildq"), &own, 0o755);
    has(&l.expect(0, &["update"]), "is yours");
    assert_eq!(l.read(".local/bin/buildq"), own);
}

#[test]
fn homebase_updates_itself() {
    let l = Lab::new("self-update");
    let program = l.path("homebase");
    fs::copy(env!("CARGO_BIN_EXE_homebase"), &program).unwrap();
    let old = fs::read(&program).unwrap();
    let run = |code: i32, args: &[&str]| {
        let mut c = std::process::Command::new(&program);
        c.args(args).env_clear().env("HOME", &l.home).env("PATH", &l.tools).env("TMPDIR", &l.base);
        let d = c.current_dir(&l.base).output().unwrap();
        let text = String::from_utf8_lossy(&d.stdout).into_owned() + &String::from_utf8_lossy(&d.stderr);
        assert_eq!(d.status.code(), Some(code), "{args:?}\n{text}");
        text
    };
    run(1, &["self-update"]); // no release
    let here = concat!("v", env!("CARGO_PKG_VERSION"));
    l.release("homebase", here);
    has(&run(0, &["self-update"]), "is up to date");

    let new = l.release("homebase", "v99.0.0");
    has(&run(0, &["self-update", "--check"]), "v99.0.0 is there");
    let file = fs::read_dir(l.base.join("releases/homebase/v99.0.0"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| !p.ends_with("SHA256SUMS"))
        .unwrap();
    fs::write(&file, "something else").unwrap();
    has(&run(1, &["self-update"]), "sha256");
    assert!(fs::read(&program).unwrap() == old, "it stays as it was");
    fs::write(&file, &new).unwrap();
    has(&run(0, &["self-update"]), "is now v99.0.0");
    assert_eq!(fs::read_to_string(&program).unwrap(), new);
}

#[test]
fn a_git_address_and_a_commit() {
    let mut l = Lab::new("pins");
    for t in ["COOR", "BUILDQ", "ROOST"] {
        l.unset(&format!("HOMEBASE_SRC_{t}"));
    }
    l.git(&["init", "-q", "git"]);
    let program = l.base.join("git/src/buildq");
    let standin = fs::read_to_string(l.base.join("src/buildq/buildq")).unwrap();
    put(&program, &standin, 0o755);
    let commit = || {
        l.git(&["-C", "git", "add", "."]);
        l.git(&["-C", "git", "commit", "-qm", "x"]);
        l.git(&["-C", "git", "rev-parse", "HEAD"])
    };
    let one = commit();
    put(&program, &(standin + "# two\n"), 0o755);
    let two = commit();
    let file = l.base.join("versions");
    let url = format!("file://{}", l.base.join("git").display());
    let pin_to = |c: &str| fs::write(&file, format!("BUILDQ_URL={url}\nBUILDQ_COMMIT={c}\nBUILDQ_TAG=\n")).unwrap();
    l.set("HOMEBASE_TEST_VERSIONS", &l.base.join("versions").display().to_string());

    pin_to("1111111111111111111111111111111111111111");
    l.expect(1, &["install", "buildq"]);
    assert!(!l.has(".local/bin/buildq"));
    pin_to(&one);
    l.expect(0, &["install", "buildq"]);
    has_not(&l.read(".local/bin/buildq"), "# two");
    pin_to(&two);
    has(&l.expect(0, &["install", "buildq"]), "homebase update");
    has_not(&l.read(".local/bin/buildq"), "# two");
    has(&l.expect(0, &["update", "--check"]), "would   update buildq");
    l.expect(0, &["update"]);
    has(&l.read(".local/bin/buildq"), "# two");
    has(&l.expect(0, &["update"]), "Nothing changed.");
    l.expect(0, &["uninstall"]);
    let left: Vec<_> = fs::read_dir(&l.home).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left, [".standin-systemd"]);
}

// ---- new

/// What the scripts of version 0.1 wrote is recognised, kept and goes on.
#[test]
fn a_set_up_of_the_scripts() {
    let l = Lab::new("old-setup");
    let home = l.home.display().to_string();
    let mut list = String::new();
    let mut add = |tool: &str, file: &str, text: &str, mode: u32| {
        put(&l.path(file), text, mode);
        let d = std::process::Command::new("sha256sum").arg(l.path(file)).output().unwrap();
        let sum = String::from_utf8(d.stdout).unwrap();
        list += &format!("{tool} {} {home}/{file}\n", sum.split(' ').next().unwrap());
    };
    for t in ["coor", "buildq", "roost"] {
        add(t, &format!(".local/bin/{t}"), &fs::read_to_string(l.base.join("src").join(t).join(t)).unwrap(), 0o755);
        l.write(
            &format!(".local/state/homebase/pins/{t}"),
            &format!("local:{}\n", l.base.join("src").join(t).display()),
        );
    }
    add("buildq", ".config/buildq/config", "threads = 3\nmax_runs = 1\n", 0o644);
    add("buildq", "agents/anna/CLAUDE.md", "# old rules\n", 0o644);
    let roost = format!("# Settings of roost, begun by homebase.\n\n[limits]\nmin_memory = \"2G\"\n\n[[session]]\nname = \"anna\"\ndir = \"{home}/agents/anna/project\"\ncommand = \"claude\"\nhome = \"{home}/agents/anna/coor\"\nenv = {{ TMPDIR = \"{home}/agents/anna/tmp\" }}\n");
    add("roost", ".config/roost/config.toml", &roost, 0o644);
    l.write(".local/state/homebase/files", &list);
    l.write(".local/state/homebase/dirs", &format!("{home}/.local/bin\n{home}/.config/buildq\n{home}/.config/roost\n"));
    put(&l.path("agents/anna/coor/credentials"), "signed-in\n", 0o600);
    put(&l.path("agents/anna/start.sh"), "#!/bin/sh\n", 0o700);
    l.git(&["clone", "-q", "project", "home/agents/anna/project"]);
    l.write(".claude/.credentials.json", "{}");

    has(&l.expect(0, &["worker", "list"]), "anna");
    let before = l.snapshot();
    has(&l.expect(0, &["install", "coor", "buildq"]), "Nothing changed.");
    has(&l.expect(0, &["workers", "anna"]), "Nothing changed.");
    same(&before, &l.snapshot());
    let t = l.expect(0, &["worker", "add", "ben", "--profile", "codex", "--repo", &l.repo()]);
    has_not(&t, "is yours");
    let new = l.read(".config/roost/config.toml");
    has(&new, roost.split_once("[limits]").unwrap().1.trim());
    has(&new, "profile = \"codex\"");
    // A dated copy of what was there.
    let copies: Vec<_> = fs::read_dir(l.path(".local/state/homebase/copies")).unwrap().flatten().collect();
    assert_eq!(copies.len(), 1);
    assert!(copies.iter().any(|c| fs::read_to_string(c.path()).unwrap() == roost));
    // The old session takes a profile and keeps its folder and login.
    l.expect(0, &["worker", "change", "anna", "--profile", "codex"]);
    let new = l.read(".config/roost/config.toml");
    has_not(&new, "command = \"claude\"");
    has(&new, "agents/anna/tmp");
    // After a sign-in at GitHub, the broker knows the agent under a longer name.
    l.write("agents/anna/coor/config.toml", "agent_id = \"gh-7.anna\"\n");
    has(&l.expect(0, &["worker", "remove", "anna"]), "coor token revoke --agent gh-7.anna --home");
    has_not(&l.read(".config/roost/config.toml"), "\"anna\"");
    assert!(l.has("agents/anna/coor/credentials") && l.has("agents/anna/project/.git"));
    l.expect(0, &["remove"]);
    assert!(!l.has(".local/bin/roost") && l.has("agents/ben/coor/credentials") && !l.has(".local/state/homebase"));
}

#[test]
fn without_a_terminal_there_is_no_question() {
    let mut l = Lab::new("no-terminal");
    let empty = l.snapshot();
    has(&l.expect(2, &[]), "homebase check");
    has(&l.expect(2, &["worker", "add"]), "name the workers");
    let t = l.expect(2, &["setup"]);
    has(&t, "--workers");
    let t = l.expect(2, &["setup", "--workers", "anna"]);
    has(&t, "--profile");
    has(&t, "--repo");
    has(&l.expect(1, &["worker", "add", "anna"]), "homebase install coor");
    same(&empty, &l.snapshot());
    l.expect(0, &["install", "coor", "roost"]);
    let before = l.snapshot();
    has(&l.expect(2, &["worker", "add", "anna"]), "--profile is missing");
    has(&l.expect(2, &["worker", "add", "anna", "--profile", "claude"]), "--repo");
    has(&l.expect(2, &["worker", "add", "anna", "--profile", "claude-local"]), "--url");
    has(&l.expect(2, &["worker", "add", "anna", "--profile", "claude-local", "--url", "http://h:1"]), "--model");
    has(&l.expect(2, &["worker", "add", "a", "a"]), "two times");
    has(&l.expect(2, &["worker", "change", "anna"]), "--profile P or --repo");
    has(&l.expect(2, &["worker"]), "add, change, remove or list");
    has(&l.expect(2, &["check", "--yes=1"]), "has no value");
    has(&l.expect(2, &["check", "--port"]), "--port");
    has(&l.expect(1, &["login"]), "coor join");
    same(&before, &l.snapshot());
    // An older roost does not know profiles.
    l.set("ROOST_IS", "0.1.0");
    let t = l.expect(1, &["worker", "add", "anna", "--profile", "claude", "--repo", "none"]);
    has(&t, "homebase update roost");
    has(&l.expect(1, &["check"]), "old     roost");
    same(&before, &l.snapshot());
}

#[test]
fn a_key_never_shows() {
    let l = Lab::new("key");
    l.expect(0, &["install", "coor", "roost"]);
    let args = [
        "worker",
        "add",
        "anna",
        "--profile",
        "claude-local",
        "--url",
        "http://m.example:8000",
        "--model",
        "m-1",
        "--repo",
        "none",
    ];
    let before = l.snapshot();
    let mut seen = l.expect(2, &[&args[..], &["--key", "SECRET-k"]].concat());
    has(&seen, "--key-stdin");
    seen += &l.expect(2, &[&args[..], &["--key=SECRET-k"]].concat());
    seen += &l.expect(2, &["install", "--token=SECRET-k"]);
    let bad = l.run_with(&[&args[..], &["--key-stdin"]].concat(), Some("SECRET k\n"));
    assert_eq!(bad.code, 2);
    seen += &bad.text;
    same(&before, &l.snapshot());
    let dry = l.run_with(&[&args[..], &["--key-stdin", "--dry-run"]].concat(), Some("SECRET-k\n"));
    assert_eq!(dry.code, 0, "{}", dry.text);
    has(&dry.text, "claude-local.env");
    same(&before, &l.snapshot());
    let o = l.run_with(&[&args[..], &["--key-stdin"]].concat(), Some("SECRET-k\n"));
    assert_eq!(o.code, 0, "{}", o.text);
    let env = ".config/roost/claude-local.env";
    has(&l.read(env), "ANTHROPIC_AUTH_TOKEN=SECRET-k\n");
    has(&l.read(env), "ANTHROPIC_BASE_URL=http://m.example:8000\n");
    assert_eq!(l.mode(env), 0o600);
    seen += &(dry.text + &o.text);
    // Another model: the key stays, and the old file has a private copy.
    seen += &l.expect(0, &["profile", "set", "claude-local", "--url", "https://m.example", "--model", "m-2"]);
    has(&l.read(env), "ANTHROPIC_AUTH_TOKEN=SECRET-k\n");
    let copy = fs::read_dir(l.path(".config/roost"))
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().contains(".env.homebase-"));
    let copy = copy.unwrap().path();
    assert_eq!(l.mode(&copy.display().to_string()), 0o600);
    seen += &l.run(&["check", "--json"]).text;
    seen += &l.expect(0, &["profile", "list"]);
    let config = l.read(".config/roost/config.toml");
    has(&config, "model = \"m-2\"");
    seen += &(l.read("calls") + &config);
    // It is a login: remove leaves it there.
    seen += &l.expect(0, &["remove"]);
    assert!(l.has(env) && l.has("agents/anna/work"));
    has_not(&seen, "SECRET");
    fs::set_permissions(l.path(env), std::os::unix::fs::PermissionsExt::from_mode(0o644)).unwrap();
}

#[test]
fn set_up_with_flags() {
    let l = Lab::new("setup");
    let args = [
        "setup",
        "--repo",
        &l.repo(),
        "--workers",
        "anna,ben",
        "--profile",
        "claude",
        "--remote-control",
        "--coordinator",
        "lead",
        "--threads",
        "2",
        "--builds",
        "1",
    ];
    let before = l.snapshot();
    let t = l.expect(0, &[&args[..], &["--dry-run"]].concat());
    for part in ["would   install coor", "would   clone", "would   make the agent lead", "would   start roost"] {
        has(&t, part);
    }
    same(&before, &l.snapshot());
    // No claude login yet: the timer waits for a person.
    let t = l.expect(1, &args);
    has(&t, "roost run anna");
    let c = l.read(".config/roost/config.toml");
    for part in [
        "remote_control = true",
        "[profile.coordinator]\nextends = \"claude\"\nalways = true",
        "name = \"lead\"\nprofile = \"coordinator\"",
    ] {
        has(&c, part);
    }
    has(&l.read(".config/buildq/config"), "threads = 2\n");
    has(&l.read(".config/buildq/config"), "max_runs = 1\n");
    has(&l.read(".config/buildq/config"), "\ndisk_temp_high = 75\ndisk_temp_low = 68\n");
    assert!(!l.has(".standin-systemd/roost.timer"));
    l.write(".claude/.credentials.json", "{}");
    l.expect(0, &args);
    assert!(l.has(".standin-systemd/roost.timer"));
    let before = l.snapshot();
    let t = l.expect(0, &args);
    has(&t, "Nothing changed.");
    same(&before, &l.snapshot());
}

#[test]
fn a_worker_with_its_own_repository_or_none() {
    let l = Lab::new("repos");
    l.expect(0, &["install", "roost"]);
    l.expect(0, &["worker", "add", "a", "--no-coor", "--profile", "claude", "--repo", &l.repo()]);
    l.expect(0, &["worker", "add", "b", "--no-coor", "--profile", "claude", "--repo", "none"]);
    assert!(l.has("agents/a/project/.git") && l.has("agents/b/work") && !l.has("agents/a/coor"));
    has_not(&l.read(".config/roost/config.toml"), "home =");
    l.write("agents/b/work/mine", "x");
    l.expect(0, &["worker", "change", "b", "--repo", &l.repo()]);
    assert!(l.has("agents/b/work/mine") && l.has("agents/b/project/.git"));
    has(&l.expect(2, &["worker", "change", "zed", "--profile", "claude"]), "no 'zed'");
    has(&l.expect(2, &["worker", "change", "b", "--profile", "zed"]), "no profile 'zed'");
}

#[test]
fn without_roost_coor_makes_the_agent() {
    let l = Lab::new("only-coor");
    l.expect(0, &["install", "coor"]);
    l.expect(0, &["worker", "add", "anna", "--profile", "claude"]);
    assert!(l.has("agents/anna/start.sh") && l.has("agents/anna/project/.git") && !l.has(".config/roost"));
    has(&l.expect(0, &["worker", "add", "anna", "--profile", "claude"]), "Nothing changed.");
    has(&l.expect(1, &["check"]), "ok      worker    anna"); // 1: ~/.local/bin is not in the search path
}

#[test]
fn edit_mine_adds_lines_and_keeps_a_dated_copy() {
    let l = Lab::new("edit-mine");
    l.write(".cargo/config.toml", "[net]\nretry = 5 # mine\n");
    l.expect(0, &["install", "coor", "sccache", "roost", "--edit-mine"]);
    let c = l.read(".cargo/config.toml");
    has(&c, "retry = 5 # mine");
    has(&c, "rustc-wrapper = \"sccache\"");
    let mine = "# mine\n[[session]]\nname = \"x\"\ndir = \"~\"\ncommand = \"top\"\nkind = \"program\"\n";
    // The settings are really a link into a folder of your own.
    l.write("dots/roost.toml", mine);
    fs::create_dir_all(l.path(".config/roost")).unwrap();
    std::os::unix::fs::symlink(l.path("dots/roost.toml"), l.path(".config/roost/config.toml")).unwrap();
    l.expect(0, &["worker", "add", "anna", "--profile", "claude", "--repo", "none", "--edit-mine"]);
    let c = l.read("dots/roost.toml");
    assert!(c.starts_with(mine) && c.contains("\"anna\"") && l.path(".config/roost/config.toml").is_symlink(), "{c}");
    let copies = fs::read_dir(l.path("dots"))
        .unwrap()
        .flatten()
        .filter(|e| fs::read_to_string(e.path()).unwrap() == mine)
        .count();
    assert_eq!(copies, 1);
    // Broken settings: said, and not touched.
    l.write("dots/roost.toml", "[[session\n");
    has(&l.expect(1, &["worker", "list"]), "not clear to me");
    l.expect(0, &["remove"]);
    assert_eq!(l.read(".cargo/config.toml"), "[net]\nretry = 5 # mine\n");
    assert_eq!(l.read("dots/roost.toml"), "[[session\n");
}

#[test]
fn check_for_programs() {
    let mut l = Lab::new("json");
    l.set("PATH", &format!("{}:{}", l.path(".local/bin").display(), l.tools.display()));
    let t = l.expect(0, &["check", "--json"]);
    let mut c = std::process::Command::new("python3");
    c.args(["-c", "import json,sys; d=json.loads(sys.argv[1]); assert d['ok'] is True and any(r['part']=='tmux' and r['state']=='ok' for r in d['rows'])", &t]);
    assert!(c.status().unwrap().success(), "{t}");
    has(&l.expect(0, &["check"]), "All is well.");
}

/// The way of version 0.1: a clone, and `./homebase check` in it.
#[test]
fn the_start_script() {
    let l = Lab::new("start-script");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("homebase");
    let run = |args: &[&str]| {
        let mut c = std::process::Command::new(&script);
        c.args(args)
            .env_clear()
            .env("HOME", &l.home)
            .env("PATH", &l.tools)
            .env("CARGO_TARGET_DIR", l.base.join("target"));
        let d = c.output().unwrap();
        (d.status.code(), String::from_utf8_lossy(&d.stdout).into_owned() + &String::from_utf8_lossy(&d.stderr))
    };
    l.hide("cargo");
    let (code, t) = run(&["check"]);
    assert_eq!(code, Some(1));
    has(&t, "cargo install --locked --git https://github.com/NeoTech/homebase");
    // A cargo that "builds" a program which shows its words.
    put(&l.tools.join("cargo"), "#!/bin/sh\nmkdir -p \"$CARGO_TARGET_DIR/release\"\nprintf '#!/bin/sh\\necho got \"$@\"\\n' >\"$CARGO_TARGET_DIR/release/homebase\"\nchmod +x \"$CARGO_TARGET_DIR/release/homebase\"\n", 0o755);
    let (code, t) = run(&["install", "--check"]);
    assert_eq!(code, Some(0));
    has(&t, "got install --check");
}

/// With the real curl and a small server.
#[test]
fn a_model_server_that_does_not_list_the_model() {
    use std::io::{Read, Write};
    let l = Lab::new("models");
    l.expect(0, &["install", "roost"]);
    let real =
        std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|d| d.join("curl")).find(|p| p.exists()).unwrap();
    fs::remove_file(l.tools.join("curl")).unwrap();
    std::os::unix::fs::symlink(real, l.tools.join("curl")).unwrap();
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", server.local_addr().unwrap());
    let (send, asked) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for s in server.incoming() {
            let (mut s, mut text) = (s.unwrap(), Vec::new());
            let mut b = [0; 4096];
            while !text.ends_with(b"\r\n\r\n") {
                let n = s.read(&mut b).unwrap();
                text.extend(&b[..n]);
            }
            let text = String::from_utf8(text).unwrap();
            let right = text.contains("Authorization: Bearer SECRET-k\r\n");
            let (code, body) = if right { ("200 OK", "{\"data\":[{\"id\":\"listed-1\"}]}") } else { ("401 No", "{}") };
            s.write_all(
                format!("HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                    .as_bytes(),
            )
            .unwrap();
            send.send(text).unwrap();
        }
    });
    let config = ".config/roost/config.toml";
    let set = |model: &str, url: &str, key: Option<&str>| {
        let mut a = vec!["profile", "set", "claude-local", "--url", url, "--model", model];
        a.extend(key.map(|_| "--key-stdin"));
        let o = l.run_with(&a, key);
        assert_eq!(o.code, 0, "{}", o.text);
        has_not(&o.text, "SECRET");
        o.text
    };
    has(&set("other", &url, Some("SECRET-bad")), "refuses the key");
    has(&l.read(config), "server = {}");
    let t = set("other", &url, Some("SECRET-k"));
    has(&t, "does not list the model other");
    has(&t, "listed-1");
    has_not(&l.read(config), "server = {}");
    asked.try_iter().for_each(drop);
    set("listed-1", &url, None); // the key that is in the file
    has(&l.read(config), "server = {}");
    assert_eq!(asked.try_iter().count(), 1, "one question");
    has(&set("other", "http://127.0.0.1:1", None), "no answer now");
    has(&l.read(config), "server = {}");
}
