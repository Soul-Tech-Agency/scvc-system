use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use rusqlite::{Connection, OpenFlags};

use crate::store::{Store, StoreError, StoreResult, ts};

pub const LOW_DISK_BYTES: u64 = 200 * 1024 * 1024;
pub const RESUME_DISK_BYTES: u64 = 300 * 1024 * 1024;
pub const RECREATED_KEY: &str = "recreated_at";
pub const LOW_DISK_KEY: &str = "low_disk";
pub const CORRUPT_KEPT: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileHealth {
    Missing,
    Ok,
    Corrupt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recovery {
    pub from_backup: bool,
    pub kept_as: Option<PathBuf>,
}

fn quick_check_conn(conn: &Connection) -> rusqlite::Result<bool> {
    let mut stmt = conn.prepare("PRAGMA quick_check")?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows.len() == 1 && rows[0] == "ok")
}

pub fn verified(path: &Path) -> bool {
    path.exists()
        && Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .and_then(|conn| quick_check_conn(&conn))
        .unwrap_or(false)
}

pub fn check_file(path: &Path) -> FileHealth {
    if !path.exists() {
        return FileHealth::Missing;
    }
    let result = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .and_then(|conn| quick_check_conn(&conn));
    match result.map_err(StoreError::Sql) {
        Ok(true) => FileHealth::Ok,
        Ok(false) => FileHealth::Corrupt,
        Err(e) if e.is_corrupt() => FileHealth::Corrupt,
        Err(e) => {
            tracing::warn!(error = %e.code(), "database check could not run");
            FileHealth::Ok
        }
    }
}

fn sidecars(path: &Path) -> [PathBuf; 2] {
    let with = |suffix: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    };
    [with("-wal"), with("-shm")]
}

fn stem(path: &Path) -> &str {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("balanca")
}

fn corrupt_name(path: &Path, now: DateTime<Utc>) -> PathBuf {
    let base = format!("{}.corrupt-{}", stem(path), now.format("%Y%m%dT%H%M%SZ"));
    let used = corrupt_files(path)
        .iter()
        .filter_map(|p| {
            let name = p.file_name()?.to_str()?;
            let rest = name.strip_prefix(&base)?.strip_suffix(".db")?;
            match rest {
                "" => Some(1),
                _ => rest.strip_prefix('-')?.parse::<u32>().ok(),
            }
        })
        .max();
    match used {
        None => path.with_file_name(format!("{base}.db")),
        Some(n) => path.with_file_name(format!("{base}-{}.db", n + 1)),
    }
}

fn corrupt_files(path: &Path) -> Vec<PathBuf> {
    let Some(dir) = path.parent() else {
        return vec![];
    };
    let prefix = format!("{}.corrupt-", stem(path));
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&prefix) && n.ends_with(".db"))
        })
        .collect()
}

pub fn prune_corrupt(path: &Path, keep: usize) -> usize {
    let prefix = format!("{}.corrupt-", stem(path));
    let mut found = corrupt_files(path);
    found.sort_by_key(|p| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let rest = &name[prefix.len()..name.len() - 3];
        let (stamp, n) = rest.split_once('-').unwrap_or((rest, "1"));
        (stamp.to_string(), n.parse::<u32>().unwrap_or(1))
    });
    found.reverse();
    let mut removed = 0;
    for old in found.into_iter().skip(keep) {
        if std::fs::remove_file(&old).is_ok() {
            removed += 1;
        }
        for side in sidecars(&old) {
            let _ = std::fs::remove_file(side);
        }
    }
    removed
}

fn io(e: std::io::Error) -> StoreError {
    StoreError::Corrupt(format!("data file: {}", e.kind()))
}

pub fn recover(db: &Path, backup: &Path, now: DateTime<Utc>) -> StoreResult<Recovery> {
    let mut kept_as = None;
    if db.exists() {
        let target = corrupt_name(db, now);
        std::fs::rename(db, &target).map_err(io)?;
        for (side, kept) in sidecars(db).iter().zip(sidecars(&target)) {
            if side.exists() {
                std::fs::rename(side, kept).map_err(io)?;
            }
        }
        kept_as = Some(target);
        prune_corrupt(db, CORRUPT_KEPT);
    }
    let from_backup = verified(backup);
    if from_backup {
        std::fs::copy(backup, db).map_err(io)?;
    }
    let store = Store::open(db)?;
    store.set_setting(RECREATED_KEY, &ts(now))?;
    tracing::warn!(from_backup, "local database recreated");
    Ok(Recovery {
        from_backup,
        kept_as,
    })
}

impl Store {
    pub fn quick_check(&self) -> StoreResult<bool> {
        Ok(quick_check_conn(self.connection())?)
    }

    pub fn backup_to(&self, dest: &Path) -> StoreResult<()> {
        let mut tmp = dest.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        let _ = std::fs::remove_file(&tmp);
        self.connection().backup(rusqlite::MAIN_DB, &tmp, None)?;
        if !verified(&tmp) {
            let _ = std::fs::remove_file(&tmp);
            return Err(StoreError::Corrupt("backup copy failed its check".into()));
        }
        std::fs::rename(&tmp, dest).map_err(io)?;
        Ok(())
    }

    pub fn recreated_at(&self) -> StoreResult<Option<DateTime<Utc>>> {
        Ok(self
            .setting(RECREATED_KEY)?
            .and_then(|v| DateTime::parse_from_rfc3339(&v).ok())
            .map(|d| d.with_timezone(&Utc)))
    }

    pub fn low_disk(&self) -> StoreResult<bool> {
        Ok(self.setting(LOW_DISK_KEY)?.is_some())
    }

    pub fn set_low_disk(&self, low: bool) -> StoreResult<()> {
        if low {
            self.set_setting(LOW_DISK_KEY, "1")
        } else {
            self.delete_setting(LOW_DISK_KEY)
        }
    }
}

pub fn disk_low(was_low: bool, available: u64) -> bool {
    if was_low {
        available < RESUME_DISK_BYTES
    } else {
        available < LOW_DISK_BYTES
    }
}
