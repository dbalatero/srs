use crate::Card;
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;

const OUTPUT_LIMIT: usize = 32 * 1024;

struct Output {
    status: ExitStatus,
    log: String,
}

fn runner_error(message: impl std::fmt::Display) -> String {
    format!("Runner: {message}")
}

fn read_pipe(mut pipe: impl Read, sender: mpsc::SyncSender<Vec<u8>>) {
    let mut buf = [0; 2048];
    while let Ok(n) = pipe.read(&mut buf) {
        if n == 0 || sender.send(buf[..n].to_vec()).is_err() {
            break;
        }
    }
}

fn run(
    mut command: Command,
    dir: &Path,
    cancel: &AtomicBool,
    seconds: u64,
) -> Result<Output, String> {
    if cancel.load(Ordering::Relaxed) {
        return Err(runner_error("cancelled"));
    }
    command
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let program = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .spawn()
        .map_err(|e| runner_error(format!("could not start {program}: {e}")))?;
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    let (tx, rx) = mpsc::sync_channel(8);
    let tx2 = tx.clone();
    thread::spawn(move || read_pipe(out, tx));
    thread::spawn(move || read_pipe(err, tx2));
    let mut buf = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let mut eof = false;
    let failure = loop {
        if cancel.load(Ordering::Relaxed) {
            break "cancelled";
        }
        if Instant::now() >= deadline {
            break "time limit reached";
        }
        if !eof {
            match rx.recv_timeout(Duration::from_millis(8)) {
                Ok(bytes) => {
                    if buf.len() + bytes.len() > OUTPUT_LIMIT {
                        break "output limit reached";
                    }
                    buf.extend(bytes);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => eof = true,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        } else {
            match child.try_wait() {
                Ok(Some(status)) => {
                    return Ok(Output {
                        status,
                        log: String::from_utf8_lossy(&buf).into_owned(),
                    });
                }
                Ok(None) => thread::sleep(Duration::from_millis(5)),
                Err(_) => break "could not wait for subprocess",
            }
        }
    };
    #[cfg(unix)]
    {
        // rustc can have a linker child, and submitted code can spawn subprocesses.
        let _ = Command::new("/bin/kill")
            .args(["-KILL", "--", &format!("-{}", child.id())])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
    Err(runner_error(failure))
}

fn cache_dir() -> Result<PathBuf, String> {
    let root = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".cache")))
        .ok_or_else(|| runner_error("set HOME or XDG_CACHE_HOME"))?;
    let dir = root.join("execute-rust").join("runner-v1");
    fs::create_dir_all(&dir).map_err(runner_error)?;
    Ok(dir)
}

fn rustc(args: &[&str], dir: &Path, cancel: &AtomicBool) -> Result<Output, String> {
    let mut cmd = Command::new("rustc");
    cmd.args(["--edition=2024", "--error-format=short", "-Awarnings"])
        .args(args);
    run(cmd, dir, cancel, 30)
}

fn reference_compiles(
    card: &Card,
    dir: &Path,
    cache: &Path,
    cancel: &AtomicBool,
) -> Result<bool, String> {
    static VERSION: OnceLock<String> = OnceLock::new();
    if VERSION.get().is_none() {
        let version = rustc(&["-vV"], dir, cancel)?;
        if !version.status.success() {
            return Err(runner_error(version.log));
        }
        let _ = VERSION.set(version.log);
    }
    let source = format!(
        "fn main() {{\n{}\nlet _ = {{\n{}\n}};\n}}",
        card.setup, card.code
    );
    let mut hash = DefaultHasher::new();
    (VERSION.get(), &source).hash(&mut hash);
    let path = cache.join(format!("{:016x}.reference", hash.finish()));
    if let Ok(saved) = fs::read_to_string(&path) {
        match saved.as_str() {
            "ok" => return Ok(true),
            "compile-error" => return Ok(false),
            _ => {}
        }
    }
    fs::write(dir.join("reference.rs"), source).map_err(runner_error)?;
    let out = rustc(&["--emit=metadata", "reference.rs"], dir, cancel)?;
    let compiled = out.status.success();
    if !compiled
        && !(out.status.code() == Some(1)
            && out.log.contains("reference.rs:")
            && out.log.contains("error"))
    {
        return Err(runner_error(out.log));
    }
    let mut entry = tempfile::NamedTempFile::new_in(cache).map_err(runner_error)?;
    std::io::Write::write_all(&mut entry, if compiled { b"ok" } else { b"compile-error" })
        .map_err(runner_error)?;
    entry.persist(path).map_err(runner_error)?;
    Ok(compiled)
}

fn feedback(out: Output, file: &str, answer_start: usize, lines: usize) -> String {
    out.log
        .lines()
        .map(|line| {
            if let Some((number, rest)) = line
                .strip_prefix(file)
                .and_then(|s| s.strip_prefix(':'))
                .and_then(|s| s.split_once(':'))
                && let Ok(n) = number.parse::<usize>()
                && (answer_start..answer_start + lines).contains(&n)
            {
                return format!("answer:{}:{rest}", n - answer_start + 1);
            }
            line.to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn rust_grade(
    card: &Card,
    answer: &str,
    predict_error: bool,
    dir: &Path,
    cache: &Path,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let repair = card.kind == "repair";
    if !repair {
        let compiles = reference_compiles(card, dir, cache, cancel)?;
        if compiles == card.compile_error {
            return Err(runner_error(
                "reference compilation disagrees with the course",
            ));
        }
        if predict_error {
            return if compiles {
                Err("This example compiles. Predict its value.".into())
            } else {
                Ok(())
            };
        }
        if !compiles {
            return Err("This example has no value. Try “Doesn’t compile”.".into());
        }
    } else if predict_error {
        return Err("Edit the starter to pass its checks.".into());
    }

    let marker = "execute-rust:checks-complete";
    let compile = |prefix: String, suffix: String| -> Result<(), String> {
        let start = prefix.lines().count() + 1;
        fs::write(dir.join("exercise.rs"), format!("{prefix}{answer}{suffix}"))
            .map_err(runner_error)?;
        let out = rustc(&["exercise.rs", "-o", "exercise"], dir, cancel)?;
        if out.status.success() {
            Ok(())
        } else {
            Err(feedback(out, "exercise.rs", start, answer.lines().count()))
        }
    };
    if repair {
        compile(
            format!("fn main() {{\n{}\n", card.setup),
            format!("\n{}\nprintln!(\"{marker}\");\n}}", card.check),
        )?;
    } else {
        // Evaluate setup twice from one lexical definition. Both branches share type
        // inference, including types declared inside the setup itself.
        let prefix = format!(
            "fn main() {{\nlet mut expected = None;\nfor first in [true, false] {{\n{}\nif first {{ expected = Some({{\n{}\n}}); }} else {{\nlet predicted = {{\n",
            card.setup, card.code
        );
        let suffix = format!(
            "\n}};\nassert_eq!(&predicted,expected.as_ref().unwrap(),\"left is your prediction; right is the expected value\");\nprintln!(\"{marker}\");\n}}\n}}\n}}"
        );
        if let Err(diagnostic) = compile(prefix, suffix) {
            if !diagnostic.contains("E0597") && !diagnostic.contains("E0716") {
                return Err(diagnostic);
            }
            // A view into setup must remain alive through the comparison. Nest the
            // second setup in its own scope so both sets of backing values survive.
            compile(
                format!(
                    "fn main() {{\n{}\nlet expected = {{\n{}\n}};\n{{\n{}\nif false {{ let _ = {{\n{}\n}}; return; }}\nlet predicted = {{\n",
                    card.setup, card.code, card.setup, card.code
                ),
                format!(
                    "\n}};\nassert_eq!(predicted,expected,\"left is your prediction; right is the expected value\");\nprintln!(\"{marker}\");\n}}\n}}"
                ),
            )?;
        }
    }
    let out = run(Command::new(dir.join("exercise")), dir, cancel, 4)?;
    completed(out, marker)
}

fn completed(out: Output, marker: &str) -> Result<(), String> {
    if out.status.success() && out.log.trim_end().ends_with(marker) {
        Ok(())
    } else if out.log.trim().is_empty() {
        Err("The program ended before completing its checks.".into())
    } else {
        Err(out.log.trim().to_owned())
    }
}

fn js_grade(
    card: &Card,
    answer: &str,
    predict_error: bool,
    dir: &Path,
    cancel: &AtomicBool,
) -> Result<(), String> {
    if predict_error || card.compile_error {
        return Err("Predict the JavaScript value or repair the code.".into());
    }
    let marker = "execute-rust:checks-complete";
    let header = "const assert = require('node:assert/strict');\n";
    let (prefix, suffix) = if card.kind == "repair" {
        (
            format!("{header}{}\n", card.setup),
            format!("\n{}\n", card.check),
        )
    } else {
        // Direct eval yields the JS completion value, including for multi-statement prompts.
        fs::write(dir.join("reference.txt"), &card.code).map_err(runner_error)?;
        (
            format!(
                "{header}const source = require('node:fs').readFileSync('reference.txt', 'utf8');\nconst expected = (() => {{\n{}\nreturn eval(source);\n}})();\nconst predicted = (() => {{\n{}\nreturn (\n",
                card.setup, card.setup
            ),
            "\n);\n})();\nassert.deepStrictEqual(predicted, expected);\n".into(),
        )
    };
    let source = format!("{prefix}{answer}{suffix}console.log('{marker}');\n");
    fs::write(dir.join("exercise.cjs"), source).map_err(runner_error)?;
    let mut cmd = Command::new("node");
    cmd.arg("exercise.cjs");
    let mut out = run(cmd, dir, cancel, 4)?;
    for n in 0..answer.lines().count() {
        let location = format!(
            "{}/exercise.cjs:{}",
            dir.display(),
            prefix.lines().count() + n + 1
        );
        // Node uses a bare line number for syntax errors and line:column in stack traces.
        for delimiter in [':', '\n'] {
            out.log = out.log.replace(
                &format!("{location}{delimiter}"),
                &format!("answer:{}{delimiter}", n + 1),
            );
        }
    }
    completed(out, marker)
}

pub fn grade(
    lang: &str,
    card: &Card,
    answer: &str,
    predict_error: bool,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let cache = cache_dir()?;
    let work = TempDir::new_in(&cache).map_err(runner_error)?;
    match lang {
        "rust" => rust_grade(card, answer, predict_error, work.path(), &cache, cancel),
        "js" | "javascript" => js_grade(card, answer, predict_error, work.path(), cancel),
        _ => Err(runner_error(format!("unknown language {lang}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rust(card: &Card, answer: &str, error: bool) -> Result<(), String> {
        let temp = TempDir::new().unwrap();
        rust_grade(
            card,
            answer,
            error,
            temp.path(),
            temp.path(),
            &AtomicBool::new(false),
        )
    }

    #[test]
    fn equivalent_expression_uses_independent_setup() {
        let card = Card {
            setup: "let mut values = vec![2];".into(),
            code: "values.push(4); values.len()".into(),
            ..Default::default()
        };
        assert!(rust(&card, "values.len() + 1", false).is_ok());
        assert!(rust(&card, "values.len()", false).is_err());
        assert!(
            rust(&card, "values.+", false)
                .unwrap_err()
                .contains("answer:1:")
        );
        assert!(rust(&card, "", true).is_err());
    }

    #[test]
    fn compile_error_is_verified_against_reference() {
        let card = Card {
            code: "let x = String::new(); let _y = x; x.len()".into(),
            compile_error: true,
            ..Default::default()
        };
        assert!(rust(&card, "", true).is_ok());
        assert!(rust(&card, "0", false).is_err());
    }

    #[test]
    fn setup_preserves_inference_local_types_and_borrowed_results() {
        for (setup, code, answer) in [
            ("let mut xs = Vec::new();", "xs.push(4); xs.len()", "1"),
            (
                "#[derive(Debug, PartialEq)] struct Token(u8);",
                "Token(2)",
                "Token(1 + 1)",
            ),
            (
                "let name = String::from(\"apple\");",
                "&name[1..]",
                "\"pple\"",
            ),
        ] {
            let card = Card {
                setup: setup.into(),
                code: code.into(),
                ..Default::default()
            };
            rust(&card, answer, false).unwrap();
        }
    }

    #[test]
    fn repair_must_reach_checks() {
        let card = Card {
            kind: "repair".into(),
            check: "assert_eq!(total, 3);".into(),
            ..Default::default()
        };
        assert!(rust(&card, "let total = 1+2;", false).is_ok());
        assert!(rust(&card, "let total = 1; return;", false).is_err());
    }

    #[test]
    fn cancellation_stops_running_submission() {
        let temp = TempDir::new().unwrap();
        let cancelled = AtomicBool::new(false);
        thread::scope(|s| {
            s.spawn(|| {
                thread::sleep(Duration::from_millis(50));
                cancelled.store(true, Ordering::Relaxed);
            });
            let mut command = Command::new("sh");
            command.args(["-c", "sleep 10"]);
            assert_eq!(
                run(command, temp.path(), &cancelled, 2).err().unwrap(),
                "Runner: cancelled"
            );
        });
    }

    #[test]
    fn bounds_execution_time_and_output() {
        let tmp = TempDir::new().unwrap();
        let cancel = AtomicBool::new(false);
        let mut sleep = Command::new("sleep");
        sleep.arg("5");
        assert_eq!(
            run(sleep, tmp.path(), &cancel, 1).err().unwrap(),
            "Runner: time limit reached"
        );
        let flood = Command::new("yes");
        assert_eq!(
            run(flood, tmp.path(), &cancel, 3).err().unwrap(),
            "Runner: output limit reached"
        );
    }

    #[test]
    fn javascript_compares_structural_values() {
        if Command::new("node").arg("--version").output().is_err() {
            return;
        }
        let temp = TempDir::new().unwrap();
        let card = Card {
            setup: "const xs = [2];".into(),
            code: "xs.push(4); xs".into(),
            ..Default::default()
        };
        assert!(
            js_grade(
                &card,
                "[xs[0], 2+2]",
                false,
                temp.path(),
                &AtomicBool::new(false)
            )
            .is_ok()
        );
        assert!(js_grade(&card, "xs", false, temp.path(), &AtomicBool::new(false)).is_err());
    }
}
