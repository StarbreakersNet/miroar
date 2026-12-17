//! Downloads with `curl`, shipped with macOS and with Windows 10 and later. The tools
//! are called by their full path: a `curl` or `tar` placed earlier in the PATH
//! (Git Bash's, for example) is never used instead.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::{Error, ErrorKind};

const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const PROGRESS_EVERY: Duration = Duration::from_millis(250);

pub fn system_tool(name: &str) -> PathBuf {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        PathBuf::from(root).join("System32").join(format!("{name}.exe"))
    } else {
        PathBuf::from("/usr/bin").join(name)
    }
}

/// Without a console window on Windows.
pub fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn curl(user_agent: &str) -> Command {
    let mut command = command(&system_tool("curl"));
    command.args(["-fsSL", "--proto", "=https", "--proto-redir", "=https"]);
    command.args(["--connect-timeout", "20", "--retry", "2", "-A", user_agent]);
    command
}

fn unreachable(error: std::io::Error) -> Error {
    Error::new(ErrorKind::Unreachable, format!("curl: {error}"))
}

/// Response body; a missing page (private repository or no release) gives `NotPublished`.
pub fn text(url: &str, user_agent: &str) -> Result<String, Error> {
    let output = curl(user_agent).arg(url).output().map_err(unreachable)?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let error = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let kind = if error.contains("404") { ErrorKind::NotPublished } else { ErrorKind::Unreachable };
    Err(Error::new(kind, error))
}

/// Writes `url` to `path`; `progress` regularly receives the number of bytes received.
pub fn file(url: &str, path: &Path, user_agent: &str, progress: impl Fn(u64)) -> Result<(), Error> {
    let mut child = curl(user_agent)
        .arg("-o")
        .arg(path)
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(unreachable)?;
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(unreachable)? {
            break status;
        }
        if started.elapsed() > DOWNLOAD_TIMEOUT {
            let _ = child.kill();
            return Err(Error::new(ErrorKind::DownloadFailed, "download timed out"));
        }
        progress(std::fs::metadata(path).map_or(0, |m| m.len()));
        std::thread::sleep(PROGRESS_EVERY);
    };
    if status.success() { Ok(()) } else { Err(Error::new(ErrorKind::DownloadFailed, format!("{url}: {status}"))) }
}
