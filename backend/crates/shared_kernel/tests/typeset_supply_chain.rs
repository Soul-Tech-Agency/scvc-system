#![cfg(feature = "typeset")]
#![allow(clippy::expect_used)]

use std::process::Command;

const NETWORK_CRATES: [&str; 10] = [
    "hyper",
    "hyper-util",
    "hyper-rustls",
    "reqwest",
    "ureq",
    "curl",
    "isahc",
    "attohttpc",
    "minreq",
    "typst-kit",
];

fn tree(arguments: &[&str]) -> (bool, String, String) {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let manifest = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
    let output = Command::new(cargo)
        .args(["tree", "--manifest-path", manifest, "--locked", "--offline"])
        .args(["-p", "shared_kernel", "-F", "typeset", "--target", "all"])
        .args(arguments)
        .output()
        .expect("cargo tree runs");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn no_network_crate_is_reachable_through_typeset() {
    for name in NETWORK_CRATES {
        let (success, stdout, stderr) = tree(&["-e", "normal", "-i", name]);
        let absent = stderr.contains("did not match any packages")
            || (success
                && !stdout
                    .lines()
                    .any(|line| line.starts_with(&format!("{name} v"))));
        assert!(absent, "{name}: {stdout}{stderr}");
    }
}

#[test]
fn typst_assets_carries_no_bundled_fonts() {
    let (success, stdout, stderr) = tree(&["-e", "features", "-i", "typst-assets"]);

    assert!(success, "{stderr}");
    assert!(stdout.contains("typst-assets"), "{stdout}");
    assert!(
        !stdout.contains("typst-assets feature \"fonts\""),
        "{stdout}"
    );
}
