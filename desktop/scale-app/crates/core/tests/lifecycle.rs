mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::{DateTime, TimeZone, Utc};
use common::{FakeApi, FakeSource, brt, finished, scale_id, start, ticket};
use scale_core::engine::{Engine, EngineConfig};
use scale_core::lifecycle::{
    self, FileHealth, LOW_DISK_BYTES, RESUME_DISK_BYTES, check_file, recover,
};
use scale_core::store::Store;

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 10, 29, 12, 0, 0).unwrap()
}

#[test]
fn a_garbage_file_is_corrupt_and_a_good_one_passes() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("balanca.db");
    assert_eq!(check_file(&db), FileHealth::Missing);
    drop(Store::open(&db).unwrap());
    assert_eq!(check_file(&db), FileHealth::Ok);
    let bad = dir.path().join("bad.db");
    std::fs::write(&bad, vec![0x42u8; 8192]).unwrap();
    assert_eq!(check_file(&bad), FileHealth::Corrupt);
    let err = Store::open(&bad).err().unwrap();
    assert!(err.is_corrupt(), "{err}");
    assert_eq!(err.code(), "sqlite_corrupt");
}

#[test]
fn a_corrupt_database_is_kept_aside_and_restored_from_the_daily_backup() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("balanca.db");
    let bak = dir.path().join("balanca.bak.db");
    let store = Store::open(&db).unwrap();
    store.set_setting("marker", "from-backup").unwrap();
    store.backup_to(&bak).unwrap();
    assert_eq!(check_file(&bak), FileHealth::Ok);
    store.set_setting("marker", "after-backup").unwrap();
    drop(store);
    std::fs::write(&db, vec![0x13u8; 16384]).unwrap();
    assert_eq!(check_file(&db), FileHealth::Corrupt);

    let r = recover(&db, &bak, now()).unwrap();
    assert!(r.from_backup);
    let kept = r.kept_as.unwrap();
    assert!(
        kept.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("balanca.corrupt-20261029T120000Z")
    );
    assert!(kept.exists());
    let store = Store::open(&db).unwrap();
    assert_eq!(
        store.setting("marker").unwrap().as_deref(),
        Some("from-backup")
    );
    assert_eq!(store.recreated_at().unwrap(), Some(now()));
}

#[test]
fn without_a_good_backup_the_database_starts_empty() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("balanca.db");
    let bak = dir.path().join("balanca.bak.db");
    std::fs::write(&db, vec![0x13u8; 4096]).unwrap();
    std::fs::write(&bak, vec![0x14u8; 4096]).unwrap();
    let r = recover(&db, &bak, now()).unwrap();
    assert!(!r.from_backup);
    let store = Store::open(&db).unwrap();
    assert_eq!(store.setting("marker").unwrap(), None);
    assert!(store.recreated_at().unwrap().is_some());
    assert!(store.quick_check().unwrap());
}

#[test]
fn the_disk_guard_has_hysteresis() {
    assert!(lifecycle::disk_low(false, LOW_DISK_BYTES - 1));
    assert!(!lifecycle::disk_low(false, LOW_DISK_BYTES));
    assert!(lifecycle::disk_low(true, RESUME_DISK_BYTES - 1));
    assert!(!lifecycle::disk_low(true, RESUME_DISK_BYTES));
}

#[tokio::test]
async fn low_disk_stops_reading_but_not_sending() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let free = Arc::new(AtomicU64::new(RESUME_DISK_BYTES * 2));
    let probe = free.clone();
    let mut e = Engine::new(
        Store::open_in_memory().unwrap(),
        Box::new(source.clone()),
        Box::new(api.clone()),
        EngineConfig::new(scale_id(), start(2026, 10, 1)),
    )
    .with_space_probe(Box::new(move || Some(probe.load(Ordering::SeqCst))));
    for _ in 0..3 {
        e.read_cycle(now()).await.unwrap();
    }
    assert_eq!(e.status(now()).unwrap().counts.pending, 1);

    free.store(LOW_DISK_BYTES - 1, Ordering::SeqCst);
    source.put(2, finished(ticket(2, brt(2026, 10, 21, 8, 0))));
    e.read_cycle(now()).await.unwrap();
    e.edit_scan(now()).await.unwrap();
    let status = e.status(now()).unwrap();
    assert!(status.low_disk);
    assert_eq!(status.counts.pending, 1, "nothing new is read");
    assert_eq!(
        e.send_next(now()).await.unwrap(),
        scale_core::engine::SendStep::Sent,
        "sending goes on"
    );

    free.store(LOW_DISK_BYTES + 1, Ordering::SeqCst);
    e.read_cycle(now()).await.unwrap();
    assert!(e.status(now()).unwrap().low_disk, "not before 300 MB");
    free.store(RESUME_DISK_BYTES, Ordering::SeqCst);
    for _ in 0..3 {
        e.read_cycle(now()).await.unwrap();
    }
    let status = e.status(now()).unwrap();
    assert!(!status.low_disk);
    assert_eq!(status.counts.pending, 1, "ticket 2 is read again");
}
