// A bounded, event-driven DAG scheduler. Only earlier declarations can be
// dependencies. This gives a stable failure order without runtime cycle checks.
mod flow_io;
use super::*;
use std::path::PathBuf;
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};
const MAX_TASKS: usize = 16;
const MAX_INPUT: usize = 4 << 20;
const USAGE: &str =
    "Usage: flow tasks PLAN.flowtasks --jobs N [--read NAME=PATH] [--create NAME=PATH]";
enum Action {
    Execute {
        file: String,
        source: String,
        program: Box<Program>,
    },
    Read(PathBuf),
    Create(PathBuf),
}
struct Task {
    name: String,
    action: Action,
    deps: Vec<usize>,
    stdin: bool,
    publish: bool,
    cancel: AtomicBool,
}

fn read(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(limit as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() > limit {
        return Err(format!(
            "Flow error F3008 — Task size limit exceeded at {}",
            path.display()
        ));
    }
    Ok(bytes)
}

fn load(path: &Path, collections: bool, mut grants: flow_io::Grants) -> Result<Vec<Task>, String> {
    let plan = String::from_utf8(read(path, 65536)?).map_err(|_| "Expected UTF-8 task plan")?;
    let mut lines = plan.trim_start_matches('\u{feff}').lines();
    if lines.next() != Some("FlowTasks 1") {
        return Err("Expected FlowTasks 1 header".into());
    }
    let mut tasks: Vec<Task> = Vec::new();
    let mut remaining = 8 << 20;
    for (i, line) in lines.enumerate() {
        let fields: Vec<_> = line.split_whitespace().collect();
        if fields.is_empty() || fields[0].starts_with('#') {
            continue;
        }
        let invalid = || format!("Invalid task at {}:{}", path.display(), i + 2);
        let [name, file, inputs @ ..] = fields.as_slice() else {
            return Err(invalid());
        };
        if tasks.len() == MAX_TASKS {
            return Err("Flow error F3008 — Limit of 16 tasks".into());
        }
        if *name == "stdin"
            || name.len() > 64
            || !name.starts_with(|c: char| c.is_ascii_lowercase())
            || !name
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
            || tasks.iter().any(|t| t.name == *name)
        {
            return Err(format!("{}: invalid or duplicate name", invalid()));
        }
        let stdin = inputs == ["stdin"];
        let mut deps = Vec::new();
        if !stdin {
            for input in inputs {
                let idx = tasks.iter().position(|t| t.name == *input).ok_or_else(|| {
                    format!("{}: expected an earlier task named {input}", invalid())
                })?;
                if deps.contains(&idx) {
                    return Err(format!("{}: duplicate input {input}", invalid()));
                }
                if matches!(tasks[idx].action, Action::Create(_)) {
                    return Err("FlowIO.create must be a terminal task".into());
                }
                tasks[idx].publish = false;
                deps.push(idx);
            }
        }
        let action = match *file {
            "FlowIO.read" if inputs.is_empty() => Action::Read(grants.take(name, file)?),
            "FlowIO.create" if !deps.is_empty() => Action::Create(grants.take(name, file)?),
            "FlowIO.read" | "FlowIO.create" => {
                return Err(format!("{}: invalid FlowIO inputs", invalid()))
            }
            _ => load_program(path, file, collections, &mut remaining)?,
        };
        tasks.push(Task {
            name: name.to_string(),
            action,
            deps,
            stdin,
            publish: true,
            cancel: AtomicBool::new(false),
        });
    }
    if tasks.is_empty() {
        return Err("Empty task plan".into());
    }
    grants.finish()?;
    Ok(tasks)
}
fn load_program(
    path: &Path,
    file: &str,
    collections: bool,
    remaining: &mut usize,
) -> Result<Action, String> {
    let invalid = || format!("Invalid task filename {file}");
    let stem = file
        .strip_suffix(".flow")
        .or_else(|| file.strip_suffix(".flowb"))
        .ok_or_else(invalid)?;
    if stem.is_empty()
        || !stem
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        return Err(invalid());
    }
    let target = path.with_file_name(file);
    if !std::fs::symlink_metadata(&target)
        .map_err(|e| format!("{file}: {e}"))?
        .is_file()
    {
        return Err(format!(
            "{file}: expected a regular file beside the task plan"
        ));
    }
    let bytes = read(&target, *remaining)?;
    *remaining -= bytes.len();
    let file = target.display().to_string();
    let (program, source) = if file.ends_with(".flowb") {
        let (typed, _) = bytecode::decode(&bytes, false)
            .map_err(|e| format!("Flow error F4001 — {e} in {file}"))?;
        (typed.into_program(), String::new())
    } else {
        let source = String::from_utf8(bytes)
            .map_err(|_| format!("Flow error F1001 — Invalid UTF-8 in {file}"))?;
        let text = source.strip_prefix('\u{feff}').unwrap_or(&source);
        let typed = compile_profile(text, collections).map_err(|e| e.render(&file, text))?;
        (typed.into_program(), source)
    };
    Ok(Action::Execute {
        file,
        source,
        program: Box::new(program),
    })
}
impl Task {
    fn execute(&self, data: Vec<u8>, budget: u64) -> Result<Vec<u8>, String> {
        match &self.action {
            Action::Read(path) => flow_io::read_text(path),
            // Stage output. Nothing touches the destination until every task succeeds.
            Action::Create(_) => Ok(data),
            Action::Execute {
                program,
                file,
                source,
            } => {
                let mut output = Vec::new();
                runtime::run_program(
                    program,
                    data.as_slice(),
                    &mut output,
                    budget,
                    false,
                    Some(&self.cancel),
                )
                .map_err(|e| e.render(file, source))?;
                Ok(output)
            }
        }
    }
}

enum State {
    Pending,
    Running,
    Done(Vec<u8>),
}
fn input(task: &Task, states: &[State], stdin: &[u8]) -> Result<Vec<u8>, String> {
    if task.stdin {
        return Ok(stdin.to_vec());
    }
    let mut bytes = Vec::new();
    for &i in &task.deps {
        let State::Done(part) = &states[i] else {
            unreachable!()
        };
        if bytes.len() + part.len() > MAX_INPUT {
            return Err("Flow error F3008 — Task input exceeds 4 MiB".into());
        }
        bytes.extend(part);
    }
    Ok(bytes)
}

fn schedule(
    tasks: &[Task],
    workers: usize,
    budget: u64,
    stdin: &[u8],
) -> Result<Vec<State>, String> {
    let mut states: Vec<_> = tasks.iter().map(|_| State::Pending).collect();
    let mut limit = tasks.len();
    let mut failure = None;
    thread::scope(|scope| {
        let (tx, rx) = mpsc::channel();
        let mut active = 0;
        loop {
            while active < workers {
                let Some(index) = (0..limit).find(|&i| {
                    matches!(states[i], State::Pending)
                        && tasks[i]
                            .deps
                            .iter()
                            .all(|&d| matches!(states[d], State::Done(_)))
                }) else {
                    break;
                };
                let task = &tasks[index];
                let data = input(task, &states, stdin);
                states[index] = State::Running;
                let send = tx.clone();
                let spawn = thread::Builder::new()
                    .name(format!("flow-{}", task.name))
                    .stack_size(8 << 20)
                    .spawn_scoped(scope, move || {
                        // Always notify the scheduler, even if a worker unwinds.
                        let result = std::panic::catch_unwind(|| {
                            data.and_then(|data| task.execute(data, budget))
                        })
                        .unwrap_or_else(|_| Err("Task worker stopped unexpectedly".into()));
                        let _ = send.send((index, result));
                    });
                if let Err(e) = spawn {
                    for t in tasks {
                        t.cancel.store(true, Ordering::Relaxed)
                    }
                    return Err(format!("Cannot start task {}: {e}", task.name));
                }
                active += 1;
            }
            if active == 0 {
                break;
            }
            let (index, result) = rx.recv().map_err(|_| "Task worker stopped")?;
            active -= 1;
            if index >= limit {
                continue;
            }
            match result {
                Ok(output) => states[index] = State::Done(output),
                Err(error) => {
                    limit = index;
                    failure = Some(format!("{error}\nTask {}", tasks[index].name));
                    for t in &tasks[index + 1..] {
                        t.cancel.store(true, Ordering::Relaxed)
                    }
                }
            }
        }
        if let Some(error) = failure {
            return Err(error);
        }
        Ok(states)
    })
}

pub fn run(args: &[String], collections: bool, budget: u64) -> Result<(), String> {
    let [path, flag, count, permissions @ ..] = args else {
        return Err(USAGE.into());
    };
    if !path.ends_with(".flowtasks") || flag != "--jobs" {
        return Err(USAGE.into());
    }
    let workers = count
        .parse()
        .ok()
        .filter(|n| (1..=8).contains(n))
        .ok_or(USAGE)?;
    let tasks = load(
        Path::new(path),
        collections,
        flow_io::Grants::parse(permissions)?,
    )?;
    let mut stdin = Vec::new();
    if tasks.iter().any(|t| t.stdin) {
        io::stdin()
            .lock()
            .take(MAX_INPUT as u64 + 1)
            .read_to_end(&mut stdin)
            .map_err(|e| e.to_string())?;
        if stdin.len() > MAX_INPUT {
            return Err("Flow error F3008 — Task input exceeds 4 MiB".into());
        }
    }
    let states = schedule(&tasks, workers, budget, &stdin)?;
    let mut output = Vec::new();
    let mut staged = None;
    for (task, state) in tasks.iter().zip(states) {
        let State::Done(data) = state else {
            return Err("Incomplete task plan".into());
        };
        if let Action::Create(path) = &task.action {
            staged = Some((path, data));
        } else if task.publish {
            if output.len() + data.len() > 16 << 20 {
                return Err("Flow error F3008 — Task output exceeds 16 MiB".into());
            }
            output.extend(data);
        }
    }
    if let Some((path, data)) = staged {
        flow_io::create(path, &data)?;
    }
    io::stdout()
        .lock()
        .write_all(&output)
        .map_err(|e| e.to_string())
}
