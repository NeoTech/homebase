//! Finished programs from the releases on GitHub, and `homebase self-update`.
//!
//! The releases are public, so the `curl` of the system is enough. A downloaded program is
//! compared with the checksum of its release before anything uses it.

use std::path::{Path, PathBuf};

use crate::ctx::{sum, write_file, Ctx};
use crate::util::{fault, program, run, version_of, Res, LONG, SHORT};

const REPO: &str = env!("CARGO_PKG_REPOSITORY");
const HERE: &str = env!("CARGO_PKG_VERSION");

/// The file of a release of buildq, roost or homebase for a machine. None: there is none, and
/// cargo has to build it.
fn name_for(tool: &str, system: &str, processor: &str) -> Option<String> {
    let processor = if processor == "aarch64" { "arm64" } else { processor };
    let known = match system {
        "linux" => matches!(processor, "x86_64" | "arm64"),
        "macos" => tool != "roost" && processor == "arm64",
        "windows" => tool != "roost" && processor == "x86_64",
        _ => false,
    };
    known.then(|| program(&format!("{tool}-{system}-{processor}")))
}

pub fn file_name(tool: &str) -> Option<String> {
    name_for(tool, std::env::consts::OS, std::env::consts::ARCH)
}

fn curl(c: &Ctx, args: &[&str], to: Option<&Path>, url: &str) -> Res<String> {
    let mut curl = c.command("curl");
    curl.args(["--fail", "--silent", "--show-error", "--location", "--proto", "=https", "--proto-redir", "=https"]);
    curl.args(["--tlsv1.2", "--retry", "2", "--connect-timeout", "20", "--max-time", "600"]).args(args);
    if let Some(to) = to {
        curl.arg("--output").arg(to);
    }
    let d = run(curl.arg(url), LONG)?;
    if !d.ok() {
        return fault(format!("cannot get {url}: {}", d.err.trim()));
    }
    Ok(d.out)
}

/// The list of checksums of one release.
pub fn sums(c: &Ctx, repo: &str, tag: &str) -> Res<String> {
    curl(c, &[], None, &format!("{repo}/releases/download/{tag}/SHA256SUMS"))
}

/// One file of a release, in the work folder, with the right checksum.
pub fn get(c: &mut Ctx, repo: &str, tag: &str, name: &str) -> Res<PathBuf> {
    let list = sums(c, repo, tag)?;
    let new = c.work_folder()?.join(name);
    curl(c, &[], Some(&new), &format!("{repo}/releases/download/{tag}/{name}"))?;
    if sum_in(&list, name) != Some(sum(&new)?) {
        return fault(format!("{name} does not have the sha256 that its release names; it is not installed"));
    }
    Ok(new)
}

/// The sha256 of one file in a list of `sha256sum`. None also when it is there twice.
fn sum_in(list: &str, name: &str) -> Option<String> {
    let mut found = rows(list).filter(|(_, file)| *file == name).map(|(sum, _)| sum);
    found.next().filter(|_| found.next().is_none())
}

/// Is a file with this sha256 in the list?
pub fn names_sum(list: &str, sum: &str) -> bool {
    rows(list).any(|(s, _)| s == sum)
}

fn rows(list: &str) -> impl Iterator<Item = (String, &str)> {
    list.lines().filter_map(|l| {
        let (sum, file) = l.split_once(' ')?;
        (sum.len() == 64).then(|| (sum.to_lowercase(), file.trim_start().trim_start_matches('*')))
    })
}

/// The tag in the address to which `releases/latest` leads.
fn tag_in(address: &str) -> Option<&str> {
    let (_, tag) = address.trim().rsplit_once("/releases/tag/")?;
    version_of(tag).filter(|[a, b, d]| tag == format!("v{a}.{b}.{d}")).map(|_| tag)
}

/// Puts the newest release of homebase in the place of this program. A dry run only looks.
pub fn self_update(c: &mut Ctx) -> Res {
    let text = curl(c, &["--head", "--write-out", "\n%{url_effective}"], None, &format!("{REPO}/releases/latest"))?;
    let Some(tag) = tag_in(text.lines().last().unwrap_or_default()) else {
        return fault(format!("there is no release at {REPO}/releases"));
    };
    if version_of(HERE) >= version_of(tag) {
        c.info(&format!("homebase {HERE} is up to date (newest release: {tag})"));
        return Ok(());
    }
    if c.dry {
        c.info(&format!("homebase {tag} is there, this is {HERE}. To install it: homebase self-update"));
        return Ok(());
    }
    let Some(name) = file_name("homebase") else {
        return fault("the releases have no program for this system; README.md says how to build it");
    };
    let here = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
    // The file, not a link to it.
    let here = if cfg!(windows) { here } else { here.canonicalize().map_err(|e| e.to_string())? };
    let new = get(c, REPO, tag, &name)?;
    let bytes = std::fs::read(&new).map_err(|e| format!("cannot read the new program: {e}"))?;
    write_file(&new, &bytes, 0o755)?; // with the right to run
    let d = run(std::process::Command::new(&new).arg("--version"), SHORT)?;
    if !d.ok() || d.out.trim() != format!("homebase {}", tag.trim_start_matches('v')) {
        return fault(format!("the new program does not say that it is {tag}; nothing was changed"));
    }
    replace(&here, &bytes)?;
    c.info(&format!("{} is now {tag}, it was v{HERE}. For the tools: homebase update", here.display()));
    Ok(())
}

#[cfg(not(windows))]
fn replace(program: &Path, bytes: &[u8]) -> Res {
    write_file(program, bytes, 0o755)
}

/// Windows does not replace a program that runs, but it lets it have a new name.
#[cfg(windows)]
fn replace(program: &Path, bytes: &[u8]) -> Res {
    let old = program.with_extension("old.exe");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(program, &old).map_err(|e| format!("cannot move {} away: {e}", program.display()))?;
    write_file(program, bytes, 0o755).inspect_err(|_| {
        let _ = std::fs::rename(&old, program);
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_sum_of_one_file() {
        let (a, b) = ("A".repeat(64), "b".repeat(64));
        let list = format!("{a}  coor.exe\n{b} *other\n{b}  twice\n{a}  twice\nshort  bad\n");
        assert_eq!(sum_in(&list, "coor.exe").unwrap(), "a".repeat(64));
        assert_eq!(sum_in(&list, "other").unwrap(), b);
        for n in ["twice", "bad", "coor", ""] {
            assert_eq!(sum_in(&list, n), None, "{n}");
        }
        assert!(names_sum(&list, &b) && !names_sum(&list, "short") && !names_sum(&list, ""));
    }

    #[test]
    fn a_file_for_each_machine() {
        let f = |t, s, p| name_for(t, s, p).is_some();
        assert!(
            f("roost", "linux", "aarch64") && f("buildq", "macos", "aarch64") && f("homebase", "windows", "x86_64")
        );
        assert!(
            !f("roost", "macos", "aarch64")
                && !f("buildq", "macos", "x86_64")
                && !f("buildq", "windows", "aarch64")
                && !f("buildq", "linux", "riscv64")
        );
    }

    #[test]
    fn the_newest_tag() {
        let at = |end: &str| format!("{REPO}/releases{end}\n");
        assert_eq!(tag_in(&at("/tag/v1.2.3")), Some("v1.2.3"));
        for bad in ["", "/tag/1.2.3", "/tag/v1.2.3-rc1", "/tag/v1.2.3/../x", "/tag/v01.2.3"] {
            assert_eq!(tag_in(&at(bad)), None, "{bad}");
        }
    }
}
