use super::{IO_TIMEOUT, MAX_LINE, Request, decode, encode};
use crate::pty::UserEvent;
use std::fs::Permissions;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use winit::event_loop::EventLoopProxy;
pub fn listen_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    dir.join(format!("koral-{}.sock", std::process::id()))
}

pub fn default_socket_path() -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("KORAL_SOCKET").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(explicit));
    }
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)?;
    let mut candidates: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("koral-") && name.ends_with(".sock"))
        })
        .collect();
    candidates.sort();
    candidates
        .into_iter()
        .rev()
        .find(|path| UnixStream::connect(path).is_ok())
}

type WatcherList = Arc<Mutex<Vec<(Option<u64>, Sender<String>)>>>;

pub struct Server {
    path: PathBuf,
    watchers: WatcherList,
}

impl Server {
    pub fn start(proxy: EventLoopProxy<UserEvent>) -> std::io::Result<Self> {
        Self::bind_with(listen_path(), move |request, reply| {
            let _ = proxy.send_event(UserEvent::Ipc(request, reply));
        })
    }

    pub fn bind_with<F>(path: PathBuf, dispatch: F) -> std::io::Result<Self>
    where
        F: Fn(Request, Sender<String>) + Send + 'static,
    {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        std::fs::set_permissions(&path, Permissions::from_mode(0o600))?;
        let watchers: WatcherList = Arc::new(Mutex::new(Vec::new()));
        let watchers_bg = watchers.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else {
                    break;
                };
                handle_client(stream, &dispatch, &watchers_bg);
            }
        });
        Ok(Self { path, watchers })
    }

    pub fn publish(&self, pane_id: u64, ndjson_line: &str) -> usize {
        let Ok(mut list) = self.watchers.lock() else {
            return 0;
        };
        let mut delivered = 0usize;
        list.retain(|(filter, tx)| {
            if filter.is_none_or(|target| target == pane_id) {
                let ok = tx.send(ndjson_line.to_string()).is_ok();
                if ok {
                    delivered += 1;
                }
                ok
            } else {
                true
            }
        });
        delivered
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Ok(mut list) = self.watchers.lock() {
            list.clear();
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(target_os = "linux")]
pub fn verify_peer(stream: &UnixStream) -> bool {
    use std::os::unix::io::AsRawFd;
    const SOL_SOCKET: i32 = 1;
    const SO_PEERCRED: i32 = 17;
    #[repr(C)]
    struct UCred {
        pid: i32,
        uid: u32,
        gid: u32,
    }
    unsafe extern "C" {
        fn geteuid() -> u32;
        fn getsockopt(
            sockfd: i32,
            level: i32,
            optname: i32,
            optval: *mut UCred,
            optlen: *mut u32,
        ) -> i32;
    }
    let mut cred = UCred {
        pid: 0,
        uid: u32::MAX,
        gid: u32::MAX,
    };
    let mut len = std::mem::size_of::<UCred>() as u32;
    // SAFETY: `cred` matches kernel `struct ucred` and `len` is initialized to its byte size.
    let rc = unsafe {
        getsockopt(
            stream.as_raw_fd(),
            SOL_SOCKET,
            SO_PEERCRED,
            &mut cred,
            &mut len,
        )
    };
    // SAFETY: `geteuid()` has no preconditions and returns the effective UID of this process.
    rc == 0 && cred.uid == unsafe { geteuid() }
}

#[cfg(not(target_os = "linux"))]
pub fn verify_peer(_stream: &UnixStream) -> bool {
    true
}

fn handle_client<F>(mut stream: UnixStream, dispatch: &F, watchers: &WatcherList)
where
    F: Fn(Request, Sender<String>),
{
    if !verify_peer(&stream) {
        let _ = stream.write_all(b"ERR unauthorized\n");
        let _ = stream.flush();
        return;
    }
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let mut line = String::new();
    let Ok(read) = reader.by_ref().take(MAX_LINE as u64).read_line(&mut line) else {
        return;
    };
    if read == 0 {
        return;
    }
    match decode(&line) {
        Ok(Request::Watch { pane }) => {
            let watchers = watchers.clone();
            std::thread::spawn(move || {
                let (tx, rx) = mpsc::channel::<String>();
                if let Ok(mut list) = watchers.lock() {
                    list.push((pane, tx));
                }
                if stream.write_all(b"OK\n").is_err() || stream.flush().is_err() {
                    return;
                }
                loop {
                    match rx.recv_timeout(Duration::from_millis(500)) {
                        Ok(event_line) => {
                            if stream.write_all(event_line.as_bytes()).is_err()
                                || stream.write_all(b"\n").is_err()
                                || stream.flush().is_err()
                            {
                                break;
                            }
                        }
                        Err(RecvTimeoutError::Timeout) => continue,
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
            });
        }
        Ok(request) => {
            let (tx, rx) = mpsc::channel();
            dispatch(request, tx);
            let response = rx
                .recv_timeout(IO_TIMEOUT)
                .unwrap_or_else(|_| "ERR timed out\n".to_string());
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.flush();
        }
        Err(error) => {
            let response = format!("ERR {error}\n");
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.flush();
        }
    }
}

pub fn watch(
    socket: Option<PathBuf>,
    request: &Request,
    mut on_line: impl FnMut(&str),
) -> Result<(), String> {
    let path = socket
        .or_else(default_socket_path)
        .ok_or_else(|| "no running koral socket found".to_string())?;
    let mut stream = UnixStream::connect(&path)
        .map_err(|e| format!("cannot connect to {}: {e}", path.display()))?;
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    stream
        .write_all(encode(request).as_bytes())
        .map_err(|e| format!("write error: {e}"))?;
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let _ = stream.set_read_timeout(None);
    let mut reader = BufReader::new(stream);
    let mut header = String::new();
    let n = reader
        .read_line(&mut header)
        .map_err(|e| format!("read error: {e}"))?;
    if n == 0 {
        return Err("connection closed before acknowledgement".to_string());
    }
    if header != "OK\n" {
        return if let Some(err) = header.strip_prefix("ERR ") {
            Err(err.trim().to_string())
        } else {
            Err(format!("unexpected reply: {}", header.trim()))
        };
    }
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => return Ok(()),
            Ok(_) => on_line(line.trim_end_matches(['\r', '\n'])),
            Err(e) => return Err(format!("stream read error: {e}")),
        }
    }
}

pub fn send(socket: Option<PathBuf>, request: &Request) -> Result<String, String> {
    let path = socket
        .or_else(default_socket_path)
        .ok_or_else(|| "no running koral socket found".to_string())?;
    let mut stream = UnixStream::connect(&path)
        .map_err(|e| format!("cannot connect to {}: {e}", path.display()))?;
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    stream
        .write_all(encode(request).as_bytes())
        .map_err(|e| format!("write error: {e}"))?;
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let mut reply = String::new();
    stream
        .read_to_string(&mut reply)
        .map_err(|e| format!("read error: {e}"))?;
    if let Some(body) = reply.strip_prefix("OK\n") {
        Ok(body.trim_end_matches('\n').to_string())
    } else if reply.trim() == "OK" {
        Ok(String::new())
    } else if let Some(err) = reply.strip_prefix("ERR ") {
        Err(err.trim().to_string())
    } else {
        Err(format!("unexpected reply: {}", reply.trim()))
    }
}
