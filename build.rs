use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=assets/my-fences.ico");
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg=/MANIFESTINPUT:app.manifest");
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("icon.res");
    fs::write(&out, icon_res(&fs::read("assets/my-fences.ico").unwrap())).unwrap();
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
