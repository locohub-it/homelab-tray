//! Opening a command in the user's terminal, per OS. The argv building is pure (and tested for
//! every OS); only `run` touches the system.

use crate::ssh;
use serde::Serialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Linux,
}

pub fn current_os() -> Os {
    if cfg!(target_os = "macos") {
        Os::Mac
    } else if cfg!(windows) {
        Os::Windows
    } else {
        Os::Linux
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TerminalInfo {
    pub id: String,
    pub name: String,
}

/// What to run inside the terminal.
#[derive(Debug, Clone, PartialEq)]
pub enum Job {
    /// an argv such as ["ssh", "-t", "root@host"]
    Command(Vec<String>),
    /// create ~/.ssh/id_ed25519 if missing and copy the public key to user@host
    KeySetup { user: String, host: String },
}

/// A process to start.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Launch {
    pub program: String,
    pub args: Vec<String>,
    /// Windows only: appended unquoted to the command line (cmd.exe /K ...).
    pub raw_tail: Option<String>,
    /// Windows only: the program is a console app and needs its own window.
    pub new_console: bool,
}

/// (id, display name). macOS ids are bundle identifiers (same as the old macOS app stored);
/// Windows ids are "wt" / "powershell" / "cmd"; Linux ids are the executable names.
pub fn known(os: Os) -> Vec<(&'static str, &'static str)> {
    match os {
        Os::Mac => vec![
            ("com.apple.Terminal", "Terminal"),
            ("com.googlecode.iterm2", "iTerm"),
            ("com.mitchellh.ghostty", "Ghostty"),
            ("dev.warp.Warp-Stable", "Warp"),
        ],
        Os::Windows => vec![("wt", "Windows Terminal"), ("powershell", "PowerShell"), ("cmd", "Command Prompt")],
        Os::Linux => vec![
            ("x-terminal-emulator", "Default terminal (x-terminal-emulator)"),
            ("gnome-terminal", "GNOME Terminal"),
            ("konsole", "Konsole"),
            ("xfce4-terminal", "Xfce Terminal"),
            ("kitty", "kitty"),
            ("alacritty", "Alacritty"),
            ("wezterm", "WezTerm"),
            ("xterm", "xterm"),
        ],
    }
}

pub fn find_in_path(name: &str) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    for extra in ["/usr/local/bin", "/usr/bin", "/bin", "/snap/bin", "/opt/homebrew/bin"] {
        dirs.push(PathBuf::from(extra));
    }
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join(".local/bin"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local).join("Microsoft/WindowsApps"));
    }
    dirs.into_iter().map(|d| d.join(name)).find(|p| p.is_file())
}

fn mac_app_exists(app: &str) -> bool {
    let mut candidates = vec![PathBuf::from("/Applications").join(app), PathBuf::from("/System/Applications/Utilities").join(app)];
    if let Some(home) = std::env::var_os("HOME") {
        candidates.push(PathBuf::from(home).join("Applications").join(app));
    }
    candidates.iter().any(|p| p.exists())
}

fn installed(os: Os, id: &str) -> bool {
    match os {
        Os::Mac => match id {
            "com.apple.Terminal" => mac_app_exists("Terminal.app"),
            "com.googlecode.iterm2" => mac_app_exists("iTerm.app"),
            "com.mitchellh.ghostty" => mac_app_exists("Ghostty.app"),
            "dev.warp.Warp-Stable" => mac_app_exists("Warp.app"),
            _ => false,
        },
        Os::Windows => match id {
            "wt" => find_in_path("wt.exe").is_some(),
            _ => true, // PowerShell and cmd ship with Windows
        },
        Os::Linux => find_in_path(id).is_some(),
    }
}

/// Installed terminals of the running OS.
pub fn list_terminals() -> Vec<TerminalInfo> {
    let os = current_os();
    known(os)
        .into_iter()
        .filter(|(id, _)| installed(os, id))
        .map(|(id, name)| TerminalInfo { id: id.into(), name: name.into() })
        .collect()
}

/// The configured terminal if it is installed, else the first installed one.
pub fn pick(configured: &str, available: &[TerminalInfo]) -> Option<String> {
    available.iter().find(|t| t.id == configured).or(available.first()).map(|t| t.id.clone())
}

// ---- scripts ---------------------------------------------------------------------------------

/// The shell line for a job (POSIX).
fn job_sh(job: &Job) -> Option<String> {
    match job {
        Job::Command(argv) => Some(ssh::render_sh(argv)),
        Job::KeySetup { user, host } => ssh::key_setup_sh(user, host),
    }
}

/// Wraps a job line: waits for Enter when the command failed (so an error stays readable).
pub fn sh_body(job: &Job) -> Option<String> {
    let line = job_sh(job)?;
    Some(format!("{line} || {{ printf 'Press Enter to close'; read _; }}"))
}

/// Content of the temporary .command script used on macOS.
pub fn mac_script(job: &Job) -> Option<String> {
    Some(format!("#!/bin/sh\nrm -f \"$0\"\n{}\n", sh_body(job)?))
}

fn ps_script(job: &Job) -> Option<String> {
    match job {
        Job::Command(argv) => Some(ssh::render_ps(argv)),
        Job::KeySetup { user, host } => ssh::key_setup_ps(user, host),
    }
}

/// UTF-16LE + base64, the format of `powershell -EncodedCommand` (avoids all quoting problems).
pub fn encode_ps(script: &str) -> String {
    let mut bytes = Vec::with_capacity(script.len() * 2);
    for u in script.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    base64(&bytes)
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// The process that opens `job` in terminal `id` on `os`. `mac_script_path` is the already written
/// temporary script (macOS only).
pub fn build_launch(os: Os, id: &str, job: &Job, mac_script_path: &str) -> Result<Launch, String> {
    match os {
        Os::Mac => {
            if id == "com.mitchellh.ghostty" {
                return Ok(Launch {
                    program: "/usr/bin/open".into(),
                    args: ["-na", "Ghostty", "--args", "-e", mac_script_path].map(String::from).to_vec(),
                    ..Default::default()
                });
            }
            Ok(Launch {
                program: "/usr/bin/open".into(),
                args: ["-b", id, mac_script_path].map(String::from).to_vec(),
                ..Default::default()
            })
        }
        Os::Windows => {
            let ps = encode_ps(&ps_script(job).ok_or("invalid SSH target")?);
            // System programs by full path (%SystemRoot%\System32), never looked up in the current folder / PATH.
            let powershell = ps_exe();
            match id {
                "wt" => Ok(Launch {
                    program: "wt.exe".into(),
                    args: [powershell.as_str(), "-NoExit", "-NoProfile", "-EncodedCommand", &ps].map(String::from).to_vec(),
                    ..Default::default()
                }),
                "cmd" => {
                    let tail = match job {
                        Job::Command(argv) => format!("/K {}", ssh::render_cmd(argv)),
                        Job::KeySetup { .. } => format!("/K {powershell} -NoProfile -EncodedCommand {ps}"),
                    };
                    Ok(Launch { program: crate::http::system32("cmd.exe"), raw_tail: Some(tail), new_console: true, ..Default::default() })
                }
                _ => Ok(Launch {
                    program: powershell,
                    args: ["-NoExit", "-NoProfile", "-EncodedCommand", &ps].map(String::from).to_vec(),
                    new_console: true,
                    ..Default::default()
                }),
            }
        }
        Os::Linux => {
            let body = sh_body(job).ok_or("invalid SSH target")?;
            let sh: Vec<String> = vec!["sh".into(), "-c".into(), body];
            let (flag, prefix): (Vec<&str>, Vec<&str>) = match id {
                "gnome-terminal" => (vec!["--"], vec![]),
                "xfce4-terminal" => (vec!["-x"], vec![]),
                "kitty" => (vec![], vec![]),
                "wezterm" => (vec!["--"], vec!["start"]),
                _ => (vec!["-e"], vec![]), // x-terminal-emulator, konsole, alacritty, xterm
            };
            if !known(Os::Linux).iter().any(|(k, _)| *k == id) {
                return Err(format!("unknown terminal: {id}"));
            }
            let mut args: Vec<String> = prefix.iter().map(|s| s.to_string()).collect();
            args.extend(flag.iter().map(|s| s.to_string()));
            args.extend(sh);
            Ok(Launch { program: id.into(), args, ..Default::default() })
        }
    }
}

/// Full path of Windows PowerShell.
fn ps_exe() -> String {
    crate::http::system32(r"WindowsPowerShell\v1.0\powershell.exe")
}

/// Opens `job` in the terminal configured in `terminal_app` (or the first installed one).
pub fn run(terminal_app: &str, job: &Job) -> Result<(), String> {
    let os = current_os();
    let avail = list_terminals();
    let id = pick(terminal_app, &avail).ok_or("no supported terminal found")?;
    let mut script_path = String::new();
    if os == Os::Mac {
        let body = mac_script(job).ok_or("invalid SSH target")?;
        let name = format!(
            "homelabtray-{}-{}.command",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
        );
        let path = std::env::temp_dir().join(name);
        // never write into an existing file / link: remove a stale one, then create exclusively
        let _ = std::fs::remove_file(&path);
        write_new_private(&path, body.as_bytes()).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
        }
        script_path = path.to_string_lossy().into_owned();
    }
    let launch = build_launch(os, &id, job, &script_path)?;
    spawn(&launch)
}

/// Creates a new file readable only by the owner; fails if the path already exists (`create_new`).
fn write_new_private(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(path)?.write_all(data)
}

fn spawn(l: &Launch) -> Result<(), String> {
    let mut cmd = std::process::Command::new(&l.program);
    cmd.args(&l.args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if let Some(tail) = &l.raw_tail {
            cmd.raw_arg(tail);
        }
        if l.new_console {
            cmd.creation_flags(0x0000_0010); // CREATE_NEW_CONSOLE
        }
    }
    #[cfg(not(windows))]
    let _ = (&l.raw_tail, l.new_console);
    cmd.spawn().map(|_| ()).map_err(|e| format!("{}: {e}", l.program))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job() -> Job {
        Job::Command(ssh::lxc_argv("root", "10.0.0.5", 101, true).unwrap())
    }

    #[test]
    fn base64_known_values() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        // "a" in UTF-16LE is 61 00
        assert_eq!(encode_ps("a"), "YQA=");
    }

    #[test]
    fn mac_launch() {
        let l = build_launch(Os::Mac, "com.googlecode.iterm2", &job(), "/tmp/x.command").unwrap();
        assert_eq!(l.program, "/usr/bin/open");
        assert_eq!(l.args, ["-b", "com.googlecode.iterm2", "/tmp/x.command"]);
        let g = build_launch(Os::Mac, "com.mitchellh.ghostty", &job(), "/tmp/x.command").unwrap();
        assert_eq!(g.args, ["-na", "Ghostty", "--args", "-e", "/tmp/x.command"]);
        let script = mac_script(&job()).unwrap();
        assert!(script.starts_with("#!/bin/sh\n") && script.contains("ssh -t root@10.0.0.5 pct enter 101 || {"));
    }

    #[test]
    fn windows_launch() {
        let ps_path = ps_exe();
        assert!(ps_path.ends_with(r"\System32\WindowsPowerShell\v1.0\powershell.exe"));
        let wt = build_launch(Os::Windows, "wt", &job(), "").unwrap();
        assert_eq!(wt.program, "wt.exe", "Windows Terminal lives in the user's WindowsApps: by name");
        assert_eq!(&wt.args[..4], [ps_path.as_str(), "-NoExit", "-NoProfile", "-EncodedCommand"]);
        let cmd = build_launch(Os::Windows, "cmd", &job(), "").unwrap();
        assert_eq!(cmd.program, crate::http::system32("cmd.exe"));
        assert!(cmd.program.ends_with(r"\System32\cmd.exe"));
        assert_eq!(cmd.raw_tail.as_deref(), Some("/K ssh -t root@10.0.0.5 pct enter 101"));
        assert!(cmd.new_console);
        let ps = build_launch(Os::Windows, "powershell", &Job::KeySetup { user: "root".into(), host: "10.0.0.5".into() }, "").unwrap();
        assert_eq!(ps.program, ps_path);
        assert!(ps.new_console && ps.args.contains(&"-EncodedCommand".to_string()));
    }

    #[test]
    fn script_file_is_created_exclusively() {
        let p = std::env::temp_dir().join(format!("homelabtray-test-new-{}", std::process::id()));
        let _ = std::fs::remove_file(&p);
        write_new_private(&p, b"one").unwrap();
        assert!(write_new_private(&p, b"two").is_err(), "an existing file is never reused");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "one");
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn linux_launch_flags() {
        let j = job();
        let body = sh_body(&j).unwrap();
        let check = |id: &str, head: &[&str]| {
            let l = build_launch(Os::Linux, id, &j, "").unwrap();
            assert_eq!(l.program, id);
            let mut expect: Vec<String> = head.iter().map(|s| s.to_string()).collect();
            expect.extend(["sh".into(), "-c".into(), body.clone()]);
            assert_eq!(l.args, expect, "{id}");
        };
        check("gnome-terminal", &["--"]);
        check("konsole", &["-e"]);
        check("xfce4-terminal", &["-x"]);
        check("kitty", &[]);
        check("alacritty", &["-e"]);
        check("wezterm", &["start", "--"]);
        check("xterm", &["-e"]);
        check("x-terminal-emulator", &["-e"]);
        assert!(build_launch(Os::Linux, "evil; rm", &j, "").is_err());
    }

    #[test]
    fn picks_configured_or_first() {
        let a = vec![
            TerminalInfo { id: "a".into(), name: "A".into() },
            TerminalInfo { id: "b".into(), name: "B".into() },
        ];
        assert_eq!(pick("b", &a).as_deref(), Some("b"));
        assert_eq!(pick("zzz", &a).as_deref(), Some("a"));
        assert_eq!(pick("", &a).as_deref(), Some("a"));
        assert_eq!(pick("a", &[]), None);
    }
}
