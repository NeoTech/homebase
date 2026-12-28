//! What every step uses: the folders, the list of what homebase wrote, and the one way to change
//! something. Each step looks first. The same steps run two times: first with `dry`, which only
//! collects the list of changes, then for real.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

use crate::os;
use crate::sys::System;
use crate::util::{complain, fault, say, stamp, which, Res, Stop};

/// A text that never comes to the screen: it has no `Debug` and no `Display`.
#[derive(Clone, PartialEq)]
pub struct Secret(String);

impl Secret {
    pub fn new(text: String) -> Secret {
        Secret(text)
    }

    /// Only for the private file that it goes into.
    pub fn for_file(&self) -> &str {
        &self.0
    }
}

pub struct Ctx {
    pub sys: Box<dyn System>,
    pub home: PathBuf,
    pub user: String,
    pub bin: PathBuf,
    /// What homebase put in: `files`, `dirs`, `pins/`, `previous/`, `copies/`.
    pub state: PathBuf,
    path: OsString,
    /// `~/.local/bin` was in the search path of the caller.
    pub on_path: bool,
    /// Only say what would change.
    pub dry: bool,
    /// Say nothing: the list of changes is made for a question.
    pub quiet: bool,
    /// Add lines also to settings files that are not from homebase, after a dated copy.
    pub edit_yours: bool,
    /// The changes and what is left for the person, in order.
    pub plan: Vec<String>,
    pub left: Vec<String>,
    pub changes: usize,
    pub incomplete: bool,
    /// With `dry`: files that would be there by now.
    pretend: BTreeMap<PathBuf, String>,
    work: Option<PathBuf>,
    /// Files that a dry run would record as they are now.
    accepted: Vec<PathBuf>,
}

/// What `put` found.
#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Put {
    /// It is there as it should be, or was written now.
    There,
    /// A file of the user is in the way; it stays.
    Yours,
}

#[derive(PartialEq, Clone, Copy)]
pub enum Mode {
    /// Written once, then it belongs to the user.
    Keep,
    /// homebase writes it again when its text changes.
    Refresh,
}

impl Ctx {
    pub fn new(sys: Box<dyn System>) -> Res<Ctx> {
        let home = os::home().filter(|h| h.is_absolute() && h.is_dir());
        let Some(home) = home else { return fault("HOME is not a folder") };
        let bin = home.join(".local/bin");
        let given = std::env::var_os("PATH").unwrap_or_default();
        let on_path = std::env::split_paths(&given).any(|p| p == bin);
        let path = std::env::join_paths(std::iter::once(bin.clone()).chain(std::env::split_paths(&given)))
            .map_err(|_| "the name of the folder of HOME has a ':' or a ';' in it, or a quote".to_string())?;
        Ok(Ctx {
            sys,
            user: os::user_name().unwrap_or_default(),
            state: home.join(".local/state/homebase"),
            bin,
            home,
            path,
            on_path,
            dry: false,
            quiet: false,
            edit_yours: false,
            plan: Vec::new(),
            left: Vec::new(),
            changes: 0,
            incomplete: false,
            pretend: BTreeMap::new(),
            work: None,
            accepted: Vec::new(),
        })
    }

    // ---- messages

    fn line(&self, text: &str) {
        if !self.quiet {
            say(&crate::ui::wrap(&self.tilde(text), crate::ui::columns(), 8));
        }
    }

    /// `~/` for the home folder: shorter, and it can be copied.
    fn tilde(&self, text: &str) -> String {
        text.replace(&format!("{}/", self.home.display()), "~/")
    }

    pub fn head(&self, text: &str) {
        self.line(&format!("== {text}"));
    }

    pub fn ok(&self, text: &str) {
        self.line(&format!("ok      {text}"));
    }

    pub fn info(&self, text: &str) {
        self.line(&format!("        {text}"));
    }

    /// A step that only the person can do.
    pub fn todo(&mut self, text: &str) {
        self.left.push(self.tilde(text));
        self.line(&format!("TO DO   {text}"));
    }

    /// The same, and this step cannot go on without it.
    pub fn undone<T>(&mut self, text: &str) -> Res<T> {
        self.todo(text);
        self.incomplete = true;
        Err(Stop::Told)
    }

    pub fn bad(&mut self, text: &str) {
        self.incomplete = true;
        if self.quiet {
            self.left.push(self.tilde(text));
        } else {
            complain(&format!("FAILED  {}", self.tilde(text)));
        }
    }

    /// Runs one step. What goes wrong there does not stop the other steps; a signal does.
    pub fn step(&mut self, what: impl FnOnce(&mut Ctx) -> Res) -> Res<bool> {
        match what(self) {
            Ok(()) => Ok(true),
            Err(Stop::Told) => {
                self.incomplete = true;
                Ok(false)
            }
            Err(Stop::Fault(t)) => {
                self.bad(&t);
                Ok(false)
            }
            Err(e) => Err(e),
        }
    }

    /// Says what comes now. False in a dry run, so: `if !c.change("...") { return Ok(()) }`
    pub fn change(&mut self, text: &str) -> bool {
        self.changes += 1;
        self.plan.push(self.tilde(text));
        self.line(&format!("{}{text}", if self.dry { "would   " } else { "change  " }));
        !self.dry
    }

    /// Runs `what` without a change and without a word. Gives the list of changes, and what is
    /// left for the person.
    pub fn plan(&mut self, what: impl FnOnce(&mut Ctx) -> Res) -> Res<(Vec<String>, Vec<String>)> {
        let before = (self.dry, self.quiet, self.changes, self.incomplete);
        (self.dry, self.quiet) = (true, true);
        self.plan.clear();
        self.left.clear();
        let result = what(self);
        (self.dry, self.quiet, self.changes, self.incomplete) = before;
        self.pretend.clear();
        let lists = (std::mem::take(&mut self.plan), std::mem::take(&mut self.left));
        match result {
            Ok(()) | Err(Stop::Told) => Ok(lists),
            Err(Stop::Fault(t)) => {
                let (plan, mut left) = lists;
                left.push(t);
                Ok((plan, left))
            }
            Err(e) => Err(e),
        }
    }

    // ---- programs

    pub fn command(&self, name: &str) -> Command {
        let mut c = Command::new(self.which(name).unwrap_or_else(|| name.into()));
        c.env("PATH", &self.path);
        c
    }

    /// Where homebase puts this program.
    pub fn program(&self, name: &str) -> PathBuf {
        self.bin.join(crate::util::program(name))
    }

    pub fn which(&self, name: &str) -> Option<PathBuf> {
        which(name, &self.path)
    }

    /// Is this program there, or would it be there after the steps before?
    pub fn have(&self, name: &str) -> bool {
        self.which(name).is_some() || self.pretend.contains_key(&self.program(name))
    }

    /// In a dry run: from here on, act as if this file had this text.
    pub fn pretend(&mut self, file: &Path, text: &str) {
        self.pretend.insert(file.into(), text.into());
    }

    // ---- files

    /// `~/x` for a path in the home folder.
    pub fn short(&self, p: &Path) -> String {
        match p.strip_prefix(&self.home) {
            Ok(rest) if !rest.as_os_str().is_empty() => format!("~/{}", rest.display()),
            _ => p.display().to_string(),
        }
    }

    pub fn read(&self, file: &Path) -> Option<String> {
        self.pretend.get(file).cloned().or_else(|| std::fs::read_to_string(file).ok())
    }

    /// A private folder for downloads and builds. On the disk, not in /tmp, which can be in memory.
    pub fn work_folder(&mut self) -> Res<PathBuf> {
        if let Some(w) = &self.work {
            return Ok(w.clone());
        }
        let base = self.home.join(".cache/homebase");
        self.make_dirs(&base)?;
        let new = base.join(format!("work.{}-{}", std::process::id(), stamp()));
        os::create_private_dir(&new).map_err(|e| format!("cannot make a work folder in ~/.cache: {e}"))?;
        self.work = Some(new.clone());
        Ok(new)
    }

    /// Makes a folder, and writes down each one that was not there.
    pub fn make_dirs(&self, dir: &Path) -> Res {
        let mut new = Vec::new();
        for d in dir.ancestors() {
            if d.is_dir() {
                break;
            }
            new.push(d.display().to_string());
        }
        if new.is_empty() {
            return Ok(());
        }
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
        self.make_dirs(&self.state)?;
        self.append("dirs", &new.join("\n"))
    }

    fn append(&self, list: &str, line: &str) -> Res {
        let file = self.state.join(list);
        let r =
            std::fs::OpenOptions::new().append(true).create(true).open(&file).and_then(|mut f| writeln!(f, "{line}"));
        r.map_err(|e| Stop::Fault(format!("cannot write {}: {e}", file.display())))
    }

    /// The list of files: "tool sha256 path" on each line.
    pub fn records(&self) -> Vec<(String, String, PathBuf)> {
        let text = std::fs::read_to_string(self.state.join("files")).unwrap_or_default();
        let one = |l: &str| {
            let mut w = l.splitn(3, ' ');
            Some((w.next()?.to_string(), w.next()?.to_string(), PathBuf::from(w.next()?)))
        };
        text.lines().filter_map(one).collect()
    }

    fn recorded(&self, file: &Path) -> Option<String> {
        self.records().into_iter().rfind(|(_, _, p)| p == file).map(|(_, sum, _)| sum)
    }

    /// homebase wrote it.
    pub fn mine(&self, file: &Path) -> bool {
        self.recorded(file).is_some()
    }

    /// homebase wrote it, and nobody changed it since.
    pub fn unchanged(&self, file: &Path) -> bool {
        self.accepted.iter().any(|f| f == file)
            || file.is_file() && self.recorded(file).is_some_and(|s| sum(file).is_ok_and(|now| now == s))
    }

    pub fn forget(&self, file: &Path) -> Res {
        if !self.mine(file) {
            return Ok(());
        }
        let rest = self.records().into_iter().filter(|(_, _, p)| p != file);
        let text: String = rest.map(|(t, s, p)| format!("{t} {s} {}\n", p.display())).collect();
        write_file(&self.state.join("files"), text.as_bytes(), 0o644)
    }

    pub fn record(&self, tool: &str, file: &Path) -> Res {
        self.make_dirs(&self.state)?;
        self.forget(file)?;
        self.append("files", &format!("{tool} {} {}", sum(file)?, file.display()))
    }

    /// From here on, this file counts as it is now. In a dry run nothing is written.
    pub fn accept(&mut self, tool: &str, file: &Path) -> Res {
        if self.dry {
            self.accepted.push(file.into());
            return Ok(());
        }
        self.record(tool, file)
    }

    /// Writes a file of settings, but never over one that is not from homebase or that somebody
    /// changed.
    pub fn put(&mut self, tool: &str, file: &Path, mode: Mode, text: &str) -> Res<Put> {
        self.put_as(tool, file, mode, text, "")
    }

    /// The same, and `what` says in the list of changes what is new.
    pub fn put_as(&mut self, tool: &str, file: &Path, mode: Mode, text: &str, what: &str) -> Res<Put> {
        let text = format!("{}\n", text.trim_end_matches('\n'));
        let name = file.display();
        if file.symlink_metadata().is_ok() || self.pretend.contains_key(file) {
            if self.read(file).is_some_and(|t| t.trim_end_matches('\n') == text.trim_end_matches('\n')) {
                self.ok(&name.to_string());
                return Ok(Put::There);
            }
            if !self.pretend.contains_key(file) {
                if !self.mine(file) {
                    self.ok(&format!("{name} is yours; not changed"));
                    return Ok(Put::Yours);
                }
                if !self.unchanged(file) {
                    self.ok(&format!("{name} was changed by you; not changed"));
                    return Ok(if mode == Mode::Keep { Put::There } else { Put::Yours });
                }
                if mode == Mode::Keep {
                    self.ok(&name.to_string());
                    return Ok(Put::There);
                }
            }
        }
        let what = if what.is_empty() { String::new() } else { format!(" ({what})") };
        if !self.change(&format!("write {name}{what}")) {
            self.pretend(file, &text);
            return Ok(Put::There);
        }
        if let Some(dir) = file.parent() {
            self.make_dirs(dir)?;
        }
        if file.is_file() {
            self.copy_aside(file, &self.state.join("copies"))?;
        }
        write_file(file, text.as_bytes(), 0o644)?;
        self.record(tool, file)?;
        Ok(Put::There)
    }

    /// Changes a file of the user, who agreed to it: a dated copy stays next to it.
    pub fn edit(&mut self, file: &Path, what: &str, text: &str) -> Res {
        if !self.change(&format!("change {}, which is yours; a dated copy stays next to it ({what})", file.display())) {
            self.pretend(file, text);
            return Ok(());
        }
        // A link, for example into a folder of settings, stays a link.
        let real = file.canonicalize().map_err(|e| format!("cannot read {}: {e}", file.display()))?;
        let copy = self.copy_aside(&real, real.parent().unwrap_or(&self.home))?;
        self.info(&format!("the copy: {}", copy.display()));
        let mode = real.metadata().map_or(0o644, |m| os::mode(&m));
        write_file(&real, text.as_bytes(), mode)
    }

    /// A private file with a secret in it, mode 0600. It is a login: homebase never removes it.
    pub fn put_private(&mut self, file: &Path, what: &str, text: &Secret) -> Res {
        let same = std::fs::read_to_string(file).is_ok_and(|t| t == text.for_file());
        if same && file.metadata().is_ok_and(|m| os::private(&m)) {
            self.ok(&format!("{} ({what})", file.display()));
            return Ok(());
        }
        if !self.change(&format!("write {} ({what}; only you can read it)", file.display())) {
            return Ok(());
        }
        if let Some(dir) = file.parent() {
            self.make_dirs(dir)?;
        }
        if file.is_file() && !same {
            self.copy_aside(file, file.parent().unwrap_or(&self.home))?;
        }
        write_file(file, text.for_file().as_bytes(), 0o600)
    }

    /// `FILE.homebase-20261231-235959` in `to`, with the rights of the file. A copy is never
    /// written over an older one.
    fn copy_aside(&self, file: &Path, to: &Path) -> Res<PathBuf> {
        if !to.is_dir() {
            self.make_dirs(&self.state)?;
            std::fs::create_dir_all(to).map_err(|e| format!("cannot make {}: {e}", to.display()))?;
        }
        let bytes = std::fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
        let mode = file.metadata().map_or(0o600, |m| os::mode(&m));
        let base = format!("{}.homebase-{}", file.file_name().unwrap_or_default().to_string_lossy(), stamp());
        for i in 0..1000 {
            let copy = to.join(if i == 0 { base.clone() } else { format!("{base}-{i}") });
            if copy.symlink_metadata().is_err() {
                write_file(&copy, &bytes, mode)?;
                return Ok(copy);
            }
        }
        fault(format!("cannot make a copy of {}", file.display()))
    }

    /// Removes what homebase wrote for one tool; what somebody changed stays.
    pub fn remove_files(&mut self, tool: &str) -> Res {
        for (_, _, file) in self.records().into_iter().filter(|(t, _, _)| t == tool) {
            if file.symlink_metadata().is_err() {
                if !self.dry {
                    self.forget(&file)?;
                }
            } else if !self.unchanged(&file) {
                self.ok(&format!("{} was changed by you; it stays", file.display()));
                if !self.dry {
                    self.forget(&file)?;
                }
            } else if self.change(&format!("remove {}", file.display())) {
                match std::fs::remove_file(&file) {
                    Ok(()) => self.forget(&file)?,
                    Err(e) => self.bad(&format!("cannot remove {}: {e}", file.display())),
                }
            }
        }
        Ok(())
    }

    /// The small notes in the state folder.
    pub fn note(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.state.join(name)).ok().map(|t| t.trim().to_string())
    }

    pub fn set_note(&self, name: &str, text: &str) -> Res {
        let file = self.state.join(name);
        self.make_dirs(&self.state)?;
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
        }
        write_file(&file, format!("{text}\n").as_bytes(), 0o644)
    }

    pub fn drop_note(&self, name: &str) {
        let _ = std::fs::remove_file(self.state.join(name));
    }
}

impl Drop for Ctx {
    fn drop(&mut self) {
        if let Some(w) = &self.work {
            let _ = std::fs::remove_dir_all(w);
        }
    }
}

pub fn sum(file: &Path) -> Res<String> {
    let bytes = std::fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    Ok(Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect())
}

/// Writes a new file next to the old one and puts it in with a rename: nobody sees a half file,
/// and a program that runs keeps its old one. The rights are right from the first byte.
pub fn write_file(file: &Path, bytes: &[u8], mode: u32) -> Res {
    let mut new = file.as_os_str().to_owned();
    new.push(format!(".new{}", std::process::id()));
    let new = PathBuf::from(new);
    let _ = std::fs::remove_file(&new);
    let write = || {
        let mut f = os::create_private(&new, mode)?;
        f.write_all(bytes)?;
        os::set_mode(&f, mode)?;
        f.sync_all()?;
        drop(f); // Windows does not rename an open file
        std::fs::rename(&new, file)
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&new);
        Stop::Fault(format!("cannot write {}: {e}", file.display()))
    })
}

/// A file of `settings/` with its `@NAME@` filled in.
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut text = template.to_string();
    for (name, value) in values {
        text = text.replace(&format!("@{name}@"), value);
    }
    text
}
