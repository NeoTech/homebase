//! One order: which tools, which profiles, which workers. The guide and the command line both
//! make one, and it runs the same way.

use std::path::PathBuf;

use crate::ctx::Ctx;
use crate::roost::{need_new, write_key, Kind, Profile, Server, Settings};
use crate::tools::{self, Limits};
use crate::util::{fault, Res};
use crate::workers::{self, Access, Repo, Worker};

pub struct Job {
    pub tools: Vec<&'static str>,
    pub limits: Limits,
    /// The repository of the machine. None: leave it as it is.
    pub base: Option<String>,
    pub profiles: Vec<Profile>,
    pub workers: Vec<Worker>,
    pub access: Access,
}

impl Job {
    pub fn new(access: Access) -> Job {
        Job {
            tools: Vec::new(),
            limits: Limits::default(),
            base: None,
            profiles: Vec::new(),
            workers: Vec::new(),
            access,
        }
    }

    /// Tools and settings: nothing here needs a login.
    pub fn first(&self, c: &mut Ctx) -> Res<bool> {
        for t in &self.tools {
            c.head(t);
            if *t == "roost" {
                c.step(tools::install_roost)?;
            } else {
                c.step(|c| tools::install(c, t, &self.limits))?;
            }
        }
        if self.workers.is_empty() && self.profiles.is_empty() && self.base.is_none() {
            return Ok(true);
        }
        if !c.have("roost") {
            if self.workers.is_empty() {
                return crate::util::usage(
                    "profiles are settings of roost, and roost is not installed: homebase install roost",
                );
            }
            return Ok(true); // coor makes the agents in `second`
        }
        c.head("settings of the workers");
        c.step(|c| self.settings(c))
    }

    /// All of it in one change of the file.
    fn settings(&self, c: &mut Ctx) -> Res {
        need_new(c)?;
        let mut s = Settings::load(c)?;
        let (mut lines, mut what) = (String::new(), Vec::new());
        if let Some(repo) = &self.base {
            s.set_base_repo(repo)?;
            lines += &format!("repo = \"{repo}\"      # above the first [\n\n");
            what.push(format!("base repository {repo}"));
        }
        for p in &self.profiles {
            write_key(c, p)?;
            lines += &format!("{}\n", s.set_profile(p, &c.home)?);
            what.push(format!("profile {}", p.name));
        }
        let (more, names) = workers::add_sessions(c, &mut s, &self.workers, &self.access)?;
        lines += &more;
        if !names.is_empty() {
            what.push(format!("sessions {}", names.join(", ")));
        }
        if what.is_empty() {
            return Ok(());
        }
        if s.save(c, &what.join(", "), &lines)? {
            return Ok(());
        }
        c.incomplete = true;
        Err(crate::util::Stop::Told)
    }

    /// The folders of the workers and their logins on the broker.
    pub fn second(&self, c: &mut Ctx) -> Res<bool> {
        let mut good = true;
        for w in &self.workers {
            c.head(&w.name);
            good &= c.step(|c| {
                if c.have("roost") {
                    return workers::make(c, &w.name, &self.access);
                }
                if !self.access.coor {
                    return fault("without coor and roost there is nothing that makes a worker");
                }
                let kind = self.profiles.iter().find(|p| p.name == w.profile).map(|p| p.kind);
                let kind = kind.or_else(|| Kind::parse(&w.profile).ok()).unwrap_or(Kind::Claude);
                workers::make_without_roost(c, w, kind, &self.access)
            })?;
        }
        Ok(good)
    }

    /// All of it, for the list of changes and for a run without questions.
    pub fn all(&self, c: &mut Ctx) -> Res {
        let good = self.first(c)? && self.second(c)?;
        if good && self.tools.contains(&"roost") {
            c.head("roost looks after the sessions");
            c.step(start_when_ready)?;
        }
        Ok(())
    }
}

/// The timer of roost comes after the first start by hand: a new agent asks for its login.
fn start_when_ready(c: &mut Ctx) -> Res {
    let s = Settings::load(c)?;
    let waits = |s: &crate::roost::Session| workers::lacks(c, s).iter().any(|l| matches!(l, workers::Lack::Program(_)));
    if let Some(w) = s.sessions(&c.home).iter().find(|s| waits(s)).filter(|_| !c.dry) {
        c.todo(&format!("start each new agent once by hand, log in, answer its first questions and end it: roost run {}. Then: homebase install roost", w.name));
        c.incomplete = true;
        return Ok(());
    }
    tools::start_roost(c)
}

/// What the person said about the kind of an agent.
#[derive(Default, Clone)]
pub struct Wish {
    pub kind: Option<Kind>,
    pub server: Option<Server>,
    pub remote_control: bool,
    pub always: bool,
}

/// The profiles that must be written so that `name` exists. Err: which flag is missing.
pub fn profiles_for(s: &Settings, name: &str, wish: &Wish) -> Result<Vec<Profile>, String> {
    if s.profiles().iter().any(|p| p == name) && wish.kind.is_none() && wish.server.is_none() && !wish.remote_control {
        return Ok(Vec::new());
    }
    if name == "coordinator" {
        let base = wish.kind.unwrap_or(Kind::Claude);
        let mut all = profiles_for(s, base.name(), &Wish { kind: None, ..wish.clone() })?;
        all.push(Profile::coordinator(base.name(), base));
        return Ok(all);
    }
    let Some(kind) = wish.kind.or_else(|| s.profile_kind(name)).or_else(|| Kind::parse(name).ok()) else {
        let known = s.profiles().join(" ");
        return Err(format!("there is no profile '{name}'. Those that are there: {known}. New ones: claude, claude-local, codex, coordinator, or --kind KIND"));
    };
    if kind == Kind::Local && wish.server.is_none() {
        return Err("a model server needs --url ADDRESS and --model NAME (and --key-file FILE or --key-stdin)".into());
    }
    if kind != Kind::Local && wish.server.is_some() {
        return Err("--url, --model and the key go with --kind claude-local".into());
    }
    if kind != Kind::Claude && wish.remote_control {
        return Err("--remote-control needs a login at claude.ai: only for --kind claude".into());
    }
    let p = Profile {
        name: name.into(),
        server: wish.server.clone(),
        remote_control: wish.remote_control,
        ..Profile::of(kind)
    };
    Ok(vec![Profile { always: wish.always, ..p }])
}

/// The admin login of the broker, if this account has one in its usual place.
pub fn admin_folder(c: &Ctx) -> Option<PathBuf> {
    Some(c.home.join(".coor/broker-admin")).filter(|p| p.join("credentials").is_file())
}

pub fn worker(name: &str, profile: &str, repo: &Repo) -> Worker {
    Worker { name: name.into(), profile: profile.into(), repo: repo.clone() }
}
