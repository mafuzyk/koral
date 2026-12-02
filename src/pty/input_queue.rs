//! Bounded FIFO for the asynchronous Windows PTY writer. A message is admitted
//! atomically, and its storage remains charged while a partial write is in flight.
//! Control traffic has reserved capacity, not permission to overtake earlier input.
use std::collections::VecDeque;
use std::io::{self, ErrorKind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

const NORMAL_BYTES: usize = 8 * 1024 * 1024;
const NORMAL_MESSAGES: usize = 4096;
const RESERVED_BYTES: usize = 1024 * 1024;
const RESERVED_MESSAGES: usize = 256;

#[derive(Default)]
struct State {
    pending: VecDeque<Box<[u8]>>,
    bytes: usize,
    messages: usize,
    closed: bool,
}

#[derive(Clone)]
pub struct WindowsInputQueue {
    inner: Arc<(Mutex<State>, Condvar)>,
    normal_bytes: usize,
    normal_messages: usize,
    reserved_bytes: usize,
    reserved_messages: usize,
}

impl Default for WindowsInputQueue {
    fn default() -> Self {
        Self::with_limits(
            NORMAL_BYTES,
            NORMAL_MESSAGES,
            RESERVED_BYTES,
            RESERVED_MESSAGES,
        )
    }
}

impl WindowsInputQueue {
    pub fn with_limits(
        normal_bytes: usize,
        normal_messages: usize,
        reserved_bytes: usize,
        reserved_messages: usize,
    ) -> Self {
        Self {
            inner: Arc::new((Mutex::new(State::default()), Condvar::new())),
            normal_bytes,
            normal_messages,
            reserved_bytes,
            reserved_messages,
        }
    }

    pub fn send(&self, bytes: Vec<u8>) -> Result<(), &'static str> {
        self.enqueue(bytes, false)
    }

    pub fn send_control(&self, bytes: Vec<u8>) -> Result<(), &'static str> {
        self.enqueue(bytes, true)
    }

    fn enqueue(&self, bytes: Vec<u8>, control: bool) -> Result<(), &'static str> {
        let (lock, ready) = &*self.inner;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        if state.closed {
            return Err("terminal input is closed");
        }
        if bytes.is_empty() {
            return Ok(());
        }
        let byte_limit =
            self.normal_bytes
                .saturating_add(if control { self.reserved_bytes } else { 0 });
        let message_limit =
            self.normal_messages
                .saturating_add(if control { self.reserved_messages } else { 0 });
        if bytes.len() > byte_limit {
            return Err("input exceeds terminal queue limit");
        }
        if state.bytes > byte_limit - bytes.len() || state.messages >= message_limit {
            return Err("terminal input queue is full; retry after it drains");
        }
        state.bytes += bytes.len();
        state.messages += 1;
        state.pending.push_back(bytes.into_boxed_slice());
        ready.notify_one();
        Ok(())
    }

    pub fn close(&self) {
        let (lock, ready) = &*self.inner;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        state.closed = true;
        state.pending.clear();
        state.bytes = 0;
        state.messages = 0;
        ready.notify_all();
    }

    fn next(&self, closed: &AtomicBool) -> Option<Box<[u8]>> {
        let (lock, ready) = &*self.inner;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if state.closed || closed.load(Ordering::Acquire) {
                return None;
            }
            if let Some(bytes) = state.pending.pop_front() {
                return Some(bytes);
            }
            state = ready
                .wait_timeout(state, Duration::from_millis(50))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    fn complete(&self, size: usize) {
        let mut state = self.inner.0.lock().unwrap_or_else(|e| e.into_inner());
        if !state.closed {
            state.bytes -= size;
            state.messages -= 1;
        }
    }

    pub fn usage(&self) -> (usize, usize) {
        let state = self.inner.0.lock().unwrap_or_else(|e| e.into_inner());
        (state.bytes, state.messages)
    }

    pub fn drain_to(
        &self,
        closed: &AtomicBool,
        mut write: impl FnMut(&[u8]) -> io::Result<usize>,
    ) -> io::Result<()> {
        let result = (|| {
            while let Some(bytes) = self.next(closed) {
                let mut sent = 0;
                while sent < bytes.len() {
                    if closed.load(Ordering::Acquire)
                        || self
                            .inner
                            .0
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .closed
                    {
                        return Ok(());
                    }
                    match write(&bytes[sent..]) {
                        Ok(0) => return Err(ErrorKind::WriteZero.into()),
                        Ok(n) => sent += n,
                        Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                        Err(e) if e.kind() == ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(5))
                        }
                        Err(e) => return Err(e),
                    }
                }
                self.complete(bytes.len());
            }
            Ok(())
        })();
        self.close();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::time::Instant;

    #[test]
    fn saturation_charges_inflight_preserves_fifo_and_recovers() {
        let queue = WindowsInputQueue::with_limits(8, 2, 4, 2);
        let closed = Arc::new(AtomicBool::new(false));
        let gate = Arc::new(AtomicBool::new(false));
        let attempts = Arc::new(AtomicUsize::new(0));
        let output = Arc::new(Mutex::new(Vec::new()));
        queue.send(b"abcd".to_vec()).unwrap();
        let worker = {
            let (queue, closed, gate, attempts, output) = (
                queue.clone(),
                closed.clone(),
                gate.clone(),
                attempts.clone(),
                output.clone(),
            );
            std::thread::spawn(move || {
                queue.drain_to(&closed, |bytes| {
                    attempts.fetch_add(1, Ordering::Relaxed);
                    if !gate.load(Ordering::Acquire) {
                        return Err(ErrorKind::WouldBlock.into());
                    }
                    let n = bytes.len().min(2);
                    output.lock().unwrap().extend_from_slice(&bytes[..n]);
                    Ok(n)
                })
            })
        };
        let deadline = Instant::now() + Duration::from_secs(2);
        while attempts.load(Ordering::Relaxed) == 0 && Instant::now() < deadline {
            std::thread::yield_now();
        }
        assert!(attempts.load(Ordering::Relaxed) > 0);
        queue.send(b"efgh".to_vec()).unwrap();
        assert_eq!(queue.usage(), (8, 2));
        assert!(queue.send(b"REJECTED".to_vec()).is_err());
        queue.send_control(b"\x03".to_vec()).unwrap();
        queue.send_control(b"rst".to_vec()).unwrap();
        assert!(queue.send_control(b"x".to_vec()).is_err());
        assert_eq!(queue.usage(), (12, 4));
        gate.store(true, Ordering::Release);
        let deadline = Instant::now() + Duration::from_secs(2);
        while queue.usage() != (0, 0) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(queue.usage(), (0, 0));
        queue.send(b"last".to_vec()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while queue.usage() != (0, 0) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(queue.usage(), (0, 0));
        queue.close();
        worker.join().unwrap().unwrap();
        assert_eq!(&*output.lock().unwrap(), b"abcdefgh\x03rstlast");
        assert!(queue.send(b"x".to_vec()).is_err());
    }

    #[test]
    fn concurrent_admissions_are_atomic_and_transport_failure_closes_queue() {
        let queue = WindowsInputQueue::with_limits(32, 8, 0, 0);
        let workers: Vec<_> = (0..16)
            .map(|i| {
                let queue = queue.clone();
                std::thread::spawn(move || queue.send(vec![i; 4]).is_ok())
            })
            .collect();
        let accepted = workers
            .into_iter()
            .map(|w| w.join().unwrap())
            .filter(|ok| *ok)
            .count();
        assert_eq!(accepted, 8);
        assert_eq!(queue.usage(), (32, 8));
        let error = queue
            .drain_to(&AtomicBool::new(false), |_| {
                Err(ErrorKind::BrokenPipe.into())
            })
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::BrokenPipe);
        assert_eq!(queue.usage(), (0, 0));
        assert!(queue.send_control(vec![0]).is_err());
    }
}
