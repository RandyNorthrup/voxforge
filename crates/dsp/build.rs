//! Embeds every JSON file in the repository `presets/` folder as a factory
//! voice. Adding a voice is a new JSON file. No source change is needed.
use std::fmt::Write as _;
use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let folder = manifest.join("..").join("..").join("presets");
    println!("cargo:rerun-if-changed={}", folder.display());
    let mut files: Vec<PathBuf> = std::fs::read_dir(&folder)
        .unwrap_or_else(|error| panic!("read {}: {error}", folder.display()))
        .map(|entry| entry.expect("preset directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    assert!(
        !files.is_empty(),
        "no factory presets in {}",
        folder.display()
    );
    let mut source = String::from("pub(crate) const FACTORY: &[(&str, &str)] = &[\n");
    for path in files {
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .expect("preset file name is valid UTF-8");
        let full = path
            .canonicalize()
            .unwrap_or_else(|error| panic!("resolve {}: {error}", path.display()));
        println!("cargo:rerun-if-changed={}", full.display());
        writeln!(
            source,
            "    ({stem:?}, include_str!({:?})),",
            full.display().to_string()
        )
        .expect("write to string");
    }
    source.push_str("];\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("out dir")).join("factory.rs");
    std::fs::write(&out, source).unwrap_or_else(|error| panic!("write {}: {error}", out.display()));
}
