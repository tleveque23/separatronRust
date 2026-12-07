//! A stand-in for the Python workers, for the engine's tests. The first argument
//! says what it does:
//!   echo     prints a step, a progress, and `done` with the length of stdin as seconds
//!   fail     writes a Python-like error on stderr and exits with code 2
//!   hang     prints a progress, then waits a minute
//!   family   starts `hang` as its child, prints the child's pid, then waits for it

use std::io::{Read, Write};
use std::time::Duration;

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    let mut out = std::io::stdout();
    match mode.as_str() {
        "echo" => {
            let mut input = String::new();
            std::io::stdin().read_to_string(&mut input).expect("stdin");
            writeln!(out, "not an event").unwrap();
            writeln!(out, r#"{{"event":"step","index":0,"count":1,"model":"m.ckpt"}}"#).unwrap();
            writeln!(out, r#"{{"event":"progress","fraction":0.5}}"#).unwrap();
            writeln!(out, r#"{{"event":"done","seconds":{}}}"#, input.len()).unwrap();
        }
        "fail" => {
            eprintln!("  50%|#####     | 5/10 [00:01<00:01]");
            eprintln!("RuntimeError: CUDA out of memory");
            std::process::exit(2);
        }
        "hang" => {
            writeln!(out, r#"{{"event":"progress","fraction":0.5}}"#).unwrap();
            out.flush().unwrap();
            std::thread::sleep(Duration::from_secs(60));
        }
        "family" => {
            let exe = std::env::current_exe().expect("own path");
            let mut child =
                std::process::Command::new(exe).arg("hang").stdout(std::process::Stdio::null()).spawn().expect("child");
            writeln!(out, "{}", child.id()).unwrap();
            out.flush().unwrap();
            let _ = child.wait();
        }
        _ => std::process::exit(64),
    }
}
