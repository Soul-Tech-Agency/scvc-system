//! Every environment variable the API reads must reach the container and be documented.
//!
//! `deploy/docker-compose.yml` lists the `api` service's environment explicitly, so a variable
//! missing there never reaches the container, whatever the operator sets in EasyPanel. These tests
//! take the names from the source of `config.rs` (its non-test part: every upper-case string
//! literal is a variable name) plus the ones `main.rs` reads outside it, and check each against
//! the compose file and the variables table of `backend/app/CLAUDE.md`.

use std::collections::BTreeSet;
use std::path::Path;

const CONFIG_SOURCE: &str = include_str!("config.rs");

/// Read in `main.rs`, not through `config.rs`: `EnvFilter::try_from_default_env` reads it.
const READ_OUTSIDE_CONFIG: [&str; 1] = ["RUST_LOG"];

fn variables_read_by_the_api() -> BTreeSet<String> {
    let production = CONFIG_SOURCE
        .split("#[cfg(test)]")
        .next()
        .unwrap_or_default();
    let mut names: BTreeSet<String> = production
        .split('"')
        .skip(1)
        .step_by(2)
        .filter(|literal| is_variable_name(literal))
        .map(str::to_string)
        .collect();
    names.extend(READ_OUTSIDE_CONFIG.map(str::to_string));
    names
}

fn is_variable_name(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_uppercase())
        && text
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

fn read_relative_to_crate(path: &str) -> String {
    let full = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    std::fs::read_to_string(&full).unwrap_or_else(|error| panic!("{}: {error}", full.display()))
}

/// The keys of `services.api.environment`, read line by line (the file uses the map form).
fn compose_api_environment() -> BTreeSet<String> {
    let compose = read_relative_to_crate("../../deploy/docker-compose.yml");
    compose
        .lines()
        .skip_while(|line| *line != "  api:")
        .skip(1)
        .take_while(|line| line.starts_with("    "))
        .skip_while(|line| line.trim_end() != "    environment:")
        .skip(1)
        .map_while(|line| line.strip_prefix("      "))
        .filter_map(|entry| entry.split_once(':'))
        .map(|(key, _)| key.trim().to_string())
        .collect()
}

/// The names in the first column of the table under `## Environment variables`.
fn documented_variables() -> BTreeSet<String> {
    let claude_md = read_relative_to_crate("CLAUDE.md");
    claude_md
        .lines()
        .skip_while(|line| *line != "## Environment variables")
        .skip(1)
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'))
        .filter_map(|row| row.split('|').nth(1))
        .flat_map(|cell| cell.split('`').skip(1).step_by(2))
        .map(str::to_string)
        .collect()
}

fn missing_from(names: &BTreeSet<String>, found: &BTreeSet<String>) -> Vec<String> {
    names.difference(found).cloned().collect()
}

#[test]
fn the_api_reads_the_variables_this_test_expects() {
    let names = variables_read_by_the_api();
    for expected in [
        "DATABASE_URL",
        "APP_ENV",
        "SCALE_APP_DOWNLOAD_BASE_URL",
        "S3_ENDPOINT",
        "RUST_LOG",
    ] {
        assert!(
            names.contains(expected),
            "{expected} not found in {names:?}"
        );
    }
}

#[test]
fn the_deploy_compose_passes_every_variable_the_api_reads() {
    let environment = compose_api_environment();
    assert!(
        environment.contains("DATABASE_URL"),
        "could not read the api environment of deploy/docker-compose.yml: {environment:?}"
    );
    let missing = missing_from(&variables_read_by_the_api(), &environment);
    assert!(
        missing.is_empty(),
        "deploy/docker-compose.yml (services.api.environment) is missing {missing:?}"
    );
}

#[test]
fn backend_app_claude_md_documents_every_variable_the_api_reads() {
    let documented = documented_variables();
    let missing = missing_from(&variables_read_by_the_api(), &documented);
    assert!(
        missing.is_empty(),
        "the variables table of backend/app/CLAUDE.md is missing {missing:?}"
    );
}
