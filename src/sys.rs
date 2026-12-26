//! What depends on the system: services, start at boot, the size of the machine. Linux with
//! systemd is complete. For another system, write one more `System`.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::ctx::Ctx;
use crate::util::{fault, run, Res, SHORT};

/// Processors, and memory and free disk in GB.
#[derive(Debug, Clone, Copy)]
pub struct Machine {
    pub cpus: u64,
    pub memory: u64,
    pub disk: u64,
}

pub trait System {
    fn name(&self) -> &'static str;
    /// Can homebase run services for this user? Err: why not, and what to do.
    fn services(&self, c: &Ctx) -> Result<(), String>;
    fn active(&self, c: &Ctx, service: &str) -> bool;
    fn enabled(&self, c: &Ctx, service: &str) -> bool;
    /// The file of the service that runs `sccache`, and its text.
    fn sccache_service(&self, c: &Ctx, sccache: &Path, port: u16) -> Option<(PathBuf, String)>;
    /// What `start` does, in words for the list of changes.
    fn start_words(&self, service: &str) -> String;
    fn restart_words(&self, service: &str) -> String;
    /// Now, and after each start of the machine.
    fn start(&self, c: &Ctx, service: &str) -> Res;
    fn stop(&self, c: &Ctx, service: &str) -> Res;
    /// After a service file is gone.
    fn reload(&self, c: &Ctx);
    /// Do the services of this user start with the machine? None: it cannot be said.
    fn at_boot(&self, c: &Ctx) -> Option<bool>;
    fn set_at_boot(&self, c: &Ctx) -> bool;
    fn at_boot_words(&self) -> &'static str;
    fn memory(&self) -> u64;
    /// Is this folder on a disk in memory?
    fn in_memory(&self, dir: &Path) -> bool;
    /// Things of this machine that can become a problem: name and advice.
    fn advice(&self, c: &Ctx) -> Vec<(&'static str, String)>;
    /// How to get packages of the system.
    fn packages(&self, names: &str) -> String;
}

pub fn this() -> Box<dyn System> {
    if cfg!(target_os = "linux") {
        Box::new(Linux)
    } else {
        Box::new(Other)
    }
}

pub fn measure(c: &Ctx) -> Machine {
    let cpus = std::thread::available_parallelism().map_or(1, |n| n.get() as u64);
    Machine { cpus, memory: c.sys.memory(), disk: free_disk(&c.home) }
}

#[allow(clippy::unnecessary_cast)] // the types differ between systems
fn free_disk(dir: &Path) -> u64 {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else { return 0 };
    // SAFETY: `s` is a plain C struct, and the path ends with a zero byte.
    unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(path.as_ptr(), &raw mut s) != 0 {
            return 0;
        }
        (s.f_bavail as u64).saturating_mul(s.f_frsize as u64) >> 30
    }
}

struct Linux;

impl Linux {
    fn ctl(&self, c: &Ctx, args: &[&str]) -> Res<bool> {
        Ok(run(c.command("systemctl").arg("--user").args(args), SHORT)?.ok())
    }
}

/// A text inside "..." of a systemd file: `%`, `\` and `"` have a meaning there.
fn unit_text(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%").replace('$', "$$")
}

impl System for Linux {
    fn name(&self) -> &'static str {
        "Linux"
    }

    fn services(&self, c: &Ctx) -> Result<(), String> {
        if c.which("systemctl").is_some() && self.ctl(c, &["show-environment"]).unwrap_or(false) {
            Ok(())
        } else {
            Err("there is no systemd for this user. Log in with ssh, not with su or sudo. See docs/troubleshooting.md"
                .into())
        }
    }

    fn active(&self, c: &Ctx, service: &str) -> bool {
        self.ctl(c, &["is-active", "--quiet", service]).unwrap_or(false)
    }

    fn enabled(&self, c: &Ctx, service: &str) -> bool {
        self.ctl(c, &["is-enabled", "--quiet", service]).unwrap_or(false)
    }

    fn sccache_service(&self, c: &Ctx, sccache: &Path, port: u16) -> Option<(PathBuf, String)> {
        let home = unit_text(&c.home.display().to_string());
        let path = format!("{home}/.cargo/bin:/usr/local/bin:/usr/bin:/bin");
        let text = crate::ctx::fill(
            include_str!("../settings/sccache.service"),
            &[
                ("HOME", &home),
                ("PATH", &path),
                ("PORT", &port.to_string()),
                ("SCCACHE", &unit_text(&sccache.display().to_string())),
            ],
        );
        Some((c.home.join(".config/systemd/user/sccache.service"), text))
    }

    fn start_words(&self, service: &str) -> String {
        format!("systemctl --user enable --now {service}")
    }

    fn restart_words(&self, service: &str) -> String {
        format!("systemctl --user daemon-reload && systemctl --user restart {service}")
    }

    fn start(&self, c: &Ctx, service: &str) -> Res {
        if self.ctl(c, &["daemon-reload"])? && self.ctl(c, &["enable", "--now", "--quiet", service])? {
            return Ok(());
        }
        fault(format!("systemd did not start it. See: systemctl --user status {service}"))
    }

    fn stop(&self, c: &Ctx, service: &str) -> Res {
        if self.ctl(c, &["disable", "--now", "--quiet", service])? {
            return Ok(());
        }
        fault(format!("systemd did not stop {service}"))
    }

    fn reload(&self, c: &Ctx) {
        if self.services(c).is_ok() {
            let _ = self.ctl(c, &["daemon-reload"]);
        }
    }

    fn at_boot(&self, c: &Ctx) -> Option<bool> {
        let args = ["show-user", &c.user, "--property=Linger", "--value"];
        let d = run(c.command("loginctl").args(args), SHORT).ok()?;
        Some(d.out.trim() == "yes")
    }

    fn set_at_boot(&self, c: &Ctx) -> bool {
        let _ = run(c.command("loginctl").args(["--no-ask-password", "enable-linger"]), SHORT);
        self.at_boot(c) == Some(true)
    }

    fn at_boot_words(&self) -> &'static str {
        "loginctl enable-linger"
    }

    fn memory(&self) -> u64 {
        let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let kb = text.lines().find_map(|l| l.strip_prefix("MemTotal:")?.split_whitespace().next()?.parse::<u64>().ok());
        (kb.unwrap_or(0) + (1 << 19)) >> 20
    }

    fn in_memory(&self, dir: &Path) -> bool {
        let d = Command::new("stat").args(["-f", "-c", "%T"]).arg(dir).output();
        d.is_ok_and(|d| String::from_utf8_lossy(&d.stdout).trim() == "tmpfs")
    }

    fn advice(&self, c: &Ctx) -> Vec<(&'static str, String)> {
        let trim = run(c.command("systemctl").args(["is-enabled", "--quiet", "fstrim.timer"]), SHORT);
        if self.services(c).is_err() || trim.is_ok_and(|d| d.ok()) {
            return Vec::new();
        }
        let text = "an SSD gets slow when many build files are deleted and it is not told: sudo systemctl enable --now fstrim.timer";
        vec![("fstrim", text.into())]
    }

    fn packages(&self, names: &str) -> String {
        format!("sudo apt install {names}")
    }
}

/// macOS until somebody writes its services (launchd): homebase looks, installs programs and
/// makes agents, but it starts nothing.
struct Other;

impl System for Other {
    fn name(&self) -> &'static str {
        "macOS"
    }

    fn services(&self, _: &Ctx) -> Result<(), String> {
        Err("homebase cannot run services on this system yet. Here `check`, `install coor buildq` and the settings for cargo work; sccache starts with the first build".into())
    }

    fn active(&self, _: &Ctx, _: &str) -> bool {
        false
    }

    fn enabled(&self, _: &Ctx, _: &str) -> bool {
        false
    }

    fn sccache_service(&self, _: &Ctx, _: &Path, _: u16) -> Option<(PathBuf, String)> {
        None
    }

    fn start_words(&self, service: &str) -> String {
        format!("start {service} by hand")
    }

    fn restart_words(&self, service: &str) -> String {
        format!("start {service} again by hand")
    }

    fn start(&self, c: &Ctx, _: &str) -> Res {
        self.services(c).map_err(crate::util::Stop::Fault)
    }

    fn stop(&self, _: &Ctx, _: &str) -> Res {
        Ok(())
    }

    fn reload(&self, _: &Ctx) {}

    fn at_boot(&self, _: &Ctx) -> Option<bool> {
        None
    }

    fn set_at_boot(&self, _: &Ctx) -> bool {
        false
    }

    fn at_boot_words(&self) -> &'static str {
        "not possible here yet"
    }

    fn memory(&self) -> u64 {
        // SAFETY: only two numbers of the system.
        let (pages, size) = unsafe { (libc::sysconf(libc::_SC_PHYS_PAGES), libc::sysconf(libc::_SC_PAGESIZE)) };
        (u64::try_from(pages).unwrap_or(0).saturating_mul(u64::try_from(size).unwrap_or(0)) + (1 << 29)) >> 30
    }

    fn in_memory(&self, _: &Path) -> bool {
        false
    }

    fn advice(&self, _: &Ctx) -> Vec<(&'static str, String)> {
        Vec::new()
    }

    fn packages(&self, names: &str) -> String {
        format!("brew install {names}")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn odd_folder_names_in_a_service() {
        assert_eq!(super::unit_text(r#"/a 5%/"b"$"#), r#"/a 5%%/\"b\"$$"#);
    }
}
