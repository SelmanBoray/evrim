//! bodies/*.xml dosyalarını programa gömer: tek dosyalık program başka klasörden de çalışır.
use std::{env, fs, path::Path};

fn main() {
    let dir = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../bodies");
    println!("cargo:rerun-if-changed={}", dir.display());
    println!("cargo:rerun-if-changed=build.rs");
    let mut out = String::from("pub const FILES: &[(&str, &str)] = &[\n");
    for key in ["insansi", "raptor", "dortayakli", "kanguru", "tirtil"] {
        let p = dir.join(format!("{key}.xml"));
        println!("cargo:rerun-if-changed={}", p.display());
        if let Ok(p) = p.canonicalize() { out += &format!("    ({key:?}, include_str!({:?})),\n", p.display().to_string()); }
    }
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("bodies.rs"), out + "];\n").unwrap();
}
