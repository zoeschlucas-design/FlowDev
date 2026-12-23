//! Zero-dependency capability-gated structured concurrency: thread-backed tasks and typed channels.

use crate::net_http::Capabilities;
use std::fmt;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConcurrencyError {
    CapabilityDenied(String),
    Disconnected(String),
    Timeout(String),
    Panicked(String),
    Poisoned(String),
}

impl fmt::Display for ConcurrencyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CapabilityDenied(msg) => write!(f, "Flow error F5002 — {msg}"),
            Self::Disconnected(msg) => write!(f, "Channel disconnected: {msg}"),
            Self::Timeout(msg) => write!(f, "Concurrency timeout: {msg}"),
            Self::Panicked(msg) => write!(f, "Task panicked: {msg}"),
            Self::Poisoned(msg) => write!(f, "Channel lock poisoned: {msg}"),
        }
    }
}

impl std::error::Error for ConcurrencyError {}

fn require_concurrency(caps: Capabilities) -> Result<(), ConcurrencyError> {
    if caps.concurrency {
        Ok(())
    } else {
        Err(ConcurrencyError::CapabilityDenied(
            "Concurrency capability denied (pass --concurrency to enable)".to_string(),
        ))
    }
}

/// Cloneable multi-producer, multi-consumer typed channel backed by std::sync::mpsc.
#[derive(Debug)]
pub struct Channel<T> {
    tx: mpsc::Sender<T>,
    rx: Arc<Mutex<mpsc::Receiver<T>>>,
}

impl<T> Clone for Channel<T> {
    fn clone(&self) -> Self {
        Self {
            tx: self.tx.clone(),
            rx: Arc::clone(&self.rx),
        }
    }
}

impl<T> Channel<T> {
    pub fn new(caps: Capabilities) -> Result<Self, ConcurrencyError> {
        require_concurrency(caps)?;
        let (tx, rx) = mpsc::channel();
        Ok(Self {
            tx,
            rx: Arc::new(Mutex::new(rx)),
        })
    }

    pub fn send(&self, value: T) -> Result<(), ConcurrencyError> {
        self.tx
            .send(value)
            .map_err(|_| ConcurrencyError::Disconnected("Receiver dropped".to_string()))
    }

    pub fn recv(&self, timeout: Duration) -> Result<T, ConcurrencyError> {
        let guard = self.rx.lock().map_err(|_| {
            ConcurrencyError::Poisoned("Channel receiver lock poisoned".to_string())
        })?;
        guard.recv_timeout(timeout).map_err(|err| match err {
            mpsc::RecvTimeoutError::Timeout => {
                ConcurrencyError::Timeout("Timed out waiting to receive from channel".to_string())
            }
            mpsc::RecvTimeoutError::Disconnected => {
                ConcurrencyError::Disconnected("All senders dropped".to_string())
            }
        })
    }

    pub fn try_recv(&self) -> Result<Option<T>, ConcurrencyError> {
        let guard = self.rx.lock().map_err(|_| {
            ConcurrencyError::Poisoned("Channel receiver lock poisoned".to_string())
        })?;
        match guard.try_recv() {
            Ok(v) => Ok(Some(v)),
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(mpsc::TryRecvError::Disconnected) => Err(ConcurrencyError::Disconnected(
                "All senders dropped".to_string(),
            )),
        }
    }
}

/// Handle to a spawned concurrent task with bounded-timeout joining.
pub struct TaskHandle<T> {
    result_rx: mpsc::Receiver<Result<T, String>>,
    join_handle: Option<thread::JoinHandle<()>>,
}

/// Spawns a capability-gated OS thread executing f, returning a bounded-join TaskHandle.
pub fn spawn_task<T, F>(caps: Capabilities, f: F) -> Result<TaskHandle<T>, ConcurrencyError>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    require_concurrency(caps)?;
    let (tx, rx) = mpsc::sync_channel(1);
    let join_handle = thread::Builder::new()
        .name("flow-task".to_string())
        .spawn(move || {
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
                .map_err(|_| "Spawned Flow task panicked".to_string());
            let _ = tx.send(outcome);
        })
        .map_err(|e| ConcurrencyError::Panicked(format!("Failed to spawn OS thread: {e}")))?;
    Ok(TaskHandle {
        result_rx: rx,
        join_handle: Some(join_handle),
    })
}

/// Joins a spawned task with a bounded timeout so callers and tests never hang.
pub fn join_task<T>(mut handle: TaskHandle<T>, timeout: Duration) -> Result<T, ConcurrencyError> {
    let outcome = handle
        .result_rx
        .recv_timeout(timeout)
        .map_err(|err| match err {
            mpsc::RecvTimeoutError::Timeout => {
                ConcurrencyError::Timeout("Timed out waiting for task to finish".to_string())
            }
            mpsc::RecvTimeoutError::Disconnected => {
                ConcurrencyError::Panicked("Task exited without producing a result".to_string())
            }
        })?;
    if let Some(jh) = handle.join_handle.take() {
        let _ = jh.join();
    }
    outcome.map_err(ConcurrencyError::Panicked)
}
