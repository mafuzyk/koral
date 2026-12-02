#![cfg(windows)]
//! Native child fixtures use Win32 console I/O, not synthetic parser injection.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use alacritty_terminal::event::{VoidListener, WindowSize};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::{Term, test::TermSize};
use alacritty_terminal::tty::{self, Options, Pty, Shell};
use base64::Engine;
use koral::pty::{WindowsInputQueue, pump, term_config, write_loop_windows};
use koral::session::Session;
use polling::Poller;
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::Console::{
    DISABLE_NEWLINE_AUTO_RETURN, ENABLE_PROCESSED_OUTPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING,
    GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetConsoleCP, SetConsoleMode,
    SetConsoleOutputCP,
};

const APC: &[u8] = b"\x1b_Ga=T,f=32,s=1,v=1,i=42,c=12,r=6,q=2;/wAA/w==\x1b\\";
const INPUT_LEN: usize = 256 * 1024;
const PRODUCERS: usize = 4;
const RECORDS: usize = 128;
const RECORD_LEN: usize = 512;

#[test]
fn async_writer_reports_last_message_failure_without_another_write() {
    use std::io::{self, Write};

    struct DelayedFailure {
        entered: mpsc::Sender<()>,
        release: mpsc::Receiver<()>,
        zero: bool,
    }
    impl Write for DelayedFailure {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            assert!(!bytes.is_empty());
            self.entered.send(()).unwrap();
            self.release.recv_timeout(Duration::from_secs(5)).unwrap();
            if self.zero {
                Ok(0)
            } else {
                Err(io::Error::from_raw_os_error(112))
            }
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    for zero in [false, true] {
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (failure_tx, failure_rx) = mpsc::channel();
        let queue = WindowsInputQueue::default();
        let closed = Arc::new(AtomicBool::new(false));
        let writer = tty::windows::UnblockedWriter::new(
            DelayedFailure {
                entered: entered_tx,
                release: release_rx,
                zero,
            },
            1024,
        );
        let failed_queue = queue.clone();
        writer.on_failure(move |error| {
            failed_queue.close();
            failure_tx.send(error).unwrap();
        });
        queue.send(b"final message".to_vec()).unwrap();
        let drain_queue = queue.clone();
        let worker = thread::spawn(move || {
            let mut writer = writer;
            drain_queue.drain_to(&closed, |bytes| writer.write(bytes))
        });
        entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while queue.usage() != (0, 0) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(
            queue.usage(),
            (0, 0),
            "last message accepted by intermediate pipe"
        );
        release_tx.send(()).unwrap();
        let error = failure_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        if zero {
            assert_eq!(error.kind(), io::ErrorKind::WriteZero);
        } else {
            assert_eq!(error.raw_os_error(), Some(112));
        }
        assert!(queue.send(b"not admitted".to_vec()).is_err());
        worker.join().unwrap().unwrap();
    }
}

#[test]
fn async_writer_retains_early_failure_and_does_not_probe_empty_sink() {
    use std::io::{self, Write};
    struct Sink {
        delivered: mpsc::Sender<Vec<u8>>,
        dropped: mpsc::Sender<()>,
        fail: bool,
    }
    impl Write for Sink {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            assert!(!bytes.is_empty(), "empty probe reached OS sink");
            if self.fail {
                return Err(io::Error::from_raw_os_error(112));
            }
            self.delivered.send(bytes.to_vec()).unwrap();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    impl Drop for Sink {
        fn drop(&mut self) {
            let _ = self.dropped.send(());
        }
    }
    for fail in [false, true] {
        let (delivered_tx, delivered_rx) = mpsc::channel();
        let (dropped_tx, dropped_rx) = mpsc::channel();
        let (failure_tx, failure_rx) = mpsc::channel();
        let mut writer = tty::windows::UnblockedWriter::new(
            Sink {
                delivered: delivered_tx,
                dropped: dropped_tx,
                fail,
            },
            1024,
        );
        assert_eq!(writer.write(b"final").unwrap(), 5);
        if fail {
            // Sink drop follows report_failure, so registration is truly late.
            dropped_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            writer.on_failure(move |error| failure_tx.send(error).unwrap());
            assert_eq!(
                failure_rx
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap()
                    .raw_os_error(),
                Some(112)
            );
            assert!(matches!(
                failure_rx.try_recv(),
                Err(mpsc::TryRecvError::Disconnected)
            ));
        } else {
            writer.on_failure(move |error| failure_tx.send(error).unwrap());
            assert_eq!(
                delivered_rx.recv_timeout(Duration::from_secs(5)).unwrap(),
                b"final"
            );
            drop(writer);
            dropped_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(matches!(
                failure_rx.recv_timeout(Duration::from_secs(5)),
                Err(mpsc::RecvTimeoutError::Disconnected)
            ));
        }
    }
}

fn record(producer: usize, sequence: usize) -> Vec<u8> {
    let mut result = format!("P{producer}N{sequence:04}:").into_bytes();
    result.resize(RECORD_LEN, b'A' + producer as u8);
    result
}

fn raw_write(handle: HANDLE, mut bytes: &[u8]) {
    while !bytes.is_empty() {
        let mut written = 0;
        assert_ne!(
            unsafe {
                WriteFile(
                    handle,
                    bytes.as_ptr(),
                    bytes.len() as u32,
                    &mut written,
                    std::ptr::null_mut(),
                )
            },
            0,
            "{}",
            std::io::Error::last_os_error()
        );
        assert!(written > 0);
        bytes = &bytes[written as usize..];
    }
}

fn fixture_mode() -> Option<String> {
    std::env::var("KORAL_NATIVE_TEST_CHILD").ok()
}

fn send_apc(handle: HANDLE, keys: &str, rgba: &[u8]) {
    let payload = base64::engine::general_purpose::STANDARD.encode(rgba);
    let message = format!("\x1b_G{keys};{payload}\x1b\\");
    // Deliberately use fragmented child writes; ConPTY and the Koral scanner
    // must preserve the same byte stream across read boundaries.
    for chunk in message.as_bytes().chunks(17) {
        raw_write(handle, chunk);
    }
}

const CHECKER: [u8; 16] = [
    255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
];
const ANIMATED: [u8; 4] = [240, 40, 240, 255];

fn graphics_layout(handle: HANDLE) {
    raw_write(
        handle,
        b"\x1b[?1049h\x1b[2J\x1b[HNative Kitty Graphics: checker and animated square",
    );
    send_apc(handle, "a=t,f=32,s=2,v=2,i=42,q=2", &CHECKER);
    send_apc(handle, "a=t,f=32,s=1,v=1,i=43,q=2", &ANIMATED);
    raw_write(handle, b"\x1b[?2026h\x1b[5;4H");
    send_apc(handle, "a=p,i=42,c=12,r=6,C=1,q=2", &[]);
    raw_write(handle, b"\x1b[5;22H");
    send_apc(handle, "a=p,i=43,c=12,r=6,C=1,q=2", &[]);
    raw_write(handle, b"\x1b[12;1H\x1b[?2026l");
    send_apc(
        handle,
        "a=f,f=32,s=1,v=1,i=43,z=1200,X=1,q=2",
        &[0, 210, 255, 255],
    );
    send_apc(handle, "a=a,i=43,r=1,z=1200,q=2", &[]);
    send_apc(handle, "a=a,i=43,s=3,v=1,q=2", &[]);
    raw_write(handle, b"RAW_LAYOUT_DONE");
}

#[test]
fn child_fixture() {
    let Some(mode) = fixture_mode() else { return };
    let out = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    assert_ne!(unsafe { SetConsoleOutputCP(65001) }, 0);
    assert_ne!(
        unsafe {
            SetConsoleMode(
                out,
                ENABLE_PROCESSED_OUTPUT
                    | ENABLE_VIRTUAL_TERMINAL_PROCESSING
                    | DISABLE_NEWLINE_AUTO_RETURN,
            )
        },
        0
    );
    match mode.as_str() {
        "graphics" => {
            raw_write(out, b"\r\nRAW_APC_BEGIN\r\n\x1b[31mred\x1b[0m\r\n");
            raw_write(out, APC);
            raw_write(out, b"\r\nRAW_APC_END\r\n");
        }
        "graphics_layout" | "graphics_visual" => {
            graphics_layout(out);
            if mode == "graphics_visual" {
                thread::sleep(Duration::from_secs(45));
            }
        }
        "input" => {
            let input = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
            assert_ne!(unsafe { SetConsoleCP(65001) }, 0);
            assert_ne!(unsafe { SetConsoleMode(input, 0) }, 0);
            raw_write(out, b"\r\nRAW_INPUT_READY\r\n");
            thread::sleep(Duration::from_millis(900));
            let mut total = 0;
            let mut buf = [0u8; 4096];
            let tail = b"TAILEND";
            while total < INPUT_LEN + tail.len() {
                let size = buf.len().min(INPUT_LEN + tail.len() - total);
                let mut read = 0;
                assert_ne!(
                    unsafe {
                        ReadFile(
                            input,
                            buf.as_mut_ptr(),
                            size as u32,
                            &mut read,
                            std::ptr::null_mut(),
                        )
                    },
                    0,
                    "{}",
                    std::io::Error::last_os_error()
                );
                assert!(read > 0);
                for &byte in &buf[..read as usize] {
                    let expected = if total < INPUT_LEN {
                        b'A' + (total % 26) as u8
                    } else {
                        tail[total - INPUT_LEN]
                    };
                    assert_eq!(byte, expected, "input mismatch at {total}");
                    total += 1;
                }
            }
            raw_write(out, b"\r\nRAW_INPUT_EXACT\r\n");
        }
        "concurrent_input" => {
            let input = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
            assert_ne!(unsafe { SetConsoleCP(65001) }, 0);
            assert_ne!(unsafe { SetConsoleMode(input, 0) }, 0);
            raw_write(out, b"\r\nRAW_INPUT_READY\r\n");
            thread::sleep(Duration::from_millis(750));
            let mut next = [0; PRODUCERS];
            for _ in 0..PRODUCERS * RECORDS {
                let mut bytes = [0u8; RECORD_LEN];
                let mut offset = 0;
                while offset < bytes.len() {
                    let mut read = 0;
                    assert_ne!(
                        unsafe {
                            ReadFile(
                                input,
                                bytes[offset..].as_mut_ptr(),
                                (bytes.len() - offset) as u32,
                                &mut read,
                                std::ptr::null_mut(),
                            )
                        },
                        0
                    );
                    assert!(read > 0);
                    offset += read as usize;
                }
                assert_eq!(bytes[0], b'P');
                let producer = usize::from(bytes[1] - b'0');
                assert!(producer < PRODUCERS);
                assert_eq!(
                    bytes.as_slice(),
                    record(producer, next[producer]),
                    "interleaved or reordered bytes"
                );
                next[producer] += 1;
            }
            assert_eq!(next, [RECORDS; PRODUCERS]);
            raw_write(out, b"\r\nRAW_CONCURRENT_EXACT\r\n");
        }
        "throughput" => {
            raw_write(out, b"\r\nRAW_THROUGHPUT_BEGIN\r\n");
            let mut line = vec![b'x'; 80];
            line.extend_from_slice(b"\r\n");
            let payload = line.repeat(128);
            for _ in 0..400 {
                raw_write(out, &payload);
            }
            raw_write(out, b"\r\nRAW_THROUGHPUT_END\r\n");
        }
        _ => panic!("unknown fixture"),
    }
    thread::sleep(Duration::from_millis(100));
}

fn fixture(mode: &str) -> Pty {
    fixture_with_runtime(
        mode,
        std::env::var_os("KORAL_TEST_CONPTY_RUNTIME").map(Into::into),
    )
    .unwrap()
}

fn fixture_with_runtime(mode: &str, runtime: Option<std::path::PathBuf>) -> std::io::Result<Pty> {
    let options = Options {
        shell: Some(Shell::new(
            std::env::current_exe()
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            vec![
                "--exact".into(),
                "child_fixture".into(),
                "--nocapture".into(),
            ],
        )),
        env: [("KORAL_NATIVE_TEST_CHILD".into(), mode.into())].into(),
        escape_args: true,
        conpty_runtime: runtime,
        ..Options::default()
    };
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
}

#[test]
fn explicit_missing_or_corrupted_runtime_is_rejected_without_fallback() {
    let path = std::env::temp_dir().join(format!("koral-conpty-invalid-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(path.clone());
    assert!(fixture_with_runtime("graphics", Some(path.join("missing"))).is_err());
    assert!(fixture_with_runtime("graphics", Some(path.clone())).is_err());
    // Correct lengths, wrong hashes: exercise integrity rather than merely size.
    std::fs::write(path.join("conpty.dll"), vec![0; 119608]).unwrap();
    std::fs::write(path.join("OpenConsole.exe"), vec![0; 1089336]).unwrap();
    let error = fixture_with_runtime("graphics", Some(path.clone()))
        .err()
        .expect("tampered runtime must fail");
    assert!(error.to_string().contains("hash mismatch"), "{error}");
    if let Some(valid) = std::env::var_os("KORAL_TEST_CONPTY_RUNTIME") {
        std::fs::copy(
            std::path::PathBuf::from(valid).join("conpty.dll"),
            path.join("conpty.dll"),
        )
        .unwrap();
        let error = fixture_with_runtime("graphics", Some(path))
            .err()
            .expect("tampered host must fail");
        assert!(error.to_string().contains("hash mismatch"), "{error}");
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn capture(mode: &str) -> (Vec<u8>, Duration, Option<Duration>) {
    let pty = Arc::new(Mutex::new(fixture(mode)));
    let wake = Arc::new(Poller::new().unwrap());
    let closed = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let start = Instant::now();
    let timed = mode == "throughput";
    let reader = {
        let (pty, wake, closed) = (pty.clone(), wake.clone(), closed.clone());
        thread::spawn(move || {
            let mut output = Vec::new();
            let mut first = None;
            let mut last = None;
            let status = pump(&pty, &wake, &closed, |part| {
                if let Some(chunks) = part {
                    for chunk in chunks {
                        let from = output.len().saturating_sub(32);
                        output.extend_from_slice(chunk);
                        if timed {
                            if first.is_none() && contains(&output[from..], b"RAW_THROUGHPUT_BEGIN")
                            {
                                first = Some(Instant::now());
                            }
                            if last.is_none() && contains(&output[from..], b"RAW_THROUGHPUT_END") {
                                last = Some(Instant::now());
                            }
                        }
                    }
                }
            });
            let interval = first
                .zip(last)
                .map(|(first, last)| last.duration_since(first));
            let _ = tx.send((status.and_then(|s| s.code()), output, interval));
        })
    };
    let result = rx.recv_timeout(Duration::from_secs(20));
    closed.store(true, Ordering::Release);
    let _ = wake.notify();
    reader.join().unwrap();
    let (status, output, interval) = result.expect("native child timed out");
    assert_eq!(status, Some(0), "{}", String::from_utf8_lossy(&output));
    (output, start.elapsed(), interval)
}

#[test]
fn probe_native_graphics_transport() {
    let (output, elapsed, _) = capture("graphics");
    assert!(contains(&output, b"RAW_APC_BEGIN"));
    assert!(contains(&output, b"RAW_APC_END"));
    let apc = contains(&output, APC);
    let mut session = Session::new(Term::new(
        term_config(),
        &TermSize::new(100, 30),
        VoidListener,
    ));
    session.graphics.set_cell(8, 16);
    session.feed(&output, Instant::now());
    let image = session.graphics.image(42);
    eprintln!(
        "native graphics: child_write=ok bytes={} exact_apc={} image={} placement={} elapsed_ms={}",
        output.len(),
        apc,
        image.is_some(),
        session.graphics.has_placements(),
        elapsed.as_millis()
    );
    eprintln!("native graphics raw={:?}", String::from_utf8_lossy(&output));
    if apc {
        assert_eq!(image.unwrap().rgba, vec![255, 0, 0, 255]);
        assert!(session.graphics.has_placements());
    } else {
        assert!(
            image.is_none(),
            "unexpected image despite missing exact APC"
        );
        assert!(
            std::env::var_os("KORAL_REQUIRE_KITTY_TRANSPORT").is_none(),
            "native ConPTY stripped/changed the APC"
        );
    }
}

#[test]
fn native_graphics_placement_and_animation_after_synchronized_update() {
    let (output, _, _) = capture("graphics_layout");
    let end = output
        .windows(b"RAW_LAYOUT_DONE".len())
        .position(|w| w == b"RAW_LAYOUT_DONE")
        .expect("layout fixture completed");
    let mut session = Session::new(Term::new(
        term_config(),
        &TermSize::new(100, 30),
        VoidListener,
    ));
    session.graphics.set_cell(8, 16);
    let now = Instant::now();
    for chunk in output[..end].chunks(31) {
        session.feed(chunk, now);
    }
    let Some(image) = session.graphics.image(42) else {
        assert!(
            std::env::var_os("KORAL_REQUIRE_KITTY_TRANSPORT").is_none(),
            "native APC placement transport failed"
        );
        return;
    };
    assert_eq!(image.rgba, CHECKER);
    assert_eq!(session.graphics.image(43).unwrap().rgba, ANIMATED);
    let rows = koral::view::rows(&session.term, &session.blocks);
    let lines = session.term.screen_lines();
    let placed = koral::view::placed(
        &session.term,
        &session.graphics,
        &rows,
        rows.len().saturating_sub(lines),
        lines,
    );
    let checker = placed.iter().find(|picture| picture.image == 42).unwrap();
    let animated = placed.iter().find(|picture| picture.image == 43).unwrap();
    assert_eq!(
        (checker.row, checker.column, checker.columns, checker.rows),
        (4, 3, 12, 6),
        "{placed:?}"
    );
    assert_eq!(
        (
            animated.row,
            animated.column,
            animated.columns,
            animated.rows
        ),
        (4, 21, 12, 6),
        "{placed:?}"
    );
    assert!(!session.graphics.advance_animations(now).0);
    assert!(
        session
            .graphics
            .advance_animations(now + Duration::from_millis(1300))
            .0
    );
    assert_eq!(session.graphics.image(43).unwrap().rgba, [0, 210, 255, 255]);
    eprintln!(
        "native layout: checker at (4,3), animation at (4,21), frame switched after real APC transport"
    );
}

#[test]
fn native_input_saturates_then_delivers_exact_fifo_to_child() {
    let pty = Arc::new(Mutex::new(fixture("input")));
    let wake = Arc::new(Poller::new().unwrap());
    let closed = Arc::new(AtomicBool::new(false));
    let output = Arc::new(Mutex::new(Vec::new()));
    let (tx, rx) = mpsc::channel();
    let queue = WindowsInputQueue::with_limits(INPUT_LEN, 8, 16, 4);
    let reader = {
        let (pty, wake, closed, output) =
            (pty.clone(), wake.clone(), closed.clone(), output.clone());
        thread::spawn(move || {
            let status = pump(&pty, &wake, &closed, |part| {
                if let Some(chunks) = part {
                    for chunk in chunks {
                        output.lock().unwrap().extend_from_slice(chunk);
                    }
                }
            });
            let _ = tx.send(status.and_then(|s| s.code()));
        })
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    while !contains(&output.lock().unwrap(), b"RAW_INPUT_READY") && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    let ready = contains(&output.lock().unwrap(), b"RAW_INPUT_READY");
    let bytes = (0..INPUT_LEN)
        .map(|n| b'A' + (n % 26) as u8)
        .collect::<Vec<_>>();
    for chunk in bytes.chunks(INPUT_LEN / 8) {
        queue.send(chunk.to_vec()).unwrap();
    }
    assert_eq!(queue.usage(), (INPUT_LEN, 8));
    assert!(queue.send(b"REJECTED".to_vec()).is_err());
    queue.send_control(b"TAIL".to_vec()).unwrap();
    let writer = {
        let (pty, closed, queue) = (pty.clone(), closed.clone(), queue.clone());
        thread::spawn(move || write_loop_windows(pty, queue, closed))
    };
    let deadline = Instant::now() + Duration::from_secs(15);
    let start = Instant::now();
    while queue.usage() != (0, 0) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    let recovered = queue.usage() == (0, 0);
    let final_sent = queue.send(b"END".to_vec()).is_ok();
    let result = rx.recv_timeout(Duration::from_secs(15));
    closed.store(true, Ordering::Release);
    queue.close();
    let _ = wake.notify();
    let writer_result = writer.join().unwrap();
    reader.join().unwrap();
    assert!(ready && recovered && final_sent);
    writer_result.unwrap();
    assert_eq!(
        result.unwrap(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.lock().unwrap())
    );
    assert!(
        contains(&output.lock().unwrap(), b"RAW_INPUT_EXACT"),
        "{}",
        String::from_utf8_lossy(&output.lock().unwrap())
    );
    eprintln!(
        "native saturation delivered {} ordered bytes; drain/recovery wall_ms={}",
        INPUT_LEN + 7,
        start.elapsed().as_millis()
    );
}

#[test]
fn native_raw_output_workload() {
    let (output, elapsed, interval) = capture("throughput");
    assert!(contains(&output, b"RAW_THROUGHPUT_BEGIN"));
    assert!(contains(&output, b"RAW_THROUGHPUT_END"));
    let begin = output
        .windows(b"RAW_THROUGHPUT_BEGIN".len())
        .position(|w| w == b"RAW_THROUGHPUT_BEGIN")
        .unwrap()
        + b"RAW_THROUGHPUT_BEGIN".len();
    let end = output
        .windows(b"RAW_THROUGHPUT_END".len())
        .position(|w| w == b"RAW_THROUGHPUT_END")
        .unwrap();
    let payload = &output[begin..end];
    assert_eq!(
        payload.iter().filter(|b| **b == b'x').count(),
        80 * 128 * 400
    );
    let interval = interval.expect("missing transport markers");
    assert!(!interval.is_zero());
    eprintln!(
        "native raw output: producer_bytes={} transport_bytes={} receipt_interval_ms={:.2} payload_mib_per_s={:.2} pump_to_exit_ms={}",
        82 * 128 * 400,
        payload.len(),
        interval.as_secs_f64() * 1000.0,
        payload.len() as f64 / (1024.0 * 1024.0) / interval.as_secs_f64(),
        elapsed.as_millis()
    );
}

#[test]
fn concurrent_producers_retry_atomic_rejections_and_preserve_each_stream() {
    let pty = Arc::new(Mutex::new(fixture("concurrent_input")));
    let wake = Arc::new(Poller::new().unwrap());
    let closed = Arc::new(AtomicBool::new(false));
    let queue = WindowsInputQueue::with_limits(16 * RECORD_LEN, 16, 4 * RECORD_LEN, 4);
    let output = Arc::new(Mutex::new(Vec::new()));
    let (tx, rx) = mpsc::channel();
    let reader = {
        let (pty, wake, closed, output) =
            (pty.clone(), wake.clone(), closed.clone(), output.clone());
        thread::spawn(move || {
            let status = pump(&pty, &wake, &closed, |part| {
                if let Some(chunks) = part {
                    for chunk in chunks {
                        output.lock().unwrap().extend_from_slice(chunk);
                    }
                }
            });
            let _ = tx.send(status.and_then(|s| s.code()));
        })
    };
    let writer = {
        let (pty, closed, queue) = (pty.clone(), closed.clone(), queue.clone());
        thread::spawn(move || write_loop_windows(pty, queue, closed))
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    while !contains(&output.lock().unwrap(), b"RAW_INPUT_READY") && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    let ready = contains(&output.lock().unwrap(), b"RAW_INPUT_READY");
    let start = Instant::now();
    let producers: Vec<_> = (0..PRODUCERS)
        .map(|producer| {
            let queue = queue.clone();
            thread::spawn(move || {
                let deadline = Instant::now() + Duration::from_secs(15);
                let mut rejected = 0;
                for sequence in 0..RECORDS {
                    loop {
                        let data = record(producer, sequence);
                        let result = if producer == 0 {
                            queue.send_control(data)
                        } else {
                            queue.send(data)
                        };
                        if result.is_ok() {
                            break;
                        }
                        rejected += 1;
                        if Instant::now() >= deadline {
                            return Err("producer timeout");
                        }
                        thread::sleep(Duration::from_millis(1));
                    }
                }
                Ok(rejected)
            })
        })
        .collect();
    let results: Vec<_> = producers.into_iter().map(|p| p.join().unwrap()).collect();
    let result = rx.recv_timeout(Duration::from_secs(15));
    closed.store(true, Ordering::Release);
    queue.close();
    let _ = wake.notify();
    writer.join().unwrap().unwrap();
    reader.join().unwrap();
    assert!(ready);
    let retries: usize = results.into_iter().map(Result::unwrap).sum();
    assert!(retries > 0, "fixture must exercise real backpressure");
    assert_eq!(
        result.unwrap(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.lock().unwrap())
    );
    assert!(contains(&output.lock().unwrap(), b"RAW_CONCURRENT_EXACT"));
    eprintln!(
        "concurrent input: {} bytes, {retries} rejected admissions retried, wall_ms={}",
        PRODUCERS * RECORDS * RECORD_LEN,
        start.elapsed().as_millis()
    );
}
