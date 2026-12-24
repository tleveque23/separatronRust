//! Runs a command line tool, streams its stdout lines, and keeps the end of its
//! stderr for error messages. Cancelling stops the tool and the processes it started.
//!
//! On Linux and macOS the tool gets its own process group: cancelling sends SIGTERM
//! to the group (the separation worker stops its step then), and SIGKILL if it is
//! still there after a few seconds. On Windows the tool and its children are ended
//! with `taskkill /T`, and no console window opens for them.

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Child;
use tokio_util::sync::CancellationToken;

/// How long a cancelled tool has to stop before it is killed.
const GRACE: Duration = Duration::from_secs(5);
/// How much of stderr is kept.
const TAIL_BYTES: usize = 4096;

/// A tool to run.
#[derive(Debug, Clone, Default)]
pub struct Command {
    pub program: PathBuf,
    pub arguments: Vec<OsString>,
    /// Added to the app's own environment.
    pub environment: Vec<(OsString, OsString)>,
    /// Written to stdin, which is then closed. `None`: no stdin.
    pub input: Option<Vec<u8>>,
}

impl Command {
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self { program: program.into(), ..Self::default() }
    }

    pub fn args<I, S>(mut self, arguments: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.arguments.extend(arguments.into_iter().map(Into::into));
        self
    }

    pub fn env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.environment.push((key.into(), value.into()));
        self
    }

    pub fn input(mut self, input: Vec<u8>) -> Self {
        self.input = Some(input);
        self
    }
}

/// How a tool ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessOutput {
    /// The exit code. `None` when a signal ended it.
    pub code: Option<i32>,
    /// The last lines the tool wrote to stderr.
    pub error_tail: String,
}

impl ProcessOutput {
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }
}

#[derive(Debug)]
pub enum RunError {
    /// The tool can't be started (missing, not executable).
    Spawn(std::io::Error),
    Io(std::io::Error),
    Cancelled,
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunError::Spawn(error) => write!(f, "The tool can’t be started: {error}"),
            RunError::Io(error) => write!(f, "The tool can’t be read: {error}"),
            RunError::Cancelled => write!(f, "Cancelled"),
        }
    }
}

impl std::error::Error for RunError {}

/// Tools still running, stopped when the app quits.
static RUNNING: Mutex<Option<HashSet<u32>>> = Mutex::new(None);

struct Registration(Option<u32>);

impl Registration {
    fn new(pid: Option<u32>) -> Self {
        if let Some(pid) = pid {
            RUNNING.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::new).insert(pid);
        }
        Self(pid)
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        if let (Some(pid), Some(set)) = (self.0, RUNNING.lock().unwrap_or_else(|e| e.into_inner()).as_mut()) {
            set.remove(&pid);
        }
    }
}

/// Stops every running tool, without waiting. Call it when the app quits.
pub fn terminate_all() {
    let pids: Vec<u32> = RUNNING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|set| set.iter().copied().collect())
        .unwrap_or_default();
    for pid in pids {
        signal_stop_sync(pid);
    }
}

/// Runs the tool to its end, calling `on_line` for each stdout line, in order.
/// When `cancel` fires, stops the tool and returns `RunError::Cancelled`.
pub async fn run(
    command: &Command,
    mut on_line: impl FnMut(&str) + Send,
    cancel: &CancellationToken,
) -> Result<ProcessOutput, RunError> {
    if cancel.is_cancelled() {
        return Err(RunError::Cancelled);
    }
    let mut process = tokio::process::Command::new(&command.program);
    process
        .args(&command.arguments)
        .envs(command.environment.iter().map(|(key, value)| (key, value)))
        .stdin(if command.input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    process.process_group(0);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        process.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = process.spawn().map_err(RunError::Spawn)?;
    let _registration = Registration::new(child.id());

    let writer = match (command.input.clone(), child.stdin.take()) {
        (Some(input), Some(mut stdin)) => Some(tokio::spawn(async move {
            // A tool that stops early closes its stdin: that is not an error here.
            let _ = stdin.write_all(&input).await;
            let _ = stdin.shutdown().await;
        })),
        _ => None,
    };

    let tail = Arc::new(Mutex::new(Vec::<u8>::new()));
    let reader = child.stderr.take().map(|mut stderr| {
        let tail = Arc::clone(&tail);
        tokio::spawn(async move {
            let mut buffer = [0u8; 4096];
            while let Ok(count) = stderr.read(&mut buffer).await {
                if count == 0 {
                    break;
                }
                let mut kept = tail.lock().unwrap_or_else(|e| e.into_inner());
                kept.extend_from_slice(&buffer[..count]);
                if kept.len() > TAIL_BYTES {
                    let excess = kept.len() - TAIL_BYTES;
                    kept.drain(..excess);
                }
            }
        })
    });

    let stdout = child.stdout.take().expect("stdout is piped");
    let mut lines = BufReader::new(stdout);
    let mut line = Vec::new();
    const MAX_LINE_BYTES: usize = 1024 * 1024;
    loop {
        line.clear();
        let read = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                stop(&mut child).await;
                if let Some(writer) = writer { writer.abort(); }
                if let Some(reader) = reader { reader.abort(); }
                return Err(RunError::Cancelled);
            }
            read = read_bounded_line(&mut lines, &mut line, MAX_LINE_BYTES) => read,
        };
        match read {
            Ok(0) => break,
            Ok(_) => {
                let text = String::from_utf8_lossy(&line);
                on_line(text.trim_end_matches(['\n', '\r']));
            }
            Err(error) => {
                stop(&mut child).await;
                if let Some(writer) = writer {
                    writer.abort();
                }
                if let Some(reader) = reader {
                    reader.abort();
                }
                return Err(RunError::Io(error));
            }
        }
    }

    let status = tokio::select! {
        biased;
        _ = cancel.cancelled() => {
            stop(&mut child).await;
            if let Some(writer) = writer { writer.abort(); }
            if let Some(reader) = reader { reader.abort(); }
            return Err(RunError::Cancelled);
        }
        status = child.wait() => status.map_err(RunError::Io)?,
    };
    if let Some(writer) = writer {
        let _ = writer.await;
    }
    if let Some(reader) = reader {
        // A grandchild that kept stderr open must not hold the result back.
        let _ = tokio::time::timeout(Duration::from_secs(2), reader).await;
    }
    let error_tail = String::from_utf8_lossy(&tail.lock().unwrap_or_else(|e| e.into_inner())).trim().to_owned();
    Ok(ProcessOutput { code: status.code(), error_tail })
}

async fn read_bounded_line<R: tokio::io::AsyncBufRead + Unpin>(
    reader: &mut R,
    out: &mut Vec<u8>,
    max_bytes: usize,
) -> std::io::Result<usize> {
    let mut total = 0usize;
    loop {
        let buf = reader.fill_buf().await?;
        if buf.is_empty() {
            return Ok(total);
        }
        let (consume, done) = match buf.iter().position(|&b| b == b'\n') {
            Some(pos) => (pos + 1, true),
            None => (buf.len(), false),
        };
        let room = max_bytes.saturating_sub(out.len());
        let copy = consume.min(room);
        if copy > 0 {
            out.extend_from_slice(&buf[..copy]);
        }
        reader.consume(consume);
        total += consume;
        if done {
            return Ok(total);
        }
    }
}

/// Asks the tool and its children to stop, then kills them after the grace time.
async fn stop(child: &mut Child) {
    let Some(pid) = child.id() else { return };
    signal_stop(pid).await;
    if tokio::time::timeout(GRACE, child.wait()).await.is_err() {
        signal_kill(pid).await;
        let _ = child.kill().await;
    }
}

#[cfg(unix)]
fn signal_stop_sync(pid: u32) {
    let Ok(pgid) = libc::pid_t::try_from(pid) else { return };
    if pgid <= 0 {
        return;
    }
    // SAFETY: kill only sends a signal; a negative pid names the tool's process group.
    unsafe {
        libc::kill(-pgid, libc::SIGTERM);
    }
}

#[cfg(unix)]
async fn signal_stop(pid: u32) {
    signal_stop_sync(pid);
}

#[cfg(unix)]
async fn signal_kill(pid: u32) {
    let Ok(pgid) = libc::pid_t::try_from(pid) else { return };
    if pgid <= 0 {
        return;
    }
    // SAFETY: as above.
    unsafe {
        libc::kill(-pgid, libc::SIGKILL);
    }
}

#[cfg(windows)]
fn signal_stop_sync(pid: u32) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

#[cfg(windows)]
async fn signal_stop(pid: u32) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // Windows has no SIGTERM: end the tool and every process it started asynchronously.
    let _ = tokio::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .await;
}

#[cfg(windows)]
async fn signal_kill(pid: u32) {
    signal_stop(pid).await;
}
