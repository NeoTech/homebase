//! The settings of roost (version 0.2.0 or later): profiles, sessions and the base repository.
//! They are also the memory of homebase: what is in them and not on the machine yet is left to do.

use std::path::{Path, PathBuf};
use std::time::Duration;

use toml_edit::{value, DocumentMut, Item, Table};

use crate::ctx::{Ctx, Mode, Put, Secret};
use crate::tools::{pinned, roost_is_new};
use crate::util::{fault, run, usage, Res};

pub fn file(c: &Ctx) -> PathBuf {
    c.home.join(".config/roost/config.toml")
}

/// What an agent is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// Claude Code with a login.
    Claude,
    /// Claude Code with a model server of your own.
    Local,
    Codex,
}

impl Kind {
    pub fn parse(text: &str) -> Result<Kind, String> {
        match text {
            "claude" => Ok(Kind::Claude),
            "claude-local" => Ok(Kind::Local),
            "codex" => Ok(Kind::Codex),
            _ => Err(format!("'{text}' is no kind. The kinds: claude, claude-local, codex")),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Claude => "claude",
            Kind::Local => "claude-local",
            Kind::Codex => "codex",
        }
    }

    /// The program, which is also the tool for coor.
    pub fn program(self) -> &'static str {
        if self == Kind::Codex {
            "codex"
        } else {
            "claude"
        }
    }
}

/// A model server: its address, the model and the key.
#[derive(Clone)]
pub struct Server {
    pub url: String,
    pub model: String,
    /// None: keep the key that is there; without one, a word that is no secret.
    pub key: Option<Secret>,
    /// A session waits until the server is there and lists the model.
    pub wait: bool,
}

/// A profile to write.
#[derive(Clone)]
pub struct Profile {
    pub name: String,
    pub kind: Kind,
    pub server: Option<Server>,
    pub remote_control: bool,
    /// Comes back also after a normal end.
    pub always: bool,
    /// Takes the rest from this profile.
    pub extends: Option<String>,
}

impl Profile {
    pub fn of(kind: Kind) -> Profile {
        Profile { name: kind.name().into(), kind, server: None, remote_control: false, always: false, extends: None }
    }

    /// A coordinator is a session of another profile that comes back always.
    pub fn coordinator(base: &str, kind: Kind) -> Profile {
        let name = "coordinator".into();
        Profile { name, always: true, extends: Some(base.into()), ..Profile::of(kind) }
    }

    /// Its lines in the settings. The key is not in them.
    fn text(&self, home: &Path) -> String {
        let q = |t: &str| value(t).to_string().trim().to_string();
        let mut t = format!("[profile.{}]\n", self.name);
        if let Some(e) = &self.extends {
            t += &format!("extends = {}\n", q(e));
        } else {
            t += &match self.kind {
                Kind::Local => "command = \"claude --model {model}\"\n".to_string(),
                k => format!("command = \"{}\"\n", k.program()),
            };
            t += "temp = \"~/agents/{name}/tmp\"\n";
        }
        if self.always {
            t += "always = true\n";
        }
        if self.remote_control {
            t += "remote_control = true\n";
        }
        if let Some(s) = &self.server {
            t += &format!("model = {}\n", q(&s.model));
            let file = env_file(home, &self.name);
            let short = file.strip_prefix(home).map_or(file.display().to_string(), |p| format!("~/{}", p.display()));
            t += &format!("env_file = {}\n", q(&short));
            if s.wait && s.url.starts_with("http://") {
                t += "# A session starts only when the server is there and has the model.\nserver = {}\n";
            }
            t += &format!("\n[profile.{}.env]\n", self.name);
            for v in ["", "DEFAULT_OPUS_", "DEFAULT_SONNET_", "DEFAULT_HAIKU_", "DEFAULT_FABLE_"] {
                t += &format!("ANTHROPIC_{v}MODEL = \"{{model}}\"\n");
            }
            t += "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC = \"1\"\n";
        }
        t
    }
}

pub fn env_file(home: &Path, profile: &str) -> PathBuf {
    home.join(".config/roost").join(format!("{profile}.env"))
}

/// The value of one line `NAME=value` in a private file.
fn env_value(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|l| Some(l.trim().strip_prefix(name)?.trim_start().strip_prefix('=')?.trim().to_string()))
}

pub fn good_name(name: &str) -> Result<String, String> {
    let ok = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    // `all` means all sessions for roost.
    if name.is_empty() || name.len() > 31 || name.starts_with('-') || name == "all" || !name.chars().all(ok) {
        return Err(format!("'{name}': a name has small letters, digits and '-', and at most 31 of them"));
    }
    Ok(name.into())
}

pub fn good_url(url: &str) -> Result<String, String> {
    let rest = url.strip_prefix("http://").or_else(|| url.strip_prefix("https://"));
    let plain = |t: &str| t.chars().all(|c| c.is_ascii_graphic() && !"\"'\\@".contains(c));
    match rest {
        Some(r) if !r.is_empty() && !r.starts_with('/') && plain(r) => {
            // Claude Code adds /v1/messages itself.
            let url = url.trim_end_matches('/');
            Ok(url.strip_suffix("/v1").unwrap_or(url).into())
        }
        _ => Err("An address looks like http://192.0.2.10:8000 (without a user or a key in it).".into()),
    }
}

pub fn good_model(model: &str) -> Result<String, String> {
    let ok = |c: char| c.is_ascii_alphanumeric() || "-_./:@+".contains(c);
    if model.is_empty() || model.starts_with('-') || !model.chars().all(ok) {
        return Err("Type the name of the model as the server knows it, without spaces.".into());
    }
    Ok(model.into())
}

/// A key is one word. The message never repeats it.
pub fn good_key(key: &Secret) -> Result<(), String> {
    if !key.for_file().is_empty() && key.for_file().chars().all(|c| c.is_ascii_graphic() && !"\"'\\#".contains(c)) {
        Ok(())
    } else {
        Err("This is no key: a key is one word without spaces, quotes and special letters.".into())
    }
}

/// `OWNER/NAME` of GitHub becomes its address; an address or a full path stays.
pub fn good_repo(repo: &str) -> Result<String, String> {
    let bad = || format!("'{repo}' is no repository. Write OWNER/NAME, an https or git@ address, or a full path");
    if repo.is_empty() || repo.starts_with('-') || repo.chars().any(|c| c.is_control() || c == ' ' || c == '{') {
        return Err(bad());
    }
    if let Some((_, rest)) = repo.split_once("://") {
        // A password in an address would be in a settings file and on the screen.
        let host = rest.split('/').next().unwrap_or_default();
        let user = host.rsplit_once('@').map(|(u, _)| u);
        if user.is_some_and(|u| u.contains(':') || repo.starts_with("http")) {
            return Err(
                "Leave the user and the key out of the address; git asks for them, or uses its login helper".into()
            );
        }
        return Ok(repo.into());
    }
    if repo.starts_with('/') || repo.contains('@') && repo.contains(':') {
        return Ok(repo.into());
    }
    let name = |t: &str| {
        !t.is_empty() && !t.starts_with('.') && t.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    match repo.split_once('/') {
        Some((o, n)) if name(o) && name(n) => Ok(format!("https://github.com/{o}/{n}")),
        _ => Err(bad()),
    }
}

/// `OWNER/NAME` of a GitHub address, for coor.
pub fn github_name(repo: &str) -> Option<String> {
    let rest = ["https://github.com/", "git@github.com:", "ssh://git@github.com/"]
        .iter()
        .find_map(|p| repo.strip_prefix(p))?;
    let rest = rest.trim_end_matches('/').trim_end_matches(".git");
    (rest.matches('/').count() == 1).then(|| rest.to_string())
}

/// The folder name of a clone.
pub fn folder_of(repo: &str) -> String {
    let name = repo.trim_end_matches('/').rsplit(['/', ':']).next().unwrap_or_default().trim_end_matches(".git");
    // These names have a meaning in the folder of an agent.
    if name.is_empty() || ["coor", "tmp", ".", ".."].contains(&name) {
        "project".into()
    } else {
        name.into()
    }
}

/// One session of the settings, with what its profile gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub name: String,
    pub profile: Option<String>,
    pub dir: Option<PathBuf>,
    pub home: Option<PathBuf>,
    pub env_file: Option<PathBuf>,
    /// Its repository, after the profile and the top of the file. Empty: none.
    pub repo: String,
    /// The name of the program.
    pub program: String,
    /// No agent, for example a monitor.
    pub other: bool,
}

pub struct Settings {
    pub path: PathBuf,
    /// What is on the disk; None: no file yet.
    old: Option<String>,
    text: String,
    doc: DocumentMut,
}

impl Settings {
    /// The settings that are there, or the first lines of new ones.
    pub fn load(c: &Ctx) -> Res<Settings> {
        let path = file(c);
        let old = c.read(&path);
        let text = old.clone().unwrap_or_else(|| include_str!("../settings/roost.toml").into());
        let doc = text.parse::<DocumentMut>().map_err(|e| format!("{} is not clear to me:\n{e}", path.display()))?;
        Ok(Settings { path, old, text, doc })
    }

    fn set(&mut self, text: String) -> Res {
        self.doc = text
            .parse::<DocumentMut>()
            .map_err(|e| format!("these settings of roost would be wrong; nothing was written:\n{e}"))?;
        self.text = text;
        Ok(())
    }

    fn append(&mut self, lines: &str) -> Res {
        let text = format!("{}\n\n{lines}", self.text.trim_end());
        self.set(text)
    }

    pub fn profiles(&self) -> Vec<String> {
        let t = self.doc.get("profile").and_then(|p| p.as_table_like());
        t.map(|t| t.iter().map(|(k, _)| k.to_string()).collect()).unwrap_or_default()
    }

    /// A field of a profile, from it or from those that it extends.
    fn of_profile(&self, name: &str, key: &str) -> Option<&Item> {
        let mut name = name.to_string();
        for _ in 0..20 {
            let p = self.doc.get("profile")?.get(&name)?;
            if let Some(v) = p.get(key) {
                return Some(v);
            }
            name = p.get("extends")?.as_str()?.into();
        }
        None
    }

    pub fn profile_kind(&self, name: &str) -> Option<Kind> {
        let command = self.of_profile(name, "command")?.as_str()?;
        Some(match program_of(command).as_str() {
            "codex" => Kind::Codex,
            _ if self.of_profile(name, "env_file").is_some() => Kind::Local,
            _ => Kind::Claude,
        })
    }

    /// Address and model of a profile for a model server. The key stays in its file.
    pub fn server(&self, c: &Ctx, profile: &str) -> (Option<String>, Option<String>) {
        let url =
            std::fs::read_to_string(env_file(&c.home, profile)).ok().and_then(|t| env_value(&t, "ANTHROPIC_BASE_URL"));
        (url, self.of_profile(profile, "model").and_then(|m| m.as_str()).map(str::to_string))
    }

    pub fn base_repo(&self) -> Option<String> {
        self.doc.get("repo").and_then(|r| r.as_str()).filter(|r| !r.is_empty()).map(str::to_string)
    }

    pub fn sessions(&self, home: &Path) -> Vec<Session> {
        let Some(list) = self.doc.get("session") else { return Vec::new() };
        let tables: Vec<&dyn toml_edit::TableLike> = match (list.as_array_of_tables(), list.as_array()) {
            (Some(a), _) => a.iter().map(|t| t as _).collect(),
            (_, Some(a)) => a.iter().filter_map(|v| v.as_inline_table()).map(|t| t as _).collect(),
            _ => Vec::new(),
        };
        let one = |t: &dyn toml_edit::TableLike| {
            let name = t.get("name")?.as_str()?.to_string();
            let profile = t.get("profile").and_then(|p| p.as_str()).map(str::to_string);
            let get = |key: &str| {
                let v = t.get(key).or_else(|| self.of_profile(profile.as_deref()?, key)).or_else(|| match key {
                    "repo" => self.doc.get(key),
                    _ => None,
                })?;
                let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
                let n = name.get(name.len() - digits..).unwrap_or_default();
                Some(v.as_str()?.replace("{name}", &name).replace("{n}", n))
            };
            let path = |key: &str| {
                get(key).filter(|p| !p.is_empty()).map(|p| match p.strip_prefix("~/") {
                    Some(rest) => home.join(rest),
                    None if p == "~" => home.into(),
                    None => PathBuf::from(p),
                })
            };
            Some(Session {
                dir: path("dir"),
                home: path("home"),
                env_file: path("env_file"),
                repo: get("repo").unwrap_or_default(),
                program: get("tool").unwrap_or_else(|| program_of(&get("command").unwrap_or_default())),
                other: get("kind").is_some_and(|k| k == "program"),
                name: name.clone(),
                profile: profile.clone(),
            })
        };
        tables.into_iter().filter_map(one).collect()
    }

    pub fn session(&self, home: &Path, name: &str) -> Option<Session> {
        self.sessions(home).into_iter().find(|s| s.name == name)
    }

    // ---- changes; `save` writes them

    pub fn set_base_repo(&mut self, repo: &str) -> Res {
        self.doc.insert("repo", value(repo));
        self.set(self.doc.to_string())
    }

    /// Adds a profile, or changes the fields that homebase knows.
    pub fn set_profile(&mut self, p: &Profile, home: &Path) -> Res<String> {
        let lines = p.text(home);
        if !self.profiles().contains(&p.name) {
            self.append(&lines)?;
            return Ok(lines);
        }
        let new = lines.parse::<DocumentMut>().map_err(|e| e.to_string())?;
        let from = new.get("profile").and_then(|t| t.get(&p.name)).and_then(|t| t.as_table());
        let to = self.doc.get_mut("profile").and_then(|t| t.get_mut(&p.name)).and_then(|t| t.as_table_like_mut());
        let (Some(from), Some(to)) = (from, to) else { return fault(format!("the profile {} is no table", p.name)) };
        for key in ["extends", "remote_control", "always", "model", "env_file", "server"] {
            if from.get(key).is_none() {
                to.remove(key);
            }
        }
        if p.server.is_none() {
            // The variables for a model server mean nothing without one.
            if let Some(env) = to.get_mut("env").and_then(|e| e.as_table_like_mut()) {
                let ours: Vec<String> =
                    env.iter().filter(|(_, v)| v.as_str() == Some("{model}")).map(|(k, _)| k.to_string()).collect();
                for k in ours {
                    env.remove(&k);
                }
            }
        }
        for (key, new) in from {
            // A command of the same program with your own words stays as it is.
            let same = |i: &Item| i.as_str().map(program_of);
            let yours = key == "command"
                && to.get(key).is_some_and(|old| {
                    same(old) == same(new) && old.as_str().is_some_and(|o| o.contains("{model}")) == p.server.is_some()
                });
            if yours || key == "temp" && to.contains_key("temp") {
                continue;
            }
            match (new.as_table(), to.get_mut(key).and_then(|t| t.as_table_like_mut())) {
                (Some(n), Some(old)) => {
                    for (k, v) in n {
                        old.insert(k, v.clone());
                    }
                }
                _ => {
                    to.insert(key, new.clone());
                }
            }
        }
        self.set(self.doc.to_string())?;
        Ok(lines)
    }

    pub fn add_session(&mut self, lines: &str) -> Res {
        self.append(lines)
    }

    fn table(&mut self, name: &str) -> Option<&mut Table> {
        let all = self.doc.get_mut("session")?.as_array_of_tables_mut()?;
        all.iter_mut().find(|t| t.get("name").and_then(|n| n.as_str()) == Some(name))
    }

    /// Another profile for a session. What it said itself about the agent goes; its folder, its
    /// login and the rest stay.
    pub fn change_session(&mut self, name: &str, profile: Option<&str>, repo: Option<(&str, &str)>) -> Res {
        let Some(t) = self.table(name) else {
            return fault(format!("I cannot change {name} in the settings of roost"));
        };
        if let Some(p) = profile {
            for key in ["command", "tool", "model", "env_file", "server", "remote_control", "resume", "resume_last"] {
                t.remove(key);
            }
            t.insert("profile", value(p));
        }
        if let Some((repo, dir)) = repo {
            t.insert("repo", value(repo));
            t.insert("dir", value(dir));
        }
        self.set(self.doc.to_string())
    }

    pub fn remove_session(&mut self, name: &str) -> Res {
        let all = self.doc.get_mut("session").and_then(|s| s.as_array_of_tables_mut());
        let Some(all) = all else { return fault(format!("I cannot change {name} in the settings of roost")) };
        all.retain(|t| t.get("name").and_then(|n| n.as_str()) != Some(name));
        if all.is_empty() {
            self.doc.remove("session");
        }
        self.set(self.doc.to_string())
    }

    /// Writes the settings. `lines` is what the person has to add when the file is theirs.
    /// False: it was not written, so the steps after it cannot go on.
    pub fn save(self, c: &mut Ctx, what: &str, lines: &str) -> Res<bool> {
        if self.old.as_deref().is_some_and(|o| o.trim_end() == self.text.trim_end()) {
            c.ok(&format!("{}: {what}", c.short(&self.path)));
            return Ok(true);
        }
        if !c.dry {
            check(c, &self.text)?;
        }
        let yours = self.path.exists() && !c.unchanged(&self.path);
        if yours && c.edit_yours {
            c.edit(&self.path, what, &self.text)?;
            return Ok(true);
        }
        if yours {
            c.ok(&format!("{} is yours; not changed", self.path.display()));
            c.todo(&format!(
                "{what} in {}, or run this again with --edit-mine (a dated copy stays):\n{}",
                self.path.display(),
                lines.trim_end()
            ));
            return Ok(false);
        }
        Ok(c.put_as("roost", &self.path, Mode::Refresh, &self.text, what)? == Put::There)
    }
}

fn program_of(command: &str) -> String {
    let first = command.split_whitespace().next().unwrap_or_default().trim_matches(['"', '\'']);
    first.rsplit('/').next().unwrap_or_default().into()
}

/// roost itself reads the new settings before they are in use. It only looks.
fn check(c: &mut Ctx, text: &str) -> Res {
    let work = c.work_folder()?;
    let (new, state) = (work.join("roost.toml"), work.join("roost-state"));
    crate::ctx::write_file(&new, text.as_bytes(), 0o600)?;
    let mut r = c.command("roost");
    r.arg("--config").arg(&new).arg("--state").arg(&state).arg("doctor");
    let d = run(&mut r, Duration::from_secs(120))?;
    if !d.ok() && d.out.trim().is_empty() {
        return fault(format!("roost does not take these settings; nothing was written: {}", d.err.trim()));
    }
    Ok(())
}

/// Stops when roost is there, but too old for these settings.
pub fn need_new(c: &mut Ctx) -> Res {
    if roost_is_new(c) {
        return Ok(());
    }
    let how = if c.mine(&c.bin.join("roost")) {
        "homebase update roost".to_string()
    } else {
        format!("cargo install --locked --git {}", pinned("ROOST_URL"))
    };
    c.undone(&format!("this roost is too old for profiles, it must be {} or later: {how}", pinned("ROOST_MIN")))
}

/// The new key of a profile, or the one that is in its file.
pub fn key_for(c: &Ctx, p: &Profile) -> Option<Secret> {
    let old =
        || std::fs::read_to_string(env_file(&c.home, &p.name)).ok().and_then(|t| env_value(&t, "ANTHROPIC_AUTH_TOKEN"));
    p.server.as_ref().and_then(|s| s.key.clone()).or_else(|| old().map(Secret::new))
}

/// The private file with the address and the key of a model server.
pub fn write_key(c: &mut Ctx, p: &Profile) -> Res {
    if p.kind != Kind::Local || p.extends.is_some() {
        return Ok(());
    }
    let Some(s) = &p.server else { return usage("a profile for a model server needs --url and --model") };
    let file = env_file(&c.home, &p.name);
    let key = key_for(c, p).map_or("none".into(), |k| k.for_file().to_string());
    let text = format!(
        "# Written by homebase for the profile {}. It can hold a key: keep it private (mode 0600).\nANTHROPIC_BASE_URL={}\nANTHROPIC_AUTH_TOKEN={key}\n",
        p.name, s.url
    );
    c.put_private(&file, "address and key of the model server", &Secret::new(text))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn settings(text: &str) -> Settings {
        Settings { path: "/x".into(), old: None, text: text.into(), doc: text.parse().unwrap() }
    }

    const MINE: &str = "# my file\ntmux_session = \"main\" # as always\n\n[[session]]\nname = \"anna\" # the first\ndir = \"~/agents/anna/project\"\ncommand = \"claude --model x\"\nhome = \"/h/agents/anna/coor\"\nenv = { TMPDIR = \"/h/agents/anna/tmp\" }\n\n[[session]]\nname = \"ben-2\"\ndir = \"/b\"\ncommand = \"codex\"\n";

    #[test]
    fn a_change_leaves_the_rest_of_the_file_as_it_is() {
        let mut s = settings(MINE);
        s.set_base_repo("https://example.org/a.git").unwrap();
        s.set_profile(&Profile::of(Kind::Claude), Path::new("/h")).unwrap();
        s.change_session("anna", Some("claude"), None).unwrap();
        for kept in
            ["# my file", "# as always", "# the first", "TMPDIR", "name = \"ben-2\"\ndir = \"/b\"\ncommand = \"codex\""]
        {
            assert!(s.text.contains(kept), "{kept}: {}", s.text);
        }
        assert!(!s.text.contains("--model x"));
        let anna = s.session(Path::new("/h"), "anna").unwrap();
        assert_eq!(anna.program, "claude");
        assert_eq!(anna.dir.unwrap(), Path::new("/h/agents/anna/project"));
        assert_eq!(anna.home.unwrap(), Path::new("/h/agents/anna/coor"));
        assert_eq!(anna.repo, "https://example.org/a.git");
        s.remove_session("anna").unwrap();
        assert_eq!(s.sessions(Path::new("/h")).len(), 1);
    }

    #[test]
    fn a_profile_for_a_model_server_and_back() {
        let mut s = settings("");
        let server = Server {
            url: "http://m:1".into(),
            model: "org/m-1".into(),
            key: Some(Secret::new("SECRET".into())),
            wait: true,
        };
        let mut p = Profile { server: Some(server), ..Profile::of(Kind::Local) };
        s.set_profile(&p, Path::new("/h")).unwrap();
        s.set_profile(&Profile::coordinator("claude-local", Kind::Local), Path::new("/h")).unwrap();
        s.add_session("[[session]]\nname = \"w-12\"\nprofile = \"coordinator\"\ndir = \"/s/{n}\"\n").unwrap();
        assert_eq!(s.profile_kind("coordinator"), Some(Kind::Local));
        let w = s.session(Path::new("/h"), "w-12").unwrap();
        assert_eq!(w.env_file.unwrap(), Path::new("/h/.config/roost/claude-local.env"));
        assert_eq!(w.dir.unwrap(), Path::new("/s/12"));
        assert!(!s.text.contains("SECRET") && s.text.contains("server = {}"), "{}", s.text);
        if let Some(v) = &mut p.server {
            (v.url, v.model) = ("https://m".into(), "m-2".into());
        }
        s.set_profile(&p, Path::new("/h")).unwrap();
        assert!(!s.text.contains("server = {}") && s.text.contains("m-2") && !s.text.contains("m-1"), "{}", s.text);
        p = Profile { name: "claude-local".into(), ..Profile::of(Kind::Claude) };
        s.set_profile(&p, Path::new("/h")).unwrap();
        assert_eq!(s.profile_kind("claude-local"), Some(Kind::Claude), "{}", s.text);
    }

    #[test]
    fn repositories_and_names() {
        assert_eq!(good_repo("a/b.c").unwrap(), "https://github.com/a/b.c");
        for r in ["https://x.org/a.git", "git@h:a/b.git", "/srv/a", "ssh://git@h/a", "file:///a/b"] {
            assert_eq!(good_repo(r).unwrap(), r);
        }
        for r in ["", "a", "a/b/c", "-x", "https://u:SECRET@h/a", "https://SECRET@h/a", "a b", "../x"] {
            assert!(good_repo(r).is_err_and(|e| !e.contains("SECRET") || r.is_empty()), "{r}");
        }
        assert_eq!(folder_of("git@h:a/b.git"), "b");
        assert_eq!(folder_of("https://h/a/coor"), "project");
        assert_eq!(github_name("git@github.com:a/b.git").unwrap(), "a/b");
        assert!(good_name("a-1").is_ok() && good_name("../x").is_err() && good_name("all").is_err());
        assert_eq!(good_url("http://h:1/v1/").unwrap(), "http://h:1");
        assert!(good_url("https://h").is_ok() && good_url("ftp://h").is_err() && good_url("http://k@h").is_err());
        assert!(good_key(&Secret::new("a b".into())).is_err() && good_key(&Secret::new("sk-1_x".into())).is_ok());
    }
}
