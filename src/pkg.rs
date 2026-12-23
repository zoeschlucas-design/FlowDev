// Offline package manager, deterministic registry, and SHA-256 integrity checks.
#![forbid(unsafe_code)]

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub type PkgResult<T> = std::result::Result<T, String>;
pub type Version = [u32; 3];
pub type Requirements = BTreeMap<String, Constraint>;
pub type Solution = BTreeMap<String, Version>;
pub type Sources = BTreeMap<String, String>;
pub type Graph = BTreeMap<String, Requirements>;

pub const MAX_MANIFEST: usize = 65_536;
pub const MAX_SOURCE: usize = 8 * 1024 * 1024;
pub const MAX_LOCK: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Constraint {
    pub min: Version,
    pub compatible: bool,
}

impl Constraint {
    pub fn matches(&self, v: Version) -> bool {
        if !self.compatible {
            return self.min == v;
        }
        let significant = self.min.iter().position(|&x| x != 0).unwrap_or(2);
        v >= self.min && v[..=significant] == self.min[..=significant]
    }

    pub fn format(&self) -> String {
        if self.compatible {
            format!("^{}", label(self.min))
        } else {
            label(self.min)
        }
    }
}

#[derive(Clone, Debug)]
pub struct PackageMeta {
    pub name: String,
    pub version: Version,
    pub description: String,
}

#[derive(Clone, Debug)]
pub struct RegistryEntry {
    pub name: String,
    pub version: Version,
    pub sha256: String,
    pub deps: Requirements,
    pub description: String,
}

#[derive(Clone, Debug)]
struct ResolvedSource {
    spec: String,
    src: String,
}

// Pure-Rust FIPS 180-4 SHA-256 (zero external crates).
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, slot) in w[..16].iter_mut().enumerate() {
            let j = i * 4;
            *slot = u32::from_be_bytes([chunk[j], chunk[j + 1], chunk[j + 2], chunk[j + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn sha256_hex(data: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = sha256_bytes(data);
    let mut s = String::with_capacity(64);
    for b in digest {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

pub fn package_checksum(spec: &str, src: &str) -> String {
    let mut payload = Vec::with_capacity(spec.len() + src.len() + 64);
    payload.extend_from_slice(b"FlowPkg 1\n");
    payload.extend_from_slice(format!("Flow.pkg {}\n", spec.len()).as_bytes());
    payload.extend_from_slice(spec.as_bytes());
    payload.extend_from_slice(format!("main.flow {}\n", src.len()).as_bytes());
    payload.extend_from_slice(src.as_bytes());
    sha256_hex(&payload)
}

pub fn parse_version(s: &str) -> PkgResult<Version> {
    if s.len() > 32 {
        return Err("Invalid version length".into());
    }
    let nums: Vec<_> = s
        .split('.')
        .map(|n| n.parse::<u32>().ok().filter(|v| v.to_string() == n))
        .collect();
    match nums.as_slice() {
        [Some(a), Some(b), Some(c)] => Ok([*a, *b, *c]),
        _ => Err(format!("Invalid version {s}")),
    }
}

pub fn parse_constraint(range: &str) -> PkgResult<Constraint> {
    Ok(Constraint {
        min: parse_version(range.strip_prefix('^').unwrap_or(range))?,
        compatible: range.starts_with('^'),
    })
}

pub fn label(v: Version) -> String {
    format!("{}.{}.{}", v[0], v[1], v[2])
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        && !matches!(name, "aux" | "prn" | "nul" | "con")
        && !(name.len() == 4
            && (name.starts_with("com") || name.starts_with("lpt"))
            && name.ends_with(|c: char| c.is_ascii_digit()))
}

pub fn parse_manifest(s: &str) -> PkgResult<Requirements> {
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
        if !valid_name(name) {
            return Err(format!("Invalid package name {name}"));
        }
        let constraint = parse_constraint(range)?;
        if deps.insert((*name).to_string(), constraint).is_some() {
            return Err(format!("Duplicate dependency {name}"));
        }
        if deps.len() > 128 {
            return Err("Too many dependencies".into());
        }
    }
    Ok(deps)
}

pub fn parse_meta(s: &str) -> PkgResult<PackageMeta> {
    let mut name: Option<String> = None;
    let mut ver: Option<Version> = None;
    let mut description = String::new();
    for raw in s.lines() {
        let line = raw.trim();
        let Some(rest) = line.strip_prefix('#') else {
            continue;
        };
        let rest = rest.trim();
        if let Some(val) = rest.strip_prefix("name:") {
            let v = val.trim();
            if !valid_name(v) {
                return Err(format!("Invalid package name {v}"));
            }
            name = Some(v.to_string());
        } else if let Some(val) = rest.strip_prefix("version:") {
            ver = Some(parse_version(val.trim())?);
        } else if let Some(val) = rest.strip_prefix("description:") {
            description = val.trim().replace(['\t', '\r', '\n'], " ");
        }
    }
    let name = name.ok_or("Flow.pkg missing '# name: <pkg>' metadata header")?;
    let version = ver.ok_or("Flow.pkg missing '# version: <x.y.z>' metadata header")?;
    Ok(PackageMeta {
        name,
        version,
        description,
    })
}

pub fn read_file_bounded(path: &Path, limit: usize) -> PkgResult<String> {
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

pub fn ensure_dir(path: &Path) -> PkgResult<()> {
    if !path
        .symlink_metadata()
        .map_err(|e| format!("{}: {e}", path.display()))?
        .is_dir()
    {
        return Err("Expected local directory, no symlinks".into());
    }
    Ok(())
}

pub fn put_new(path: &Path, text: &str) -> PkgResult<()> {
    fs::File::create_new(path)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn visit(
    name: &str,
    graph: &Graph,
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

pub fn validate_graph(root: &Requirements, chosen: &Solution, graph: &Graph) -> PkgResult<()> {
    for (n, c) in root.iter().chain(graph.values().flatten()) {
        if !chosen.get(n).is_some_and(|v| c.matches(*v)) {
            return Err(format!("Pin for {n} violates dependency requirements"));
        }
    }
    let mut done = BTreeSet::new();
    if !root
        .keys()
        .all(|n| visit(n, graph, &mut BTreeSet::new(), &mut done))
        || done.len() != chosen.len()
    {
        return Err("Cyclic or unreachable dependency".into());
    }
    Ok(())
}

fn package_local_path(name: &str, v: Version) -> PathBuf {
    Path::new("packages").join(name).join(label(v))
}

fn solve_local(
    root: &Requirements,
    chosen: &mut Solution,
    graph: &mut Graph,
    budget: &mut usize,
) -> PkgResult<bool> {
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
    ensure_dir(&dir)?;
    let mut versions = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())?.take(257) {
        let entry = entry.map_err(|e| e.to_string())?;
        versions.push(parse_version(&entry.file_name().to_string_lossy())?);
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
        let path = package_local_path(&n, v);
        ensure_dir(&path)?;
        graph.insert(
            n.clone(),
            parse_manifest(&read_file_bounded(&path.join("Flow.pkg"), MAX_MANIFEST)?)?,
        );
        chosen.insert(n.clone(), v);
        if solve_local(root, chosen, graph, budget)? {
            return Ok(true);
        }
        graph.remove(&n);
        chosen.remove(&n);
    }
    Ok(false)
}

fn read_local_pkg(n: &str, v: Version) -> PkgResult<(String, String)> {
    let dir = package_local_path(n, v);
    ensure_dir(dir.parent().unwrap())?;
    ensure_dir(&dir)?;
    Ok((
        read_file_bounded(&dir.join("Flow.pkg"), MAX_MANIFEST)?,
        read_file_bounded(&dir.join("main.flow"), MAX_SOURCE)?,
    ))
}

pub fn format_lock(
    root_text: &str,
    root: &Requirements,
    chosen: &Solution,
    pkgs: &BTreeMap<String, (String, String)>,
) -> PkgResult<String> {
    let mut graph = Graph::new();
    let mut snapshot = String::from("FlowLock 1\n");
    for (n, v) in chosen {
        snapshot.push_str(&format!("{n} {}\n", label(*v)));
    }
    snapshot.push_str(&format!("\n{}\n{root_text}", root_text.len()));
    for n in chosen.keys() {
        let (spec, src) = pkgs
            .get(n)
            .ok_or_else(|| format!("Missing source for {n}"))?;
        graph.insert(n.clone(), parse_manifest(spec)?);
        snapshot.push_str(&format!("{} {}\n", spec.len(), src.len()));
        snapshot.push_str(spec);
        snapshot.push_str(src);
        if snapshot.len() > MAX_LOCK {
            return Err("Lock exceeds 16 MiB".into());
        }
    }
    validate_graph(root, chosen, &graph)?;
    Ok(snapshot)
}

pub fn cmd_lock(root_text: &str, root: &Requirements) -> PkgResult<()> {
    ensure_dir(Path::new("packages"))?;
    let mut chosen = Solution::new();
    let mut graph = Graph::new();
    if !solve_local(root, &mut chosen, &mut graph, &mut 4096)? {
        return Err("Missing, cyclic or conflicting local dependencies".into());
    }
    let mut pkgs = BTreeMap::new();
    for (n, &v) in &chosen {
        pkgs.insert(n.clone(), read_local_pkg(n, v)?);
    }
    let snapshot = format_lock(root_text, root, &chosen, &pkgs)?;
    put_new(Path::new("Flow.lock"), &snapshot)
}

struct Cursor<'a>(&'a str);
impl<'a> Cursor<'a> {
    fn line(&mut self) -> PkgResult<&'a str> {
        let (head, rest) = self.0.split_once('\n').ok_or("Truncated lock header")?;
        self.0 = rest;
        Ok(head)
    }
    fn field(&mut self, size: &str, max: usize) -> PkgResult<&'a str> {
        let n = size
            .parse::<usize>()
            .map_err(|_| "Invalid lock field length")?;
        if n > max || n.to_string() != size {
            return Err("Invalid lock field length".into());
        }
        let (field, rest) = self
            .0
            .split_at_checked(n)
            .ok_or("Truncated or invalid UTF-8 field")?;
        self.0 = rest;
        Ok(field)
    }
}

pub fn load_lock(
    text: &str,
    root_text: &str,
    root: &Requirements,
    compare_store: bool,
) -> PkgResult<(Solution, Sources)> {
    let mut cursor = Cursor(text);
    if cursor.line()? != "FlowLock 1" {
        return Err("Unsupported lockfile".into());
    }
    let mut chosen = Solution::new();
    loop {
        let line = cursor.line()?;
        if line.is_empty() {
            break;
        }
        let (n, v) = line.split_once(' ').ok_or("Invalid lock pin")?;
        if !valid_name(n)
            || chosen.len() >= 128
            || chosen
                .last_key_value()
                .is_some_and(|(prev, _)| prev.as_str() >= n)
        {
            return Err("Invalid, repeated or unsorted package name".into());
        }
        chosen.insert(n.into(), parse_version(v)?);
    }
    let size = cursor.line()?;
    if cursor.field(size, MAX_MANIFEST)? != root_text {
        return Err("Root Flow.pkg differs from Flow.lock".into());
    }
    let mut sources = Sources::new();
    let mut graph = Graph::new();
    if compare_store {
        ensure_dir(Path::new("packages"))?;
    }
    for (name, &v) in &chosen {
        let (a, b) = cursor
            .line()?
            .split_once(' ')
            .ok_or("Missing package lengths")?;
        let spec = cursor.field(a, MAX_MANIFEST)?;
        let src = cursor.field(b, MAX_SOURCE)?;
        graph.insert(name.clone(), parse_manifest(spec)?);
        if compare_store {
            let (local_spec, local_src) = read_local_pkg(name, v)?;
            if local_spec != spec || local_src != src {
                return Err(format!("Lock mismatch for {name}"));
            }
        }
        sources.insert(name.clone(), src.to_owned());
    }
    if !cursor.0.is_empty() {
        return Err("Trailing bytes in Flow.lock".into());
    }
    validate_graph(root, &chosen, &graph)?;
    Ok((chosen, sources))
}

pub fn cmd_verify(out: &Path, sources: &Sources) -> PkgResult<()> {
    ensure_dir(out)?;
    for (n, src) in sources {
        let dir = out.join(n);
        ensure_dir(&dir)?;
        if read_file_bounded(&dir.join("main.flow"), MAX_SOURCE)? != *src {
            return Err(format!("Installed source differs from Flow.lock for {n}"));
        }
    }
    println!("Verified {} pinned sources", sources.len());
    Ok(())
}

// --- Project & Registry Commands ---

pub fn cmd_init(name: &str, dir: &Path) -> PkgResult<()> {
    if !valid_name(name) {
        return Err(format!("Invalid package name {name}"));
    }
    let manifest_path = dir.join("Flow.pkg");
    if manifest_path.exists() {
        return Err(format!("{} already exists", manifest_path.display()));
    }
    let src_dir = dir.join("src");
    fs::create_dir_all(&src_dir).map_err(|e| format!("Create src/: {e}"))?;
    let manifest_body =
        format!("# name: {name}\n# version: 1.0.0\n# description: Flow package {name}\n");
    put_new(&manifest_path, &manifest_body)?;
    let main_path = src_dir.join("main.flow");
    if !main_path.exists() {
        let main_body = format!("Say \"Hello from {name}\"\n");
        put_new(&main_path, &main_body)?;
    }
    println!("Initialized Flow package {name} in {}", dir.display());
    Ok(())
}

pub fn cmd_add(dir: &Path, name: &str, constraint_str: &str) -> PkgResult<()> {
    if !valid_name(name) {
        return Err(format!("Invalid package name {name}"));
    }
    let constraint = parse_constraint(constraint_str)?;
    let formatted = constraint.format();
    let manifest_path = dir.join("Flow.pkg");
    let existing = if manifest_path.exists() {
        read_file_bounded(&manifest_path, MAX_MANIFEST)?
    } else {
        String::new()
    };
    let _ = parse_manifest(&existing)?;
    let mut lines: Vec<String> = Vec::new();
    let mut replaced = false;
    for raw in existing.lines() {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && !trimmed.starts_with('#') {
            let mut parts = trimmed.split_whitespace();
            if parts.next() == Some(name) {
                lines.push(format!("{name} {formatted}"));
                replaced = true;
                continue;
            }
        }
        lines.push(raw.to_string());
    }
    if !replaced {
        lines.push(format!("{name} {formatted}"));
    }
    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    let _ = parse_manifest(&out)?;
    fs::write(&manifest_path, out).map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    println!("Added {name} {formatted} to Flow.pkg");
    Ok(())
}

fn find_package_source(pkg_dir: &Path) -> PkgResult<PathBuf> {
    for rel in ["src/lib.flow", "main.flow", "src/main.flow"] {
        let p = pkg_dir.join(rel);
        if p.exists() {
            return Ok(p);
        }
    }
    Err(format!(
        "No package source found in {} (expected src/lib.flow, main.flow, or src/main.flow)",
        pkg_dir.display()
    ))
}

fn format_deps_csv(deps: &Requirements) -> String {
    if deps.is_empty() {
        return "-".to_string();
    }
    deps.iter()
        .map(|(k, c)| format!("{k}@{}", c.format()))
        .collect::<Vec<_>>()
        .join(",")
}

fn parse_deps_csv(s: &str) -> PkgResult<Requirements> {
    let mut deps = Requirements::new();
    if s.is_empty() || s == "-" {
        return Ok(deps);
    }
    for item in s.split(',') {
        let (k, c) = item
            .split_once('@')
            .ok_or_else(|| format!("Invalid dependency entry '{item}' in registry index"))?;
        if !valid_name(k) {
            return Err(format!("Invalid dependency name '{k}' in registry index"));
        }
        deps.insert(k.to_string(), parse_constraint(c)?);
    }
    Ok(deps)
}

fn read_index_file(path: &Path, expected_name: &str) -> PkgResult<Vec<RegistryEntry>> {
    let text = read_file_bounded(path, MAX_LOCK)?;
    let mut entries = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim_end_matches('\r');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<_> = line.split('\t').collect();
        if cols.len() < 3 {
            return Err(format!(
                "Malformed index line {} in {}",
                idx + 1,
                path.display()
            ));
        }
        let version = parse_version(cols[0])?;
        let sha256 = cols[1].to_string();
        if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!(
                "Invalid SHA-256 in {} line {}",
                path.display(),
                idx + 1
            ));
        }
        let deps = parse_deps_csv(cols[2])?;
        let description = cols.get(3).copied().unwrap_or("").to_string();
        entries.push(RegistryEntry {
            name: expected_name.to_string(),
            version,
            sha256,
            deps,
            description,
        });
    }
    Ok(entries)
}

fn write_index_file(path: &Path, entries: &[RegistryEntry]) -> PkgResult<()> {
    let mut sorted = entries.to_vec();
    sorted.sort_by_key(|e| e.version);
    let mut body = String::from("# FlowRegistryIndex 1\n");
    for e in sorted {
        body.push_str(&format!(
            "{}\t{}\t{}\t{}\n",
            label(e.version),
            e.sha256,
            format_deps_csv(&e.deps),
            e.description.replace(['\t', '\r', '\n'], " ")
        ));
    }
    fs::write(path, body).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn cmd_publish(pkg_dir: &Path, registry_dir: &Path) -> PkgResult<RegistryEntry> {
    let spec_path = pkg_dir.join("Flow.pkg");
    let spec = read_file_bounded(&spec_path, MAX_MANIFEST)?;
    let meta = parse_meta(&spec)?;
    let deps = parse_manifest(&spec)?;
    let src_path = find_package_source(pkg_dir)?;
    let src = read_file_bounded(&src_path, MAX_SOURCE)?;
    let digest = package_checksum(&spec, &src);

    let index_dir = registry_dir.join("index");
    let pkg_out_dir =
        registry_dir
            .join("packages")
            .join(format!("{}-{}", meta.name, label(meta.version)));
    fs::create_dir_all(&index_dir).map_err(|e| format!("Create index/: {e}"))?;
    fs::create_dir_all(&pkg_out_dir).map_err(|e| format!("Create package dir: {e}"))?;

    let index_path = index_dir.join(format!("{}.tsv", meta.name));
    let mut entries = if index_path.exists() {
        read_index_file(&index_path, &meta.name)?
    } else {
        Vec::new()
    };
    if let Some(existing) = entries.iter().find(|e| e.version == meta.version) {
        if existing.sha256 != digest {
            return Err(format!(
                "Package {} {} already published with a different checksum",
                meta.name,
                label(meta.version)
            ));
        }
    } else {
        entries.push(RegistryEntry {
            name: meta.name.clone(),
            version: meta.version,
            sha256: digest.clone(),
            deps: deps.clone(),
            description: meta.description.clone(),
        });
    }

    fs::write(pkg_out_dir.join("Flow.pkg"), &spec).map_err(|e| format!("Write Flow.pkg: {e}"))?;
    fs::write(pkg_out_dir.join("main.flow"), &src).map_err(|e| format!("Write main.flow: {e}"))?;
    fs::write(pkg_out_dir.join("SHA256"), format!("{digest}\n"))
        .map_err(|e| format!("Write SHA256: {e}"))?;
    write_index_file(&index_path, &entries)?;

    let entry = RegistryEntry {
        name: meta.name,
        version: meta.version,
        sha256: digest,
        deps,
        description: meta.description,
    };
    println!(
        "Published {} {} ({})",
        entry.name,
        label(entry.version),
        entry.sha256
    );
    Ok(entry)
}

fn load_stdlib_candidate(
    base_dir: &Path,
    name: &str,
) -> PkgResult<Option<(RegistryEntry, ResolvedSource)>> {
    let candidates = [base_dir.join(name), base_dir.join("stdlib").join(name)];
    for dir in candidates {
        let spec_path = dir.join("Flow.pkg");
        let lib_path = dir.join("src").join("lib.flow");
        if spec_path.is_file() && lib_path.is_file() {
            let spec = read_file_bounded(&spec_path, MAX_MANIFEST)?;
            let meta = parse_meta(&spec)?;
            if meta.name != name {
                continue;
            }
            let deps = parse_manifest(&spec)?;
            let src = read_file_bounded(&lib_path, MAX_SOURCE)?;
            let digest = package_checksum(&spec, &src);
            return Ok(Some((
                RegistryEntry {
                    name: meta.name,
                    version: meta.version,
                    sha256: digest,
                    deps,
                    description: meta.description,
                },
                ResolvedSource { spec, src },
            )));
        }
    }
    Ok(None)
}

fn load_registry_candidates(
    registry_dir: &Path,
    stdlib_dir: Option<&Path>,
    name: &str,
) -> PkgResult<Vec<(RegistryEntry, Option<ResolvedSource>)>> {
    let index_path = registry_dir.join("index").join(format!("{name}.tsv"));
    let mut out = Vec::new();
    if index_path.is_file() {
        for entry in read_index_file(&index_path, name)? {
            out.push((entry, None));
        }
    }
    if out.is_empty() {
        if let Some(sd) = stdlib_dir {
            if let Some((entry, src)) = load_stdlib_candidate(sd, name)? {
                out.push((entry, Some(src)));
            }
        }
    }
    if out.is_empty() {
        if let Some((entry, src)) = load_stdlib_candidate(registry_dir, name)? {
            out.push((entry, Some(src)));
        }
    }
    out.sort_by_key(|(e, _)| e.version);
    Ok(out)
}

fn verify_and_read_registry_pkg(
    registry_dir: &Path,
    entry: &RegistryEntry,
    preloaded: Option<&ResolvedSource>,
) -> PkgResult<(String, String)> {
    if let Some(src) = preloaded {
        let actual = package_checksum(&src.spec, &src.src);
        if actual != entry.sha256 {
            return Err(format!(
                "SHA-256 mismatch for {} {} (expected {}, got {actual})",
                entry.name,
                label(entry.version),
                entry.sha256
            ));
        }
        return Ok((src.spec.clone(), src.src.clone()));
    }
    let pkg_dir =
        registry_dir
            .join("packages")
            .join(format!("{}-{}", entry.name, label(entry.version)));
    ensure_dir(&pkg_dir)?;
    let spec = read_file_bounded(&pkg_dir.join("Flow.pkg"), MAX_MANIFEST)?;
    let src = read_file_bounded(&pkg_dir.join("main.flow"), MAX_SOURCE)?;
    let actual = package_checksum(&spec, &src);
    if actual != entry.sha256 {
        return Err(format!(
            "SHA-256 mismatch for {} {} (expected {}, got {actual})",
            entry.name,
            label(entry.version),
            entry.sha256
        ));
    }
    let sha_file = pkg_dir.join("SHA256");
    if sha_file.exists() {
        let recorded = read_file_bounded(&sha_file, 128)?;
        if recorded.trim() != entry.sha256 {
            return Err(format!(
                "SHA256 file mismatch for {} {}",
                entry.name,
                label(entry.version)
            ));
        }
    }
    Ok((spec, src))
}

#[allow(clippy::too_many_arguments)]
fn solve_registry(
    registry_dir: &Path,
    stdlib_dir: Option<&Path>,
    root: &Requirements,
    chosen: &mut Solution,
    chosen_entries: &mut BTreeMap<String, (RegistryEntry, Option<ResolvedSource>)>,
    graph: &mut Graph,
    budget: &mut usize,
) -> PkgResult<bool> {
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
    let candidates = load_registry_candidates(registry_dir, stdlib_dir, &n)?;
    if candidates.len() > 256 {
        return Err("Too many candidate versions".into());
    }
    for (entry, preloaded) in candidates.into_iter().rev() {
        let v = entry.version;
        if !root
            .iter()
            .chain(graph.values().flatten())
            .filter(|(k, _)| **k == n)
            .all(|(_, c)| c.matches(v))
        {
            continue;
        }
        graph.insert(n.clone(), entry.deps.clone());
        chosen.insert(n.clone(), v);
        chosen_entries.insert(n.clone(), (entry, preloaded));
        if solve_registry(
            registry_dir,
            stdlib_dir,
            root,
            chosen,
            chosen_entries,
            graph,
            budget,
        )? {
            return Ok(true);
        }
        graph.remove(&n);
        chosen.remove(&n);
        chosen_entries.remove(&n);
    }
    Ok(false)
}

pub fn cmd_install_registry(
    project_dir: &Path,
    registry_dir: &Path,
    stdlib_dir: Option<&Path>,
) -> PkgResult<()> {
    let manifest_path = project_dir.join("Flow.pkg");
    let root_text = read_file_bounded(&manifest_path, MAX_MANIFEST)?;
    let root = parse_manifest(&root_text)?;

    let mut chosen = Solution::new();
    let mut chosen_entries = BTreeMap::new();
    let mut graph = Graph::new();
    if !solve_registry(
        registry_dir,
        stdlib_dir,
        &root,
        &mut chosen,
        &mut chosen_entries,
        &mut graph,
        &mut 4096,
    )? {
        return Err("Missing, cyclic or conflicting registry dependencies".into());
    }

    // Verify SHA-256 of EVERY chosen package BEFORE modifying Flow.lock or flow-vendor/.
    let mut pkgs = BTreeMap::new();
    for (n, (entry, preloaded)) in &chosen_entries {
        let (spec, src) = verify_and_read_registry_pkg(registry_dir, entry, preloaded.as_ref())?;
        pkgs.insert(n.clone(), (spec, src));
    }

    let snapshot = format_lock(&root_text, &root, &chosen, &pkgs)?;
    let vendor_dir = project_dir.join("flow-vendor");
    if vendor_dir.exists() {
        fs::remove_dir_all(&vendor_dir).map_err(|e| format!("Clean flow-vendor: {e}"))?;
    }
    fs::create_dir(&vendor_dir).map_err(|e| format!("Create flow-vendor: {e}"))?;
    for (n, (_, src)) in &pkgs {
        let dir = vendor_dir.join(n);
        fs::create_dir(&dir).map_err(|e| e.to_string())?;
        put_new(&dir.join("main.flow"), src)?;
        println!("Installed {n} {}", label(chosen[n]));
    }
    fs::write(project_dir.join("Flow.lock"), snapshot)
        .map_err(|e| format!("Write Flow.lock: {e}"))?;
    Ok(())
}

pub fn cmd_search(registry_dir: &Path, query: Option<&str>) -> PkgResult<Vec<RegistryEntry>> {
    let needle = query.unwrap_or("").to_ascii_lowercase();
    let mut latest: BTreeMap<String, RegistryEntry> = BTreeMap::new();

    let index_dir = registry_dir.join("index");
    if index_dir.is_dir() {
        for item in fs::read_dir(&index_dir).map_err(|e| e.to_string())? {
            let item = item.map_err(|e| e.to_string())?;
            let path = item.path();
            if path.extension().and_then(|s| s.to_str()) != Some("tsv") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if !valid_name(stem) {
                continue;
            }
            let entries = read_index_file(&path, stem)?;
            if let Some(best) = entries.into_iter().max_by_key(|e| e.version) {
                latest.insert(stem.to_string(), best);
            }
        }
    }

    // Also inspect direct stdlib directories if present.
    for base in [registry_dir.to_path_buf(), registry_dir.join("stdlib")] {
        if !base.is_dir() {
            continue;
        }
        if let Ok(rd) = fs::read_dir(&base) {
            for item in rd.flatten() {
                let p = item.path();
                if !p.is_dir() {
                    continue;
                }
                let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if !valid_name(name) || latest.contains_key(name) {
                    continue;
                }
                if let Ok(Some((entry, _))) = load_stdlib_candidate(&base, name) {
                    latest.insert(name.to_string(), entry);
                }
            }
        }
    }

    let mut matches = Vec::new();
    for entry in latest.into_values() {
        if needle.is_empty()
            || entry.name.to_ascii_lowercase().contains(&needle)
            || entry.description.to_ascii_lowercase().contains(&needle)
        {
            if entry.description.is_empty() {
                println!("{} {}", entry.name, label(entry.version));
            } else {
                println!(
                    "{} {} - {}",
                    entry.name,
                    label(entry.version),
                    entry.description
                );
            }
            matches.push(entry);
        }
    }
    if matches.is_empty() {
        println!("No packages found");
    }
    Ok(matches)
}
