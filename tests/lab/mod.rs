//! A new HOME for each test, and stand-ins for coor, systemd, sccache, buildq, roost, cargo and
//! the agents. homebase sees only the programs that are linked here, so it cannot reach real ones.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU16, Ordering};

const PROGRAMS: [&str; 36] = [
    "bash", "sh", "env", "awk", "basename", "cat", "chmod", "cmp", "cp", "cut", "date", "dirname", "find", "git",
    "grep", "head", "id", "install", "ln", "ls", "mkdir", "mktemp", "mv", "nice", "python3", "readlink", "rm", "sed",
    "sleep", "sort", "stat", "tail", "touch", "uname", "uniq", "wc",
];

static NEXT: AtomicU16 = AtomicU16::new(0);

pub struct Lab {
    pub base: PathBuf,
    pub home: PathBuf,
    pub tools: PathBuf,
    pub port: u16,
    pub env: Vec<(String, String)>,
}

pub struct Out {
    pub code: i32,
    pub text: String,
}

fn standins() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/standins")
}

pub fn put(path: &Path, text: &str, mode: u32) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

impl Lab {
    pub fn new(name: &str) -> Lab {
        let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&base);
        let (home, tools) = (base.join("home"), base.join("tools"));
        for d in [&home, &tools, &base.join("src")] {
            fs::create_dir_all(d).unwrap();
        }
        let path = std::env::var_os("PATH").unwrap();
        for p in PROGRAMS {
            let from = std::env::split_paths(&path).map(|d| d.join(p)).find(|f| f.exists());
            std::os::unix::fs::symlink(from.unwrap_or_else(|| panic!("the tests need {p}")), tools.join(p)).unwrap();
        }
        for p in ["systemctl", "loginctl", "sccache", "cargo", "claude", "curl"] {
            fs::copy(standins().join(p), tools.join(p)).unwrap();
        }
        fs::copy(standins().join("claude"), tools.join("codex")).unwrap();
        for p in ["tmux", "gh"] {
            put(&tools.join(p), "#!/bin/sh\n", 0o755);
        }
        let port = 20000 + (std::process::id() % 200) as u16 * 100 + NEXT.fetch_add(1, Ordering::Relaxed);
        let mut env = Vec::new();
        for t in ["coor", "buildq", "roost"] {
            let src = base.join("src").join(t);
            fs::create_dir_all(&src).unwrap();
            fs::copy(standins().join(t), src.join(t)).unwrap();
            env.push((format!("HOMEBASE_SRC_{}", t.to_uppercase()), src.display().to_string()));
        }
        // A repository to clone.
        let lab = Lab { base, home, tools, port, env };
        lab.git(&["init", "-q", "-b", "main", "project"]);
        lab.git(&["-C", "project", "commit", "-q", "--allow-empty", "-m", "one"]);
        lab
    }

    pub fn git(&self, args: &[&str]) -> String {
        let mut c = Command::new("git");
        c.args(["-c", "user.name=t", "-c", "user.email=t@example.com"]).args(args);
        let d = c.current_dir(&self.base).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap();
        assert!(d.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&d.stderr));
        String::from_utf8(d.stdout).unwrap().trim().into()
    }

    pub fn repo(&self) -> String {
        self.base.join("project").display().to_string()
    }

    pub fn set(&mut self, name: &str, value: &str) {
        self.unset(name);
        self.env.push((name.into(), value.into()));
    }

    pub fn unset(&mut self, name: &str) {
        self.env.retain(|(n, _)| n != name);
    }

    /// homebase with nothing of the real environment.
    pub fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_homebase"));
        c.args(args).env_clear().env("HOME", &self.home).env("PATH", &self.tools).env("TMPDIR", &self.base);
        c.env("SCCACHE_SERVER_PORT", self.port.to_string())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("PYTHONDONTWRITEBYTECODE", "1");
        c.envs(self.env.iter().map(|(a, b)| (a, b))).current_dir(&self.base);
        c
    }

    pub fn run(&self, args: &[&str]) -> Out {
        self.run_with(args, None)
    }

    pub fn run_with(&self, args: &[&str], input: Option<&str>) -> Out {
        let mut c = self.command(args);
        c.stdout(Stdio::piped()).stderr(Stdio::piped());
        c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
        let mut child = c.spawn().unwrap();
        if let Some(t) = input {
            use std::io::Write;
            child.stdin.take().unwrap().write_all(t.as_bytes()).unwrap();
        }
        let d = child.wait_with_output().unwrap();
        let text = String::from_utf8_lossy(&d.stdout).into_owned() + &String::from_utf8_lossy(&d.stderr);
        Out { code: d.status.code().unwrap(), text }
    }

    /// Runs it and looks at the exit code.
    #[track_caller]
    pub fn expect(&self, code: i32, args: &[&str]) -> String {
        let o = self.run(args);
        assert_eq!(o.code, code, "{args:?}\n{}", o.text);
        o.text
    }

    pub fn path(&self, p: &str) -> PathBuf {
        self.home.join(p)
    }

    pub fn has(&self, p: &str) -> bool {
        self.path(p).symlink_metadata().is_ok()
    }

    pub fn read(&self, p: &str) -> String {
        fs::read_to_string(self.path(p)).unwrap_or_default()
    }

    pub fn mode(&self, p: &str) -> u32 {
        fs::metadata(self.path(p)).unwrap().permissions().mode() & 0o777
    }

    pub fn write(&self, p: &str, text: &str) {
        put(&self.path(p), text, 0o644);
    }

    /// Moves a program away, or back.
    pub fn hide(&self, tool: &str) {
        fs::rename(self.tools.join(tool), self.base.join(tool)).unwrap();
    }

    pub fn show(&self, tool: &str) {
        fs::rename(self.base.join(tool), self.tools.join(tool)).unwrap();
    }

    pub fn change_source(&self, tool: &str) {
        let f = self.base.join("src").join(tool).join(tool);
        fs::write(&f, fs::read_to_string(&f).unwrap() + "# new\n").unwrap();
    }

    /// Makes a release that the stand-in for curl gives, the newest one, and returns its program.
    pub fn release(&self, tool: &str, tag: &str) -> String {
        let dir = self.base.join("releases").join(tool).join(tag);
        let processor = if cfg!(target_arch = "aarch64") { "arm64" } else { "x86_64" };
        let name = format!("{tool}-{}-{processor}", std::env::consts::OS);
        let text = format!("#!/bin/sh\necho \"{tool} {}\"\n", tag.trim_start_matches('v'));
        put(&dir.join(&name), &text, 0o644);
        let d = Command::new("sha256sum").arg(&name).current_dir(&dir).output().unwrap();
        put(&dir.join("SHA256SUMS"), &String::from_utf8(d.stdout).unwrap(), 0o644);
        put(&self.base.join("releases").join(tool).join("latest"), tag, 0o644);
        text
    }

    /// All files below HOME with mode, time and content; without what the stand-ins write.
    pub fn snapshot(&self) -> BTreeMap<String, String> {
        let mut all = BTreeMap::new();
        walk(&self.home, &self.home, &mut all);
        all
    }

    pub fn stop_server(&self) {
        if let Ok(pid) = fs::read_to_string(self.path("listener")) {
            let _ = Command::new("kill").arg(pid.trim()).stderr(Stdio::null()).status();
        }
    }
}

fn walk(home: &Path, dir: &Path, all: &mut BTreeMap<String, String>) {
    use std::os::unix::fs::MetadataExt;
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        let name = p.strip_prefix(home).unwrap().display().to_string();
        if ["calls", ".standin-systemd", ".cache/sccache", "listener"].contains(&name.as_str()) {
            continue;
        }
        let m = p.symlink_metadata().unwrap();
        let mut text = format!("{:o} {}.{}", m.mode(), m.mtime(), m.mtime_nsec());
        if m.is_file() {
            text += &format!(" {:?}", String::from_utf8_lossy(&fs::read(&p).unwrap()));
        }
        all.insert(name, text);
        if m.is_dir() {
            walk(home, &p, all);
        }
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        self.stop_server();
    }
}

#[track_caller]
pub fn same(a: &BTreeMap<String, String>, b: &BTreeMap<String, String>) {
    let differ: Vec<_> =
        a.iter().filter(|(k, v)| b.get(*k) != Some(v)).chain(b.iter().filter(|(k, _)| !a.contains_key(*k))).collect();
    assert!(differ.is_empty(), "{differ:#?}");
}

#[track_caller]
pub fn has(text: &str, part: &str) {
    assert!(text.contains(part), "no {part:?} in:\n{text}");
}

#[track_caller]
pub fn has_not(text: &str, part: &str) {
    assert!(!text.contains(part), "{part:?} is in:\n{text}");
}
