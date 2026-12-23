// Flow's image writer uses offsets relative to the first instruction. Code
// and literals are read-only. The Windows import table lives on its own page.
fn put16(buf: &mut [u8], i: usize, x: u16) {
    buf[i..i + 2].copy_from_slice(&x.to_le_bytes())
}
fn put32(buf: &mut [u8], i: usize, x: usize) {
    buf[i..i + 4].copy_from_slice(&(x as u32).to_le_bytes())
}
fn put64(buf: &mut [u8], i: usize, x: u64) {
    buf[i..i + 8].copy_from_slice(&x.to_le_bytes())
}

pub(super) fn linux(code: Vec<u8>) -> Vec<u8> {
    // Position-independent ELF64 with a read/execute load segment and NX stack.
    let mut b = vec![0; 0x100];
    b[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    put16(&mut b, 16, 3);
    put16(&mut b, 18, 62);
    put32(&mut b, 20, 1);
    put64(&mut b, 24, 0x100);
    put64(&mut b, 32, 64);
    put16(&mut b, 52, 64);
    put16(&mut b, 54, 56);
    put16(&mut b, 56, 2);
    put32(&mut b, 64, 1);
    put32(&mut b, 68, 5);
    let size = (b.len() + code.len()) as u64;
    put64(&mut b, 96, size);
    put64(&mut b, 104, size);
    put64(&mut b, 112, 4096);
    put32(&mut b, 120, 0x6474e551);
    put32(&mut b, 124, 6);
    put64(&mut b, 168, 16);
    b.extend(code);
    b
}

#[allow(clippy::too_many_arguments)]
fn push_shdr(
    out: &mut Vec<u8>,
    name: u32,
    sh_type: u32,
    flags: u64,
    addr: u64,
    offset: u64,
    size: u64,
    link: u32,
    info: u32,
    align: u64,
    entsize: u64,
) {
    let start = out.len();
    out.resize(start + 64, 0);
    put32(out, start, name as usize);
    put32(out, start + 4, sh_type as usize);
    put64(out, start + 8, flags);
    put64(out, start + 16, addr);
    put64(out, start + 24, offset);
    put64(out, start + 32, size);
    put32(out, start + 40, link as usize);
    put32(out, start + 44, info as usize);
    put64(out, start + 48, align);
    put64(out, start + 56, entsize);
}

fn push_sym(out: &mut Vec<u8>, name: u32, info: u8, shndx: u16, value: u64, size: u64) {
    let start = out.len();
    out.resize(start + 24, 0);
    put32(out, start, name as usize);
    out[start + 4] = info;
    put16(out, start + 6, shndx);
    put64(out, start + 8, value);
    put64(out, start + 16, size);
}

fn build_bare_elf(code: Vec<u8>, embedded_meta: Option<&[u8]>) -> Vec<u8> {
    // Bare-metal x86-64 static ELF64 (ET_EXEC) at 0x400000 with explicit _start,
    // zero PT_INTERP, zero PT_DYNAMIC, and zero OS libc/shared-library dependencies.
    const BASE_VADDR: u64 = 0x40_0000;
    const CODE_OFF: usize = 0x100;
    let entry_vaddr = BASE_VADDR + CODE_OFF as u64;
    let code_len = code.len();

    let mut b = vec![0u8; CODE_OFF];
    b[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    put16(&mut b, 16, 2); // ET_EXEC
    put16(&mut b, 18, 62); // EM_X86_64
    put32(&mut b, 20, 1); // EV_CURRENT
    put64(&mut b, 24, entry_vaddr);
    put64(&mut b, 32, 64); // e_phoff
    put16(&mut b, 52, 64); // e_ehsize
    put16(&mut b, 54, 56); // e_phentsize
    put16(&mut b, 56, 1); // e_phnum (single PT_LOAD)
    put16(&mut b, 58, 64); // e_shentsize

    // PT_LOAD covering ELF header + program header + .text
    let load_size = (CODE_OFF + code_len) as u64;
    put32(&mut b, 64, 1); // PT_LOAD
    put32(&mut b, 68, 5); // PF_R | PF_X
    put64(&mut b, 72, 0); // p_offset
    put64(&mut b, 80, BASE_VADDR); // p_vaddr
    put64(&mut b, 88, BASE_VADDR); // p_paddr
    put64(&mut b, 96, load_size); // p_filesz
    put64(&mut b, 104, load_size); // p_memsz
    put64(&mut b, 112, 0x1000); // p_align

    b.extend(code);

    // Optional .flow.embedded metadata section (non-alloc note/metadata section).
    let meta_off = b.len();
    if let Some(meta) = embedded_meta {
        b.extend_from_slice(meta);
    }

    // Section header string table (.shstrtab)
    let shstrtab_off = b.len();
    let mut shstrtab = Vec::new();
    shstrtab.push(0);
    let name_text = shstrtab.len() as u32;
    shstrtab.extend_from_slice(b".text\0");
    let name_shstrtab = shstrtab.len() as u32;
    shstrtab.extend_from_slice(b".shstrtab\0");
    let name_strtab = shstrtab.len() as u32;
    shstrtab.extend_from_slice(b".strtab\0");
    let name_symtab = shstrtab.len() as u32;
    shstrtab.extend_from_slice(b".symtab\0");
    let name_embedded = shstrtab.len() as u32;
    if embedded_meta.is_some() {
        shstrtab.extend_from_slice(b".flow.embedded\0");
    }
    b.extend_from_slice(&shstrtab);

    // Symbol string table (.strtab)
    let strtab_off = b.len();
    let mut strtab = Vec::new();
    strtab.push(0);
    let sym_start_name = strtab.len() as u32;
    strtab.extend_from_slice(b"_start\0");
    let sym_embedded_name = strtab.len() as u32;
    if embedded_meta.is_some() {
        strtab.extend_from_slice(b"flow_embedded_entry\0");
    }
    b.extend_from_slice(&strtab);

    // Align .symtab to 8 bytes
    while !b.len().is_multiple_of(8) {
        b.push(0);
    }
    let symtab_off = b.len();
    push_sym(&mut b, 0, 0, 0, 0, 0); // STN_UNDEF
    push_sym(
        &mut b,
        sym_start_name,
        0x12,
        1,
        entry_vaddr,
        code_len as u64,
    );
    if embedded_meta.is_some() {
        push_sym(
            &mut b,
            sym_embedded_name,
            0x12,
            1,
            entry_vaddr,
            code_len as u64,
        );
    }
    let symtab_size = (b.len() - symtab_off) as u64;

    // Align section header table to 8 bytes
    while !b.len().is_multiple_of(8) {
        b.push(0);
    }
    let shoff = b.len() as u64;
    let shnum: u16 = if embedded_meta.is_some() { 6 } else { 5 };
    put64(&mut b, 40, shoff);
    put16(&mut b, 60, shnum);
    put16(&mut b, 62, 2); // e_shstrndx = .shstrtab

    // [0] SHT_NULL
    push_shdr(&mut b, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
    // [1] .text
    push_shdr(
        &mut b,
        name_text,
        1,
        6,
        entry_vaddr,
        CODE_OFF as u64,
        code_len as u64,
        0,
        0,
        16,
        0,
    );
    // [2] .shstrtab
    push_shdr(
        &mut b,
        name_shstrtab,
        3,
        0,
        0,
        shstrtab_off as u64,
        shstrtab.len() as u64,
        0,
        0,
        1,
        0,
    );
    // [3] .strtab
    push_shdr(
        &mut b,
        name_strtab,
        3,
        0,
        0,
        strtab_off as u64,
        strtab.len() as u64,
        0,
        0,
        1,
        0,
    );
    // [4] .symtab (sh_link = 3 [.strtab], sh_info = 1 [first non-local symbol])
    push_shdr(
        &mut b,
        name_symtab,
        2,
        0,
        0,
        symtab_off as u64,
        symtab_size,
        3,
        1,
        8,
        24,
    );
    if let Some(meta) = embedded_meta {
        // [5] .flow.embedded
        push_shdr(
            &mut b,
            name_embedded,
            1,
            0,
            0,
            meta_off as u64,
            meta.len() as u64,
            0,
            0,
            4,
            0,
        );
    }
    b
}

pub(super) fn freestanding(code: Vec<u8>) -> Vec<u8> {
    build_bare_elf(code, None)
}

pub(super) fn embedded(
    code: Vec<u8>,
    worst_case_stack: usize,
    max_call_depth: usize,
    static_limit: usize,
    budget: u64,
) -> Vec<u8> {
    let mut meta = Vec::with_capacity(36);
    meta.extend_from_slice(b"FLEM"); // Flow Embedded Metadata magic
    meta.extend_from_slice(&1u32.to_le_bytes()); // format version
    meta.extend_from_slice(&1u32.to_le_bytes()); // zero_heap = true
    meta.extend_from_slice(&(worst_case_stack as u32).to_le_bytes());
    meta.extend_from_slice(&(max_call_depth as u32).to_le_bytes());
    meta.extend_from_slice(&(static_limit as u32).to_le_bytes());
    meta.extend_from_slice(&(code.len() as u32).to_le_bytes());
    meta.extend_from_slice(&budget.to_le_bytes());
    build_bare_elf(code, Some(&meta))
}

pub(super) fn windows(mut code: Vec<u8>, imports: &[(usize, usize)]) -> Vec<u8> {
    const PAGE: usize = 4096;
    let mut b = vec![0u8; 512];
    b[..2].copy_from_slice(b"MZ");
    put32(&mut b, 60, 0x80);
    b[128..132].copy_from_slice(b"PE\0\0");
    put16(&mut b, 132, 0x8664);
    put16(&mut b, 134, 2);
    put16(&mut b, 148, 240);
    put16(&mut b, 150, 0x22);
    let raw = code.len().next_multiple_of(512);
    let data = PAGE + code.len().next_multiple_of(PAGE);
    let h = 152;
    put16(&mut b, h, 0x20b);
    put32(&mut b, h + 4, raw);
    put32(&mut b, h + 8, 512);
    put32(&mut b, h + 16, PAGE);
    put32(&mut b, h + 20, PAGE);
    put64(&mut b, h + 24, 0x140000000);
    put32(&mut b, h + 32, PAGE);
    put32(&mut b, h + 36, 512);
    put16(&mut b, h + 40, 6);
    put16(&mut b, h + 48, 6);
    put32(&mut b, h + 56, data + PAGE);
    put32(&mut b, h + 60, 512);
    put16(&mut b, h + 68, 3);
    put16(&mut b, h + 70, 0x8160);
    for (offset, size) in [(72, 1048576), (80, 4096), (88, 1048576), (96, 4096)] {
        put64(&mut b, h + offset, size)
    }
    put32(&mut b, h + 108, 16);
    // Import directory, empty relocation block (all code is PC-relative), IAT.
    for (i, offset, size) in [(1, 0, 40), (5, 256, 12), (12, 80, 32)] {
        put32(&mut b, h + 112 + 8 * i, data + offset);
        put32(&mut b, h + 116 + 8 * i, size)
    }
    for (i, name, len, rva, bytes, pos, flags) in [
        (392, b".text", code.len(), PAGE, raw, 512, 0x60000020),
        (432, b".data", 512, data, 512, 512 + raw, 0xc0000040),
    ] {
        b[i..i + 5].copy_from_slice(name);
        for (offset, v) in [(8, len), (12, rva), (16, bytes), (20, pos), (36, flags)] {
            put32(&mut b, i + offset, v)
        }
    }
    let mut table = vec![0; 512];
    put32(&mut table, 0, data + 48);
    put32(&mut table, 12, data + 112);
    put32(&mut table, 16, data + 80);
    table[112..124].copy_from_slice(b"KERNEL32.dll");
    put32(&mut table, 256, PAGE);
    put32(&mut table, 260, 12);
    for (i, name) in ["GetStdHandle", "WriteFile", "ExitProcess"]
        .iter()
        .enumerate()
    {
        let entry = 128 + i * 32;
        table[entry + 2..entry + 2 + name.len()].copy_from_slice(name.as_bytes());
        for offset in [48, 80] {
            put64(&mut table, offset + 8 * i, (data + entry) as u64)
        }
    }
    for &(at, index) in imports {
        put32(&mut code, at, data + 80 + 8 * index - (PAGE + at + 4));
    }
    b.extend(code);
    b.resize(512 + raw, 0);
    b.extend(table);
    b
}
