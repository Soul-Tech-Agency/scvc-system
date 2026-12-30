//! Every environment variable the API reads must reach the container and be documented.
//!
//! `deploy/docker-compose.yml` lists the `api` service's environment explicitly, so a variable
//! missing there never reaches the container, whatever the operator sets in EasyPanel. These tests
//! take the names from the source of `config.rs`, `config/media.rs` and
//! `config/technical_supplier.rs` (their non-test part: every upper-case string
//! literal is a variable name) plus the ones `main.rs` reads outside it, and check each against
//! the compose file and the variables table of `backend/app/CLAUDE.md`.

use std::collections::BTreeSet;
use std::path::Path;

const CONFIG_SOURCES: [&str; 3] = [
    include_str!("config.rs"),
    include_str!("config/media.rs"),
    include_str!("config/technical_supplier.rs"),
];

/// Read in `main.rs`, not through `config.rs`: `EnvFilter::try_from_default_env` reads it.
const READ_OUTSIDE_CONFIG: [&str; 1] = ["RUST_LOG"];

fn variables_read_by_the_api() -> BTreeSet<String> {
    let mut names: BTreeSet<String> = CONFIG_SOURCES
        .iter()
        .flat_map(|source| {
            source
                .split("#[cfg(test)]")
                .next()
                .unwrap_or_default()
                .split('"')
                .skip(1)
                .step_by(2)
        })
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
        "MEDIA_AUTH_SECRET",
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

/// The lines of one service of `deploy/docker-compose.yml`, without its name line.
fn compose_service(name: &str) -> Vec<String> {
    let compose = read_relative_to_crate("../../deploy/docker-compose.yml");
    let header = format!("  {name}:");
    compose
        .lines()
        .skip_while(|line| *line != header)
        .skip(1)
        .take_while(|line| line.is_empty() || line.starts_with("    "))
        .map(str::to_string)
        .collect()
}

/// The lines of the top-level `x-backup-db-env` block of `deploy/docker-compose.yml` (the environment shared by `backup` and `backup-gate`).
fn backup_db_env() -> Vec<String> {
    let compose = read_relative_to_crate("../../deploy/docker-compose.yml");
    let lines: Vec<String> = compose
        .lines()
        .skip_while(|line| *line != "x-backup-db-env: &backup-db-env")
        .skip(1)
        .take_while(|line| line.is_empty() || line.starts_with("  "))
        .map(str::to_string)
        .collect();
    assert!(
        !lines.is_empty(),
        "deploy/docker-compose.yml has no x-backup-db-env block"
    );
    lines
}

/// The pinned image of the backup service: its `image:` line, with or without a YAML anchor
/// (`image: &backup-image itbm/...`), must be exactly `itbm/postgres-backup-s3:<tag>@sha256:<64 hex digits>`.
/// Another image, a tag without a digest or a short digest does not pass.
fn pinned_backup_image(service: &[String]) -> Option<String> {
    let line = service
        .iter()
        .find_map(|line| line.strip_prefix("    image: "))?;
    let reference = match line.strip_prefix('&') {
        Some(anchored) => anchored.split_once(' ')?.1,
        None => line,
    };
    let rest = reference.strip_prefix("itbm/postgres-backup-s3:")?;
    let (tag, digest) = rest.split_once("@sha256:")?;
    let valid = !tag.is_empty()
        && !tag.contains(char::is_whitespace)
        && digest.len() == 64
        && digest.chars().all(|c| c.is_ascii_hexdigit());
    valid.then(|| reference.to_string())
}

#[test]
fn the_pinned_backup_image_check_refuses_anything_but_the_pinned_image() {
    let digest = "5665479ff0a96cb25669f2a54268da28adcc1544b046b7b7caeecc08d1d60ab3";
    let service = |image: String| vec![format!("    image: {image}")];
    let image = |reference: &str| pinned_backup_image(&service(reference.to_string()));
    assert!(image(&format!("itbm/postgres-backup-s3:1.4.0@sha256:{digest}")).is_some());
    assert!(
        image(&format!(
            "&backup-image itbm/postgres-backup-s3:1.4.0@sha256:{digest}"
        ))
        .is_some()
    );
    assert!(
        image("itbm/postgres-backup-s3:1.4.0").is_none(),
        "no digest"
    );
    assert!(
        image("&backup-image itbm/postgres-backup-s3:1.4.0").is_none(),
        "no digest"
    );
    assert!(
        image("itbm/postgres-backup-s3:1.4.0@sha256:5665479f").is_none(),
        "short digest"
    );
    assert!(image(&format!("other/postgres-backup-s3:1.4.0@sha256:{digest}")).is_none());
    assert!(
        image(&format!(
            "&backup-image evil/itbm/postgres-backup-s3:1@sha256:{digest}"
        ))
        .is_none()
    );
    assert!(
        image("*backup-image").is_none(),
        "an alias is not the pinned image"
    );
}

#[test]
fn the_deploy_compose_backs_up_postgres_to_r2_without_exposing_it() {
    let backup = compose_service("backup");
    // The database/R2 environment is shared with the backup-gate through the top-level `x-backup-db-env` anchor;
    // the service must use it (not some other environment) and the checks below read its variables.
    assert!(
        backup
            .iter()
            .any(|line| line == "    environment: *backup-db-env"),
        "the backup service must take its environment from the x-backup-db-env anchor: {backup:?}"
    );
    let shared = backup_db_env();
    let has = |text: &str| {
        backup
            .iter()
            .chain(shared.iter())
            .any(|line| line.contains(text))
    };
    assert!(
        pinned_backup_image(&backup).is_some(),
        "the backup service must run itbm/postgres-backup-s3:<tag>@sha256:<64 hex digest> (an anchor such as &backup-image is fine): {backup:?}"
    );
    for required in [
        "${BACKUP_S3_ENDPOINT:?",
        "${BACKUP_S3_BUCKET:?",
        "${BACKUP_S3_ACCESS_KEY_ID:?",
        "${BACKUP_S3_SECRET_ACCESS_KEY:?",
        "${BACKUP_ENCRYPTION_PASSPHRASE:?",
    ] {
        assert!(has(required), "the backup service must require {required}");
    }
    for expected in [
        "POSTGRES_HOST: postgres",
        "POSTGRES_DATABASE: scvc",
        "ENCRYPTION_PASSWORD: ",
        "condition: service_healthy",
        "<<: [*restart, *hardening]",
    ] {
        assert!(has(expected), "the backup service is missing {expected:?}");
    }
    for service in ["postgres", "backup", "backup-files"] {
        let lines = compose_service(service);
        for forbidden in ["    ports:", "    networks:", "    network_mode:"] {
            assert!(
                !lines.iter().any(|line| line.starts_with(forbidden)),
                "the {service} service must stay only on the compose network, found {forbidden:?}"
            );
        }
    }
}

#[test]
fn the_deploy_compose_backs_up_the_files_bucket_to_r2_encrypted() {
    let backup_files = compose_service("backup-files");
    let has = |text: &str| backup_files.iter().any(|line| line.contains(text));
    assert!(
        has("image: rclone/rclone:"),
        "deploy/docker-compose.yml has no backup-files service: {backup_files:?}"
    );
    for expected in [
        "${BACKUP_S3_ENDPOINT:?",
        "${BACKUP_S3_BUCKET:?",
        "${BACKUP_S3_ACCESS_KEY_ID:?",
        "${BACKUP_S3_SECRET_ACCESS_KEY:?",
        "${BACKUP_FILES_ENCRYPTION_PASSPHRASE:?",
        "RCLONE_CONFIG_ENC_TYPE: crypt",
        "target: /backup-files.sh",
        "<<: [*restart, *hardening]",
    ] {
        assert!(
            has(expected),
            "the backup-files service is missing {expected:?}"
        );
    }
    let compose = read_relative_to_crate("../../deploy/docker-compose.yml");
    let script: Vec<&str> = compose
        .lines()
        .skip_while(|line| *line != "  backup-files-script:")
        .skip(1)
        .take_while(|line| line.is_empty() || line.starts_with("    "))
        .collect();
    for expected in ["--backup-dir \"enc:deleted/", "/runs/", "rclone obscure -"] {
        assert!(
            script.iter().any(|line| line.contains(expected)),
            "the backup-files script is missing {expected:?}"
        );
    }
}

#[test]
fn the_api_gets_only_the_read_side_of_the_backups() {
    let api = compose_service("api");
    let has = |text: &str| api.iter().any(|line| line.contains(text));
    for passed in [
        "BACKUP_S3_ENDPOINT:",
        "BACKUP_S3_BUCKET:",
        "BACKUP_S3_PREFIX:",
        "BACKUP_FILES_S3_PREFIX:",
        "BACKUP_STATUS_ACCESS_KEY_ID: ${BACKUP_STATUS_ACCESS_KEY_ID:-}",
        "BACKUP_STATUS_SECRET_ACCESS_KEY: ${BACKUP_STATUS_SECRET_ACCESS_KEY:-}",
    ] {
        assert!(has(passed), "the api service is missing {passed:?}");
    }
    for secret in [
        "BACKUP_S3_ACCESS_KEY_ID",
        "BACKUP_S3_SECRET_ACCESS_KEY",
        "BACKUP_ENCRYPTION_PASSPHRASE",
        "BACKUP_FILES_ENCRYPTION_PASSPHRASE",
        "BACKUP_POSTGRES_PASSWORD",
    ] {
        assert!(
            !has(secret),
            "the api service must never receive {secret}: it only reads the backup bucket"
        );
    }
}
