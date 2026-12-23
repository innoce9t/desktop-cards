use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=assets/my-fences.ico");
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg=/MANIFESTINPUT:app.manifest");
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("icon.res");
    fs::write(&out, {
        let mut res = icon_res(&fs::read("assets/my-fences.ico").unwrap());
        entry(&mut res, 16, 1, 0x30, &version_info());
        res
    })
    .unwrap();
    println!("cargo:rustc-link-arg={}", out.display());
}

fn word(v: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([v[at], v[at + 1]])
}

fn dword(v: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([v[at], v[at + 1], v[at + 2], v[at + 3]])
}

/// One entry of a .res file: a 32-byte header with numeric type and name.
fn entry(res: &mut Vec<u8>, kind: u16, name: u16, flags: u16, data: &[u8]) {
    res.extend((data.len() as u32).to_le_bytes());
    res.extend(32u32.to_le_bytes());
    res.extend([0xff, 0xff]);
    res.extend(kind.to_le_bytes());
    res.extend([0xff, 0xff]);
    res.extend(name.to_le_bytes());
    res.extend(0u32.to_le_bytes()); // data version
    res.extend(flags.to_le_bytes());
    res.extend(0u16.to_le_bytes()); // language neutral
    res.extend(0u32.to_le_bytes()); // version
    res.extend(0u32.to_le_bytes()); // characteristics
    res.extend(data);
    while !res.len().is_multiple_of(4) {
        res.push(0);
    }
}

/// A block of version information: its size, the value's size, a type (1 is
/// text), a name, the value and more blocks, each starting on four bytes.
fn block(name: &str, value: &[u8], length: usize, text: u16, inside: &[Vec<u8>]) -> Vec<u8> {
    fn pad(v: &mut Vec<u8>) {
        while !v.len().is_multiple_of(4) {
            v.push(0);
        }
    }
    let mut v = vec![0, 0];
    v.extend((length as u16).to_le_bytes());
    v.extend(text.to_le_bytes());
    v.extend(wide(name));
    pad(&mut v);
    v.extend(value);
    for b in inside {
        pad(&mut v);
        v.extend(b);
    }
    let size = (v.len() as u16).to_le_bytes();
    v[..2].copy_from_slice(&size);
    v
}
fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}
/// The name Task Manager, Startup apps and Explorer show for the program.
fn version_info() -> Vec<u8> {
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let n: Vec<u32> = version.split('.').map(|p| p.parse().unwrap()).collect();
    let (high, low) = (n[0] << 16 | n[1], n[2] << 16);
    // Signature, layout, file and product version, flags, Windows, program.
    let fixed: Vec<u8> = [
        0xfeef04bd, 0x10000, high, low, high, low, 0x3f, 0, 0x40004, 1, 0, 0, 0,
    ]
    .iter()
    .flat_map(|d: &u32| d.to_le_bytes())
    .collect();
    let text = |name: &str, value: &str| {
        block(name, &wide(value), value.encode_utf16().count() + 1, 1, &[])
    };
    let strings = [
        text("CompanyName", "Ahsan Nawazish"),
        text("FileDescription", "Desktop Cards"),
        text("FileVersion", &version),
        text("LegalCopyright", "\u{a9} 2026 Ahsan Nawazish"),
        text("ProductName", "Desktop Cards"),
        text("ProductVersion", &version),
    ];
    let table = block("040904b0", &[], 0, 1, &strings);
    let language = [0x09, 0x04, 0xb0, 0x04];
    let inside = [
        block("StringFileInfo", &[], 0, 1, &[table]),
        block(
            "VarFileInfo",
            &[],
            0,
            1,
            &[block("Translation", &language, 4, 0, &[])],
        ),
    ];
    block("VS_VERSION_INFO", &fixed, fixed.len(), 0, &inside)
}

/// The .ico's images as RT_ICON resources 1.., grouped as icon 1, so the exe
/// shows it in Explorer and the app can load it.
fn icon_res(ico: &[u8]) -> Vec<u8> {
    let mut res = Vec::new();
    entry(&mut res, 0, 0, 0, &[]);
    let count = word(ico, 4) as usize;
    let mut group = vec![0, 0, 1, 0];
    group.extend((count as u16).to_le_bytes());
    for i in 0..count {
        let at = 6 + i * 16;
        let size = dword(ico, at + 8) as usize;
        let offset = dword(ico, at + 12) as usize;
        let id = i as u16 + 1;
        entry(&mut res, 3, id, 0x1010, &ico[offset..offset + size]);
        group.extend(&ico[at..at + 12]);
        group.extend(id.to_le_bytes());
    }
    entry(&mut res, 14, 1, 0x1030, &group);
    res
}
