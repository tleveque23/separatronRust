//! The process runner, with a stand-in worker (`src/bin/fake_worker.rs`).

use separatron_engine::process::{Command, RunError, run};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

fn fake(mode: &str) -> Command {
    Command::new(env!("CARGO_BIN_EXE_separatron-fake-worker")).args([mode])
}

#[tokio::test]
async fn streams_the_lines_in_order_and_passes_stdin() {
    let mut lines = Vec::new();
    let command = fake("echo").input(b"12345".to_vec());
    let output = run(&command, |line| lines.push(line.to_owned()), &CancellationToken::new()).await.unwrap();
    assert!(output.success());
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0], "not an event");
    assert_eq!(lines[3], r#"{"event":"done","seconds":5}"#);
}

#[tokio::test]
async fn keeps_the_end_of_stderr_and_the_exit_code() {
    let output = run(&fake("fail"), |_| {}, &CancellationToken::new()).await.unwrap();
    assert_eq!(output.code, Some(2));
    assert!(!output.success());
    assert!(output.error_tail.ends_with("RuntimeError: CUDA out of memory"));
}

#[tokio::test]
async fn a_missing_tool_is_a_spawn_error() {
    let command = Command::new("/no/such/tool");
    assert!(matches!(run(&command, |_| {}, &CancellationToken::new()).await, Err(RunError::Spawn(_))));
}

#[tokio::test]
async fn cancelling_stops_the_tool_at_once() {
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    let started = Instant::now();
    let result = run(&fake("hang"), move |_| trigger.cancel(), &cancel).await;
    assert!(matches!(result, Err(RunError::Cancelled)));
    assert!(started.elapsed() < Duration::from_secs(4), "took {:?}", started.elapsed());
}

#[tokio::test]
async fn a_cancelled_token_runs_nothing() {
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert!(matches!(run(&fake("echo"), |_| {}, &cancel).await, Err(RunError::Cancelled)));
}

/// The separation worker runs each step in a child process: cancelling stops it too.
#[cfg(unix)]
#[tokio::test]
async fn cancelling_stops_the_children_too() {
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    let mut child = None;
    let result = run(
        &fake("family"),
        |line| {
            child = line.parse::<i32>().ok();
            trigger.cancel();
        },
        &cancel,
    )
    .await;
    assert!(matches!(result, Err(RunError::Cancelled)));
    let child = child.expect("the child's pid");
    // The child may take a moment to be reaped by init; it must not keep running.
    let mut alive = true;
    for _ in 0..50 {
        // SAFETY: signal 0 only checks that the process exists.
        let gone = unsafe { libc::kill(child, 0) } != 0;
        let zombie =
            std::fs::read_to_string(format!("/proc/{child}/stat")).map(|s| s.contains(") Z ")).unwrap_or(false);
        if gone || zombie {
            alive = false;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!alive, "the child {child} still runs");
}
