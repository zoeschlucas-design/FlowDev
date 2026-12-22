// Offline, single-version dependency resolution for local Flow source packages.
#![forbid(unsafe_code)]
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, String>;
type Version = [u32; 3];
type Requirements = BTreeMap<String, Constraint>;
type Solution = BTreeMap<String, Version>;
const MAX: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug)]
struct Constraint {
    min: Version,
    compatible: bool,
}
impl Constraint {
    fn matches(&self, v: Version) -> bool {
        if !self.compatible {
            return self.min == v;
        }
        let significant = self.min.iter().position(|&x| x != 0).unwrap_or(2);
        v >= self.min && v[..=significant] == self.min[..=significant]
    }
}
fn version(s: &str) -> Result<Version> {
    let nums: Vec<_> = s
        .split('.')
        .map(|n| n.parse::<u32>().ok().filter(|v| v.to_string() == n))
        .collect();
    match nums.as_slice() {
        [Some(a), Some(b), Some(c)] => Ok([*a, *b, *c]),
        _ => Err(format!("Invalid version {s}")),
    }
}
fn label(v: Version) -> String {
    format!("{}.{}.{}", v[0], v[1], v[2])
}
fn valid(name: &str) -> bool {
    name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        && !matches!(name, "aux" | "prn" | "nul" | "con")
        && !(name.len() == 4
            && (name.starts_with("com") || name.starts_with("lpt"))
            && name.ends_with(|c: char| c.is_ascii_digit()))
}
fn manifest(s: &str) -> Result<Requirements> {
    let mut deps = Requirements::new();
    for line in s
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let fields: Vec<_> = line.split_whitespace().collect();
        let [name, range] = fields.as_slice() else {
            return Err(format!("Expected package and version: {line}"));
        };
        if !valid(name) {
            return Err(format!("Invalid package name {name}"));
        }
        let constraint = Constraint {
            min: version(range.strip_prefix('^').unwrap_or(range))?,
            compatible: range.starts_with('^'),
        };
        if deps.insert(name.to_string(), constraint).is_some() {
            return Err(format!("Duplicate dependency {name}"));
        }
        if deps.len() > 128 {
            return Err("Too many dependencies".into());
        }
    }
    Ok(deps)
}
fn read(path: &Path, limit: usize) -> Result<String> {
    let mut s = String::new();
    if !path
        .symlink_metadata()
        .map_err(|e| format!("{}: {e}", path.display()))?
        .is_file()
    {
        return Err("Expected regular file".into());
    }
    fs::File::open(path)
        .and_then(|f| f.take(limit as u64 + 1).read_to_string(&mut s))
        .map_err(|e| e.to_string())?;
    if s.len() > limit {
        return Err("File too large".into());
    }
    Ok(s)
}
fn directory(path: &Path) -> Result<()> {
    if !path
        .symlink_metadata()
        .map_err(|e| format!("{}: {e}", path.display()))?
        .is_dir()
    {
        return Err("Expected local directory, no symlinks".into());
    }
    Ok(())
}
fn package(name: &str, v: Version) -> PathBuf {
    Path::new("packages").join(name).join(label(v))
}
fn visit(
    name: &str,
    graph: &BTreeMap<String, Requirements>,
    active: &mut BTreeSet<String>,
    done: &mut BTreeSet<String>,
) -> bool {
    if done.contains(name) {
        return true;
    }
    if !active.insert(name.into()) {
        return false;
    }
    let ok = graph[name]
        .keys()
        .all(|dep| visit(dep, graph, active, done));
    active.remove(name);
    if ok {
        done.insert(name.into());
    }
    ok
}
fn solve(
    root: &Requirements,
    chosen: &mut Solution,
    graph: &mut BTreeMap<String, Requirements>,
    budget: &mut usize,
) -> Result<bool> {
    *budget = budget
        .checked_sub(1)
        .ok_or("Resolution search limit exceeded")?;
    if chosen.len() > 128 {
        return Err("Graph exceeds 128 packages".into());
    }
    let mut next = None;
    for (n, c) in root.iter().chain(graph.values().flatten()) {
        match chosen.get(n) {
            Some(v) if !c.matches(*v) => return Ok(false),
            None if next.is_none() => next = Some(n.clone()),
            _ => (),
        }
    }
    let Some(n) = next else {
        let mut done = BTreeSet::new();
        return Ok(root
            .keys()
            .all(|n| visit(n, graph, &mut BTreeSet::new(), &mut done)));
    };
    let dir = Path::new("packages").join(&n);
    if !dir.exists() {
        return Ok(false);
    }
    directory(&dir)?;
    let mut versions = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())?.take(257) {
        let entry = entry.map_err(|e| e.to_string())?;
        versions.push(version(&entry.file_name().to_string_lossy())?);
    }
    if versions.len() > 256 {
        return Err("Too many candidate versions".into());
    }
    versions.sort_unstable();
    for v in versions.into_iter().rev() {
        if !root
            .iter()
            .chain(graph.values().flatten())
            .filter(|(k, _)| **k == n)
            .all(|(_, c)| c.matches(v))
        {
            continue;
        }
        let path = package(&n, v);
        directory(&path)?;
        graph.insert(n.clone(), manifest(&read(&path.join("Flow.pkg"), 65536)?)?);
        chosen.insert(n.clone(), v);
        if solve(root, chosen, graph, budget)? {
            return Ok(true);
        }
        graph.remove(&n);
        chosen.remove(&n);
    }
    Ok(false)
}
fn put(path: &Path, text: &str) -> Result<()> {
    fs::File::create_new(path)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .map_err(|e| format!("{}: {e}", path.display()))
}
fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--version"] {
        println!("FlowPkg {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args != ["lock"] && args != ["install", "--locked"] {
        return Err("Use flowpkg lock or flowpkg install --locked".into());
    }
    let root_text = read(Path::new("Flow.pkg"), 65536)?;
    let root = manifest(&root_text)?;
    directory(Path::new("packages"))?;
    let lock = Path::new("Flow.lock");
    let mut chosen = Solution::new();
    let prior = if args[0] == "install" {
        let old = read(lock, MAX)?;
        let header = old.split_once("\n\n").ok_or("Malformed lockfile")?.0;
        let mut lines = header.lines();
        if lines.next() != Some("FlowLock 1") {
            return Err("Unsupported lockfile".into());
        }
        for line in lines {
            let (name, v) = line.split_once(' ').ok_or("Bad pin")?;
            if !valid(name)
                || chosen.insert(name.into(), version(v)?).is_some()
                || chosen.len() > 128
            {
                return Err("Bad lock entry".into());
            }
        }
        Some(old)
    } else {
        None
    };
    let mut graph = BTreeMap::new();
    if prior.is_none() && !solve(&root, &mut chosen, &mut graph, &mut 4096)? {
        return Err("Missing, cyclic or conflicting local dependencies".into());
    }
    let mut snapshot = String::from("FlowLock 1\n");
    for (n, v) in &chosen {
        snapshot.push_str(&format!("{n} {}\n", label(*v)))
    }
    snapshot.push_str(&format!("\n{}\n{root_text}", root_text.len()));
    let mut sources = BTreeMap::new();
    for (n, &v) in &chosen {
        let dir = package(n, v);
        directory(dir.parent().unwrap())?;
        directory(&dir)?;
        let spec = read(&dir.join("Flow.pkg"), 65536)?;
        graph.insert(n.clone(), manifest(&spec)?);
        let src = read(&dir.join("main.flow"), 8 * 1024 * 1024)?;
        snapshot.push_str(&format!("{} {}\n{spec}{src}", spec.len(), src.len()));
        if snapshot.len() > MAX {
            return Err("Lock exceeds 16 MiB".into());
        }
        sources.insert(n, src);
    }
    if prior.is_none() {
        return put(lock, &snapshot);
    }
    if prior.as_ref() != Some(&snapshot) {
        return Err("Lock mismatch. Check manifests and source bytes.".into());
    }
    for (n, c) in root.iter().chain(graph.values().flatten()) {
        if !chosen.get(n).is_some_and(|v| c.matches(*v)) {
            return Err("Pin violates dependency requirements".into());
        }
    }
    let mut done = BTreeSet::new();
    if !root
        .keys()
        .all(|n| visit(n, &graph, &mut BTreeSet::new(), &mut done))
        || done.len() != chosen.len()
    {
        return Err("Cyclic or unreachable dependency".into());
    }
    let out = Path::new("flow-vendor");
    fs::create_dir(out).map_err(|e| format!("Create flow-vendor: {e}"))?;
    for (n, src) in sources {
        let dir = out.join(n);
        fs::create_dir(&dir).map_err(|e| e.to_string())?;
        put(&dir.join("main.flow"), &src)?;
        println!("Installed {n} {}", label(chosen[n]));
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("FlowPkg: {e}");
        std::process::exit(1)
    }
}
