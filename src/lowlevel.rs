// Explicit Low-Level Memory Profile (--profile low-level).
// Provides deterministic fixed-size byte buffers, explicit alignment and
// offset reads/writes with strict bounds checking, zero implicit heap growth,
// and explicit separation from host device authority.
use std::collections::HashMap;
use std::io::Write;

pub const DEFAULT_MEMORY_BUDGET: usize = 64 * 1024; // 64 KiB fixed ceiling

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryRegion {
    bytes: Vec<u8>,
    align: usize,
}

impl MemoryRegion {
    pub fn new(size: usize, align: usize) -> Result<Self, String> {
        if size == 0 {
            return Err("Flow error F6101 — Region size must be greater than zero".into());
        }
        if !matches!(align, 1 | 2 | 4 | 8 | 16) {
            return Err(format!(
                "Flow error F6102 — Invalid alignment {align}: must be 1, 2, 4, 8, or 16"
            ));
        }
        if !size.is_multiple_of(align) {
            return Err(format!(
                "Flow error F6102 — Region size {size} must be a multiple of alignment {align}"
            ));
        }
        Ok(Self {
            bytes: vec![0u8; size],
            align,
        })
    }

    pub fn size(&self) -> usize {
        self.bytes.len()
    }

    pub fn align(&self) -> usize {
        self.align
    }

    fn check_access(&self, offset: usize, width: usize, ty_name: &str) -> Result<usize, String> {
        if !offset.is_multiple_of(width) {
            return Err(format!(
                "Flow error F6102 — Unaligned memory access: {ty_name} requires {width}-byte alignment at offset {offset}"
            ));
        }
        let end = offset.checked_add(width).ok_or_else(|| {
            format!(
                "Flow error F6103 — Out-of-bounds memory access: offset {offset} + {width} overflows"
            )
        })?;
        if end > self.bytes.len() {
            return Err(format!(
                "Flow error F6103 — Out-of-bounds memory access: {ty_name} at offset {offset}..{end} exceeds region size {}",
                self.bytes.len()
            ));
        }
        Ok(end)
    }

    pub fn write_u8(&mut self, offset: usize, v: u8) -> Result<(), String> {
        let end = self.check_access(offset, 1, "u8")?;
        self.bytes[offset..end].copy_from_slice(&[v]);
        Ok(())
    }

    pub fn write_u16(&mut self, offset: usize, v: u16) -> Result<(), String> {
        let end = self.check_access(offset, 2, "u16")?;
        self.bytes[offset..end].copy_from_slice(&v.to_le_bytes());
        Ok(())
    }

    pub fn write_u32(&mut self, offset: usize, v: u32) -> Result<(), String> {
        let end = self.check_access(offset, 4, "u32")?;
        self.bytes[offset..end].copy_from_slice(&v.to_le_bytes());
        Ok(())
    }

    pub fn write_u64(&mut self, offset: usize, v: u64) -> Result<(), String> {
        let end = self.check_access(offset, 8, "u64")?;
        self.bytes[offset..end].copy_from_slice(&v.to_le_bytes());
        Ok(())
    }

    pub fn write_i64(&mut self, offset: usize, v: i64) -> Result<(), String> {
        let end = self.check_access(offset, 8, "i64")?;
        self.bytes[offset..end].copy_from_slice(&v.to_le_bytes());
        Ok(())
    }

    pub fn read_u8(&self, offset: usize) -> Result<u8, String> {
        let end = self.check_access(offset, 1, "u8")?;
        Ok(self.bytes[offset..end][0])
    }

    pub fn read_u16(&self, offset: usize) -> Result<u16, String> {
        let end = self.check_access(offset, 2, "u16")?;
        Ok(u16::from_le_bytes(
            self.bytes[offset..end].try_into().unwrap(),
        ))
    }

    pub fn read_u32(&self, offset: usize) -> Result<u32, String> {
        let end = self.check_access(offset, 4, "u32")?;
        Ok(u32::from_le_bytes(
            self.bytes[offset..end].try_into().unwrap(),
        ))
    }

    pub fn read_u64(&self, offset: usize) -> Result<u64, String> {
        let end = self.check_access(offset, 8, "u64")?;
        Ok(u64::from_le_bytes(
            self.bytes[offset..end].try_into().unwrap(),
        ))
    }

    pub fn read_i64(&self, offset: usize) -> Result<i64, String> {
        let end = self.check_access(offset, 8, "i64")?;
        Ok(i64::from_le_bytes(
            self.bytes[offset..end].try_into().unwrap(),
        ))
    }

    pub fn zero_range(&mut self, offset: usize, len: usize) -> Result<(), String> {
        let end = offset.checked_add(len).ok_or_else(|| {
            "Flow error F6103 — Out-of-bounds memory access: zero range overflow".to_owned()
        })?;
        if end > self.bytes.len() {
            return Err(format!(
                "Flow error F6103 — Out-of-bounds memory access: zero {offset}..{end} exceeds region size {}",
                self.bytes.len()
            ));
        }
        self.bytes[offset..end].fill(0);
        Ok(())
    }

    pub fn slice(&self, offset: usize, len: usize) -> Result<&[u8], String> {
        let end = offset.checked_add(len).ok_or_else(|| {
            "Flow error F6103 — Out-of-bounds memory access: slice overflow".to_owned()
        })?;
        if end > self.bytes.len() {
            return Err(format!(
                "Flow error F6103 — Out-of-bounds memory access: slice {offset}..{end} exceeds region size {}",
                self.bytes.len()
            ));
        }
        Ok(&self.bytes[offset..end])
    }

    pub fn write_slice(&mut self, offset: usize, data: &[u8]) -> Result<(), String> {
        let end = offset.checked_add(data.len()).ok_or_else(|| {
            "Flow error F6103 — Out-of-bounds memory access: copy overflow".to_owned()
        })?;
        if end > self.bytes.len() {
            return Err(format!(
                "Flow error F6103 — Out-of-bounds memory access: copy {offset}..{end} exceeds region size {}",
                self.bytes.len()
            ));
        }
        self.bytes[offset..end].copy_from_slice(data);
        Ok(())
    }

    pub fn checksum(&self) -> u64 {
        // Deterministic 64-bit FNV-1a over the fixed buffer contents.
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in &self.bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }
}

pub struct MemorySpace {
    budget: usize,
    used: usize,
    regions: HashMap<String, MemoryRegion>,
}

impl MemorySpace {
    pub fn new(budget: usize) -> Self {
        Self {
            budget,
            used: 0,
            regions: HashMap::new(),
        }
    }

    pub fn allocate(&mut self, name: &str, size: usize, align: usize) -> Result<(), String> {
        if self.regions.contains_key(name) {
            return Err(format!(
                "Flow error F6101 — Duplicate fixed memory region '{name}'"
            ));
        }
        let next = self
            .used
            .checked_add(size)
            .ok_or_else(|| "Flow error F6101 — Low-level memory budget overflow".to_owned())?;
        if next > self.budget {
            return Err(format!(
                "Flow error F6101 — Fixed memory budget exceeded ({next} > {} bytes); implicit heap growth is forbidden",
                self.budget
            ));
        }
        let region = MemoryRegion::new(size, align)?;
        self.used = next;
        self.regions.insert(name.to_owned(), region);
        Ok(())
    }

    pub fn region(&self, name: &str) -> Result<&MemoryRegion, String> {
        self.regions
            .get(name)
            .ok_or_else(|| format!("Flow error F6103 — Unknown memory region '{name}'"))
    }

    pub fn region_mut(&mut self, name: &str) -> Result<&mut MemoryRegion, String> {
        self.regions
            .get_mut(name)
            .ok_or_else(|| format!("Flow error F6103 — Unknown memory region '{name}'"))
    }

    pub fn copy_between(
        &mut self,
        src: &str,
        src_off: usize,
        dst: &str,
        dst_off: usize,
        len: usize,
    ) -> Result<(), String> {
        let data = self.region(src)?.slice(src_off, len)?.to_vec();
        self.region_mut(dst)?.write_slice(dst_off, &data)
    }
}

fn parse_quoted(s: &str) -> Result<(&str, &str), String> {
    let s = s.trim_start();
    let rest = s
        .strip_prefix('"')
        .ok_or_else(|| format!("Flow error F6101 — Expected quoted name near '{s}'"))?;
    let end = rest
        .find('"')
        .ok_or_else(|| "Flow error F6101 — Unterminated quoted name".to_owned())?;
    Ok((&rest[..end], rest[end + 1..].trim_start()))
}

fn parse_usize(s: &str, label: &str) -> Result<usize, String> {
    s.trim()
        .parse::<usize>()
        .map_err(|_| format!("Flow error F6101 — Expected unsigned integer for {label}, got '{s}'"))
}

pub fn run_script(source: &str, budget: usize, mut out: impl Write) -> Result<(), String> {
    let mut space = MemorySpace::new(budget);
    for (line_no, raw) in source.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("Note:") {
            continue;
        }
        if line.starts_with("Device ")
            || line.starts_with("Mmio ")
            || line.starts_with("Map device")
        {
            return Err(
                "Flow error F6104 — Host device authority is separated from the low-level memory profile and is not granted"
                    .into(),
            );
        }
        if line.starts_with("Resize ") || line.starts_with("Grow ") {
            return Err(
                "Flow error F6101 — Low-level memory profile forbids implicit heap growth or resizing fixed regions"
                    .into(),
            );
        }
        if let Some(rest) = line.strip_prefix("Region ") {
            let (name, rest) = parse_quoted(rest)?;
            let parts: Vec<_> = rest.split_whitespace().collect();
            let [s_kw, size_s, a_kw, align_s] = parts.as_slice() else {
                return Err(format!(
                    "Line {}: Usage: Region \"name\" size N align A",
                    line_no + 1
                ));
            };
            if *s_kw != "size" || *a_kw != "align" {
                return Err(format!(
                    "Line {}: Usage: Region \"name\" size N align A",
                    line_no + 1
                ));
            }
            let size = parse_usize(size_s, "size")?;
            let align = parse_usize(align_s, "align")?;
            space.allocate(name, size, align)?;
        } else if let Some(rest) = line.strip_prefix("Write ") {
            let (ty, rest) = rest
                .split_once(' ')
                .ok_or_else(|| format!("Line {}: Expected type after Write", line_no + 1))?;
            let (name, rest) = parse_quoted(rest)?;
            let parts: Vec<_> = rest.split_whitespace().collect();
            let [at_kw, off_s, val_kw, val_s] = parts.as_slice() else {
                return Err(format!(
                    "Line {}: Usage: Write TYPE \"name\" at OFFSET value VAL",
                    line_no + 1
                ));
            };
            if *at_kw != "at" || *val_kw != "value" {
                return Err(format!(
                    "Line {}: Usage: Write TYPE \"name\" at OFFSET value VAL",
                    line_no + 1
                ));
            }
            let off = parse_usize(off_s, "offset")?;
            let region = space.region_mut(name)?;
            match ty {
                "u8" => region.write_u8(
                    off,
                    val_s
                        .parse()
                        .map_err(|_| format!("Flow error F6101 — Invalid u8 value '{val_s}'"))?,
                )?,
                "u16" => region.write_u16(
                    off,
                    val_s
                        .parse()
                        .map_err(|_| format!("Flow error F6101 — Invalid u16 value '{val_s}'"))?,
                )?,
                "u32" => region.write_u32(
                    off,
                    val_s
                        .parse()
                        .map_err(|_| format!("Flow error F6101 — Invalid u32 value '{val_s}'"))?,
                )?,
                "u64" => region.write_u64(
                    off,
                    val_s
                        .parse()
                        .map_err(|_| format!("Flow error F6101 — Invalid u64 value '{val_s}'"))?,
                )?,
                "i64" => region.write_i64(
                    off,
                    val_s
                        .parse()
                        .map_err(|_| format!("Flow error F6101 — Invalid i64 value '{val_s}'"))?,
                )?,
                _ => {
                    return Err(format!(
                        "Flow error F6101 — Unsupported low-level scalar type '{ty}'"
                    ));
                }
            }
        } else if let Some(rest) = line.strip_prefix("Read ") {
            let (ty, rest) = rest
                .split_once(' ')
                .ok_or_else(|| format!("Line {}: Expected type after Read", line_no + 1))?;
            let (name, rest) = parse_quoted(rest)?;
            let parts: Vec<_> = rest.split_whitespace().collect();
            let [at_kw, off_s] = parts.as_slice() else {
                return Err(format!(
                    "Line {}: Usage: Read TYPE \"name\" at OFFSET",
                    line_no + 1
                ));
            };
            if *at_kw != "at" {
                return Err(format!(
                    "Line {}: Usage: Read TYPE \"name\" at OFFSET",
                    line_no + 1
                ));
            }
            let off = parse_usize(off_s, "offset")?;
            let region = space.region(name)?;
            match ty {
                "u8" => writeln!(out, "{}", region.read_u8(off)?),
                "u16" => writeln!(out, "{}", region.read_u16(off)?),
                "u32" => writeln!(out, "{}", region.read_u32(off)?),
                "u64" => writeln!(out, "{}", region.read_u64(off)?),
                "i64" => writeln!(out, "{}", region.read_i64(off)?),
                _ => {
                    return Err(format!(
                        "Flow error F6101 — Unsupported low-level scalar type '{ty}'"
                    ));
                }
            }
            .map_err(|e| e.to_string())?;
        } else if let Some(rest) = line.strip_prefix("Zero ") {
            let (name, rest) = parse_quoted(rest)?;
            let parts: Vec<_> = rest.split_whitespace().collect();
            let [at_kw, off_s, len_kw, len_s] = parts.as_slice() else {
                return Err(format!(
                    "Line {}: Usage: Zero \"name\" at OFFSET length LEN",
                    line_no + 1
                ));
            };
            if *at_kw != "at" || *len_kw != "length" {
                return Err(format!(
                    "Line {}: Usage: Zero \"name\" at OFFSET length LEN",
                    line_no + 1
                ));
            }
            space
                .region_mut(name)?
                .zero_range(parse_usize(off_s, "offset")?, parse_usize(len_s, "length")?)?;
        } else if let Some(rest) = line.strip_prefix("Copy from ") {
            let (src, rest) = parse_quoted(rest)?;
            let rest = rest
                .strip_prefix("at ")
                .ok_or_else(|| format!("Line {}: Expected 'at OFFSET'", line_no + 1))?;
            let (src_off_s, rest) = rest
                .split_once(" to ")
                .ok_or_else(|| format!("Line {}: Expected 'to \"dst\"'", line_no + 1))?;
            let (dst, rest) = parse_quoted(rest)?;
            let parts: Vec<_> = rest.split_whitespace().collect();
            let [at_kw, dst_off_s, len_kw, len_s] = parts.as_slice() else {
                return Err(format!(
                    "Line {}: Usage: Copy from \"src\" at OFF1 to \"dst\" at OFF2 length LEN",
                    line_no + 1
                ));
            };
            if *at_kw != "at" || *len_kw != "length" {
                return Err(format!(
                    "Line {}: Usage: Copy from \"src\" at OFF1 to \"dst\" at OFF2 length LEN",
                    line_no + 1
                ));
            }
            space.copy_between(
                src,
                parse_usize(src_off_s, "source offset")?,
                dst,
                parse_usize(dst_off_s, "destination offset")?,
                parse_usize(len_s, "length")?,
            )?;
        } else if let Some(rest) = line.strip_prefix("Checksum ") {
            let (name, tail) = parse_quoted(rest)?;
            if !tail.is_empty() {
                return Err(format!("Line {}: Unexpected trailing tokens", line_no + 1));
            }
            let sum = space.region(name)?.checksum();
            writeln!(out, "{sum:016x}").map_err(|e| e.to_string())?;
        } else {
            return Err(format!(
                "Flow error F6101 — Unrecognized low-level memory directive at line {}: {line}",
                line_no + 1
            ));
        }
    }
    Ok(())
}

pub fn run_cli(args: &[String]) -> Result<(), String> {
    let mut budget = DEFAULT_MEMORY_BUDGET;
    let mut file: Option<&str> = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--memory-budget" {
            let v = args
                .get(i + 1)
                .and_then(|s| s.parse::<usize>().ok())
                .ok_or("Expected unsigned byte limit after --memory-budget")?;
            budget = v;
            i += 2;
        } else if file.is_none() {
            file = Some(&args[i]);
            i += 1;
        } else {
            return Err("Usage: flow --profile low-level FILE [--memory-budget BYTES]".into());
        }
    }
    let path = file.ok_or("Usage: flow --profile low-level FILE [--memory-budget BYTES]")?;
    let source = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    run_script(&source, budget, std::io::stdout().lock())
}
