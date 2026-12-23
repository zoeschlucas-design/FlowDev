use super::*;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_MANIFEST: u64 = 65_536;
const MAX_LOCK: usize = 16 * 1024 * 1024;
const MAX_PACKAGES: usize = 128;

type Version = (u32, u32, u32);
type Requirements = BTreeMap<String, Constraint>;
type Solution = BTreeMap<String, Version>;
type Graph = BTreeMap<String, Requirements>;

#[derive(Clone, Copy)]
struct Constraint {
    caret: bool,
    version: Version,
}

impl Constraint {
    fn matches(self, v: Version) -> bool {
        if !self.caret {
            return v == self.version;
        }
        let (a, b, c) = self.version;
        v >= self.version
            && if a > 0 {
                v.0 == a
            } else if b > 0 {
                v.0 == 0 && v.1 == b
            } else {
                v == (0, 0, c)
            }
    }
}

fn valid_pkg_name(name: &str) -> bool {
    let device = name
        .strip_prefix("com")
        .or_else(|| name.strip_prefix("lpt"))
        .is_some_and(|s| matches!(s.as_bytes(), [b'1'..=b'9']));
    !name.is_empty()
        && name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        && !matches!(name, "con" | "prn" | "aux" | "nul")
        && !device
}

fn parse_version(text: &str) -> Result<Version, String> {
    let p: Vec<_> = text.split('.').collect();
    if p.len() != 3 {
        return Err(format!("Invalid version {text}"));
    }
    let mut out = [0u32; 3];
    for (i, part) in p.into_iter().enumerate() {
        let v = part
            .parse::<u32>()
            .map_err(|_| format!("Invalid version {text}"))?;
        if v.to_string() != part {
            return Err(format!("Noncanonical version {text}"));
        }
        out[i] = v;
    }
    Ok((out[0], out[1], out[2]))
}

fn parse_manifest(text: &str) -> Result<Requirements, String> {
    let mut reqs = Requirements::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<_> = line.split_whitespace().collect();
        if parts.len() != 2 || !valid_pkg_name(parts[0]) {
            return Err(format!("Invalid manifest line {}", i + 1));
        }
        let (caret, ver) = parts[1]
            .strip_prefix('^')
            .map_or((false, parts[1]), |s| (true, s));
        let constraint = Constraint {
            caret,
            version: parse_version(ver)?,
        };
        if reqs.insert(parts[0].into(), constraint).is_some() || reqs.len() > MAX_PACKAGES {
            return Err(format!("Duplicate or excess dependency {}", parts[0]));
        }
    }
    Ok(reqs)
}

fn ensure_dir(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.file_type().is_dir() {
        return Err(format!("Expected directory {}", path.display()));
    }
    Ok(())
}

fn read_bounded(path: &Path, limit: u64) -> Result<String, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.file_type().is_file() {
        return Err(format!("Expected regular file {}", path.display()));
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(limit + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() as u64 > limit {
        return Err(format!("File exceeds limit: {}", path.display()));
    }
    String::from_utf8(bytes).map_err(|_| format!("Invalid UTF-8 in {}", path.display()))
}

struct Cursor<'a>(&'a str);
impl<'a> Cursor<'a> {
    fn line(&mut self) -> Result<&'a str, String> {
        let (head, rest) = self
            .0
            .split_once('\n')
            .ok_or("Truncated Flow.lock header")?;
        self.0 = rest;
        Ok(head)
    }
    fn field(&mut self, size: &str, max: usize) -> Result<&'a str, String> {
        let n = size
            .parse::<usize>()
            .map_err(|_| "Invalid Flow.lock field length")?;
        if n > max || n.to_string() != size {
            return Err("Invalid Flow.lock field length".into());
        }
        let (field, rest) = self
            .0
            .split_at_checked(n)
            .ok_or("Truncated or invalid UTF-8 field in Flow.lock")?;
        self.0 = rest;
        Ok(field)
    }
}

fn visit_graph(
    n: &str,
    graph: &Graph,
    active: &mut BTreeSet<String>,
    done: &mut BTreeSet<String>,
) -> bool {
    if done.contains(n) {
        return true;
    }
    if !active.insert(n.into()) {
        return false;
    }
    let ok = graph
        .get(n)
        .is_some_and(|deps| deps.keys().all(|d| visit_graph(d, graph, active, done)));
    active.remove(n);
    if ok {
        done.insert(n.into());
    }
    ok
}

fn validate_graph(root: &Requirements, chosen: &Solution, graph: &Graph) -> Result<(), String> {
    for (n, c) in root.iter().chain(graph.values().flatten()) {
        if !chosen.get(n).is_some_and(|v| c.matches(*v)) {
            return Err(format!("Pin for {n} violates dependency requirements"));
        }
    }
    let mut done = BTreeSet::new();
    if !root
        .keys()
        .all(|n| visit_graph(n, graph, &mut BTreeSet::new(), &mut done))
        || done.len() != chosen.len()
    {
        return Err("Cyclic or unreachable dependency in Flow.lock".into());
    }
    Ok(())
}

struct VerifiedPackages {
    sources: BTreeMap<String, (String, String)>,
}

fn find_project_dir(root_path: &str) -> PathBuf {
    let parent = Path::new(root_path)
        .parent()
        .filter(|p| !p.as_os_str().is_empty());
    if let Some(dir) = parent {
        if dir.join("Flow.lock").exists() || dir.join("Flow.pkg").exists() {
            return dir.to_path_buf();
        }
        if let Some(grand) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
            if grand.join("Flow.lock").exists() || grand.join("Flow.pkg").exists() {
                return grand.to_path_buf();
            }
        }
    }
    if Path::new("Flow.lock").exists() || Path::new("Flow.pkg").exists() {
        return PathBuf::from(".");
    }
    parent.unwrap_or_else(|| Path::new(".")).to_path_buf()
}

fn load_and_verify_packages(project_dir: &Path) -> Result<VerifiedPackages, String> {
    let pkg_path = project_dir.join("Flow.pkg");
    let lock_path = project_dir.join("Flow.lock");
    let vendor_dir = project_dir.join("flow-vendor");

    let root_text =
        read_bounded(&pkg_path, MAX_MANIFEST).map_err(|e| format!("Cannot read Flow.pkg ({e})"))?;
    let root_reqs = parse_manifest(&root_text)?;
    let lock_text = read_bounded(&lock_path, MAX_LOCK as u64)
        .map_err(|e| format!("Cannot read Flow.lock ({e})"))?;

    let mut cursor = Cursor(&lock_text);
    if cursor.line()? != "FlowLock 1" {
        return Err("Unsupported Flow.lock format".into());
    }
    let mut chosen = Solution::new();
    loop {
        let line = cursor.line()?;
        if line.is_empty() {
            break;
        }
        let (n, v) = line.split_once(' ').ok_or("Invalid pin in Flow.lock")?;
        if !valid_pkg_name(n)
            || chosen.len() >= MAX_PACKAGES
            || chosen
                .last_key_value()
                .is_some_and(|(prev, _)| prev.as_str() >= n)
        {
            return Err("Invalid, repeated or unsorted package name in Flow.lock".into());
        }
        chosen.insert(n.into(), parse_version(v)?);
    }
    let size = cursor.line()?;
    if cursor.field(size, MAX_MANIFEST as usize)? != root_text {
        return Err("Root Flow.pkg differs from Flow.lock".into());
    }

    let mut pinned_sources = BTreeMap::new();
    let mut graph = Graph::new();
    for name in chosen.keys() {
        let (a, b) = cursor
            .line()?
            .split_once(' ')
            .ok_or("Missing package lengths in Flow.lock")?;
        let spec = cursor.field(a, MAX_MANIFEST as usize)?;
        let src = cursor.field(b, MAX_SOURCE as usize)?;
        graph.insert(name.clone(), parse_manifest(spec)?);
        pinned_sources.insert(name.clone(), src.to_owned());
    }
    if !cursor.0.is_empty() {
        return Err("Trailing bytes in Flow.lock".into());
    }
    validate_graph(&root_reqs, &chosen, &graph)?;

    ensure_dir(&vendor_dir)
        .map_err(|_| format!("Missing flow-vendor directory in {}", project_dir.display()))?;
    let mut sources = BTreeMap::new();
    for (name, pinned) in pinned_sources {
        let pkg_dir = vendor_dir.join(&name);
        ensure_dir(&pkg_dir)
            .map_err(|_| format!("Missing installed package directory for '{name}'"))?;
        let main_path = pkg_dir.join("main.flow");
        let installed = read_bounded(&main_path, MAX_SOURCE)
            .map_err(|_| format!("Missing installed source for '{name}'"))?;
        if installed != pinned {
            return Err(format!(
                "Installed source differs from Flow.lock for '{name}'"
            ));
        }
        let display_path = if project_dir == Path::new(".") {
            format!("flow-vendor/{name}/main.flow")
        } else {
            main_path.display().to_string()
        };
        sources.insert(name, (display_path, installed));
    }

    Ok(VerifiedPackages { sources })
}

struct LoadedModule {
    pkg: String,
    program: Program,
    exported: HashSet<String>,
    imports: HashMap<String, usize>,
}

struct ModuleIndex {
    pkg: String,
    prefix: String,
    defined: HashSet<String>,
    exported: HashSet<String>,
}

fn validate_exports(program: &Program) -> Res<()> {
    for exp in &program.exports {
        if !program.defs.contains_key(&exp.name) {
            return Err(exp
                .p
                .err(2003, format!("Unknown exported definition '{}'", exp.name)));
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn load_module(
    pkg: &str,
    use_pos: Pos,
    collections: bool,
    verified: &VerifiedPackages,
    sources: &mut SourceTable,
    visiting: &mut Vec<String>,
    by_pkg: &mut HashMap<String, usize>,
    modules: &mut Vec<LoadedModule>,
) -> Result<usize, String> {
    if let Some(pos) = visiting.iter().position(|x| x == pkg) {
        let mut chain: Vec<&str> = visiting[pos..].iter().map(String::as_str).collect();
        chain.push(pkg);
        return Err(use_pos
            .err(
                2005,
                format!("Circular module import: {}", chain.join(" -> ")),
            )
            .render_in(sources));
    }
    if let Some(&id) = by_pkg.get(pkg) {
        return Ok(id);
    }
    let Some((display_path, raw_src)) = verified.sources.get(pkg) else {
        return Err(use_pos
            .err(2005, format!("Package '{pkg}' is not pinned in Flow.lock"))
            .render_in(sources));
    };
    let clean_src = raw_src.strip_prefix('\u{feff}').unwrap_or(raw_src);
    let file_id = sources.push(display_path.clone(), clean_src.to_owned());

    let parsed = lexer::lex_in(clean_src, file_id, true)
        .and_then(|lines| parser::parse_profile(lines, collections, true))
        .map_err(|e| e.render_in(sources))?;

    if let Some((stmt_pos, _)) = parsed.body.first() {
        return Err(stmt_pos
            .err(
                2004,
                format!("Imported library '{pkg}' cannot contain top-level actions"),
            )
            .render_in(sources));
    }
    validate_exports(&parsed).map_err(|e| e.render_in(sources))?;

    visiting.push(pkg.to_owned());
    let mut import_map = HashMap::new();
    for imp in &parsed.imports {
        let target_id = load_module(
            &imp.package,
            imp.p,
            collections,
            verified,
            sources,
            visiting,
            by_pkg,
            modules,
        )?;
        import_map.insert(imp.alias.clone(), target_id);
    }
    visiting.pop();

    let exported = parsed.exports.iter().map(|e| e.name.clone()).collect();
    let id = modules.len();
    modules.push(LoadedModule {
        pkg: pkg.to_owned(),
        program: parsed,
        exported,
        imports: import_map,
    });
    by_pkg.insert(pkg.to_owned(), id);
    Ok(id)
}

fn mangle(prefix: &str, name: &str) -> String {
    format!("{prefix} {name}")
}

fn resolve_qualified(
    p: Pos,
    alias: &str,
    member: &str,
    imports: &HashMap<String, usize>,
    index: &[ModuleIndex],
) -> Res<String> {
    let &target_id = imports
        .get(alias)
        .ok_or_else(|| p.err(2003, format!("Unknown module alias '{alias}'")))?;
    let target = &index[target_id];
    if !target.defined.contains(member) {
        return Err(p.err(
            2003,
            format!("Unknown definition '{member}' in module '{}'", target.pkg),
        ));
    }
    if !target.exported.contains(member) {
        return Err(p.err(
            2003,
            format!(
                "'{member}' is private to module '{}' and not exported",
                target.pkg
            ),
        ));
    }
    Ok(mangle(&target.prefix, member))
}

fn rewrite_expr(
    e: &mut Expr,
    local_prefix: Option<&str>,
    local_defs: &HashSet<String>,
    imports: &HashMap<String, usize>,
    index: &[ModuleIndex],
) -> Res<()> {
    let p = e.p;
    match &mut e.kind {
        Kind::List(_, items) | Kind::Apply(_, items) => {
            for item in items {
                rewrite_expr(item, local_prefix, local_defs, imports, index)?;
            }
        }
        Kind::Map(_, _, entries) => {
            for (k, v) in entries {
                rewrite_expr(k, local_prefix, local_defs, imports, index)?;
                rewrite_expr(v, local_prefix, local_defs, imports, index)?;
            }
        }
        Kind::MapGet(m, k) | Kind::MapHas(m, k) => {
            rewrite_expr(m, local_prefix, local_defs, imports, index)?;
            rewrite_expr(k, local_prefix, local_defs, imports, index)?;
        }
        Kind::Count(m) => {
            rewrite_expr(m, local_prefix, local_defs, imports, index)?;
        }
        Kind::RecordNew(_, fields) => {
            for (_, v) in fields {
                rewrite_expr(v, local_prefix, local_defs, imports, index)?;
            }
        }
        Kind::Field(_, r) => {
            rewrite_expr(r, local_prefix, local_defs, imports, index)?;
        }
        Kind::EnumLit(..) => (),
        Kind::Item(i, list) => {
            rewrite_expr(i, local_prefix, local_defs, imports, index)?;
            rewrite_expr(list, local_prefix, local_defs, imports, index)?;
        }
        Kind::Length(list) => {
            rewrite_expr(list, local_prefix, local_defs, imports, index)?;
        }
        Kind::Byte(i, text) => {
            rewrite_expr(i, local_prefix, local_defs, imports, index)?;
            rewrite_expr(text, local_prefix, local_defs, imports, index)?;
        }
        Kind::Lit(_) | Kind::Read(_) => (),
        Kind::Call(name, args) => {
            for arg in args.iter_mut() {
                rewrite_expr(arg, local_prefix, local_defs, imports, index)?;
            }
            if let Some(prefix) = local_prefix {
                if !local_defs.contains(name.as_str()) {
                    return Err(p.err(2003, format!("Unknown definition '{name}'")));
                }
                *name = mangle(prefix, name);
            }
        }
        Kind::QualifiedCall(alias, member, args) => {
            for arg in args.iter_mut() {
                rewrite_expr(arg, local_prefix, local_defs, imports, index)?;
            }
            let target = resolve_qualified(p, alias, member, imports, index)?;
            let moved = std::mem::take(args);
            e.kind = Kind::Call(target, moved);
        }
    }
    Ok(())
}

fn rewrite_block(
    block: &mut Block,
    local_prefix: Option<&str>,
    local_defs: &HashSet<String>,
    imports: &HashMap<String, usize>,
    index: &[ModuleIndex],
) -> Res<()> {
    for (p, stmt) in block {
        match stmt {
            Stmt::Append(_, e) | Stmt::Say(e) | Stmt::Set(_, _, e) | Stmt::SetField(_, _, e) => {
                rewrite_expr(e, local_prefix, local_defs, imports, index)?;
            }
            Stmt::SetEntry(_, k, v) => {
                rewrite_expr(k, local_prefix, local_defs, imports, index)?;
                rewrite_expr(v, local_prefix, local_defs, imports, index)?;
            }
            Stmt::RemoveEntry(_, k) => {
                rewrite_expr(k, local_prefix, local_defs, imports, index)?;
            }
            Stmt::Fail(code, msg) => {
                rewrite_expr(code, local_prefix, local_defs, imports, index)?;
                rewrite_expr(msg, local_prefix, local_defs, imports, index)?;
            }
            Stmt::Match(target, arms, otherwise) => {
                rewrite_expr(target, local_prefix, local_defs, imports, index)?;
                for (_, body) in arms {
                    rewrite_block(body, local_prefix, local_defs, imports, index)?;
                }
                if let Some(body) = otherwise {
                    rewrite_block(body, local_prefix, local_defs, imports, index)?;
                }
            }
            Stmt::Try(try_body, _, catch_body) => {
                rewrite_block(try_body, local_prefix, local_defs, imports, index)?;
                rewrite_block(catch_body, local_prefix, local_defs, imports, index)?;
            }
            Stmt::Ask(..) | Stmt::Break | Stmt::Continue | Stmt::Halt => (),
            Stmt::Return(Some(e)) => {
                rewrite_expr(e, local_prefix, local_defs, imports, index)?;
            }
            Stmt::Return(None) => (),
            Stmt::If(arms) => {
                for (cond, body) in arms {
                    if let Some(e) = cond {
                        rewrite_expr(e, local_prefix, local_defs, imports, index)?;
                    }
                    rewrite_block(body, local_prefix, local_defs, imports, index)?;
                }
            }
            Stmt::Loop(_, cond, body) => {
                rewrite_expr(cond, local_prefix, local_defs, imports, index)?;
                rewrite_block(body, local_prefix, local_defs, imports, index)?;
            }
            Stmt::Run(name, args) => {
                for arg in args.iter_mut() {
                    rewrite_expr(arg, local_prefix, local_defs, imports, index)?;
                }
                if let Some(prefix) = local_prefix {
                    if !local_defs.contains(name.as_str()) {
                        return Err(p.err(2003, format!("Unknown definition '{name}'")));
                    }
                    *name = mangle(prefix, name);
                }
            }
            Stmt::QualifiedRun(alias, member, args) => {
                for arg in args.iter_mut() {
                    rewrite_expr(arg, local_prefix, local_defs, imports, index)?;
                }
                let target = resolve_qualified(*p, alias, member, imports, index)?;
                let moved = std::mem::take(args);
                *stmt = Stmt::Run(target, moved);
            }
        }
    }
    Ok(())
}

pub fn compile_source(
    root_path: &str,
    root_source: &str,
    collections: bool,
) -> Result<(check::Typed, SourceTable), String> {
    let mut sources = SourceTable::new(root_path, root_source);
    let mut root = lexer::lex_in(root_source, 0, true)
        .and_then(|lines| parser::parse_profile(lines, collections, true))
        .map_err(|e| e.render_in(&sources))?;

    validate_exports(&root).map_err(|e| e.render_in(&sources))?;

    let mut modules = Vec::new();
    let mut root_imports = HashMap::new();

    if !root.imports.is_empty() {
        let project_dir = find_project_dir(root_path);
        let verified = load_and_verify_packages(&project_dir)
            .map_err(|msg| root.imports[0].p.err(2005, msg).render_in(&sources))?;
        let mut visiting = Vec::new();
        let mut by_pkg = HashMap::new();
        for imp in &root.imports {
            let id = load_module(
                &imp.package,
                imp.p,
                collections,
                &verified,
                &mut sources,
                &mut visiting,
                &mut by_pkg,
                &mut modules,
            )?;
            root_imports.insert(imp.alias.clone(), id);
        }
    }

    // Assign collision-free FlowB-0.1-valid prefixes (mod0, mod1, ...).
    let root_def_names: HashSet<String> = root.defs.keys().cloned().collect();
    let mut next_id = 0usize;
    let mut index = Vec::with_capacity(modules.len());
    for m in &modules {
        let prefix = loop {
            let candidate = format!("mod{next_id}");
            next_id += 1;
            let with_space = format!("{candidate} ");
            if !root_def_names.iter().any(|d| d.starts_with(&with_space)) {
                break candidate;
            }
        };
        index.push(ModuleIndex {
            pkg: m.pkg.clone(),
            prefix,
            defined: m.program.defs.keys().cloned().collect(),
            exported: m.exported.clone(),
        });
    }

    let mut display_names = HashMap::new();
    let mut merged_defs = HashMap::new();
    let mut merged_order = Vec::new();
    // Record and choice names are not mangled, so every type name must be
    // unique across the root program and all imported modules.
    let mut merged_records = std::mem::take(&mut root.records);
    let mut merged_record_order = std::mem::take(&mut root.record_order);
    let mut merged_enums = std::mem::take(&mut root.enums);
    let mut merged_enum_order = std::mem::take(&mut root.enum_order);

    for (i, mut m) in modules.into_iter().enumerate() {
        let prefix = &index[i].prefix;
        let pkg = &index[i].pkg;
        for name in std::mem::take(&mut m.program.record_order) {
            let def = m.program.records.remove(&name).unwrap();
            if merged_records.contains_key(&name) || merged_enums.contains_key(&name) {
                return Err(def
                    .p
                    .err(
                        2003,
                        format!("Duplicate type definition '{name}' in '{pkg}'"),
                    )
                    .render_in(&sources));
            }
            merged_record_order.push(name.clone());
            merged_records.insert(name, def);
        }
        for name in std::mem::take(&mut m.program.enum_order) {
            let def = m.program.enums.remove(&name).unwrap();
            if merged_records.contains_key(&name) || merged_enums.contains_key(&name) {
                return Err(def
                    .p
                    .err(
                        2003,
                        format!("Duplicate type definition '{name}' in '{pkg}'"),
                    )
                    .render_in(&sources));
            }
            merged_enum_order.push(name.clone());
            merged_enums.insert(name, def);
        }
        let local_defs = &index[i].defined;
        for name in m.program.order {
            let mut def = m.program.defs.remove(&name).unwrap();
            rewrite_block(&mut def.body, Some(prefix), local_defs, &m.imports, &index)
                .map_err(|e| e.render_in(&sources))?;
            let mangled = mangle(prefix, &name);
            display_names.insert(mangled.clone(), format!("{pkg}'s {name}"));
            merged_order.push(mangled.clone());
            merged_defs.insert(mangled, def);
        }
    }

    for name in &root.order {
        let def = root.defs.get_mut(name).unwrap();
        rewrite_block(&mut def.body, None, &root_def_names, &root_imports, &index)
            .map_err(|e| e.render_in(&sources))?;
    }
    rewrite_block(&mut root.body, None, &root_def_names, &root_imports, &index)
        .map_err(|e| e.render_in(&sources))?;

    for name in root.order {
        let def = root.defs.remove(&name).unwrap();
        merged_order.push(name.clone());
        merged_defs.insert(name, def);
    }

    let merged = Program {
        body: root.body,
        defs: merged_defs,
        order: merged_order,
        imports: vec![],
        exports: vec![],
        records: merged_records,
        record_order: merged_record_order,
        enums: merged_enums,
        enum_order: merged_enum_order,
    };

    let typed =
        check::analyze_with_names(merged, &display_names).map_err(|e| e.render_in(&sources))?;
    Ok((typed, sources))
}
