//! Install, update and removal of coor, sccache, buildq and roost.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::ctx::{fill, write_file, Ctx, Mode, Put};
use crate::sys::{measure, Machine};
use crate::util::{fault, program, run, runs, usage, version_of, Res, LONG, SHORT};

pub const TOOLS: [&str; 4] = ["coor", "sccache", "buildq", "roost"];

/// One value of the file `versions`, which is inside the program.
pub fn pinned(name: &str) -> String {
    let find = |text: &str| text.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix('=').map(str::to_string));
    // Only the test build reads another file.
    #[cfg(debug_assertions)]
    if let Some(v) = std::env::var("HOMEBASE_TEST_VERSIONS").ok().and_then(|f| find(&std::fs::read_to_string(f).ok()?))
    {
        return v;
    }
    find(include_str!("../versions")).unwrap_or_default()
}

fn local_source(tool: &str) -> Option<PathBuf> {
    std::env::var_os(format!("HOMEBASE_SRC_{}", tool.to_uppercase())).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The version that belongs in: the commit, or the local folder.
pub fn pin(tool: &str) -> String {
    match local_source(tool) {
        Some(s) => format!("local:{}", s.display()),
        None => pinned(&format!("{}_COMMIT", tool.to_uppercase())),
    }
}

/// The tools that are named, in their order; without a name all.
pub fn pick(names: &[String]) -> Res<Vec<&'static str>> {
    if let Some(n) = names.iter().find(|n| !TOOLS.contains(&n.as_str())) {
        return usage(format!("there is no tool '{n}'. The tools: {}", TOOLS.join(" ")));
    }
    Ok(TOOLS.into_iter().filter(|t| names.is_empty() || names.iter().any(|n| n == t)).collect())
}

/// Tools that run on Linux only, until they say something else. This is the one place for it.
const LINUX_ONLY: [&str; 1] = ["roost"];

fn fits(system: &str, tool: &str) -> bool {
    system == "Linux" || !LINUX_ONLY.contains(&tool)
}

fn runs_here(c: &mut Ctx, tool: &str) -> Res {
    if fits(c.sys.name(), tool) || c.have(tool) {
        return Ok(());
    }
    let url = pinned(&format!("{}_URL", tool.to_uppercase()));
    c.undone(&format!("{tool} runs on Linux only. See {url}"))
}

/// Values for buildq that the person gave; None: worked out from the machine.
#[derive(Default, Clone)]
pub struct Limits {
    pub threads: Option<u64>,
    pub builds: Option<u64>,
}

/// One compiler for each processor, but not more than one for each 2 GB of memory. A quarter of
/// that in builds, from 2 to 8, but not more than one for each 50 GB of free disk.
pub fn limits_for(m: Machine) -> (u64, u64) {
    let threads = (m.memory / 2).clamp(1, m.cpus.max(1));
    let builds = (threads / 4).clamp(2, 8).min((m.disk / 50).max(1)).min(threads);
    (threads, builds)
}

/// The size of the cache in GB: a tenth of the free disk, from 5 to 100.
pub fn cache_for(m: Machine) -> u64 {
    (m.disk / 10).clamp(5, 100)
}

// ---- programs

/// Puts the finished program into the work folder and gives its path.
fn fetch(c: &mut Ctx, tool: &str) -> Res<PathBuf> {
    let work = c.work_folder()?;
    let done = work.join(program(tool));
    let src = match local_source(tool) {
        Some(src) => {
            if !src.is_dir() {
                return fault(format!("{} is not a folder", src.display()));
            }
            if runs(&src.join(program(tool))) {
                std::fs::copy(src.join(program(tool)), &done).map_err(|e| format!("cannot copy {tool}: {e}"))?;
                return Ok(done);
            }
            src
        }
        None if tool == "coor" && cfg!(windows) => return coor_for_windows(c, &work, done),
        None => clone_pinned(c, tool, &work)?,
    };
    if tool == "coor" && local_source(tool).is_none() {
        // The installer of coor takes the release and checks its sha256.
        let mut sh = c.command("sh");
        sh.arg(src.join("scripts/install.sh")).arg(pinned("COOR_TAG")).arg(&done).env("TMPDIR", &work);
        let d = run(&mut sh, LONG)?;
        if d.ok() {
            return Ok(done);
        }
        return fault(format!("the installer of coor did not end well:\n{}{}", d.out, d.err));
    }
    if c.which("cargo").is_none() {
        return fault(format!("cargo is missing, it builds {tool}. See https://rustup.rs"));
    }
    c.info(&format!("building {tool}, this takes some minutes"));
    let target = work.join("target");
    let mut build = if cfg!(windows) { c.command("cargo") } else { c.command("nice") };
    if !cfg!(windows) {
        build.arg("cargo");
    }
    build.args(["build", "--quiet", "--release", "--locked", "-p", tool, "--manifest-path"]);
    build.arg(src.join("Cargo.toml")).arg("--target-dir").arg(&target).env("TMPDIR", &work);
    let d = run(&mut build, LONG)?;
    if !d.ok() {
        return fault(format!("{tool} could not be built:\n{}", d.err));
    }
    Ok(target.join("release").join(program(tool)))
}

/// The installer of coor does not know Windows. The same steps: the program of the release, and
/// its sha256 from the release.
fn coor_for_windows(c: &Ctx, work: &Path, done: PathBuf) -> Res<PathBuf> {
    let (url, tag) = (pinned("COOR_URL"), pinned("COOR_TAG"));
    let name = format!("coor-{tag}-x86_64-pc-windows-msvc.exe");
    let sums = work.join("SHA256SUMS");
    for (file, to) in [("SHA256SUMS", &sums), (name.as_str(), &done)] {
        let mut curl = c.command("curl");
        curl.args(["--fail", "--silent", "--show-error", "--location", "--proto", "=https", "--proto-redir", "=https"]);
        curl.args(["--tlsv1.2", "--max-time", "600", "--output"]).arg(to);
        let d = run(curl.arg(format!("{url}/releases/download/{tag}/{file}")), LONG)?;
        if !d.ok() {
            return fault(format!("cannot get {file} of coor {tag}: {}", d.err.trim()));
        }
    }
    let list = std::fs::read_to_string(&sums).map_err(|e| format!("cannot read SHA256SUMS: {e}"))?;
    if sum_in(&list, &name).is_none_or(|s| crate::ctx::sum(&done).map_or(true, |now| now != s)) {
        return fault(format!("{name} does not have the sha256 that its release names; it is not installed"));
    }
    Ok(done)
}

/// The sha256 of one file in a list of `sha256sum`. None also when it is there twice.
fn sum_in(list: &str, name: &str) -> Option<String> {
    let mut found = list.lines().filter_map(|l| {
        let (sum, file) = l.split_once(' ')?;
        (file.trim_start().trim_start_matches('*') == name && sum.len() == 64).then(|| sum.to_lowercase())
    });
    found.next().filter(|_| found.next().is_none())
}

/// Exactly the commit of `versions`: git checks its content by its hash.
fn clone_pinned(c: &Ctx, tool: &str, work: &Path) -> Res<PathBuf> {
    let (url, commit) = (pinned(&format!("{}_URL", tool.to_uppercase())), pin(tool));
    let src = work.join(format!("{tool}.src"));
    if c.which("git").is_none() {
        return fault("git is missing");
    }
    let git = |args: &[&str]| -> Res<String> {
        let mut g = c.command("git");
        g.arg("-C").arg(&src).args(args).env("GIT_TERMINAL_PROMPT", "0");
        let d = run(&mut g, LONG)?;
        if d.ok() {
            Ok(d.out)
        } else {
            fault(format!("cannot get commit {commit} from {url}: {}", d.err.trim()))
        }
    };
    std::fs::create_dir(&src).map_err(|e| format!("cannot make {}: {e}", src.display()))?;
    git(&["init", "-q"])?;
    git(&["fetch", "-q", "--depth", "1", &url, &commit])?;
    git(&["-c", "advice.detachedHead=false", "checkout", "-q", "FETCH_HEAD"])?;
    if git(&["rev-parse", "HEAD"])?.trim() != commit {
        return fault(format!("{url} gave something else than commit {commit}"));
    }
    Ok(src)
}

/// A new program goes in with a rename, so a running one is not hurt.
fn place(c: &Ctx, tool: &str, from: &Path, pin: &str) -> Res {
    let to = c.program(tool);
    c.make_dirs(&c.bin)?;
    let bytes = std::fs::read(from).map_err(|e| format!("cannot read {}: {e}", from.display()))?;
    write_file(&to, &bytes, 0o755)?;
    c.record(tool, &to)?;
    c.set_note(&format!("pins/{tool}"), pin)
}

/// True: another version than this homebase knows. Only for a program that homebase put in.
pub fn other_pin(c: &Ctx, tool: &str) -> bool {
    c.mine(&c.program(tool)) && c.note(&format!("pins/{tool}")) != Some(pin(tool))
}

fn install_program(c: &mut Ctx, tool: &str) -> Res {
    let to = c.program(tool);
    if let Some(path) = c.which(tool) {
        let p = path.display();
        if path != to || !c.mine(&path) {
            c.ok(&format!("{p} is yours; not changed"));
        } else if other_pin(c, tool) {
            c.ok(&format!("{p} (another version than this homebase knows; see: homebase update)"));
        } else {
            c.ok(&p.to_string());
        }
        return Ok(());
    }
    if to.symlink_metadata().is_ok() {
        return fault(format!("{} is there, but it is no program. Look at it and move it away", to.display()));
    }
    let from = match local_source(tool) {
        Some(s) => s.display().to_string(),
        None if tool == "coor" => format!("{}, release {}", pinned("COOR_URL"), pinned("COOR_TAG")),
        None => format!("{}, commit {:.10}", pinned(&format!("{}_URL", tool.to_uppercase())), pin(tool)),
    };
    if !c.change(&format!("install {tool} as {} (from {from})", to.display())) {
        c.pretend(&to, "");
        return Ok(());
    }
    let new = fetch(c, tool)?;
    place(c, tool, &new, &pin(tool))
}

/// `roost --version` and so on, as three numbers.
pub fn version(c: &Ctx, tool: &str) -> Option<[u64; 3]> {
    c.which(tool)?;
    version_of(&run(c.command(tool).arg("--version"), SHORT).ok()?.out)
}

/// The settings that homebase writes for roost need this version. In a dry run, a roost that
/// would come is new enough.
pub fn roost_is_new(c: &Ctx) -> bool {
    match version(c, "roost") {
        Some(v) => Some(v) >= version_of(&pinned("ROOST_MIN")),
        None => c.which("roost").is_none(),
    }
}

// ---- the four tools

pub fn install(c: &mut Ctx, tool: &str, limits: &Limits) -> Res {
    match tool {
        "coor" => install_coor(c),
        "sccache" => install_sccache(c),
        "buildq" => install_buildq(c, limits),
        _ => {
            install_roost(c)?;
            start_roost(c)
        }
    }
}

/// The settings name a channel. After the deploy of a new broker, they have only its address.
pub fn coor_connected(c: &Ctx) -> bool {
    let text = std::fs::read_to_string(c.home.join(".coor/config.toml")).unwrap_or_default();
    text.parse::<toml_edit::DocumentMut>().is_ok_and(|d| d.contains_key("channel") || d.contains_key("channels"))
}

fn install_coor(c: &mut Ctx) -> Res {
    install_program(c, "coor")?;
    if !coor_connected(c) {
        c.todo("connect to a broker: coor join OWNER/REPOSITORY --interactive. For a new broker: homebase login");
    }
    Ok(())
}

pub fn port() -> u16 {
    std::env::var("SCCACHE_SERVER_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(4226)
}

pub fn port_open() -> bool {
    let to = std::net::SocketAddr::from(([127, 0, 0, 1], port()));
    std::net::TcpStream::connect_timeout(&to, Duration::from_secs(2)).is_ok()
}

/// Asks only when a server is there: without one, some versions of sccache start it.
pub fn sccache_answers(c: &Ctx) -> bool {
    port_open() && run(c.command("sccache").arg("--show-stats"), Duration::from_secs(10)).is_ok_and(|d| d.ok())
}

fn cargo_dir(c: &Ctx) -> PathBuf {
    std::env::var_os("CARGO_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| crate::os::cargo_home(&c.home), PathBuf::from)
}

/// The value of `build.rustc-wrapper` in the settings of cargo.
fn wrapper(text: &str) -> Option<String> {
    let doc = text.parse::<toml_edit::DocumentMut>().ok()?;
    doc.get("build")?.get("rustc-wrapper")?.as_str().map(str::to_string)
}

pub fn wrapper_set(c: &Ctx) -> bool {
    let is = |w: &str| w.ends_with("sccache");
    std::env::var("RUSTC_WRAPPER").is_ok_and(|w| is(&w))
        || ["config.toml", "config"].iter().any(|f| {
            std::fs::read_to_string(cargo_dir(c).join(f)).ok().and_then(|t| wrapper(&t)).is_some_and(|w| is(&w))
        })
}

fn install_sccache(c: &mut Ctx) -> Res {
    let Some(path) = c.which("sccache") else {
        let how = c.sys.packages("sccache");
        return c
            .undone(&format!("sccache is missing: {how} (or: cargo install --locked sccache). Then run this again"));
    };
    c.ok(&path.display().to_string());
    let port = port();
    if let Some((unit, text)) = c.sys.sccache_service(c, &path, port) {
        if let Err(why) = c.sys.services(c) {
            return c.undone(&why);
        }
        let gb = cache_for(measure(c));
        let home = c.home.display().to_string();
        let settings = fill(
            include_str!("../settings/sccache.config"),
            &[("HOME", &home), ("GB", &gb.to_string()), ("BYTES", &(gb << 30).to_string())],
        );
        c.put("sccache", &c.home.join(".config/sccache/config"), Mode::Keep, &settings)?;
        let before = c.changes;
        c.put("sccache", &unit, Mode::Refresh, &text)?;
        serve_sccache(c, c.changes != before)?;
    } else if let Err(why) = c.sys.services(c) {
        c.info(&why);
    }

    if wrapper_set(c) {
        c.ok("cargo uses sccache");
        return Ok(());
    }
    let (file, lines) = (cargo_dir(c).join("config.toml"), include_str!("../settings/cargo.toml"));
    let old_name = cargo_dir(c).join("config").exists();
    if !old_name && c.put("sccache", &file, Mode::Keep, lines)? == Put::There {
        return Ok(());
    }
    if c.edit_yours && !old_name {
        if let Some(text) = with_wrapper(&std::fs::read_to_string(&file).unwrap_or_default()) {
            c.edit(&file, "add rustc-wrapper = \"sccache\"", &text)?;
            if !c.dry {
                c.set_note("cargo-line", &file.display().to_string())?;
            }
            return Ok(());
        }
    }
    let lines: Vec<&str> = lines.lines().filter(|l| !l.starts_with('#')).collect();
    c.todo(&format!("add these lines to your cargo settings in {}:\n{}", cargo_dir(c).display(), lines.join("\n")));
    Ok(())
}

/// The settings of cargo with the line for sccache. None: there is another wrapper, or the file
/// is not clear.
fn with_wrapper(text: &str) -> Option<String> {
    let mut doc = text.parse::<toml_edit::DocumentMut>().ok()?;
    let build = doc.entry("build").or_insert(toml_edit::table()).as_table_like_mut()?;
    if build.contains_key("rustc-wrapper") {
        return None;
    }
    build.insert("rustc-wrapper", toml_edit::value("sccache"));
    Some(doc.to_string())
}

fn serve_sccache(c: &mut Ctx, new_service: bool) -> Res {
    if c.sys.active(c, "sccache") {
        c.ok("the sccache server runs");
        if new_service {
            let how = c.sys.restart_words("sccache");
            c.todo(&format!("when no build runs: {how}"));
        }
    } else if port_open() {
        return c.undone("a sccache server runs that is not from systemd. When no build runs: sccache --stop-server. Then run this again");
    } else {
        let how = c.sys.start_words("sccache");
        if !c.change(&format!("start the sccache server, now and after each start of the machine: {how}")) {
            return Ok(());
        }
        c.sys.start(c, "sccache")?;
        for _ in 0..20 {
            if sccache_answers(c) {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    if !c.dry && !sccache_answers(c) {
        return fault("the sccache server gives no answer. See: journalctl --user -u sccache");
    }
    Ok(())
}

pub fn buildq_settings(c: &Ctx) -> PathBuf {
    if let Some(d) = std::env::var_os("APPDATA").filter(|v| cfg!(windows) && !v.is_empty()) {
        return PathBuf::from(d).join("buildq/config");
    }
    let base = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty());
    base.map_or_else(|| c.home.join(".config"), PathBuf::from).join("buildq/config")
}

/// The brake for a hot drive, with the defaults of buildq. Only Linux tells the temperature.
fn heat_marks(system: &str) -> &'static str {
    if system != "Linux" {
        return "";
    }
    "\n# Brake for a hot drive, in degrees Celsius: on at the high value, off below the low one.\n\
     # No brake: disk_temp_high = off\ndisk_temp_high = 75\ndisk_temp_low = 68\n"
}

fn install_buildq(c: &mut Ctx, limits: &Limits) -> Res {
    runs_here(c, "buildq")?;
    install_program(c, "buildq")?;
    let m = measure(c);
    let first = limits_for(m);
    let threads = limits.threads.unwrap_or(first.0);
    let builds = limits.builds.unwrap_or(first.1).min(threads);
    let file = buildq_settings(c);
    if file.exists() && (limits.threads.is_some() || limits.builds.is_some()) {
        c.todo(&format!("your settings of buildq are there already. To change them: buildq set threads {threads} && buildq set max_runs {builds}"));
    }
    let text = fill(
        include_str!("../settings/buildq.config"),
        &[
            ("CPUS", &m.cpus.to_string()),
            ("MEM", &m.memory.to_string()),
            ("DISK", &m.disk.to_string()),
            ("THREADS", &threads.to_string()),
            ("RUNS", &builds.to_string()),
            ("HEAT", heat_marks(c.sys.name())),
        ],
    );
    c.put("buildq", &file, Mode::Keep, &text).map(|_| ())
}

/// The program, tmux, and the start with the machine. Not yet the timer.
pub fn install_roost(c: &mut Ctx) -> Res {
    runs_here(c, "roost")?;
    install_program(c, "roost")?;
    if c.which("tmux").is_none() {
        let how = c.sys.packages("tmux");
        return c.undone(&format!("tmux is missing: {how}"));
    }
    if let Err(why) = c.sys.services(c) {
        return c.undone(&format!("{why}. Until then, let 'roost watch' run in a terminal"));
    }
    if c.sys.at_boot(c) == Some(true) {
        c.ok("your services start with the machine (linger)");
    } else {
        let how = c.sys.at_boot_words();
        if c.change(&format!("let your services start with the machine: {how}")) && !c.sys.set_at_boot(c) {
            let user = c.user.clone();
            c.todo(&format!("this needs root, or roost and sccache start only when you log in: sudo {how} {user}"));
        }
    }
    Ok(())
}

/// The timer: only when roost knows a session, and after its own `doctor` found nothing wrong.
pub fn start_roost(c: &mut Ctx) -> Res {
    if c.read(&crate::roost::file(c)).is_none() {
        c.todo("roost knows no session yet. Make workers (homebase worker add), or 'roost init' for sessions that run now. Then: homebase install roost");
        return Ok(());
    }
    if c.sys.enabled(c, "roost.timer") {
        c.ok("roost looks at the sessions each minute");
        return Ok(());
    }
    if !c.change("start roost, one look at the sessions each minute: roost install") {
        return Ok(());
    }
    let d = run(c.command("roost").arg("doctor"), Duration::from_secs(120))?;
    if !d.ok() {
        c.info(&format!("{}{}", d.out, d.err));
        return c.undone("first mend what 'roost doctor' names above. Then: homebase install roost");
    }
    let d = run(c.command("roost").arg("install"), SHORT)?;
    if !d.ok() {
        return fault(format!("roost install: {}", d.err.trim()));
    }
    c.set_note("pins/roost-timer", "")
}

// ---- update and removal

pub fn update(c: &mut Ctx, tool: &str) -> Res {
    if tool == "sccache" {
        return Ok(()); // It comes from your system, with its updates.
    }
    let to = c.program(tool);
    if !c.unchanged(&to) {
        if let Some(p) = c.which(tool) {
            c.ok(&format!("{} is yours; not changed", p.display()));
        }
        return Ok(());
    }
    let old = c.note(&format!("pins/{tool}")).unwrap_or_default();
    if old == pin(tool) && local_source(tool).is_none() {
        c.ok(&format!("{tool} is up to date"));
        return Ok(());
    }
    if tool == "buildq" && builds_run(c) {
        return c.undone("builds run now. Update buildq later: homebase update buildq");
    }
    if !c.change(&format!("update {tool}: {old} -> {}", pin(tool))) {
        return Ok(());
    }
    let new = fetch(c, tool)?;
    let read = |p: &Path| std::fs::read(p).map_err(|e| format!("cannot read {}: {e}", p.display()));
    if read(&new)? == read(&to)? {
        c.ok(&format!("{tool} is the same program"));
        return c.set_note(&format!("pins/{tool}"), &pin(tool));
    }
    c.set_note(&format!("previous/{tool}.pin"), &old)?;
    write_file(&c.state.join("previous").join(tool), &read(&to)?, 0o755)?;
    place(c, tool, &new, &pin(tool))?;
    after_new_program(c, tool);
    Ok(())
}

/// The builds of two versions of buildq would share one pool.
fn builds_run(c: &Ctx) -> bool {
    let d = run(c.command("buildq").arg("--status"), SHORT);
    d.is_ok_and(|d| {
        let mut running = d.out.lines().filter_map(|l| l.strip_prefix("running ")?.split_whitespace().next());
        running.any(|n| n != "0")
    })
}

pub fn go_back(c: &mut Ctx, tool: &str) -> Res {
    let (to, old) = (c.program(tool), c.state.join("previous").join(tool));
    if !old.is_file() {
        return fault(format!("there is no version before for {tool}"));
    }
    if !c.unchanged(&to) {
        return fault(format!("{} is not from homebase; not changed", to.display()));
    }
    let now = c.note(&format!("pins/{tool}")).unwrap_or_default();
    let before = c.note(&format!("previous/{tool}.pin")).unwrap_or_default();
    if tool == "buildq" && builds_run(c) {
        return c.undone("builds run now. Change buildq later");
    }
    if !c.change(&format!("back: {tool} {now} -> {before}")) {
        return Ok(());
    }
    let bytes = std::fs::read(&to).map_err(|e| format!("cannot read {}: {e}", to.display()))?;
    place(c, tool, &old, &before)?;
    write_file(&old, &bytes, 0o755)?;
    c.set_note(&format!("previous/{tool}.pin"), &now)?;
    after_new_program(c, tool);
    Ok(())
}

fn after_new_program(c: &mut Ctx, tool: &str) {
    if tool == "coor" {
        c.todo("a session takes the new coor when it starts again. For one after the other: roost restart NAME (it waits until the session is not busy)");
    }
}

pub fn remove(c: &mut Ctx, tool: &str) -> Res {
    if tool == "roost"
        && c.state.join("pins/roost-timer").exists()
        && c.change("stop the timer of roost: roost uninstall")
    {
        let d = run(c.command("roost").arg("uninstall"), SHORT)?;
        if !d.ok() {
            return fault(format!("roost uninstall: {}", d.err.trim()));
        }
        c.drop_note("pins/roost-timer");
    }
    let unit = c.home.join(".config/systemd/user/sccache.service");
    if tool == "sccache" && c.unchanged(&unit) && c.change("stop the sccache server") {
        if let Err(crate::util::Stop::Fault(t)) = c.sys.stop(c, "sccache") {
            c.bad(&t);
        }
    }
    if tool == "sccache" {
        remove_wrapper(c)?;
    }
    c.remove_files(tool)?;
    if !c.dry {
        for f in [format!("pins/{tool}"), format!("previous/{tool}"), format!("previous/{tool}.pin")] {
            c.drop_note(&f);
        }
        if tool == "sccache" {
            c.sys.reload(c);
        }
    }
    Ok(())
}

/// Takes the one line out again that homebase added to your settings of cargo.
fn remove_wrapper(c: &mut Ctx) -> Res {
    let Some(file) = c.note("cargo-line").map(PathBuf::from) else { return Ok(()) };
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    if wrapper(&text).as_deref() == Some("sccache") {
        let mut doc = text.parse::<toml_edit::DocumentMut>().map_err(|e| e.to_string())?;
        if let Some(b) = doc.get_mut("build").and_then(|b| b.as_table_like_mut()) {
            b.remove("rustc-wrapper");
            if b.is_empty() {
                doc.remove("build");
            }
        }
        c.edit(&file, "take out rustc-wrapper = \"sccache\"", &doc.to_string())?;
    }
    if !c.dry {
        c.drop_note("cargo-line");
    }
    Ok(())
}

/// When nothing is left: the folders that homebase made, if they are empty, and its notes.
pub fn after_remove(c: &Ctx) {
    if c.dry || !c.state.is_dir() || !c.records().is_empty() {
        return;
    }
    let text = std::fs::read_to_string(c.state.join("dirs")).unwrap_or_default();
    let mut dirs: Vec<&str> = text.lines().collect();
    dirs.sort_unstable();
    dirs.dedup();
    let _ = std::fs::remove_dir_all(&c.state);
    for dir in dirs.iter().rev() {
        let _ = std::fs::remove_dir(dir); // a folder with something in it stays
    }
    c.info("");
    c.info("Not removed: ~/agents with the work and the logins of your agents, key files for model servers, the cache ~/.cache/sccache, and linger. See docs/removal.md");
}

/// Programs that homebase needs, with what each is for.
pub fn needs(c: &Ctx) -> Vec<(&'static str, String)> {
    let p = |n: &str| c.sys.packages(n);
    let mut all = vec![("git", p("git")), ("curl", p("curl"))];
    if fits(c.sys.name(), "roost") {
        all.push(("tmux", p("tmux")));
    }
    all.extend([
        ("cargo", "it builds buildq and roost. See https://rustup.rs".into()),
        ("sccache", format!("{} (or: cargo install --locked sccache)", p("sccache"))),
    ]);
    all
}

/// Runs a program for the person, in this terminal. Its Ctrl-C is not ours.
pub fn in_front(cmd: &mut Command) -> Res<bool> {
    let r = cmd.status().map_err(|e| format!("cannot start it: {e}"))?;
    crate::util::forget_signal();
    Ok(r.success())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn first_limits() {
        // The examples of docs/limits.md.
        let f = |cpus, memory, disk| {
            let m = Machine { cpus, memory, disk };
            (limits_for(m), cache_for(m))
        };
        assert_eq!(f(4, 8, 80), ((4, 1), 8));
        assert_eq!(f(16, 16, 400), ((8, 2), 40));
        assert_eq!(f(32, 128, 1500), ((32, 8), 100));
        assert_eq!(f(1, 1, 1), ((1, 1), 5));
    }

    #[test]
    fn which_tools_run_where() {
        assert!(TOOLS.iter().all(|t| fits("Linux", t)));
        let mac: Vec<_> = TOOLS.into_iter().filter(|t| fits("macOS", t)).collect();
        assert_eq!(mac, ["coor", "sccache", "buildq"]);
    }

    #[test]
    fn the_sum_of_one_file() {
        let (a, b) = ("A".repeat(64), "b".repeat(64));
        let list = format!("{a}  coor.exe\n{b} *other\n{b}  twice\n{a}  twice\nshort  bad\n");
        assert_eq!(sum_in(&list, "coor.exe").unwrap(), "a".repeat(64));
        assert_eq!(sum_in(&list, "other").unwrap(), b);
        for n in ["twice", "bad", "coor", ""] {
            assert_eq!(sum_in(&list, n), None, "{n}");
        }
    }

    #[test]
    fn heat_marks_only_on_linux() {
        assert!(heat_marks("Linux").ends_with("\ndisk_temp_high = 75\ndisk_temp_low = 68\n"));
        assert_eq!(heat_marks("macOS"), "");
    }

    #[test]
    fn the_line_for_cargo() {
        assert_eq!(with_wrapper("[net]\na = 1\n").unwrap(), "[net]\na = 1\n\n[build]\nrustc-wrapper = \"sccache\"\n");
        assert!(with_wrapper("[build]\nrustc-wrapper = \"other\"\n").is_none());
        assert_eq!(wrapper("build.rustc-wrapper = \"/x/sccache\"").unwrap(), "/x/sccache");
    }

    #[test]
    fn versions_are_whole() {
        for t in ["COOR", "BUILDQ", "ROOST"] {
            assert_eq!(pinned(&format!("{t}_COMMIT")).len(), 40);
            assert!(pinned(&format!("{t}_URL")).starts_with("https://github.com/NeoTech/"));
        }
        assert!(version_of(&pinned("ROOST_MIN")).is_some());
    }
}
