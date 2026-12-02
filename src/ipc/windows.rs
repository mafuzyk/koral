//! Local Windows transport for the existing Koral request codec.
//! Unlike Unix sockets, named pipes cannot half-close their write side, so
//! each message has a bounded little-endian u32 length prefix on Windows.
use super::{IO_TIMEOUT, MAX_LINE, Request, decode, encode};
use crate::platform::windows::{Descriptor, Identity, owned, wide};
use crate::pty::UserEvent;
use std::io;
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{
    ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED,
    ERROR_PIPE_NOT_CONNECTED, GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::{RevertToSelf, SECURITY_ATTRIBUTES, TOKEN_QUERY};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
    PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId,
    GetNamedPipeServerProcessId, ImpersonateNamedPipeClient, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT, PeekNamedPipe,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentThread, OpenThreadToken, WaitForSingleObject,
};
use winit::event_loop::EventLoopProxy;

const PREFIX: &str = r"\\.\pipe\koral-";
const MAX_CONNECTIONS: usize = 16;
const WATCH_QUEUE: usize = 64;
const MAX_RESPONSE: usize = 64 * 1024 * 1024;
const POLL: Duration = Duration::from_millis(50);
static CLIENT_STOP: AtomicBool = AtomicBool::new(false);
static NEXT_WATCH: AtomicU64 = AtomicU64::new(0);

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
fn denied() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "IPC peer identity does not match",
    )
}

fn valid_endpoint(path: &Path) -> io::Result<Vec<u16>> {
    let name = path
        .to_str()
        .ok_or_else(|| invalid("non-Unicode pipe endpoint"))?;
    let suffix = name
        .strip_prefix(PREFIX)
        .ok_or_else(|| invalid("not a local Koral pipe"))?;
    if suffix.is_empty()
        || suffix.len() > 100
        || !suffix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err(invalid("invalid Koral pipe name"));
    }
    Ok(wide(name))
}

pub fn listen_path() -> PathBuf {
    PathBuf::from(format!("{PREFIX}{}", std::process::id()))
}

pub fn default_socket_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("KORAL_SOCKET").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(path));
    }
    let identity = Identity::current().ok()?;
    let mut paths: Vec<_> = std::fs::read_dir(r"\\.\pipe\")
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_str()?;
            name.strip_prefix("koral-")?.parse::<u32>().ok()?;
            Some(PathBuf::from(format!(r"\\.\pipe\{name}")))
        })
        .collect();
    paths.sort_unstable();
    paths
        .into_iter()
        .rev()
        .find(|path| Pipe::client(path, &identity).is_ok())
}

struct Pipe(OwnedHandle);
impl Pipe {
    fn handle(&self) -> HANDLE {
        self.0.as_raw_handle()
    }

    fn server(path: &Path, owner: &Identity, first: bool) -> io::Result<Self> {
        let name = valid_endpoint(path)?;
        // Protected DACL: no Everyone, Authenticated Users or inherited ACEs.
        // Reject remote clients in the kernel even if an account SID matches.
        let descriptor = Descriptor::new(&format!("D:P(A;;GA;;;{})", owner.sid))?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.as_ptr(),
            bInheritHandle: 0,
        };
        let flags = PIPE_ACCESS_DUPLEX
            | FILE_FLAG_OVERLAPPED
            | if first {
                FILE_FLAG_FIRST_PIPE_INSTANCE
            } else {
                0
            };
        let handle = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                flags,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                MAX_CONNECTIONS as u32 + 1,
                MAX_LINE as u32,
                MAX_LINE as u32,
                IO_TIMEOUT.as_millis() as u32,
                &attributes,
            )
        };
        // SAFETY: CreateNamedPipeW returned a newly owned handle or failure.
        Ok(Self(unsafe { owned(handle) }?))
    }

    fn client(path: &Path, owner: &Identity) -> io::Result<Self> {
        let name = valid_endpoint(path)?;
        let deadline = Instant::now() + IO_TIMEOUT;
        loop {
            let handle = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                    null_mut(),
                )
            };
            // SAFETY: CreateFileW returned a newly owned handle or failure.
            match unsafe { owned(handle) } {
                Ok(handle) => {
                    let pipe = Self(handle);
                    let mut pid = 0;
                    if unsafe { GetNamedPipeServerProcessId(pipe.handle(), &mut pid) } == 0
                        || Identity::process(pid)? != *owner
                    {
                        return Err(denied());
                    }
                    return Ok(pipe);
                }
                Err(e)
                    if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32)
                        && Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(10));
                }
                Err(e) => return Err(e),
            }
        }
    }

    // All I/O is overlapped. Cancel and await completion before freeing the
    // OVERLAPPED or its buffer, even on timeout or shutdown.
    fn operation(
        &self,
        stop: &AtomicBool,
        deadline: Option<Instant>,
        connect: bool,
        op: impl FnOnce(*mut OVERLAPPED, *mut u32) -> i32,
    ) -> io::Result<usize> {
        if stop.load(Ordering::Acquire) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        if deadline.is_some_and(|d| Instant::now() >= d) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let event = unsafe { owned(CreateEventW(null(), 1, 0, null())) }?;
        let mut ov = OVERLAPPED {
            hEvent: event.as_raw_handle(),
            ..Default::default()
        };
        let mut count = 0;
        if op(&mut ov, &mut count) != 0 {
            return Ok(count as usize);
        }
        let error = io::Error::last_os_error();
        if connect && error.raw_os_error() == Some(ERROR_PIPE_CONNECTED as i32) {
            return Ok(0);
        }
        if error.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
            return Err(error);
        }
        let failure = loop {
            if stop.load(Ordering::Acquire) {
                break io::ErrorKind::Interrupted.into();
            }
            let now = Instant::now();
            if deadline.is_some_and(|d| now >= d) {
                break io::ErrorKind::TimedOut.into();
            }
            let wait = deadline.map_or(POLL, |d| POLL.min(d.saturating_duration_since(now)));
            match unsafe {
                WaitForSingleObject(event.as_raw_handle(), wait.as_millis().max(1) as u32)
            } {
                WAIT_OBJECT_0 => {
                    if unsafe { GetOverlappedResult(self.handle(), &ov, &mut count, 0) } != 0 {
                        return Ok(count as usize);
                    }
                    return Err(io::Error::last_os_error());
                }
                WAIT_TIMEOUT => {}
                _ => break io::Error::last_os_error(),
            }
        };
        unsafe {
            CancelIoEx(self.handle(), &ov);
            GetOverlappedResult(self.handle(), &ov, &mut count, 1);
        }
        Err(failure)
    }

    fn accept(&self, stop: &AtomicBool) -> io::Result<()> {
        self.operation(stop, None, true, |ov, _| unsafe {
            ConnectNamedPipe(self.handle(), ov)
        })
        .map(|_| ())
    }

    fn read_exact(
        &self,
        mut bytes: &mut [u8],
        stop: &AtomicBool,
        deadline: Option<Instant>,
    ) -> io::Result<()> {
        while !bytes.is_empty() {
            let n = self.operation(stop, deadline, false, |ov, count| unsafe {
                ReadFile(
                    self.handle(),
                    bytes.as_mut_ptr(),
                    bytes.len().min(u32::MAX as usize) as u32,
                    count,
                    ov,
                )
            })?;
            if n == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            bytes = &mut bytes[n..];
        }
        Ok(())
    }

    fn write_all(&self, mut bytes: &[u8], stop: &AtomicBool, deadline: Instant) -> io::Result<()> {
        while !bytes.is_empty() {
            let n = self.operation(stop, Some(deadline), false, |ov, count| unsafe {
                WriteFile(
                    self.handle(),
                    bytes.as_ptr(),
                    bytes.len().min(u32::MAX as usize) as u32,
                    count,
                    ov,
                )
            })?;
            if n == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            bytes = &bytes[n..];
        }
        Ok(())
    }

    fn read_frame(
        &self,
        max: usize,
        stop: &AtomicBool,
        deadline: Option<Instant>,
    ) -> io::Result<String> {
        let mut len = [0; 4];
        self.read_exact(&mut len, stop, deadline)?;
        let len = u32::from_le_bytes(len) as usize;
        if len == 0 || len > max {
            return Err(invalid("invalid IPC frame length"));
        }
        let mut data = vec![0; len];
        self.read_exact(&mut data, stop, deadline)?;
        String::from_utf8(data).map_err(|_| invalid("invalid UTF-8 IPC frame"))
    }

    fn write_frame(&self, data: &str, stop: &AtomicBool) -> io::Result<()> {
        if data.is_empty() || data.len() > MAX_RESPONSE {
            return Err(invalid("IPC frame exceeds limit"));
        }
        let deadline = Instant::now() + IO_TIMEOUT;
        self.write_all(&(data.len() as u32).to_le_bytes(), stop, deadline)?;
        self.write_all(data.as_bytes(), stop, deadline)
    }

    fn verify_client(&self, owner: &Identity) -> io::Result<()> {
        // Identification is based on the token of the writer of the received
        // request, not merely a caller-provided PID or pipe name.
        if unsafe { ImpersonateNamedPipeClient(self.handle()) } == 0 {
            return Err(denied());
        }
        struct Revert;
        impl Drop for Revert {
            fn drop(&mut self) {
                if unsafe { RevertToSelf() } == 0 {
                    // Continuing under another identity would be unsafe.
                    std::process::abort();
                }
            }
        }
        let guard = Revert;
        let mut handle = null_mut();
        if unsafe { OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, 1, &mut handle) } == 0 {
            return Err(denied());
        }
        // SAFETY: OpenThreadToken returned a newly owned handle.
        let token = unsafe { owned(handle) }?;
        let client = Identity::from_token(&token)?;
        drop(guard);
        let mut pid = 0;
        if client != *owner
            || unsafe { GetNamedPipeClientProcessId(self.handle(), &mut pid) } == 0
            || Identity::process(pid)? != *owner
        {
            return Err(denied());
        }
        Ok(())
    }

    fn connected(&self) -> bool {
        unsafe {
            PeekNamedPipe(
                self.handle(),
                null_mut(),
                0,
                null_mut(),
                null_mut(),
                null_mut(),
            ) != 0
        }
    }
}

struct Watcher {
    id: u64,
    pane: Option<u64>,
    tx: SyncSender<String>,
}
type Watchers = Arc<Mutex<Vec<Watcher>>>;

pub struct Server {
    path: PathBuf,
    watchers: Watchers,
    stop: Arc<AtomicBool>,
    listener: Option<JoinHandle<()>>,
}

impl Server {
    pub fn start(proxy: EventLoopProxy<UserEvent>) -> io::Result<Self> {
        Self::bind_with(listen_path(), move |request, reply| {
            let _ = proxy.send_event(UserEvent::Ipc(request, reply));
        })
    }

    pub fn bind_with<F>(path: PathBuf, dispatch: F) -> io::Result<Self>
    where
        F: Fn(Request, Sender<String>) + Send + Sync + 'static,
    {
        let owner = Identity::current()?;
        let first = Pipe::server(&path, &owner, true)?;
        let watchers = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let path_bg = path.clone();
        let watchers_bg = watchers.clone();
        let stop_bg = stop.clone();
        let dispatch = Arc::new(dispatch);
        let listener = thread::Builder::new().name("koral-ipc-listener".into()).spawn(move || {
            let mut next = first;
            let mut workers: Vec<JoinHandle<()>> = Vec::new();
            while !stop_bg.load(Ordering::Acquire) {
                let mut i = 0;
                while i < workers.len() {
                    if workers[i].is_finished() {
                        let _ = workers.swap_remove(i).join();
                    } else { i += 1; }
                }
                if workers.len() >= MAX_CONNECTIONS {
                    thread::sleep(POLL);
                    continue;
                }
                if let Err(error) = next.accept(&stop_bg) {
                    if matches!(error.raw_os_error(), Some(code) if code == ERROR_NO_DATA as i32 || code == ERROR_PIPE_NOT_CONNECTED as i32 || code == ERROR_BROKEN_PIPE as i32) {
                        unsafe { DisconnectNamedPipe(next.handle()); }
                        continue;
                    }
                    break;
                }
                // Keep a live instance before passing the connected one away.
                let replacement = match Pipe::server(&path_bg, &owner, false) {
                    Ok(pipe) => pipe,
                    Err(e) => {
                        crate::config::log(&format!("IPC listener replacement failed: {e}"));
                        break;
                    }
                };
                let pipe = std::mem::replace(&mut next, replacement);
                let (owner, watchers, stop, dispatch) =
                    (owner.clone(), watchers_bg.clone(), stop_bg.clone(), dispatch.clone());
                workers.push(thread::spawn(move || {
                    let _ = handle_client(pipe, &owner, &*dispatch, &watchers, &stop);
                }));
            }
            stop_bg.store(true, Ordering::Release);
            drop(next);
            for worker in workers { let _ = worker.join(); }
        })?;
        Ok(Self {
            path,
            watchers,
            stop,
            listener: Some(listener),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn publish(&self, pane_id: u64, event: &str) -> usize {
        if event.is_empty() || event.len() > MAX_LINE {
            return 0;
        }
        let Ok(mut watchers) = self.watchers.lock() else {
            return 0;
        };
        let mut count = 0;
        watchers.retain(|watcher| {
            if watcher.pane.is_none_or(|pane| pane == pane_id) {
                let sent = watcher.tx.try_send(event.to_owned()).is_ok();
                count += usize::from(sent);
                sent
            } else {
                true
            }
        });
        count
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Ok(mut watchers) = self.watchers.lock() {
            watchers.clear();
        }
        if let Some(listener) = self.listener.take() {
            let _ = listener.join();
        }
    }
}

fn handle_client<F>(
    pipe: Pipe,
    owner: &Identity,
    dispatch: &F,
    watchers: &Watchers,
    stop: &AtomicBool,
) -> io::Result<()>
where
    F: Fn(Request, Sender<String>),
{
    let line = pipe.read_frame(MAX_LINE, stop, Some(Instant::now() + IO_TIMEOUT))?;
    pipe.verify_client(owner)?;
    if !line.ends_with('\n') || line[..line.len() - 1].contains('\n') {
        return Err(invalid("expected exactly one request line"));
    }
    let response = match decode(&line) {
        Ok(Request::Watch { pane }) => {
            let id = NEXT_WATCH.fetch_add(1, Ordering::Relaxed);
            let (tx, rx) = mpsc::sync_channel(WATCH_QUEUE);
            watchers
                .lock()
                .map_err(|_| io::Error::other("watchers poisoned"))?
                .push(Watcher { id, pane, tx });
            let result = (|| {
                pipe.write_frame("OK\n", stop)?;
                while !stop.load(Ordering::Acquire) {
                    match rx.recv_timeout(POLL) {
                        Ok(event) => pipe.write_frame(&event, stop)?,
                        Err(RecvTimeoutError::Timeout) if pipe.connected() => {}
                        Err(_) => break,
                    }
                }
                Ok(())
            })();
            if let Ok(mut watchers) = watchers.lock() {
                watchers.retain(|w| w.id != id);
            }
            return result;
        }
        Ok(request) => {
            let (tx, rx) = mpsc::channel();
            dispatch(request, tx);
            let deadline = Instant::now() + IO_TIMEOUT;
            loop {
                match rx.recv_timeout(POLL) {
                    Ok(response) => break response,
                    Err(RecvTimeoutError::Timeout)
                        if !stop.load(Ordering::Acquire) && Instant::now() < deadline => {}
                    Err(_) => break "ERR timed out\n".to_owned(),
                }
            }
        }
        Err(error) => format!("ERR {error}\n"),
    };
    pipe.write_frame(&response, stop)?;
    // Prevent discarding unread bytes at server close. ACK is internal to
    // Windows transport; CLI results remain identical to Unix.
    let mut ack = [0; 1];
    pipe.read_exact(&mut ack, stop, Some(Instant::now() + IO_TIMEOUT))?;
    if ack != [1] {
        return Err(invalid("invalid IPC acknowledgement"));
    }
    Ok(())
}

fn connect(path: Option<PathBuf>, request: &Request) -> Result<Pipe, String> {
    let path = path
        .or_else(default_socket_path)
        .ok_or("no running koral pipe found")?;
    let owner = Identity::current().map_err(|e| e.to_string())?;
    let pipe = Pipe::client(&path, &owner)
        .map_err(|e| format!("cannot connect to {}: {e}", path.display()))?;
    let line = encode(request);
    if line.len() > MAX_LINE {
        return Err("IPC request too large".into());
    }
    pipe.write_frame(&line, &CLIENT_STOP)
        .map_err(|e| format!("write error: {e}"))?;
    Ok(pipe)
}

pub fn send(path: Option<PathBuf>, request: &Request) -> Result<String, String> {
    let pipe = connect(path, request)?;
    let reply = pipe
        .read_frame(
            MAX_RESPONSE,
            &CLIENT_STOP,
            Some(Instant::now() + IO_TIMEOUT),
        )
        .map_err(|e| format!("read error: {e}"))?;
    pipe.write_all(&[1], &CLIENT_STOP, Instant::now() + IO_TIMEOUT)
        .map_err(|e| e.to_string())?;
    if let Some(body) = reply.strip_prefix("OK\n") {
        Ok(body.trim_end_matches('\n').to_owned())
    } else if reply.trim() == "OK" {
        Ok(String::new())
    } else if let Some(err) = reply.strip_prefix("ERR ") {
        Err(err.trim().to_owned())
    } else {
        Err(format!("unexpected reply: {}", reply.trim()))
    }
}

pub fn watch(
    path: Option<PathBuf>,
    request: &Request,
    mut on_line: impl FnMut(&str),
) -> Result<(), String> {
    let pipe = connect(path, request)?;
    let header = pipe
        .read_frame(MAX_LINE, &CLIENT_STOP, Some(Instant::now() + IO_TIMEOUT))
        .map_err(|e| format!("read error: {e}"))?;
    if header != "OK\n" {
        return Err(header
            .strip_prefix("ERR ")
            .unwrap_or(&header)
            .trim()
            .to_owned());
    }
    loop {
        match pipe.read_frame(MAX_LINE, &CLIENT_STOP, None) {
            Ok(line) => on_line(line.trim_end_matches(['\r', '\n'])),
            Err(e)
                if matches!(e.raw_os_error(), Some(code) if code == ERROR_BROKEN_PIPE as i32 || code == ERROR_PIPE_NOT_CONNECTED as i32)
                    || e.kind() == io::ErrorKind::UnexpectedEof =>
            {
                return Ok(());
            }
            Err(e) => return Err(format!("stream read error: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remote_and_non_koral_endpoints_are_rejected() {
        for path in [
            r"\\remote\pipe\koral-1",
            r"C:\Temp\koral",
            r"\\.\pipe\other",
            r"\\.\pipe\koral-..\bad",
        ] {
            assert!(valid_endpoint(Path::new(path)).is_err(), "{path}");
        }
        assert!(valid_endpoint(&listen_path()).is_ok());
    }
    #[test]
    fn identity_includes_session_and_integrity() {
        let current = Identity::current().unwrap();
        assert_eq!(current, Identity::process(std::process::id()).unwrap());
        assert!(!current.sid.is_empty());
    }

    fn test_path(label: &str) -> PathBuf {
        PathBuf::from(format!("{PREFIX}test-{label}-{}", std::process::id()))
    }

    #[test]
    fn operating_system_denies_pipe_access_to_sid_not_on_dacl() {
        let actual = Identity::current().unwrap();
        // Give access exclusively to a different well-known SID. This uses
        // the kernel access check, without creating accounts or changing UAC.
        let other = Identity {
            sid: if actual.sid == "S-1-5-18" {
                "S-1-5-19"
            } else {
                "S-1-5-18"
            }
            .into(),
            ..actual.clone()
        };
        let path = test_path("acl");
        let _server = Pipe::server(&path, &other, true).unwrap();
        let error = Pipe::client(&path, &actual)
            .err()
            .expect("DACL must deny caller");
        assert_eq!(error.raw_os_error(), Some(5), "{error}");
    }

    #[test]
    fn kernel_peer_identity_rejects_wrong_session_and_integrity() {
        let actual = Identity::current().unwrap();
        let path = test_path("identity");
        let server = Pipe::server(&path, &actual, true).unwrap();
        let client = Pipe::client(&path, &actual).unwrap();
        server.accept(&CLIENT_STOP).unwrap();
        client
            .write_frame(&encode(&Request::List), &CLIENT_STOP)
            .unwrap();
        server
            .read_frame(MAX_LINE, &CLIENT_STOP, Some(Instant::now() + IO_TIMEOUT))
            .unwrap();
        assert!(server.verify_client(&actual).is_ok());
        for expected in [
            Identity {
                session: actual.session.wrapping_add(1),
                ..actual.clone()
            },
            Identity {
                integrity: actual.integrity.wrapping_add(1),
                ..actual.clone()
            },
            Identity {
                sid: "S-1-0-0".into(),
                ..actual.clone()
            },
        ] {
            assert_eq!(
                server.verify_client(&expected).unwrap_err().kind(),
                io::ErrorKind::PermissionDenied
            );
        }
    }

    #[test]
    fn malformed_frames_and_stalled_connections_do_not_dispatch_or_block_shutdown() {
        let path = test_path("malformed");
        let actual = Identity::current().unwrap();
        let calls = Arc::new(AtomicU64::new(0));
        let seen = calls.clone();
        let server = Server::bind_with(path.clone(), move |_, tx| {
            seen.fetch_add(1, Ordering::Relaxed);
            let _ = tx.send("OK\n".into());
        })
        .unwrap();
        for frame in [
            0u32.to_le_bytes().to_vec(),
            ((MAX_LINE + 1) as u32).to_le_bytes().to_vec(),
            vec![1, 0, 0, 0, 0xff],
        ] {
            let client = Pipe::client(&path, &actual).unwrap();
            client
                .write_all(&frame, &CLIENT_STOP, Instant::now() + IO_TIMEOUT)
                .unwrap();
            let mut reply = [0; 1];
            let error = client
                .read_exact(&mut reply, &CLIENT_STOP, Some(Instant::now() + IO_TIMEOUT))
                .unwrap_err();
            assert_ne!(
                error.kind(),
                io::ErrorKind::TimedOut,
                "invalid frame was not rejected promptly"
            );
        }
        let stalled = Pipe::client(&path, &actual).unwrap();
        stalled
            .write_all(&[1], &CLIENT_STOP, Instant::now() + IO_TIMEOUT)
            .unwrap();
        assert!(send(Some(path.clone()), &Request::List).is_ok());
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        let start = Instant::now();
        drop(server);
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "shutdown took {:?}",
            start.elapsed()
        );
        drop(stalled);
        assert!(send(Some(path), &Request::List).is_err());
    }
}
