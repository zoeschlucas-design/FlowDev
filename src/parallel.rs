// Ordered data parallelism. Each worker owns a fresh VM per input line.
// Rendezvous channels bound completed results to one per worker.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{sync::mpsc, thread};
struct CancelOnExit<'a>(&'a AtomicBool);
impl Drop for CancelOnExit<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed)
    }
}
pub const USAGE: &str = "Usage: flow parallel FILE --jobs N (1 through 8)";
pub fn run(
    typed: check::Typed,
    jobs: usize,
    budget: u64,
    path: &str,
    source: &str,
) -> Result<(), String> {
    let mut data = Vec::new();
    io::stdin()
        .lock()
        .take(8 * 1024 * 1024 + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() > 8 * 1024 * 1024 {
        return Err("Flow error F3008 — Parallel input exceeds 8 MiB".into());
    }
    let records: Vec<_> = data.split_inclusive(|b| *b == b'\n').take(4097).collect();
    if records.len() > 4096 {
        return Err("Flow error F3008 — Parallel input exceeds 4096 records".into());
    }
    if records.is_empty() {
        return Ok(());
    }
    let workers = jobs.min(records.len());
    let program = typed.into_program();
    let mut stdout = io::stdout().lock();
    let mut remaining = 16 * 1024 * 1024usize;
    let cancelled = AtomicBool::new(false);
    thread::scope(|scope| {
        let _guard = CancelOnExit(&cancelled);
        let mut results = Vec::new();
        for worker in 0..workers {
            let (tx, rx) = mpsc::sync_channel(0);
            results.push(rx);
            let records = &records;
            let program = &program;
            let flag = &cancelled;
            thread::Builder::new()
                .name(format!("flow-{worker}"))
                .stack_size(8 * 1024 * 1024)
                .spawn_scoped(scope, move || {
                    for input in records.iter().skip(worker).step_by(workers) {
                        let mut output = Vec::new();
                        let status = runtime::run_program(
                            program,
                            *input,
                            &mut output,
                            budget,
                            false,
                            Some(flag),
                        );
                        if tx.send((output, status)).is_err() {
                            break;
                        }
                    }
                })
                .map_err(|e| format!("Cannot start Flow worker: {e}"))?;
        }
        // Dropping receivers on the earliest failing record also releases
        // workers blocked on later results. No later output is committed.
        for i in 0..records.len() {
            let (output, status) = results[i % workers]
                .recv()
                .map_err(|_| "Flow worker stopped")?;
            status.map_err(|e| {
                format!(
                    "{}\nParallel input record {}",
                    e.render(path, source),
                    i + 1
                )
            })?;
            remaining = remaining.checked_sub(output.len()).ok_or_else(|| {
                format!(
                    "Flow error F3008 — Parallel output exceeds 16 MiB at record {}",
                    i + 1
                )
            })?;
            stdout.write_all(&output).map_err(|e| e.to_string())?;
        }
        stdout.flush().map_err(|e| e.to_string())
    })
}
