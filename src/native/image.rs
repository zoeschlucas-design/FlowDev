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
