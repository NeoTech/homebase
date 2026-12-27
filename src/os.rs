//! The calls that differ between Unix and Windows: the terminal, signals, the rights of files,
//! the size of the machine. Windows from the public documentation of the Win32 API.

pub use here::*;

#[cfg(unix)]
mod here {
    use std::fs::{DirBuilder, File, Metadata, OpenOptions, Permissions};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    use std::path::{Path, PathBuf};

    /// The ending of a program file.
    pub const EXE: &str = "";

    pub fn home() -> Option<PathBuf> {
        std::env::var_os("HOME").map(PathBuf::from)
    }

    /// The home folder that cargo uses.
    pub fn cargo_home(home: &Path) -> PathBuf {
        home.join(".cargo")
    }

    pub fn is_root() -> bool {
        // SAFETY: a plain call without arguments.
        unsafe { libc::getuid() == 0 }
    }

    pub fn user_name() -> Option<String> {
        // SAFETY: getpwuid gives null or a valid entry; the text is copied at once, and homebase
        // has no other thread that asks.
        let name = unsafe {
            let p = libc::getpwuid(libc::getuid());
            (!p.is_null()).then(|| std::ffi::CStr::from_ptr((*p).pw_name).to_string_lossy().into_owned())
        };
        name.or_else(|| std::env::var("USER").ok())
    }

    // ---- files

    /// The rights of a file, as a number.
    pub fn mode(m: &Metadata) -> u32 {
        m.permissions().mode() & 0o777
    }

    /// Only its owner can read it.
    pub fn private(m: &Metadata) -> bool {
        m.permissions().mode() & 0o077 == 0
    }

    pub fn can_run(m: &Metadata) -> bool {
        m.is_file() && m.permissions().mode() & 0o111 != 0
    }

    /// A new file, for its owner only.
    pub fn create_private(file: &Path, mode: u32) -> std::io::Result<File> {
        OpenOptions::new().write(true).create_new(true).mode(mode & 0o700).open(file)
    }

    pub fn set_mode(f: &File, mode: u32) -> std::io::Result<()> {
        f.set_permissions(Permissions::from_mode(mode))
    }

    pub fn create_private_dir(dir: &Path) -> std::io::Result<()> {
        DirBuilder::new().mode(0o700).create(dir)
    }

    pub fn make_dir_private(dir: &Path) -> std::io::Result<()> {
        std::fs::set_permissions(dir, Permissions::from_mode(0o700))
    }

    // ---- the machine

    /// In GB; 0 when the system does not say it.
    #[allow(clippy::unnecessary_cast)] // the types differ between systems
    pub fn free_disk(dir: &Path) -> u64 {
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

    /// In bytes.
    pub fn memory() -> u64 {
        // SAFETY: only two numbers of the system.
        let (pages, size) = unsafe { (libc::sysconf(libc::_SC_PHYS_PAGES), libc::sysconf(libc::_SC_PAGESIZE)) };
        u64::try_from(pages).unwrap_or(0).saturating_mul(u64::try_from(size).unwrap_or(0))
    }

    // ---- signals

    extern "C" fn on_signal(_: libc::c_int) {
        crate::util::signal_came();
    }

    /// Reading from the terminal ends when one comes (no SA_RESTART).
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

    // ---- the terminal

    /// Columns and rows of the terminal; (0, 0) when it does not say them.
    pub fn size() -> (usize, usize) {
        // SAFETY: the call fills the struct or fails.
        unsafe {
            let mut s: libc::winsize = std::mem::zeroed();
            if libc::ioctl(1, libc::TIOCGWINSZ, &raw mut s) != 0 {
                (0, 0)
            } else {
                (usize::from(s.ws_col), usize::from(s.ws_row))
            }
        }
    }

    /// One line without its end. None: the input is closed, or a signal came.
    pub fn read_line() -> Option<String> {
        let mut all = Vec::new();
        loop {
            let mut b = [0u8; 1];
            // SAFETY: one byte into a buffer of one byte. `read` comes back when a signal comes.
            let n = unsafe { libc::read(0, b.as_mut_ptr().cast(), 1) };
            match (n, b) {
                _ if crate::util::stopped() => return None,
                (1, [b'\n']) => break,
                (1, [c]) => all.push(c),
                (n, _) if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted => {}
                _ => return None,
            }
        }
        Some(String::from_utf8_lossy(&all).into_owned())
    }

    /// The terminal shows what is typed again when this ends, also after Ctrl-C.
    pub struct Hidden(libc::termios);

    impl Hidden {
        pub fn begin() -> Option<Hidden> {
            // SAFETY: plain calls on the open file 0; the struct is filled before it is used.
            unsafe {
                let mut t: libc::termios = std::mem::zeroed();
                if libc::tcgetattr(0, &raw mut t) != 0 {
                    return None;
                }
                let old = t;
                t.c_lflag &= !(libc::ECHO | libc::ECHOE | libc::ECHOK);
                t.c_lflag |= libc::ECHONL;
                // TCSAFLUSH also drops what was typed before the question.
                (libc::tcsetattr(0, libc::TCSAFLUSH, &raw const t) == 0).then_some(Hidden(old))
            }
        }
    }

    impl Drop for Hidden {
        fn drop(&mut self) {
            // SAFETY: gives back the settings that `begin` read.
            unsafe { libc::tcsetattr(0, libc::TCSAFLUSH, &raw const self.0) };
        }
    }
}

/// homebase writes no secret on Windows: the commands that do so do not run there (see `main`).
/// So the rights of files are what the folder gives them.
#[cfg(windows)]
mod here {
    use std::fs::{File, Metadata, OpenOptions};
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_OPERATION_ABORTED, HANDLE};
    use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, ReadFile};
    use windows_sys::Win32::System::Console::{
        GetConsoleMode, GetConsoleScreenBufferInfo, GetStdHandle, ReadConsoleW, SetConsoleCtrlHandler,
        CONSOLE_SCREEN_BUFFER_INFO, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    pub const EXE: &str = ".exe";

    fn folder(name: &str) -> Option<PathBuf> {
        std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
    }

    /// As coor does it: HOME, which a shell of MSYS2 sets, else the folder of the user.
    pub fn home() -> Option<PathBuf> {
        folder("HOME").or_else(|| folder("USERPROFILE"))
    }

    /// cargo does not look at HOME.
    pub fn cargo_home(home: &Path) -> PathBuf {
        folder("USERPROFILE").unwrap_or_else(|| home.into()).join(".cargo")
    }

    pub fn is_root() -> bool {
        false
    }

    pub fn user_name() -> Option<String> {
        std::env::var("USERNAME").ok()
    }

    // ---- files

    pub fn mode(_: &Metadata) -> u32 {
        0o644
    }

    /// Not known, so not promised.
    pub fn private(_: &Metadata) -> bool {
        false
    }

    pub fn can_run(m: &Metadata) -> bool {
        m.is_file()
    }

    pub fn create_private(file: &Path, _: u32) -> std::io::Result<File> {
        OpenOptions::new().write(true).create_new(true).open(file)
    }

    pub fn set_mode(_: &File, _: u32) -> std::io::Result<()> {
        Ok(())
    }

    pub fn create_private_dir(dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir(dir)
    }

    pub fn make_dir_private(_: &Path) -> std::io::Result<()> {
        Err(std::io::Error::other("homebase cannot do that on Windows"))
    }

    // ---- the machine

    pub fn free_disk(dir: &Path) -> u64 {
        let path: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut free = 0u64;
        // SAFETY: the path ends with a zero; the call fills one number, the others are not asked for.
        let ok =
            unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &raw mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
        if ok == 0 {
            0
        } else {
            free >> 30
        }
    }

    pub fn memory() -> u64 {
        // SAFETY: a plain C struct that has its own size in it, as the call wants.
        unsafe {
            let mut s: MEMORYSTATUSEX = std::mem::zeroed();
            s.dwLength = u32::try_from(size_of::<MEMORYSTATUSEX>()).unwrap_or(0);
            if GlobalMemoryStatusEx(&raw mut s) == 0 {
                0
            } else {
                s.ullTotalPhys
            }
        }
    }

    // ---- signals

    unsafe extern "system" fn on_signal(_: u32) -> windows_sys::core::BOOL {
        crate::util::signal_came();
        1
    }

    pub fn catch_signals() {
        // SAFETY: the handler only stores into an atomic. It runs in a thread of its own.
        unsafe { SetConsoleCtrlHandler(Some(on_signal), 1) };
    }

    // ---- the terminal

    pub fn size() -> (usize, usize) {
        // SAFETY: the call fills the struct or fails.
        let w = unsafe {
            let mut s: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
            if GetConsoleScreenBufferInfo(GetStdHandle(STD_OUTPUT_HANDLE), &raw mut s) == 0 {
                return (0, 0);
            }
            s.srWindow
        };
        let n = |from: i16, to: i16| usize::try_from(i32::from(to) - i32::from(from) + 1).unwrap_or(0);
        (n(w.Left, w.Right), n(w.Top, w.Bottom))
    }

    /// A console gives UTF-16; a pipe, which is also an old terminal of MSYS2, gives bytes.
    pub fn read_line() -> Option<String> {
        // SAFETY: plain calls that give a handle, and a number for a console.
        let (input, console) = unsafe {
            let h = GetStdHandle(STD_INPUT_HANDLE);
            let mut mode = 0;
            (h, GetConsoleMode(h, &raw mut mode) != 0)
        };
        if console {
            let units = until_newline(|| unit(input))?;
            return Some(String::from_utf16_lossy(&units));
        }
        let bytes = until_newline(|| byte(input))?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn until_newline<T: PartialEq + From<u8>>(mut next: impl FnMut() -> Option<T>) -> Option<Vec<T>> {
        let mut all = Vec::new();
        loop {
            let c = next();
            if crate::util::stopped() {
                return None;
            }
            match c? {
                c if c == T::from(b'\n') => return Some(all),
                c => all.push(c),
            }
        }
    }

    fn unit(input: HANDLE) -> Option<u16> {
        let (mut c, mut n) = (0u16, 0u32);
        // SAFETY: one unit into a buffer of one unit. The console keeps the rest of the line.
        let (ok, why) = unsafe {
            let ok = ReadConsoleW(input, (&raw mut c).cast(), 1, &raw mut n, std::ptr::null());
            (ok, GetLastError())
        };
        if n == 0 && why == ERROR_OPERATION_ABORTED {
            // Ctrl-C. The thread of the handler may be a moment later than this.
            crate::util::signal_came();
        }
        (ok != 0 && n == 1).then_some(c)
    }

    fn byte(input: HANDLE) -> Option<u8> {
        let (mut c, mut n) = (0u8, 0u32);
        // SAFETY: one byte into a buffer of one byte.
        let ok = unsafe { ReadFile(input, &raw mut c, 1, &raw mut n, std::ptr::null_mut()) };
        (ok != 0 && n == 1).then_some(c)
    }

    /// No question for a secret on Windows yet.
    pub struct Hidden;

    impl Hidden {
        pub fn begin() -> Option<Hidden> {
            None
        }
    }
}
