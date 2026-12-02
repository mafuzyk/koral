use std::path::PathBuf;
#[cfg(unix)]
use std::{
    collections::HashMap,
    io::{ErrorKind, Read, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Stdio},
    sync::Arc,
    time::{Duration, Instant},
};

#[cfg(unix)]
use alacritty_terminal::event::WindowSize;
#[cfg(unix)]
use alacritty_terminal::tty::{
    ChildEvent, EventedPty, EventedReadWrite, Options, Shell, new as new_pty,
};
#[cfg(unix)]
use koral::marks::{Mark, Piece, Scanner};
use koral::shell::{BASH_SCRIPT, FISH_SCRIPT, ZSH_SCRIPT, plan, prepare};
#[cfg(unix)]
use polling::{Event as PollEvent, Events, PollMode, Poller};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("koral-shell-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
#[cfg(unix)]
fn plan_covers_supported_and_passthrough_shells() {
    let dir = PathBuf::from("/run/user/1000/koral/shell-integration");
    let empty = |_: &str| None;

    let bash = plan("/usr/bin/bash", &empty, &dir);
    assert_eq!(
        bash.args,
        vec![
            "--rcfile",
            "/run/user/1000/koral/shell-integration/koral.bash"
        ]
    );
    assert!(bash.env.is_empty());

    let zsh_plain = plan("zsh", &empty, &dir);
    assert!(zsh_plain.args.is_empty());
    assert_eq!(
        zsh_plain.env,
        vec![
            (
                "ZDOTDIR".to_string(),
                "/run/user/1000/koral/shell-integration/zsh".to_string()
            ),
            ("KORAL_SHELL_INTEGRATION".to_string(), String::new())
        ]
    );

    let with_zdotdir = |key: &str| match key {
        "ZDOTDIR" => Some("/home/alice/.config/zsh".to_string()),
        _ => None,
    };
    let zsh_custom = plan("/bin/zsh", &with_zdotdir, &dir);
    assert_eq!(
        zsh_custom.env,
        vec![
            (
                "ZDOTDIR".to_string(),
                "/run/user/1000/koral/shell-integration/zsh".to_string()
            ),
            ("KORAL_SHELL_INTEGRATION".to_string(), String::new()),
            (
                "KORAL_ZSH_ZDOTDIR".to_string(),
                "/home/alice/.config/zsh".to_string()
            ),
        ]
    );

    let fish_plain = plan("/usr/bin/fish", &empty, &dir);
    assert!(fish_plain.args.is_empty());
    assert_eq!(
        fish_plain.env,
        vec![
            (
                "XDG_DATA_DIRS".to_string(),
                "/run/user/1000/koral/shell-integration/fish-data:/usr/local/share:/usr/share"
                    .to_string()
            ),
            ("KORAL_SHELL_INTEGRATION".to_string(), String::new())
        ]
    );

    let with_xdg = |key: &str| match key {
        "XDG_DATA_DIRS" => Some("/custom/share".to_string()),
        _ => None,
    };
    let fish_custom = plan("fish", &with_xdg, &dir);
    assert_eq!(
        fish_custom.env,
        vec![
            (
                "XDG_DATA_DIRS".to_string(),
                "/run/user/1000/koral/shell-integration/fish-data:/custom/share".to_string()
            ),
            ("KORAL_SHELL_INTEGRATION".to_string(), String::new())
        ]
    );

    assert!(plan("sharky", &empty, &dir).args.is_empty());
    assert!(plan("sharky", &empty, &dir).env.is_empty());
    assert!(plan("/bin/sh", &empty, &dir).args.is_empty());
    assert!(plan("/bin/sh", &empty, &dir).env.is_empty());
}

#[test]
fn prepare_writes_0700_dirs_and_is_idempotent() {
    let dir = scratch("prepare");
    prepare(&dir).unwrap();

    #[cfg(unix)]
    {
        let mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
    }
    assert_eq!(
        std::fs::read_to_string(dir.join("koral.bash")).unwrap(),
        BASH_SCRIPT
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("zsh/.zshenv")).unwrap(),
        ZSH_SCRIPT
    );
    assert_eq!(
        std::fs::read_to_string(
            dir.join("fish-data/fish/vendor_conf.d/koral-shell-integration.fish")
        )
        .unwrap(),
        FISH_SCRIPT
    );

    prepare(&dir).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("koral.bash")).unwrap(),
        BASH_SCRIPT
    );
}

#[test]
fn scripts_emit_expected_marks_without_modifying_user_files() {
    for (name, script) in [
        ("bash", BASH_SCRIPT),
        ("zsh", ZSH_SCRIPT),
        ("fish", FISH_SCRIPT),
    ] {
        assert!(
            !script.contains('\r'),
            "{name} integration must use LF on every checkout"
        );
        assert!(script.contains("133;A"), "{name} missing 133;A");
        assert!(script.contains("133;C"), "{name} missing 133;C");
        assert!(script.contains("133;D"), "{name} missing 133;D");
        assert!(script.contains("]7;"), "{name} missing OSC 7");
        assert!(!script.contains(">>"), "{name} contains append redirect");
        assert!(!script.contains("rm "), "{name} contains rm");
        assert!(!script.contains("$HOME/"), "{name} writes under $HOME");
    }
}

#[test]
#[cfg(unix)]
fn live_bash_integration_emits_prompt_command_status_and_cwd_marks() {
    let dir = scratch("live-bash");
    let home = dir.join("home");
    let runtime = dir.join("runtime");
    std::fs::create_dir_all(&home).unwrap();
    prepare(&runtime).unwrap();

    let rcfile = runtime.join("koral.bash");
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(r#"exec bash --rcfile "$1" -i 2>&1"#)
        .arg("sh")
        .arg(&rcfile)
        .env("HOME", &home)
        .env_remove("KORAL_SHELL_INTEGRATION")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn interactive bash");

    {
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(b"true\nfalse\n\ncd /tmp\nexit\n").unwrap();
    }
    let output = child.wait_with_output().unwrap();
    let mut scanner = Scanner::default();
    let mut marks = Vec::new();
    scanner.feed(&output.stdout, &mut |piece| {
        if let Piece::Mark(mark) = piece {
            marks.push(mark);
        }
    });

    let cmd_ends: Vec<Option<i32>> = marks
        .iter()
        .filter_map(|mark| match mark {
            Mark::CommandEnd(status) => Some(*status),
            _ => None,
        })
        .collect();
    assert_eq!(
        cmd_ends,
        vec![Some(0), Some(1), Some(0)],
        "marks: {marks:?}"
    );
    assert!(marks.contains(&Mark::PromptStart));
    assert!(marks.contains(&Mark::PromptEnd));
    for command in ["true", "false", "cd /tmp"] {
        assert!(
            marks.contains(&Mark::CommandStart(Some(command.into()))),
            "{marks:?}"
        );
    }
    assert!(marks.contains(&Mark::Cwd("/tmp".to_string())));

    // Check PromptStart is never duplicated consecutively without an intervening PromptEnd/Cwd.
    let mut seen_start = false;
    for mark in &marks {
        match mark {
            Mark::PromptStart => {
                assert!(!seen_start, "duplicate PromptStart: {marks:?}");
                seen_start = true;
            }
            Mark::CommandStart(_) | Mark::PromptEnd => seen_start = false,
            _ => {}
        }
    }
}

#[cfg(unix)]
fn contains_tail_subslice(buf: &[u8], prev_len: usize, needle: &[u8]) -> bool {
    let start = prev_len.saturating_sub(needle.len().saturating_sub(1));
    buf[start..].windows(needle.len()).any(|w| w == needle)
}

#[test]
#[cfg(unix)]
fn bash_metadata_respects_ignored_history_and_multiline_commands() {
    let dir = scratch("bash-history-policy");
    let home = dir.join("home");
    let runtime = dir.join("runtime");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(".bashrc"), b"HISTCONTROL=ignorespace\nshopt -s cmdhist lithist\nPROMPT_COMMAND='printf \"HOOK_STATUS=%s\\\\n\" \"$?\"'\n").unwrap();
    prepare(&runtime).unwrap();
    // Bash renders PS0/PS1 on stderr. Preserve their ordering with OSC
    // marks from PROMPT_COMMAND, just as the terminal's PTY does.
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(r#"exec bash --rcfile "$1" -i 2>&1"#)
        .arg("sh")
        .arg(runtime.join("koral.bash"))
        .env("HOME", &home)
        .env_remove("KORAL_SHELL_INTEGRATION")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"false\n true\nprintf '%s\\n' \\\n 'multiline; % value'\nprintf 'AFTER_MULTILINE\\n'\nexit\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let mut marks = Vec::new();
    Scanner::default().feed(&output.stdout, &mut |piece| {
        if let Piece::Mark(mark) = piece {
            marks.push(mark);
        }
    });
    let commands: Vec<_> = marks
        .iter()
        .filter_map(|mark| {
            if let Mark::CommandStart(command) = mark {
                Some(command.as_deref())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(commands.first(), Some(&Some("false")), "{marks:?}");
    assert_eq!(
        commands.get(1),
        Some(&None),
        "ignored history must not reuse false: {marks:?}"
    );
    assert!(
        commands
            .get(2)
            .is_some_and(|command| command.is_some_and(|s| s.contains("multiline; % value"))),
        "{marks:?}"
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("HOOK_STATUS=1"),
        "user prompt hook must see failed command status"
    );
    assert_eq!(
        commands.get(3),
        Some(&Some("printf 'AFTER_MULTILINE\\n'")),
        "{marks:?}"
    );
}

#[cfg(unix)]
fn run_interactive_pty(program: &str, home: &Path, extra_env: HashMap<String, String>) -> Vec<u8> {
    let mut env = extra_env;
    env.insert("HOME".to_string(), home.display().to_string());
    env.insert("TERM".to_string(), "xterm-256color".to_string());

    let options = Options {
        shell: Some(Shell::new(program.to_string(), vec!["-i".to_string()])),
        working_directory: Some(home.to_path_buf()),
        drain_on_exit: false,
        env,
    };
    let size = WindowSize {
        num_lines: 24,
        num_cols: 80,
        cell_width: 8,
        cell_height: 16,
    };
    let mut pty = new_pty(&options, size, 0).expect("spawn shell PTY");
    let mut writer = pty.file().try_clone().expect("clone PTY master");
    let poller = Arc::new(Poller::new().expect("create poller"));
    // SAFETY: `pty` is deregistered before it drops at the end of this function.
    unsafe {
        pty.register(&poller, PollEvent::readable(0), PollMode::Level)
            .expect("register PTY with poller");
    }

    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    let mut events = Events::new();
    let mut sent_commands = false;
    let deadline = Instant::now() + Duration::from_secs(5);

    'outer: while Instant::now() < deadline {
        events.clear();
        let remaining = deadline.saturating_duration_since(Instant::now());
        let _ = poller.wait(&mut events, Some(remaining.min(Duration::from_millis(100))));

        let exited = matches!(pty.next_child_event(), Some(ChildEvent::Exited(_)));
        let mut eof = false;
        loop {
            match pty.reader().read(&mut buf) {
                Ok(0) => {
                    eof = true;
                    break;
                }
                Ok(n) => {
                    let prev_len = out.len();
                    out.extend_from_slice(&buf[..n]);
                    if contains_tail_subslice(&out, prev_len, b"\x1b[6n") {
                        let _ = writer.write_all(b"\x1b[1;1R");
                    }
                    if contains_tail_subslice(&out, prev_len, b"\x1b[0c")
                        || contains_tail_subslice(&out, prev_len, b"\x1b[c")
                    {
                        let _ = writer.write_all(b"\x1b[?62;22c");
                    }
                    if !sent_commands && contains_tail_subslice(&out, prev_len, b"\x1b]133;B\x07") {
                        writer
                            .write_all(b"true\nfalse\nexit\n")
                            .expect("write shell smoke commands");
                        sent_commands = true;
                    }
                }
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(_) => {
                    eof = true;
                    break;
                }
            }
        }

        if eof || exited {
            break 'outer;
        }
        if pty
            .reregister(&poller, PollEvent::readable(0), PollMode::Level)
            .is_err()
        {
            break 'outer;
        }
    }

    let _ = pty.deregister(&poller);
    out
}

#[cfg(unix)]
fn assert_live_shell(program: &str, home: &Path, runtime: &Path) {
    if !Command::new(program)
        .arg("--version")
        .output()
        .is_ok_and(|out| out.status.success())
    {
        assert!(
            std::env::var_os("KORAL_REQUIRE_POSIX_SHELLS").is_none(),
            "{program} is required for this validation"
        );
        eprintln!("skipping live {program} test: {program} not installed");
        return;
    }

    let empty = |_: &str| None;
    let inj = plan(program, &empty, runtime);
    let mut env: HashMap<String, String> = inj.env.into_iter().collect();
    if program == "zsh" {
        // Ubuntu's global completion setup can wait for confirmation before showing a prompt.
        env.insert("skip_global_compinit".into(), "1".into());
    }
    let out = run_interactive_pty(program, home, env);
    let mut scanner = Scanner::default();
    let mut marks = Vec::new();
    scanner.feed(&out, &mut |p| {
        if let Piece::Mark(m) = p {
            marks.push(m);
        }
    });
    assert!(
        marks.contains(&Mark::PromptEnd),
        "{program} emitted no prompt-end mark: {:?}",
        String::from_utf8_lossy(&out)
    );
    assert!(
        marks.contains(&Mark::CommandEnd(Some(0))),
        "{program} marks: {marks:?}"
    );
    assert!(
        marks.contains(&Mark::CommandEnd(Some(1))),
        "{program} marks: {marks:?}"
    );
    for command in ["true", "false"] {
        assert!(
            marks.contains(&Mark::CommandStart(Some(command.into()))),
            "{program} marks: {marks:?}"
        );
    }
}

#[test]
#[cfg(unix)]
fn live_zsh_and_fish_smoke_when_available() {
    let dir = scratch("live-others");
    let home = dir.join("home");
    let runtime = dir.join("runtime");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(".zshrc"), b"").unwrap();
    prepare(&runtime).unwrap();

    assert_live_shell("zsh", &home, &runtime);
    assert_live_shell("fish", &home, &runtime);
}

#[cfg(windows)]
#[test]
fn powershell_injection_is_session_scoped_and_cmd_is_passthrough() {
    use base64::Engine;
    use koral::shell::POWERSHELL_SCRIPT;
    let dir = scratch("powershell");
    for shell in [
        "pwsh",
        "powershell.exe",
        r"C:\Program Files\PowerShell\7\pwsh.exe",
    ] {
        let injection = plan(shell, &|_| None, &dir);
        assert_eq!(&injection.args[..2], ["-NoExit", "-EncodedCommand"]);
        let raw = base64::engine::general_purpose::STANDARD
            .decode(&injection.args[2])
            .unwrap();
        let words: Vec<u16> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        assert_eq!(String::from_utf16(&words).unwrap(), POWERSHELL_SCRIPT);
        assert!(injection.env.is_empty());
    }
    assert!(plan("cmd.exe", &|_| None, &dir).args.is_empty());
    prepare(&dir).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("koral.ps1")).unwrap(),
        POWERSHELL_SCRIPT
    );
}

#[cfg(windows)]
#[test]
fn live_windows_powershell_emits_structured_marks_through_conpty() {
    use alacritty_terminal::{
        event::WindowSize,
        tty::{self, Options, Shell},
    };
    use koral::{
        marks::{Mark, Piece, Scanner},
        pty::{WindowsInputQueue, pump, write_loop_windows},
    };
    use polling::Poller;
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::{Duration, Instant};
    let program = std::env::var("KORAL_TEST_POWERSHELL").unwrap_or_else(|_| {
        std::env::var("SystemRoot").unwrap() + "\\System32\\WindowsPowerShell\\v1.0\\powershell.exe"
    });
    let dir = scratch("live-powershell");
    let mut args = vec!["-NoLogo".into(), "-NoProfile".into()];
    args.extend(plan(&program, &|_| None, &dir).args);
    let options = Options {
        shell: Some(Shell::new(program, args)),
        working_directory: Some(dir),
        escape_args: true,
        conpty_runtime: std::env::var_os("KORAL_TEST_CONPTY_RUNTIME").map(Into::into),
        ..Options::default()
    };
    let pty = Arc::new(Mutex::new(
        tty::new(
            &options,
            WindowSize {
                num_lines: 30,
                num_cols: 100,
                cell_width: 8,
                cell_height: 16,
            },
            0,
        )
        .unwrap(),
    ));
    let wake = Arc::new(Poller::new().unwrap());
    let closed = Arc::new(AtomicBool::new(false));
    let output = Arc::new(Mutex::new(Vec::<u8>::new()));
    let input = WindowsInputQueue::default();
    let inbox = input.clone();
    let writer = {
        let (pty, closed) = (pty.clone(), closed.clone());
        std::thread::spawn(move || write_loop_windows(pty, inbox, closed))
    };
    let reader = {
        let (pty, wake, closed, output, input) = (
            pty.clone(),
            wake.clone(),
            closed.clone(),
            output.clone(),
            input.clone(),
        );
        std::thread::spawn(move || {
            pump(&pty, &wake, &closed, |part| {
                if let Some(chunks) = part {
                    let mut out = output.lock().unwrap();
                    for chunk in chunks {
                        let before = out.len();
                        out.extend_from_slice(chunk);
                        let start = before.saturating_sub(4);
                        if out[start..].windows(4).any(|w| w == b"\x1b[6n") {
                            let _ = input.send(b"\x1b[1;1R".to_vec());
                        }
                        if out[start..].windows(3).any(|w| w == b"\x1b[c") {
                            let _ = input.send(b"\x1b[?62;22c".to_vec());
                        }
                    }
                }
            })
        })
    };
    let count_prompts = || {
        output
            .lock()
            .unwrap()
            .windows(5)
            .filter(|w| *w == b"133;B")
            .count()
    };
    let mut ready = true;
    for (index, command) in [
        "Write-Output ('KORAL_'+'SUCCESS')\r",
        "cmd.exe /d /c exit 7\r",
        "throw 'KORAL_SCRIPT_FAILURE'\r",
        "cmd.exe /d /c exit 7\r",
        "Write-Output ('KORAL_'+'RECOVERED')\r",
        "exit\r",
    ]
    .iter()
    .enumerate()
    {
        let deadline = Instant::now() + Duration::from_secs(10);
        while count_prompts() <= index && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(30));
        }
        if count_prompts() <= index {
            ready = false;
            break;
        }
        input.send(command.as_bytes().to_vec()).unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while ready && !reader.is_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(30));
    }
    closed.store(true, Ordering::Release);
    let _ = wake.notify();
    drop(input);
    let _ = writer.join().unwrap();
    reader.join().unwrap();
    drop(pty);
    let output = output.lock().unwrap();
    let mut scanner = Scanner::default();
    let mut marks = Vec::new();
    scanner.feed(&output, &mut |piece| {
        if let Piece::Mark(mark) = piece {
            marks.push(mark);
        }
    });
    assert!(
        ready,
        "prompt marks missing: {:?}",
        String::from_utf8_lossy(&output)
    );
    assert!(String::from_utf8_lossy(&output).contains("KORAL_SUCCESS"));
    assert!(marks.iter().any(|m| matches!(m, Mark::Cwd(_))), "{marks:?}");
    assert!(marks.contains(&Mark::CommandEnd(Some(0))), "{marks:?}");
    assert!(marks.contains(&Mark::CommandEnd(Some(7))), "{marks:?}");
    let statuses: Vec<_> = marks
        .iter()
        .filter_map(|m| match m {
            Mark::CommandEnd(status) => Some(*status),
            _ => None,
        })
        .collect();
    assert_eq!(
        statuses,
        [Some(0), Some(7), Some(1), Some(7), Some(0)],
        "{marks:?}"
    );
    assert!(String::from_utf8_lossy(&output).contains("KORAL_RECOVERED"));
    assert!(
        marks.iter().any(
            |m| matches!(m, Mark::CommandStart(Some(command)) if command.contains("Write-Output"))
        ),
        "{marks:?}"
    );
}
