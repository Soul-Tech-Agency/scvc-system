use std::path::{Path, PathBuf};
use std::{env, fs, process};

fn fail(message: &str) -> ! {
    println!("cargo:warning={message}");
    process::exit(1)
}

fn pem_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "pem"))
        .collect();
    files.sort();
    files
}

fn main() {
    println!("cargo:rerun-if-changed=migrations");
    println!("cargo:rerun-if-changed=../../app/migrations");
    println!("cargo:rerun-if-changed=certs/icp-brasil");

    let Ok(manifest) = env::var("CARGO_MANIFEST_DIR") else {
        fail("CARGO_MANIFEST_DIR is not set");
    };
    let Ok(out) = env::var("OUT_DIR") else {
        fail("OUT_DIR is not set");
    };
    let roots: Vec<String> = pem_files(&Path::new(&manifest).join("certs/icp-brasil"))
        .iter()
        .map(|path| {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            format!(
                "    ({name:?}, include_bytes!({:?})),",
                path.display().to_string()
            )
        })
        .collect();
    let source = format!(
        "pub const ROOTS: &[(&str, &[u8])] = &[\n{}\n];\n",
        roots.join("\n")
    );
    if fs::write(Path::new(&out).join("icp_brasil_roots.rs"), source).is_err() {
        fail("could not write the ICP-Brasil root list");
    }
}
