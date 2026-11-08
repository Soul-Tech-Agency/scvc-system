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
    println!("cargo:rerun-if-changed=certs/icp-brasil-signature");

    let Ok(manifest) = env::var("CARGO_MANIFEST_DIR") else {
        fail("CARGO_MANIFEST_DIR is not set");
    };
    let Ok(out) = env::var("OUT_DIR") else {
        fail("OUT_DIR is not set");
    };
    let certs = Path::new(&manifest).join("certs");
    let tls = format!(
        "pub const ROOTS: &[(&str, &[u8])] = &[\n{}\n];\n",
        entries(&certs.join("icp-brasil")).join("\n")
    );
    if fs::write(Path::new(&out).join("icp_brasil_roots.rs"), tls).is_err() {
        fail("could not write the ICP-Brasil root list");
    }
    // Signature-only material (ADR 0018 Erratum 2): never part of `ROOTS`, never a TLS anchor.
    let signature = format!(
        "pub const SIGNATURE_INTERMEDIATES: &[(&str, &[u8])] = &[\n{}\n];\n\
         pub const SIGNATURE_ONLY_ROOTS: &[(&str, &[u8])] = &[\n{}\n];\n\
         pub const SIGNATURE_ONLY_INTERMEDIATES: &[(&str, &[u8])] = &[\n{}\n];\n",
        entries(&certs.join("icp-brasil/acs")).join("\n"),
        entries(&certs.join("icp-brasil-signature/roots")).join("\n"),
        entries(&certs.join("icp-brasil-signature/acs")).join("\n"),
    );
    if fs::write(Path::new(&out).join("icp_brasil_signature.rs"), signature).is_err() {
        fail("could not write the ICP-Brasil signature lists");
    }
}

fn entries(dir: &Path) -> Vec<String> {
    pem_files(dir)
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
        .collect()
}
