use std::path::Path;

pub use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder, InitError, RollingFileAppender, Rotation};
use tracing_subscriber::EnvFilter;

pub const FILE_PREFIX: &str = "balanca";
pub const FILE_SUFFIX: &str = "log";
pub const FILES_KEPT: usize = 14;
pub const LOG_FILTER: &str =
    "warn,scale_core=info,scale_shell=info,scale_source_bj=info,scale_secrets=info,scale_app=info";
pub const MAX_TOTAL_BYTES: u64 = 100 * 1024 * 1024;

pub fn enforce_cap(dir: &Path, max_bytes: u64) -> std::io::Result<usize> {
    let mut files = vec![];
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with(FILE_PREFIX) || !name.ends_with(FILE_SUFFIX) {
            continue;
        }
        let meta = entry.metadata()?;
        if meta.is_file() {
            files.push((name, entry.path(), meta.len()));
        }
    }
    files.sort();
    let mut total: u64 = files.iter().map(|f| f.2).sum();
    let mut removed = 0;
    for (_, path, len) in &files {
        if total <= max_bytes || removed + 1 >= files.len() {
            break;
        }
        if std::fs::remove_file(path).is_ok() {
            total -= len;
            removed += 1;
        }
    }
    Ok(removed)
}

pub fn appender(dir: &Path) -> Result<RollingFileAppender, InitError> {
    Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix(FILE_PREFIX)
        .filename_suffix(FILE_SUFFIX)
        .max_log_files(FILES_KEPT)
        .build(dir)
}

pub fn init(dir: &Path) -> Result<WorkerGuard, InitError> {
    let (writer, guard) = tracing_appender::non_blocking(appender(dir)?);
    let filter = EnvFilter::new(LOG_FILTER);
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_target(false)
        .with_writer(writer)
        .try_init();
    Ok(guard)
}
