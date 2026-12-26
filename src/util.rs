//! Small helpers: output, programs with a time limit, signals, dates.

use std::ffi::OsStr;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Why a step did not go to its end.
#[derive(Debug)]
pub enum Stop {
    /// The reason is on the screen already.
    Told,
    /// Something did not work.
    Fault(String),
    /// The command line is wrong.
    Usage(String),
    /// Ctrl-C, a signal, the end of the input, or `q`.
    Quit,
}

pub type Res<T = ()> = Result<T, Stop>;

impl From<String> for Stop {
    fn from(text: String) -> Stop {
        Stop::Fault(text)
    }
}

pub fn fault<T>(text: impl Into<String>) -> Res<T> {
    Err(Stop::Fault(text.into()))
}

pub fn usage<T>(text: impl Into<String>) -> Res<T> {
    Err(Stop::Usage(text.into()))
}

/// Text on stdout. A closed stdout is no reason to stop.
pub fn print(text: &str) {
    let mut out = std::io::stdout();
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
}

pub fn say(text: &str) {
    print(&format!("{text}\n"));
}

pub fn complain(text: &str) {
    let _ = std::io::stderr().write_all(format!("{text}\n").as_bytes());
}

static SIGNAL: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_: libc::c_int) {
    SIGNAL.store(true, Ordering::Relaxed);
}

/// Ctrl-C and a request to end only set a mark, so that the work folder and the terminal are
/// put in order. Reading from the terminal ends then (no SA_RESTART).
pub fn catch_signals() {
    for s in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: the handler only stores into an atomic; the struct is a plain C struct.
        unsafe {
            let mut a: libc::sigaction = std::mem::zeroed();
            a.sa_sigaction = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
            libc::sigaction(s, &raw const a, std::ptr::null_mut());
        }
    }
}

pub fn stopped() -> bool {
    SIGNAL.load(Ordering::Relaxed)
}

/// Ctrl-C was for a program that ran in the foreground, not for homebase.
pub fn forget_signal() {
    SIGNAL.store(false, Ordering::Relaxed);
}

pub struct Done {
    /// None: ended by a signal.
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
}

impl Done {
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }
}

pub const SHORT: Duration = Duration::from_secs(30);
/// Clones, downloads and builds.
pub const LONG: Duration = Duration::from_secs(3 * 3600);

/// Runs a program to its end, at most for `limit`; then homebase ends it (it is its own child).
/// Err: it could not start, or it took too long.
pub fn run(command: &mut Command, limit: Duration) -> Res<Done> {
    let name = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run {name}: {e}"))?;
    // Threads read the output, so that a full pipe does not stop the program. They are not
    // joined: a grandchild may keep the pipe open for ever.
    let out = reader(child.stdout.take());
    let err = reader(child.stderr.take());
    let begin = Instant::now();
    let mut nap = Duration::from_millis(1);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if stopped() || begin.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                if stopped() {
                    return Err(Stop::Quit);
                }
                return fault(format!("{name} gave no answer in {} s", limit.as_secs()));
            }
            Ok(None) => std::thread::sleep(nap),
            Err(e) => return fault(format!("cannot wait for {name}: {e}")),
        }
        nap = (nap * 2).min(Duration::from_millis(50));
    };
    if stopped() {
        return Err(Stop::Quit);
    }
    let text = |r: std::sync::mpsc::Receiver<Vec<u8>>| {
        let mut all = Vec::new();
        while let Ok(part) = r.recv_timeout(Duration::from_millis(500)) {
            all.extend(part);
        }
        String::from_utf8_lossy(&all).into_owned()
    };
    Ok(Done { code: status.code(), out: text(out), err: text(err) })
}

fn reader(pipe: Option<impl Read + Send + 'static>) -> std::sync::mpsc::Receiver<Vec<u8>> {
    let (send, receive) = std::sync::mpsc::channel();
    if let Some(mut pipe) = pipe {
        std::thread::spawn(move || {
            let mut part = [0; 8192];
            while let Ok(n @ 1..) = pipe.read(&mut part) {
                if send.send(part.get(..n).unwrap_or_default().to_vec()).is_err() {
                    break;
                }
            }
        });
    }
    receive
}

/// The full path of a program on a search path.
pub fn which(name: &str, path: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(path).map(|d| d.join(name)).find(|p| runs(p))
}

pub fn runs(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// `20261231-235959`, for the names of copies (UTC).
pub fn stamp() -> String {
    date(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()))
}

fn date(secs: u64) -> String {
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Days to a date: the well-known `civil_from_days`, for dates after 1970.
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!("{year:04}{month:02}{day:02}-{:02}{:02}{:02}", rest / 3600, rest / 60 % 60, rest % 60)
}

/// The numbers of the first word that looks like `1.2.3`.
pub fn version_of(text: &str) -> Option<[u64; 3]> {
    text.split_whitespace().find_map(|w| {
        let mut n = w.trim_start_matches('v').split('.');
        let v = [n.next()?.parse().ok()?, n.next()?.parse().ok()?, n.next()?.parse().ok()?];
        n.next().is_none().then_some(v)
    })
}

/// One word for a shell command line, with quotes only when it needs them.
pub fn quote(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./:=@%+,~".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

/// A text for JSON, with its quotes.
pub fn json(text: &str) -> String {
    let mut s = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => s += "\\\"",
            '\\' => s += "\\\\",
            c if c.is_control() => s += &format!("\\u{:04x}", c as u32),
            c => s.push(c),
        }
    }
    s + "\""
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn dates_versions_and_quotes() {
        assert_eq!(date(951_782_399), "20000228-235959");
        assert_eq!(date(951_782_400), "20000229-000000");
        assert_eq!(version_of("coor 0.1.20 (protocol 1)"), Some([0, 1, 20]));
        assert_eq!(version_of("v0.1.20"), Some([0, 1, 20]));
        assert_eq!(version_of("coor 0.1"), None);
        assert_eq!(quote("a b's"), r"'a b'\''s'");
        assert_eq!(json("a\"\\\n"), r#""a\"\\\u000a""#);
    }

    #[test]
    fn a_program_that_hangs_is_ended() {
        let e = run(Command::new("sleep").arg("5"), Duration::from_millis(100)).err().unwrap();
        assert!(matches!(e, Stop::Fault(t) if t.contains("no answer")));
    }
}
