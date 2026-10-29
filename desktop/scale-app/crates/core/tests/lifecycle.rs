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

fn corrupt_pages(db: &std::path::Path) {
    let mut bytes = std::fs::read(db).unwrap();
    for b in bytes[4096..].iter_mut() {
        *b = 0x5a;
    }
    std::fs::write(db, &bytes).unwrap();
}

async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    for _ in 0..200 {
        if ok() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for {what}");
}

#[tokio::test]
async fn a_running_engine_stops_on_corruption_and_restarts_from_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("balanca.db");
    let bak = dir.path().join("balanca.bak.db");
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let store = Store::open(&db).unwrap();
    for i in 0..400 {
        store
            .set_setting(&format!("pad{i}"), &"x".repeat(900))
            .unwrap();
    }
    let config = || EngineConfig::new(scale_id(), start(2026, 10, 1));
    let e = Engine::new(
        store,
        Box::new(source.clone()),
        Box::new(api.clone()),
        config(),
    );
    let fault = e.fault();
    e.store()
        .connection()
        .execute_batch("PRAGMA cache_size = 1; PRAGMA mmap_size = 0;")
        .unwrap();
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    let task = tokio::spawn(e.run(rx));
    until("first send", || api.received().len() == 1).await;
    Store::open_reader(&db).unwrap().backup_to(&bak).unwrap();

    source.put(2, finished(ticket(2, brt(2026, 10, 21, 8, 0))));
    corrupt_pages(&db);
    tx.send(scale_core::engine::Command::TryNow).await.unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), task)
        .await
        .expect("the sender stops on its own")
        .unwrap();
    assert_eq!(
        fault.lock().unwrap().as_deref(),
        Some(scale_core::engine::CORRUPT_FAULT)
    );
    assert_eq!(api.received().len(), 1, "nothing sent from a corrupt store");

    let r = recover(&db, &bak, now()).unwrap();
    assert!(r.from_backup);
    let e = Engine::new(
        Store::open(&db).unwrap(),
        Box::new(source.clone()),
        Box::new(api.clone()),
        config(),
    );
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    let task = tokio::spawn(e.run(rx));
    until("ticket 2 after the restart", || api.received().len() == 2).await;
    assert_eq!(api.received()[1]["external_id"], "2");
    assert_eq!(api.received().len(), 2, "ticket 1 is not sent again");
    tx.send(scale_core::engine::Command::Shutdown)
        .await
        .unwrap();
    task.await.unwrap();
    assert!(Store::open(&db).unwrap().recreated_at().unwrap().is_some());
}

#[test]
fn only_the_newest_three_corrupt_copies_are_kept_and_names_never_collide() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("balanca.db");
    let bak = dir.path().join("balanca.bak.db");
    for _ in 0..5 {
        std::fs::write(&db, vec![0x13u8; 4096]).unwrap();
        recover(&db, &bak, now()).unwrap();
        drop(std::fs::remove_file(&db));
    }
    let mut kept: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.contains(".corrupt-"))
        .collect();
    kept.sort();
    assert_eq!(
        kept,
        [
            "balanca.corrupt-20261029T120000Z-3.db",
            "balanca.corrupt-20261029T120000Z-4.db",
            "balanca.corrupt-20261029T120000Z-5.db",
        ]
    );
}

#[test]
fn an_unchecked_copy_never_replaces_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    assert!(!lifecycle::verified(&dir.path().join("missing.db")));
    let bad = dir.path().join("bad.db");
    std::fs::write(&bad, vec![0x42u8; 8192]).unwrap();
    assert!(!lifecycle::verified(&bad));
}
