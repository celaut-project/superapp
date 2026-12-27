//! Embed each `.descriptor` file below `contract/` (a copy of `contract/descriptors/` of nodo,
//! `contract.lock`) into `src/known.rs`. A new file needs no change in the code.

use std::fmt::Write as _;
use std::path::Path;

fn walk(root: &Path, at: &Path, out: &mut Vec<String>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(at)? {
        let path = entry?.path();
        if path.is_dir() {
            walk(root, &path, out)?;
        } else if path.extension().is_some_and(|e| e == "descriptor") {
            let rel = path.strip_prefix(root).unwrap_or(&path);
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=contract");
    let root = Path::new(&std::env::var("CARGO_MANIFEST_DIR")?).join("contract");
    let mut rels = Vec::new();
    walk(&root, &root, &mut rels)?;
    rels.sort();
    let mut out = String::from("pub(crate) const FILES: &[(&str, &[u8])] = &[\n");
    for rel in rels {
        let path = root.join(&rel);
        writeln!(out, "    ({rel:?}, include_bytes!({:?})),", path.display())?;
    }
    out.push_str("];\n");
    std::fs::write(Path::new(&std::env::var("OUT_DIR")?).join("known_files.rs"), out)?;
    Ok(())
}
