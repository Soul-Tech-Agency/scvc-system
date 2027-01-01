use std::path::Path;
use std::time::Duration;

use chrono::{DateTime, FixedOffset, SecondsFormat, Utc};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde_json::Value;

use crate::answer::PauseCause;
use crate::body::Fingerprint;
use crate::start::ReadPosition;
use crate::texts;

pub const ACTIVITY_KEPT: i64 = 500;
pub const DONE_KEPT_DAYS: i64 = 30;
pub const FAILED_KEPT_DAYS: i64 = 30;
pub const QUEUE_MAX_DAYS: i64 = 30;
pub const QUEUE_WARN_DAYS: i64 = 20;
pub const EXPIRED_CODE: &str = "queue_expired";
/// The system's answer, for good, about a ticket removed there.
pub const GONE_CODE: &str = "ticket_conflict";
/// The setting that says since when the driver and the carrier are read, or `TRANSPORT_DENIED`
/// while the scale's database doesn't allow it (#180).
pub const TRANSPORT_SINCE: &str = "transport_since";
pub const TRANSPORT_DENIED: &str = "no";
/// The app never waits longer than an hour: a stored wait further ahead than this was written
/// while the computer's clock was ahead, and it is over.
pub const WAIT_LIMIT_HOURS: i64 = 2;
/// When an item may be tried, by that rule. `?1` is now and `?2` is `wait_limit(now)`.
const NEXT_TRY: &str = "CASE WHEN next_attempt_at > ?2 THEN ?1 ELSE next_attempt_at END";
/// The API's message text is kept up to this many characters (QA Security INFO-1).
pub const MESSAGE_KEPT_CHARS: usize = 500;

/// Cuts at a character, never inside one.
pub fn clip_message(message: &str) -> String {
    message.chars().take(MESSAGE_KEPT_CHARS).collect()
}
/// Handled change-log marks are kept this long: far beyond the feed's 10-minute overlap.
pub const MARKS_KEPT_DAYS: i64 = 2;

const MIGRATIONS: &[&str] = &[
    r#"
CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE read_position (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    value TEXT NOT NULL
);
CREATE TABLE open_tickets (
    external_id TEXT PRIMARY KEY,
    first_seen_at TEXT NOT NULL
);
CREATE TABLE tickets (
    external_id TEXT PRIMARY KEY,
    scale_code TEXT,
    second_weighing_at TEXT,
    state TEXT NOT NULL CHECK (state IN ('queued', 'sent', 'skipped', 'invalid', 'cancelled')),
    problem TEXT,
    last_read_fp TEXT,
    last_sent_fp TEXT,
    version INTEGER NOT NULL DEFAULT 0,
    system_ticket_id TEXT,
    last_event_id TEXT,
    sent_at TEXT,
    updated_at TEXT NOT NULL
);
CREATE TABLE outbox (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    external_id TEXT NOT NULL,
    scale_code TEXT NOT NULL,
    version INTEGER NOT NULL,
    event_id TEXT NOT NULL UNIQUE,
    body TEXT,
    fingerprint TEXT NOT NULL,
    second_weighing_at TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('pending', 'sending', 'done', 'blocked', 'failed', 'superseded')),
    manual INTEGER NOT NULL DEFAULT 0,
    attempts INTEGER NOT NULL DEFAULT 0,
    next_attempt_at TEXT NOT NULL,
    last_status INTEGER,
    last_code TEXT,
    last_field TEXT,
    last_message TEXT,
    enqueued_at TEXT NOT NULL,
    finished_at TEXT
);
CREATE UNIQUE INDEX outbox_one_open ON outbox (external_id) WHERE state IN ('pending', 'sending', 'blocked');
CREATE INDEX outbox_next ON outbox (state, second_weighing_at, id);
CREATE TABLE sender_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    pause_cause TEXT,
    paused_until TEXT,
    backoff_step INTEGER NOT NULL DEFAULT 0,
    manual_pause INTEGER NOT NULL DEFAULT 0,
    clock_skew_seconds INTEGER,
    last_read_at TEXT,
    last_read_error TEXT,
    last_send_at TEXT
);
INSERT INTO sender_state (id) VALUES (1);
CREATE TABLE activity (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at TEXT NOT NULL,
    kind TEXT NOT NULL,
    external_id TEXT,
    scale_code TEXT,
    message TEXT NOT NULL
);
"#,
    r#"
ALTER TABLE tickets ADD COLUMN last_failed_fp TEXT;
"#,
    r#"
ALTER TABLE tickets ADD COLUMN first_sent_at TEXT;
UPDATE tickets SET first_sent_at = sent_at;
ALTER TABLE tickets ADD COLUMN removal_state TEXT CHECK (removal_state IN ('suspect', 'absent_once', 'removed'));
ALTER TABLE tickets ADD COLUMN removal_since TEXT;
ALTER TABLE tickets ADD COLUMN removed_at_scale_at TEXT;
ALTER TABLE tickets ADD COLUMN presence_changed_at TEXT;
ALTER TABLE tickets ADD COLUMN reported_presence TEXT CHECK (reported_presence IN ('present', 'absent', 'unknown'));
ALTER TABLE tickets ADD COLUMN presence_closed_at TEXT;
ALTER TABLE tickets ADD COLUMN presence_closed_code TEXT;
CREATE TABLE presence_reports (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    external_id TEXT NOT NULL,
    present INTEGER NOT NULL,
    observed_at TEXT NOT NULL,
    removed_at_scale_at TEXT,
    refresh_observed INTEGER NOT NULL DEFAULT 0,
    state TEXT NOT NULL CHECK (state IN ('pending', 'sending', 'done', 'failed', 'closed', 'superseded')),
    attempts INTEGER NOT NULL DEFAULT 0,
    next_attempt_at TEXT NOT NULL,
    last_status INTEGER,
    last_code TEXT,
    last_field TEXT,
    last_message TEXT,
    shown_text TEXT,
    enqueued_at TEXT NOT NULL,
    finished_at TEXT
);
CREATE UNIQUE INDEX presence_one_open ON presence_reports (external_id) WHERE state IN ('pending', 'sending');
CREATE INDEX presence_next ON presence_reports (state, next_attempt_at, id);
CREATE TABLE change_marks (
    external_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    at TEXT NOT NULL,
    seen_at TEXT NOT NULL,
    PRIMARY KEY (external_id, kind, at)
);
CREATE INDEX change_marks_seen ON change_marks (seen_at);
"#,
    r#"
ALTER TABLE tickets ADD COLUMN presence_refused TEXT CHECK (presence_refused IN ('present', 'absent'));
"#,
    r#"
ALTER TABLE tickets ADD COLUMN held INTEGER NOT NULL DEFAULT 0;
ALTER TABLE tickets ADD COLUMN held_override_fp TEXT;
ALTER TABLE open_tickets ADD COLUMN closing_since TEXT;
"#,
];

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("local database: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("local database holds unreadable data: {0}")]
    Corrupt(String),
    #[error("local database is newer than this app (version {0})")]
    TooNew(i64),
}

impl StoreError {
    pub fn is_corrupt(&self) -> bool {
        matches!(
            self,
            StoreError::Sql(e) if matches!(
                e.sqlite_error_code(),
                Some(rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase)
            )
        )
    }

    pub fn code(&self) -> String {
        if self.is_corrupt() {
            return "sqlite_corrupt".into();
        }
        match self {
            StoreError::Sql(e) => e.sqlite_error_code().map_or_else(
                || "sqlite".to_string(),
                |c| format!("sqlite_{c:?}").to_lowercase(),
            ),
            StoreError::Corrupt(_) => "corrupt".into(),
            StoreError::TooNew(_) => "too_new".into(),
        }
    }
}

pub type StoreResult<T> = Result<T, StoreError>;

pub fn ts(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn wait_limit(now: DateTime<Utc>) -> DateTime<Utc> {
    now + chrono::Duration::hours(WAIT_LIMIT_HOURS)
}

/// Whether a wait until `until` still holds, by the rule of `WAIT_LIMIT_HOURS`.
pub fn waits(until: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    until > now && until <= wait_limit(now)
}

fn parse_ts(value: &str) -> StoreResult<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .map(|d| d.with_timezone(&Utc))
        .map_err(|e| StoreError::Corrupt(e.to_string()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemState {
    Pending,
    Sending,
    Done,
    Blocked,
    Failed,
    Superseded,
}

impl ItemState {
    pub fn as_str(self) -> &'static str {
        match self {
            ItemState::Pending => "pending",
            ItemState::Sending => "sending",
            ItemState::Done => "done",
            ItemState::Blocked => "blocked",
            ItemState::Failed => "failed",
            ItemState::Superseded => "superseded",
        }
    }

    fn parse(value: &str) -> StoreResult<Self> {
        Ok(match value {
            "pending" => ItemState::Pending,
            "sending" => ItemState::Sending,
            "done" => ItemState::Done,
            "blocked" => ItemState::Blocked,
            "failed" => ItemState::Failed,
            "superseded" => ItemState::Superseded,
            other => return Err(StoreError::Corrupt(format!("outbox state {other}"))),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxItem {
    pub id: i64,
    pub external_id: String,
    pub scale_code: String,
    pub version: u32,
    pub event_id: String,
    pub body: Option<String>,
    pub fingerprint: Fingerprint,
    pub second_weighing_at: DateTime<Utc>,
    pub state: ItemState,
    pub manual: bool,
    pub attempts: u32,
    pub next_attempt_at: DateTime<Utc>,
    pub last_status: Option<u16>,
    pub last_code: Option<String>,
    pub last_field: Option<String>,
    pub last_message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer<'a> {
    pub brand: &'a str,
    pub external_id: &'a str,
    pub scale_code: &'a str,
    pub second_weighing_at: DateTime<Utc>,
    pub content: &'a Value,
    pub fingerprint: &'a Fingerprint,
    pub manual: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfferResult {
    Enqueued { event_id: String, version: u32 },
    Unchanged,
    Withdrawn,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SenderState {
    pub pause_cause: Option<PauseCause>,
    pub paused_until: Option<DateTime<Utc>>,
    pub backoff_step: u32,
    pub manual_pause: bool,
    pub clock_skew_seconds: Option<i64>,
    pub last_read_at: Option<DateTime<Utc>>,
    pub last_read_error: Option<String>,
    pub last_send_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activity {
    pub at: DateTime<Utc>,
    pub kind: String,
    pub external_id: Option<String>,
    pub scale_code: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Counts {
    pub pending: u64,
    pub blocked: u64,
    pub failed: u64,
    pub skipped: u64,
    pub cancelled: u64,
    pub invalid: u64,
    /// Held by a brand check ("Retidos (peso final)", AC-32a): `state = 'invalid'` and `held`.
    pub held: u64,
    pub open: u64,
    pub sent: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CancelledTicket {
    pub external_id: String,
    pub scale_code: Option<String>,
    pub second_weighing_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Housekeeping {
    pub purged: usize,
    pub expired: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastSent {
    pub external_id: String,
    pub scale_code: Option<String>,
    pub sent_at: DateTime<Utc>,
}

pub struct Store {
    conn: Connection,
}

const ITEM_COLUMNS: &str = "id, external_id, scale_code, version, event_id, body, fingerprint, second_weighing_at, state, manual, attempts, next_attempt_at, last_status, last_code, last_field, last_message";

fn item_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<RawItem> {
    Ok(RawItem {
        id: row.get(0)?,
        external_id: row.get(1)?,
        scale_code: row.get(2)?,
        version: row.get(3)?,
        event_id: row.get(4)?,
        body: row.get(5)?,
        fingerprint: row.get(6)?,
        second_weighing_at: row.get(7)?,
        state: row.get(8)?,
        manual: row.get(9)?,
        attempts: row.get(10)?,
        next_attempt_at: row.get(11)?,
        last_status: row.get(12)?,
        last_code: row.get(13)?,
        last_field: row.get(14)?,
        last_message: row.get(15)?,
    })
}

struct RawItem {
    id: i64,
    external_id: String,
    scale_code: String,
    version: u32,
    event_id: String,
    body: Option<String>,
    fingerprint: String,
    second_weighing_at: String,
    state: String,
    manual: bool,
    attempts: u32,
    next_attempt_at: String,
    last_status: Option<u16>,
    last_code: Option<String>,
    last_field: Option<String>,
    last_message: Option<String>,
}

impl RawItem {
    fn into_item(self) -> StoreResult<OutboxItem> {
        Ok(OutboxItem {
            id: self.id,
            external_id: self.external_id,
            scale_code: self.scale_code,
            version: self.version,
            event_id: self.event_id,
            body: self.body,
            fingerprint: Fingerprint::from_hex(self.fingerprint),
            second_weighing_at: parse_ts(&self.second_weighing_at)?,
            state: ItemState::parse(&self.state)?,
            manual: self.manual,
            attempts: self.attempts,
            next_attempt_at: parse_ts(&self.next_attempt_at)?,
            last_status: self.last_status,
            last_code: self.last_code,
            last_field: self.last_field,
            last_message: self.last_message,
        })
    }
}

fn open_item(tx: &Transaction<'_>, external_id: &str) -> StoreResult<Option<OutboxItem>> {
    tx.query_row(
        &format!("SELECT {ITEM_COLUMNS} FROM outbox WHERE external_id = ?1 AND state IN ('pending', 'sending', 'blocked')"),
        [external_id],
        item_from_row,
    )
    .optional()?
    .map(RawItem::into_item)
    .transpose()
}

fn supersede(tx: &Transaction<'_>, id: i64, now: DateTime<Utc>) -> StoreResult<()> {
    tx.execute(
        "UPDATE outbox SET state = 'superseded', body = NULL, finished_at = ?2 WHERE id = ?1",
        params![id, ts(now)],
    )?;
    Ok(())
}

impl Store {
    pub fn open(path: &Path) -> StoreResult<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| StoreError::Corrupt(format!("cannot create the data folder: {e}")))?;
        }
        Self::init(Connection::open(path)?)
    }

    pub fn open_reader(path: &Path) -> StoreResult<Self> {
        let conn = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        conn.busy_timeout(Duration::from_secs(5))?;
        let store = Store { conn };
        let version = store.schema_version()?;
        if version > MIGRATIONS.len() as i64 {
            return Err(StoreError::TooNew(version));
        }
        Ok(store)
    }

    pub fn open_in_memory() -> StoreResult<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> StoreResult<Self> {
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let mut store = Store { conn };
        store.migrate()?;
        store.recover()?;
        Ok(store)
    }

    fn migrate(&mut self) -> StoreResult<()> {
        let current: i64 = self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?;
        let latest = MIGRATIONS.len() as i64;
        if current > latest {
            return Err(StoreError::TooNew(current));
        }
        for (index, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", (index + 1) as i64)?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn schema_version(&self) -> StoreResult<i64> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    fn recover(&mut self) -> StoreResult<()> {
        self.conn.execute(
            "UPDATE outbox SET state = 'pending' WHERE state = 'sending'",
            [],
        )?;
        self.conn.execute(
            "UPDATE presence_reports SET state = 'pending' WHERE state = 'sending'",
            [],
        )?;
        self.hold_sent_anyway(Utc::now())
    }

    /// What "Enviar mesmo assim" of an older version (`held_override_fp`) left in the queue is
    /// held before anything is sent, and the next read decides (#179). Content the system already
    /// has goes on, and keeps the mark: it tells which tickets were sent that way.
    fn hold_sent_anyway(&mut self, now: DateTime<Utc>) -> StoreResult<()> {
        let tx = self.conn.transaction()?;
        let waiting = {
            let mut stmt = tx.prepare(
                "SELECT o.id, o.external_id, o.scale_code FROM outbox o JOIN tickets t ON t.external_id = o.external_id
                 WHERE o.state IN ('pending', 'blocked') AND o.fingerprint = t.held_override_fp AND o.fingerprint IS NOT t.last_sent_fp",
            )?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<Result<Vec<(i64, String, String)>, _>>()?
        };
        for (id, external_id, scale_code) in waiting {
            supersede(&tx, id, now)?;
            tx.execute(
                "UPDATE tickets SET state = 'invalid', problem = ?2, held = 1, updated_at = ?3 WHERE external_id = ?1",
                params![external_id, texts::held_in_queue(&scale_code), ts(now)],
            )?;
        }
        tx.execute(
            "UPDATE tickets SET held_override_fp = NULL WHERE held_override_fp IS NOT NULL AND held_override_fp IS NOT last_sent_fp",
            [],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn setting(&self, key: &str) -> StoreResult<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    pub fn delete_setting(&self, key: &str) -> StoreResult<()> {
        self.conn
            .execute("DELETE FROM settings WHERE key = ?1", [key])?;
        Ok(())
    }

    pub fn set_setting(&self, key: &str, value: &str) -> StoreResult<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn read_position(&self) -> StoreResult<ReadPosition> {
        let raw: Option<String> = self
            .conn
            .query_row("SELECT value FROM read_position WHERE id = 1", [], |r| {
                r.get(0)
            })
            .optional()?;
        match raw {
            None => Ok(ReadPosition::NotStarted),
            Some(v) => serde_json::from_str(&v).map_err(|e| StoreError::Corrupt(e.to_string())),
        }
    }

    pub fn set_read_position(&self, position: &ReadPosition) -> StoreResult<()> {
        let value =
            serde_json::to_string(position).map_err(|e| StoreError::Corrupt(e.to_string()))?;
        self.conn.execute(
            "INSERT INTO read_position (id, value) VALUES (1, ?1) ON CONFLICT (id) DO UPDATE SET value = excluded.value",
            [value],
        )?;
        Ok(())
    }

    pub fn open_ids(&self) -> StoreResult<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT external_id FROM open_tickets ORDER BY first_seen_at, external_id")?;
        let ids = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        Ok(ids)
    }

    pub fn mark_open(
        &self,
        external_id: &str,
        closing_since: Option<DateTime<Utc>>,
        now: DateTime<Utc>,
    ) -> StoreResult<()> {
        self.conn.execute(
            "INSERT INTO open_tickets (external_id, first_seen_at, closing_since) VALUES (?1, ?2, ?3)
             ON CONFLICT (external_id) DO UPDATE SET closing_since = excluded.closing_since",
            params![external_id, ts(now), closing_since.map(ts)],
        )?;
        Ok(())
    }

    /// Open tickets weighed before `cutoff` that still wait for the scale to close them.
    pub fn closing_overdue(&self, cutoff: DateTime<Utc>) -> StoreResult<u64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM open_tickets WHERE closing_since IS NOT NULL AND closing_since < ?1",
            [ts(cutoff)],
            |r| r.get::<_, i64>(0),
        )? as u64)
    }

    /// Whether a held read of this content goes on as finished: it is the content the system
    /// already has. A pending item is not enough: the final weight is not in the fingerprint.
    pub fn held_passes(&self, external_id: &str, fingerprint: &Fingerprint) -> StoreResult<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM tickets WHERE external_id = ?1 AND last_sent_fp = ?2)",
            params![external_id, fingerprint.as_str()],
            |r| r.get(0),
        )?)
    }

    pub fn clear_open(&self, external_id: &str) -> StoreResult<()> {
        self.conn.execute(
            "DELETE FROM open_tickets WHERE external_id = ?1",
            [external_id],
        )?;
        Ok(())
    }

    pub fn drop_open_older_than(&self, cutoff: DateTime<Utc>) -> StoreResult<usize> {
        Ok(self.conn.execute(
            "DELETE FROM open_tickets WHERE first_seen_at < ?1",
            [ts(cutoff)],
        )?)
    }

    /// A ticket already sent with this content writes nothing: the scans read it again all day.
    /// One removed in the system is not followed: only "Reenviar" sends it.
    pub fn offer(&mut self, offer: &Offer<'_>, now: DateTime<Utc>) -> StoreResult<OfferResult> {
        let tx = self.conn.transaction()?;
        let fp = offer.fingerprint.as_str();
        let ticket: Option<(Option<String>, u32, bool, bool)> = tx
            .query_row(
                "SELECT last_sent_fp, version, state = 'invalid', presence_closed_code IS ?2 FROM tickets WHERE external_id = ?1",
                [offer.external_id, GONE_CODE],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let (last_sent, version, was_invalid, gone) = ticket.unwrap_or((None, 0, false, false));
        if gone && !offer.manual {
            tx.execute(
                "UPDATE tickets SET state = 'sent', problem = NULL, held = 0, updated_at = ?2 WHERE external_id = ?1 AND state = 'invalid'",
                params![offer.external_id, ts(now)],
            )?;
            tx.commit()?;
            return Ok(OfferResult::Unchanged);
        }
        let current = open_item(&tx, offer.external_id)?;

        if !offer.manual {
            if let Some(item) = &current {
                if item.fingerprint.as_str() == fp {
                    tx.commit()?;
                    return Ok(OfferResult::Unchanged);
                }
                if item.attempts == 0 && last_sent.as_deref() == Some(fp) {
                    supersede(&tx, item.id, now)?;
                    tx.execute(
                        "UPDATE tickets SET state = 'sent', problem = NULL, held = 0, last_read_fp = ?2, updated_at = ?3 WHERE external_id = ?1",
                        params![offer.external_id, fp, ts(now)],
                    )?;
                    tx.commit()?;
                    return Ok(OfferResult::Withdrawn);
                }
            } else {
                if last_sent.as_deref() == Some(fp) {
                    tx.execute(
                        "UPDATE tickets SET state = 'sent', problem = NULL, held = 0, last_read_fp = ?2, updated_at = ?3 WHERE external_id = ?1
                           AND (state <> 'sent' OR problem IS NOT NULL OR held <> 0 OR last_read_fp IS NOT ?2)",
                        params![offer.external_id, fp, ts(now)],
                    )?;
                    tx.commit()?;
                    return Ok(OfferResult::Unchanged);
                }
                let last_closed: Option<(String, String)> = tx
                    .query_row(
                        "SELECT state, fingerprint FROM outbox WHERE external_id = ?1 AND state IN ('failed', 'done') ORDER BY id DESC LIMIT 1",
                        [offer.external_id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                let purged_failed: Option<String> = tx
                    .query_row(
                        "SELECT last_failed_fp FROM tickets WHERE external_id = ?1",
                        [offer.external_id],
                        |r| r.get(0),
                    )
                    .optional()?
                    .flatten();
                let failed_same = match &last_closed {
                    Some((state, f)) => state == "failed" && f == fp,
                    None => purged_failed.as_deref() == Some(fp),
                };
                if failed_same && !was_invalid {
                    tx.commit()?;
                    return Ok(OfferResult::Unchanged);
                }
            }
        }

        if let Some(item) = &current {
            if item.state == ItemState::Sending {
                tx.commit()?;
                return Ok(OfferResult::Unchanged);
            }
            supersede(&tx, item.id, now)?;
        }

        let next = version + 1;
        let event_id =
            crate::body::event_id(offer.brand, offer.external_id, next, offer.fingerprint);
        let body =
            serde_json::to_string(offer.content).map_err(|e| StoreError::Corrupt(e.to_string()))?;
        tx.execute(
            "INSERT INTO outbox (external_id, scale_code, version, event_id, body, fingerprint, second_weighing_at, state, manual, next_attempt_at, enqueued_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'pending', ?8, ?9, ?9)",
            params![
                offer.external_id,
                offer.scale_code,
                next,
                event_id,
                body,
                fp,
                ts(offer.second_weighing_at),
                offer.manual,
                ts(now)
            ],
        )?;
        tx.execute(
            "INSERT INTO tickets (external_id, scale_code, second_weighing_at, state, last_read_fp, version, updated_at)
             VALUES (?1, ?2, ?3, 'queued', ?4, ?5, ?6)
             ON CONFLICT (external_id) DO UPDATE SET scale_code = excluded.scale_code, second_weighing_at = excluded.second_weighing_at,
               state = 'queued', problem = NULL, held = 0, last_read_fp = excluded.last_read_fp, last_failed_fp = NULL, version = excluded.version, updated_at = excluded.updated_at",
            params![
                offer.external_id,
                offer.scale_code,
                ts(offer.second_weighing_at),
                fp,
                next,
                ts(now)
            ],
        )?;
        tx.commit()?;
        Ok(OfferResult::Enqueued {
            event_id,
            version: next,
        })
    }

    pub fn withdraw(
        &mut self,
        external_id: &str,
        scale_code: Option<&str>,
        state: &str,
        problem: Option<&str>,
        now: DateTime<Utc>,
    ) -> StoreResult<bool> {
        self.withdraw_as(external_id, scale_code, state, problem, false, now)
    }

    /// A ticket held by a brand check (AC-18a): withdrawn like an invalid one, counted apart.
    pub fn hold(
        &mut self,
        external_id: &str,
        scale_code: Option<&str>,
        second_weighing_at: DateTime<Utc>,
        problem: &str,
        now: DateTime<Utc>,
    ) -> StoreResult<bool> {
        let changed =
            self.withdraw_as(external_id, scale_code, "invalid", Some(problem), true, now)?;
        self.conn.execute(
            "UPDATE tickets SET second_weighing_at = ?2 WHERE external_id = ?1",
            params![external_id, ts(second_weighing_at)],
        )?;
        Ok(changed)
    }

    fn withdraw_as(
        &mut self,
        external_id: &str,
        scale_code: Option<&str>,
        state: &str,
        problem: Option<&str>,
        held: bool,
        now: DateTime<Utc>,
    ) -> StoreResult<bool> {
        let tx = self.conn.transaction()?;
        let previous: Option<(String, Option<String>, bool)> = tx
            .query_row(
                "SELECT state, problem, held FROM tickets WHERE external_id = ?1",
                [external_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        if let Some(item) = open_item(&tx, external_id)?
            && item.state != ItemState::Sending
        {
            supersede(&tx, item.id, now)?;
        }
        let was_sent: bool = tx
            .query_row(
                "SELECT last_sent_fp IS NOT NULL FROM tickets WHERE external_id = ?1",
                [external_id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(false);
        let new_state = if state == "skipped" && was_sent {
            "sent"
        } else {
            state
        };
        tx.execute(
            "INSERT INTO tickets (external_id, scale_code, state, problem, held, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (external_id) DO UPDATE SET scale_code = COALESCE(excluded.scale_code, tickets.scale_code),
               state = ?3, problem = ?4, held = ?5, updated_at = ?6",
            params![external_id, scale_code, new_state, problem, held, ts(now)],
        )?;
        tx.commit()?;
        let changed = previous
            .map(|(s, p, h)| s != new_state || p.as_deref() != problem || h != held)
            .unwrap_or(true);
        Ok(changed)
    }

    /// A ticket the system doesn't have goes before the ones sent again.
    pub fn next_due(&self, now: DateTime<Utc>) -> StoreResult<Option<OutboxItem>> {
        self.conn
            .query_row(
                &format!(
                    "SELECT {ITEM_COLUMNS} FROM outbox WHERE state IN ('pending', 'blocked') AND {NEXT_TRY} <= ?1
                     ORDER BY EXISTS (SELECT 1 FROM tickets t WHERE t.external_id = outbox.external_id AND t.last_sent_fp IS NOT NULL),
                       second_weighing_at, id LIMIT 1"
                ),
                [ts(now), ts(wait_limit(now))],
                item_from_row,
            )
            .optional()?
            .map(RawItem::into_item)
            .transpose()
    }

    pub fn next_attempt_at(&self, now: DateTime<Utc>) -> StoreResult<Option<DateTime<Utc>>> {
        let raw: Option<String> = self.conn.query_row(
            &format!("SELECT MIN({NEXT_TRY}) FROM outbox WHERE state IN ('pending', 'blocked')"),
            [ts(now), ts(wait_limit(now))],
            |r| r.get(0),
        )?;
        raw.as_deref().map(parse_ts).transpose()
    }

    pub fn mark_sending(&self, id: i64) -> StoreResult<()> {
        self.conn.execute(
            "UPDATE outbox SET state = 'sending', attempts = attempts + 1 WHERE id = ?1",
            [id],
        )?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn record_answer(
        tx: &Transaction<'_>,
        id: i64,
        state: ItemState,
        status: Option<u16>,
        code: Option<&str>,
        field: Option<&str>,
        message: Option<&str>,
        next_attempt_at: DateTime<Utc>,
        keep_body: bool,
        now: DateTime<Utc>,
    ) -> StoreResult<()> {
        let finished = matches!(state, ItemState::Done | ItemState::Failed).then(|| ts(now));
        tx.execute(
            "UPDATE outbox SET state = ?2, last_status = ?3, last_code = ?4, last_field = ?5, last_message = ?6,
               next_attempt_at = ?7, finished_at = ?8, body = CASE WHEN ?9 THEN body ELSE NULL END WHERE id = ?1",
            params![
                id,
                state.as_str(),
                status,
                code,
                field,
                message.map(clip_message),
                ts(next_attempt_at),
                finished,
                keep_body
            ],
        )?;
        Ok(())
    }

    pub fn mark_done(
        &mut self,
        item: &OutboxItem,
        status: u16,
        system_ticket_id: Option<&str>,
        now: DateTime<Utc>,
    ) -> StoreResult<()> {
        let tx = self.conn.transaction()?;
        Self::record_answer(
            &tx,
            item.id,
            ItemState::Done,
            Some(status),
            None,
            None,
            None,
            now,
            false,
            now,
        )?;
        tx.execute(
            "UPDATE tickets SET state = CASE WHEN state = 'queued' THEN 'sent' ELSE state END,
               last_sent_fp = ?2, system_ticket_id = COALESCE(?3, system_ticket_id), last_event_id = ?4, sent_at = ?5, updated_at = ?5,
               first_sent_at = COALESCE(first_sent_at, ?5)
             WHERE external_id = ?1",
            params![
                item.external_id,
                item.fingerprint.as_str(),
                system_ticket_id,
                item.event_id,
                ts(now)
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The system removed a ticket it had, and a send nobody asked for found out: the item leaves
    /// the queue without an error, and the ticket is no longer followed.
    pub fn mark_gone(&mut self, item: &OutboxItem, now: DateTime<Utc>) -> StoreResult<()> {
        let tx = self.conn.transaction()?;
        supersede(&tx, item.id, now)?;
        tx.execute(
            "UPDATE tickets SET state = CASE WHEN state = 'queued' THEN 'sent' ELSE state END,
               presence_closed_at = ?2, presence_closed_code = ?3, updated_at = ?2
             WHERE external_id = ?1",
            params![item.external_id, ts(now), GONE_CODE],
        )?;
        tx.commit()?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn mark_answered(
        &mut self,
        item: &OutboxItem,
        state: ItemState,
        status: Option<u16>,
        code: Option<&str>,
        field: Option<&str>,
        message: Option<&str>,
        next_attempt_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> StoreResult<()> {
        let keep_body = matches!(state, ItemState::Pending | ItemState::Blocked);
        let tx = self.conn.transaction()?;
        Self::record_answer(
            &tx,
            item.id,
            state,
            status,
            code,
            field,
            message,
            next_attempt_at,
            keep_body,
            now,
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn sender_state(&self) -> StoreResult<SenderState> {
        let row = self.conn.query_row(
            "SELECT pause_cause, paused_until, backoff_step, manual_pause, clock_skew_seconds, last_read_at, last_read_error, last_send_at
             FROM sender_state WHERE id = 1",
            [],
            |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, u32>(2)?,
                    r.get::<_, bool>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, Option<String>>(6)?,
                    r.get::<_, Option<String>>(7)?,
                ))
            },
        )?;
        let cause = row
            .0
            .map(|c| {
                serde_json::from_value(Value::String(c))
                    .map_err(|e| StoreError::Corrupt(e.to_string()))
            })
            .transpose()?;
        Ok(SenderState {
            pause_cause: cause,
            paused_until: row.1.as_deref().map(parse_ts).transpose()?,
            backoff_step: row.2,
            manual_pause: row.3,
            clock_skew_seconds: row.4,
            last_read_at: row.5.as_deref().map(parse_ts).transpose()?,
            last_read_error: row.6,
            last_send_at: row.7.as_deref().map(parse_ts).transpose()?,
        })
    }

    pub fn set_pause(
        &self,
        cause: Option<PauseCause>,
        until: Option<DateTime<Utc>>,
        backoff_step: u32,
    ) -> StoreResult<()> {
        let cause = cause.and_then(|c| {
            serde_json::to_value(c)
                .ok()
                .and_then(|v| v.as_str().map(String::from))
        });
        self.conn.execute(
            "UPDATE sender_state SET pause_cause = ?1, paused_until = ?2, backoff_step = ?3 WHERE id = 1",
            params![cause, until.map(ts), backoff_step],
        )?;
        Ok(())
    }

    pub fn set_manual_pause(&self, paused: bool) -> StoreResult<()> {
        self.conn.execute(
            "UPDATE sender_state SET manual_pause = ?1 WHERE id = 1",
            [paused],
        )?;
        Ok(())
    }

    pub fn record_read(&self, now: DateTime<Utc>, error: Option<&str>) -> StoreResult<()> {
        self.conn.execute(
            "UPDATE sender_state SET last_read_at = CASE WHEN ?2 IS NULL THEN ?1 ELSE last_read_at END, last_read_error = ?2 WHERE id = 1",
            params![ts(now), error],
        )?;
        Ok(())
    }

    pub fn record_send(
        &self,
        now: DateTime<Utc>,
        clock_skew_seconds: Option<i64>,
    ) -> StoreResult<()> {
        self.conn.execute(
            "UPDATE sender_state SET last_send_at = ?1, clock_skew_seconds = COALESCE(?2, clock_skew_seconds) WHERE id = 1",
            params![ts(now), clock_skew_seconds],
        )?;
        Ok(())
    }

    pub fn log_activity(&self, activity: &Activity) -> StoreResult<()> {
        self.conn.execute(
            "INSERT INTO activity (at, kind, external_id, scale_code, message) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                ts(activity.at),
                activity.kind,
                activity.external_id,
                activity.scale_code,
                activity.message
            ],
        )?;
        self.conn.execute(
            "DELETE FROM activity WHERE id <= (SELECT MAX(id) FROM activity) - ?1",
            [ACTIVITY_KEPT],
        )?;
        Ok(())
    }

    pub fn recent_activity(&self, limit: u32) -> StoreResult<Vec<Activity>> {
        let mut stmt = self.conn.prepare(
            "SELECT at, kind, external_id, scale_code, message FROM activity ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map([limit], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(at, kind, external_id, scale_code, message)| {
                Ok(Activity {
                    at: parse_ts(&at)?,
                    kind,
                    external_id,
                    scale_code,
                    message,
                })
            })
            .collect()
    }

    pub fn items(&self, states: &[ItemState]) -> StoreResult<Vec<OutboxItem>> {
        let list = states
            .iter()
            .map(|s| format!("'{}'", s.as_str()))
            .collect::<Vec<_>>()
            .join(", ");
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {ITEM_COLUMNS} FROM outbox WHERE state IN ({list}) ORDER BY second_weighing_at, id"
        ))?;
        let raws = stmt
            .query_map([], item_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        raws.into_iter().map(RawItem::into_item).collect()
    }

    pub fn ticket_external_id_by_code(&self, scale_code: &str) -> StoreResult<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT external_id FROM tickets WHERE scale_code = ?1 ORDER BY second_weighing_at DESC LIMIT 1",
                [scale_code],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn counts(&self) -> StoreResult<Counts> {
        let count = |sql: &str| -> StoreResult<u64> {
            Ok(self.conn.query_row(sql, [], |r| r.get::<_, i64>(0))? as u64)
        };
        Ok(Counts {
            pending: count("SELECT COUNT(*) FROM outbox WHERE state IN ('pending', 'sending')")?,
            blocked: count("SELECT COUNT(*) FROM outbox WHERE state = 'blocked'")?,
            failed: count(&format!(
                "SELECT COUNT(*) FROM outbox o WHERE {SHOWN_FAILED}"
            ))?,
            skipped: count("SELECT COUNT(*) FROM tickets WHERE state = 'skipped'")?,
            cancelled: count("SELECT COUNT(*) FROM tickets WHERE state = 'cancelled'")?,
            invalid: count("SELECT COUNT(*) FROM tickets WHERE state = 'invalid' AND held = 0")?,
            held: count("SELECT COUNT(*) FROM tickets WHERE state = 'invalid' AND held = 1")?,
            open: count("SELECT COUNT(*) FROM open_tickets")?,
            sent: count("SELECT COUNT(*) FROM tickets WHERE last_sent_fp IS NOT NULL")?,
        })
    }

    pub fn last_sent(&self) -> StoreResult<Option<LastSent>> {
        let row: Option<(String, Option<String>, String)> = self
            .conn
            .query_row(
                "SELECT external_id, scale_code, sent_at FROM tickets WHERE sent_at IS NOT NULL ORDER BY sent_at DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        row.map(|(external_id, scale_code, sent_at)| {
            Ok(LastSent {
                external_id,
                scale_code,
                sent_at: parse_ts(&sent_at)?,
            })
        })
        .transpose()
    }

    /// Sent tickets removed at the scale whose alert is still in the system (AC-56). A
    /// ticket never sent is not listed (AC-36b, AC-57); one the system no longer has is
    /// only counted (`PresenceCounts::closed`).
    pub fn cancelled_tickets(&self) -> StoreResult<Vec<CancelledTicket>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT external_id, scale_code, second_weighing_at FROM tickets
             WHERE {REMOVED_WITH_ALERT} ORDER BY updated_at DESC, external_id"
        ))?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(external_id, scale_code, at)| {
                Ok(CancelledTicket {
                    external_id,
                    scale_code,
                    second_weighing_at: at.as_deref().map(parse_ts).transpose()?,
                })
            })
            .collect()
    }

    pub fn open_work(&self) -> StoreResult<u64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM outbox WHERE state IN ('pending', 'sending', 'blocked')",
            [],
            |r| r.get::<_, i64>(0),
        )? as u64)
    }

    /// For the warning before the queue is erased: the open items, and the expired ones still
    /// listed (not the refused or held ones). It never refuses: an expired ticket deleted at the
    /// scale can't be sent any more.
    pub fn unsent(&self) -> StoreResult<u64> {
        Ok(self.conn.query_row(
            &format!(
                "SELECT COUNT(*) FROM outbox o WHERE o.state IN ('pending', 'sending', 'blocked')
                   OR (o.last_code = ?1 AND {SHOWN_FAILED})"
            ),
            [EXPIRED_CODE],
            |r| r.get::<_, i64>(0),
        )? as u64)
    }

    pub fn reset_source(&mut self) -> StoreResult<()> {
        let tx = self.conn.transaction()?;
        tx.execute_batch(
            "DELETE FROM read_position; DELETE FROM open_tickets; DELETE FROM outbox; DELETE FROM tickets;
             DELETE FROM presence_reports; DELETE FROM change_marks; DELETE FROM settings WHERE key IN ('change_cursor', 'transport_since');
             UPDATE sender_state SET pause_cause = NULL, paused_until = NULL, backoff_step = 0, last_read_error = NULL WHERE id = 1;",
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn restart_backlog(&self) -> StoreResult<()> {
        self.conn.execute("DELETE FROM read_position", [])?;
        Ok(())
    }

    /// Tickets weighed since `since` that were sent; once the driver and the carrier are read,
    /// only what went from then on, so the pass over the old tickets counts from zero.
    pub fn sent_since(&self, since: DateTime<Utc>) -> StoreResult<u64> {
        let from = self
            .setting(TRANSPORT_SINCE)?
            .filter(|v| v != TRANSPORT_DENIED);
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM tickets WHERE last_sent_fp IS NOT NULL AND second_weighing_at >= ?1 AND (?2 IS NULL OR sent_at >= ?2)",
            params![ts(since), from],
            |r| r.get::<_, i64>(0),
        )? as u64)
    }

    /// An item past `QUEUE_MAX_DAYS` leaves the queue as failed (`EXPIRED_CODE`), and its row is
    /// not purged while the ticket still needs "Reenviar": it never disappears unsent.
    pub fn housekeeping(&mut self, now: DateTime<Utc>) -> StoreResult<Housekeeping> {
        let done_cutoff = ts(now - chrono::Duration::days(DONE_KEPT_DAYS));
        let failed_cutoff = ts(now - chrono::Duration::days(FAILED_KEPT_DAYS));
        let queue_cutoff = ts(now - chrono::Duration::days(QUEUE_MAX_DAYS));
        let tx = self.conn.transaction()?;
        let expired = {
            let mut stmt = tx.prepare(
                "SELECT external_id, scale_code FROM outbox WHERE state IN ('pending', 'blocked') AND enqueued_at < ?1 ORDER BY id",
            )?;
            stmt.query_map([&queue_cutoff], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<Vec<(String, String)>, _>>()?
        };
        tx.execute(
            "UPDATE outbox SET state = 'failed', body = NULL, last_status = 0, last_code = ?2, last_field = NULL, last_message = NULL, finished_at = ?3
             WHERE state IN ('pending', 'blocked') AND enqueued_at < ?1",
            params![queue_cutoff, EXPIRED_CODE, ts(now)],
        )?;
        tx.execute(
            "UPDATE tickets SET last_failed_fp = (SELECT o.fingerprint FROM outbox o WHERE o.external_id = tickets.external_id ORDER BY o.id DESC LIMIT 1)
             WHERE external_id IN (SELECT o.external_id FROM outbox o WHERE o.state = 'failed' AND COALESCE(o.finished_at, o.enqueued_at) < ?1
               AND o.id = (SELECT MAX(id) FROM outbox WHERE external_id = o.external_id))",
            [&failed_cutoff],
        )?;
        let purged_failed = tx.execute(
            &format!(
                "DELETE FROM outbox AS o WHERE o.state = 'failed' AND COALESCE(o.finished_at, o.enqueued_at) < ?1
                   AND NOT (o.last_code IS ?2 AND {SHOWN_FAILED})"
            ),
            params![failed_cutoff, EXPIRED_CODE],
        )?;
        let purged_done = tx.execute(
            "DELETE FROM outbox WHERE state IN ('done', 'superseded') AND COALESCE(finished_at, enqueued_at) < ?1",
            [&done_cutoff],
        )?;
        tx.execute(
            "DELETE FROM presence_reports WHERE state IN ('done', 'closed', 'superseded', 'failed') AND COALESCE(finished_at, enqueued_at) < ?1",
            [&done_cutoff],
        )?;
        tx.execute(
            "DELETE FROM change_marks WHERE seen_at < ?1",
            [ts(now - chrono::Duration::days(MARKS_KEPT_DAYS))],
        )?;
        tx.commit()?;
        Ok(Housekeeping {
            purged: purged_failed + purged_done,
            expired,
        })
    }

    pub fn bodies_held(&self) -> StoreResult<u64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM outbox WHERE body IS NOT NULL",
            [],
            |r| r.get::<_, i64>(0),
        )? as u64)
    }
}

/// A sent ticket removed at the scale whose alert the system still shows (AC-56).
const REMOVED_WITH_ALERT: &str =
    "removal_state = 'removed' AND presence_closed_at IS NULL AND last_sent_fp IS NOT NULL";

/// The latest report of a ticket still watched, when it failed (a defect, shown).
const SHOWN_PRESENCE_FAILED: &str = "p.state = 'failed' AND p.id = (SELECT MAX(id) FROM presence_reports WHERE external_id = p.external_id)
     AND (t.presence_closed_at IS NULL)";

const SHOWN_FAILED: &str = "o.state = 'failed' AND o.id = (SELECT MAX(id) FROM outbox WHERE external_id = o.external_id)
     AND NOT EXISTS (SELECT 1 FROM tickets t WHERE t.external_id = o.external_id AND t.state IN ('invalid', 'skipped', 'cancelled'))";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListKind {
    Errors,
    Sent,
    Ignored,
    /// "Retidos (peso final)" (AC-32a): tickets a brand check holds; nothing sends them as they are.
    Held,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListEntry {
    pub external_id: String,
    pub scale_code: Option<String>,
    pub second_weighing_at: Option<DateTime<Utc>>,
    pub sent_at: Option<DateTime<Utc>>,
    pub problem: Option<String>,
    pub last_status: Option<u16>,
    pub last_code: Option<String>,
    pub last_message: Option<String>,
    pub blocked: bool,
    pub next_attempt_at: Option<DateTime<Utc>>,
    /// Filling in the driver and the carrier is not a correction: what was accepted before they
    /// were read and what was accepted after are counted apart.
    pub corrected: bool,
    pub cancelled: bool,
    pub was_sent: bool,
    pub removed_at_scale: bool,
}

type RawEntry = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<String>,
    bool,
    Option<String>,
    bool,
    bool,
    bool,
    bool,
);

impl Store {
    pub fn list(
        &self,
        kind: ListKind,
        offset: u32,
        limit: u32,
    ) -> StoreResult<(Vec<ListEntry>, u64)> {
        let source = match kind {
            ListKind::Errors => format!(
                "SELECT external_id, scale_code, second_weighing_at, NULL AS sent_at, problem,
                        NULL AS last_status, NULL AS last_code, NULL AS last_message, 0 AS blocked,
                        NULL AS next_attempt_at, 0 AS corrected, 0 AS cancelled, 0 AS was_sent, 0 AS removed, updated_at AS ord
                 FROM tickets WHERE state = 'invalid' AND held = 0
                 UNION ALL
                 SELECT o.external_id, o.scale_code, o.second_weighing_at, NULL, NULL,
                        o.last_status, o.last_code, o.last_message, o.state = 'blocked',
                        CASE WHEN o.state = 'blocked' THEN o.next_attempt_at END, 0, 0, 0, 0,
                        COALESCE(o.finished_at, o.enqueued_at)
                 FROM outbox o WHERE o.state = 'blocked' OR ({SHOWN_FAILED})
                 UNION ALL
                 SELECT p.external_id, t.scale_code, t.second_weighing_at, NULL, p.shown_text,
                        p.last_status, p.last_code, p.last_message, 0, NULL, 0, 0, 0, 0,
                        COALESCE(p.finished_at, p.enqueued_at)
                 FROM presence_reports p LEFT JOIN tickets t ON t.external_id = p.external_id WHERE {SHOWN_PRESENCE_FAILED}"
            ),
            ListKind::Sent => "SELECT t.external_id, t.scale_code, t.second_weighing_at, t.sent_at, NULL,
                        NULL, NULL, NULL, 0, NULL,
                        EXISTS (SELECT 1 FROM outbox d WHERE d.external_id = t.external_id AND d.state = 'done'
                          GROUP BY d.finished_at >= (SELECT value FROM settings WHERE key = 'transport_since') HAVING COUNT(*) > 1),
                        0, 1, 0, t.sent_at AS ord
                 FROM tickets t WHERE t.sent_at IS NOT NULL"
                .to_string(),
            ListKind::Held => "SELECT external_id, scale_code, second_weighing_at, sent_at, problem,
                        NULL, NULL, NULL, 0, NULL, 0, 0, last_sent_fp IS NOT NULL, 0, updated_at AS ord
                 FROM tickets WHERE state = 'invalid' AND held = 1"
                .to_string(),
            ListKind::Ignored => format!(
                "SELECT external_id, scale_code, second_weighing_at, sent_at, problem,
                        NULL, NULL, NULL, 0, NULL, 0, state = 'cancelled', last_sent_fp IS NOT NULL,
                        {REMOVED_WITH_ALERT}, updated_at AS ord
                 FROM tickets WHERE state = 'skipped' OR ({REMOVED_WITH_ALERT})"
            ),
        };
        let total = self
            .conn
            .query_row(&format!("SELECT COUNT(*) FROM ({source})"), [], |r| {
                r.get::<_, i64>(0)
            })? as u64;
        let mut stmt = self.conn.prepare(&format!(
            "SELECT * FROM ({source}) ORDER BY ord DESC, external_id DESC LIMIT ?1 OFFSET ?2"
        ))?;
        let raws: Vec<RawEntry> = stmt
            .query_map(params![limit, offset], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                    r.get(10)?,
                    r.get(11)?,
                    r.get(12)?,
                    r.get(13)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let at = |v: Option<String>| v.as_deref().map(parse_ts).transpose();
        let entries = raws
            .into_iter()
            .map(
                |(
                    external_id,
                    scale_code,
                    weighed,
                    sent,
                    problem,
                    last_status,
                    last_code,
                    last_message,
                    blocked,
                    next,
                    corrected,
                    cancelled,
                    was_sent,
                    removed_at_scale,
                )| {
                    Ok(ListEntry {
                        external_id,
                        scale_code,
                        second_weighing_at: at(weighed)?,
                        sent_at: at(sent)?,
                        problem,
                        last_status: last_status.and_then(|s| u16::try_from(s).ok()),
                        last_code,
                        last_message,
                        blocked,
                        next_attempt_at: at(next)?,
                        corrected,
                        cancelled,
                        was_sent,
                        removed_at_scale,
                    })
                },
            )
            .collect::<StoreResult<Vec<_>>>()?;
        Ok((entries, total))
    }

    pub fn ageing(&self, now: DateTime<Utc>) -> StoreResult<Option<(u64, DateTime<Utc>)>> {
        let (count, oldest): (i64, Option<String>) = self.conn.query_row(
            "SELECT COUNT(*), MIN(enqueued_at) FROM outbox WHERE state IN ('pending', 'blocked') AND enqueued_at < ?1",
            [ts(now - chrono::Duration::days(QUEUE_WARN_DAYS))],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        oldest
            .filter(|_| count > 0)
            .map(|o| {
                Ok((
                    count as u64,
                    (parse_ts(&o)? + chrono::Duration::days(QUEUE_MAX_DAYS)).max(now),
                ))
            })
            .transpose()
    }

    pub fn in_queue(&self, external_id: &str) -> StoreResult<bool> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM outbox WHERE external_id = ?1 AND state IN ('pending', 'sending')",
            [external_id],
            |r| r.get::<_, i64>(0),
        )? > 0)
    }

    pub fn ticket_scale_code(&self, external_id: &str) -> StoreResult<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT scale_code FROM tickets WHERE external_id = ?1",
                [external_id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten())
    }

    pub fn manual_pause(&self) -> StoreResult<bool> {
        Ok(self.sender_state()?.manual_pause)
    }
}

/// Where a sent ticket stands at the scale (ADR 0006, Decision 16).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Removal {
    /// A `Deleted` mark while the ticket is still present: checked again each cycle.
    Suspect,
    /// Absent in one window rescan without a log row: a second one confirms it.
    AbsentOnce,
    /// Confirmed removed at the scale: reported `present: false`.
    Removed,
}

impl Removal {
    fn parse(value: &str) -> StoreResult<Self> {
        Ok(match value {
            "suspect" => Removal::Suspect,
            "absent_once" => Removal::AbsentOnce,
            "removed" => Removal::Removed,
            other => return Err(StoreError::Corrupt(format!("removal state {other}"))),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watched {
    pub scale_code: Option<String>,
    /// The first send was accepted (AC-39): only such a ticket can raise the alert.
    pub sent: bool,
    /// The system answered that the ticket is gone (404 `scale_ticket_not_found`,
    /// 409 `ticket_conflict`): the app no longer watches it.
    pub closed: bool,
    pub removal: Option<Removal>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresenceItem {
    pub id: i64,
    pub external_id: String,
    pub scale_code: Option<String>,
    pub present: bool,
    pub observed_at: String,
    pub removed_at_scale_at: Option<String>,
    pub first_sent_at: Option<DateTime<Utc>>,
    pub refresh_observed: bool,
    pub attempts: u32,
    pub last_code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresenceDue {
    pub external_id: String,
    pub present: bool,
    pub observed_at: String,
    pub removed_at_scale_at: Option<String>,
    pub first_sent_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PresenceCounts {
    /// Confirmed removed at the scale and still watched (AC-56).
    pub removed: u64,
    pub pending: u64,
    pub failed: u64,
    /// Records closed by the system's answer (AC-55, AC-57): counted, not errors.
    pub closed: u64,
    /// A report waits because the server found the PC's clock fast (`clock_skew`).
    pub clock_refused: bool,
    /// A report failed because `observed_at` was below the floor: the clock is slow.
    pub floor_refused: bool,
    /// A report waits because the server has no presence route yet.
    pub waiting_route: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresenceFailure {
    pub external_id: String,
    pub scale_code: Option<String>,
    pub second_weighing_at: Option<DateTime<Utc>>,
    pub text: String,
}

const CHANGE_CURSOR: &str = "change_cursor";

fn supersede_presence(
    tx: &Transaction<'_>,
    external_id: &str,
    now: DateTime<Utc>,
) -> StoreResult<()> {
    let pending: Option<(i64, u32)> = tx
        .query_row(
            "SELECT id, attempts FROM presence_reports WHERE external_id = ?1 AND state = 'pending'",
            [external_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((id, attempts)) = pending {
        tx.execute(
            "UPDATE presence_reports SET state = 'superseded', finished_at = ?2 WHERE id = ?1",
            params![id, ts(now)],
        )?;
        if attempts > 0 {
            // It may have reached the server with its answer lost.
            tx.execute(
                "UPDATE tickets SET reported_presence = 'unknown' WHERE external_id = ?1",
                [external_id],
            )?;
        }
    }
    Ok(())
}

impl Store {
    pub fn change_cursor(&self) -> StoreResult<Option<crate::source::SourceCursor>> {
        Ok(self
            .setting(CHANGE_CURSOR)?
            .map(crate::source::SourceCursor::new))
    }

    pub fn set_change_cursor(&self, cursor: &crate::source::SourceCursor) -> StoreResult<()> {
        self.set_setting(CHANGE_CURSOR, cursor.as_str())
    }

    pub fn mark_handled(&self, external_id: &str, kind: &str, at: &str) -> StoreResult<bool> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM change_marks WHERE external_id = ?1 AND kind = ?2 AND at = ?3",
            params![external_id, kind, at],
            |r| r.get::<_, i64>(0),
        )? > 0)
    }

    pub fn note_mark(
        &self,
        external_id: &str,
        kind: &str,
        at: &str,
        now: DateTime<Utc>,
    ) -> StoreResult<()> {
        self.conn.execute(
            "INSERT INTO change_marks (external_id, kind, at, seen_at) VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO NOTHING",
            params![external_id, kind, at, ts(now)],
        )?;
        Ok(())
    }

    /// Whether an edit of the ticket was announced by the change log since `since`.
    pub fn edit_announced(&self, external_id: &str, since: DateTime<Utc>) -> StoreResult<bool> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM change_marks WHERE external_id = ?1 AND kind IN ('updated', 'other') AND seen_at >= ?2",
            params![external_id, ts(since)],
            |r| r.get::<_, i64>(0),
        )? > 0)
    }

    pub fn bump_counter(&self, key: &str) -> StoreResult<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, '1')
             ON CONFLICT (key) DO UPDATE SET value = CAST(CAST(value AS INTEGER) + 1 AS TEXT)",
            [key],
        )?;
        Ok(())
    }

    pub fn counter(&self, key: &str) -> StoreResult<u64> {
        Ok(self.setting(key)?.and_then(|v| v.parse().ok()).unwrap_or(0))
    }

    pub fn watched(&self, external_id: &str) -> StoreResult<Option<Watched>> {
        let row: Option<(Option<String>, bool, bool, Option<String>)> = self
            .conn
            .query_row(
                "SELECT scale_code, last_sent_fp IS NOT NULL, presence_closed_at IS NOT NULL, removal_state
                 FROM tickets WHERE external_id = ?1",
                [external_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        row.map(|(scale_code, sent, closed, removal)| {
            Ok(Watched {
                scale_code,
                sent,
                closed,
                removal: removal.as_deref().map(Removal::parse).transpose()?,
            })
        })
        .transpose()
    }

    /// Ids in a removal state, with the time it began.
    pub fn in_removal(&self, removal: &str) -> StoreResult<Vec<(String, DateTime<Utc>)>> {
        let mut stmt = self.conn.prepare(
            "SELECT external_id, COALESCE(removal_since, updated_at) FROM tickets
             WHERE removal_state = ?1 AND presence_closed_at IS NULL ORDER BY external_id",
        )?;
        let rows = stmt
            .query_map([removal], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(id, at)| Ok((id, parse_ts(&at)?)))
            .collect()
    }

    /// The "suspeito" tickets with the time of their delete row (the scale's
    /// `DataAlteracao`); the 10 minutes count from it (ADR 0006, Decision 16).
    pub fn suspects(&self) -> StoreResult<Vec<(String, DateTime<FixedOffset>)>> {
        let mut stmt = self.conn.prepare(
            "SELECT external_id, removed_at_scale_at, COALESCE(removal_since, updated_at) FROM tickets
             WHERE removal_state = 'suspect' AND presence_closed_at IS NULL ORDER BY external_id",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(id, mark_at, since)| {
                let at = match mark_at.as_deref().and_then(crate::presence::parse_time) {
                    Some(at) => at,
                    None => parse_ts(&since)?.fixed_offset(),
                };
                Ok((id, at))
            })
            .collect()
    }

    pub fn set_suspect(
        &self,
        external_id: &str,
        removed_at_scale_at: &str,
        now: DateTime<Utc>,
    ) -> StoreResult<bool> {
        Ok(self.conn.execute(
            "UPDATE tickets SET removal_state = 'suspect', removal_since = ?2, removed_at_scale_at = ?3
             WHERE external_id = ?1 AND last_sent_fp IS NOT NULL AND presence_closed_at IS NULL
               AND (removal_state IS NULL OR removal_state = 'absent_once')",
            params![external_id, ts(now), removed_at_scale_at],
        )? > 0)
    }

    pub fn set_absent_once(&self, external_id: &str, now: DateTime<Utc>) -> StoreResult<bool> {
        Ok(self.conn.execute(
            "UPDATE tickets SET removal_state = 'absent_once', removal_since = ?2
             WHERE external_id = ?1 AND removal_state IS NULL AND presence_closed_at IS NULL",
            params![external_id, ts(now)],
        )? > 0)
    }

    pub fn clear_suspect(&self, external_id: &str) -> StoreResult<()> {
        self.conn.execute(
            "UPDATE tickets SET removal_state = NULL, removal_since = NULL, removed_at_scale_at = NULL
             WHERE external_id = ?1 AND removal_state = 'suspect'",
            [external_id],
        )?;
        Ok(())
    }

    /// Confirms a sent ticket removed at the scale: its open send is withdrawn, and the
    /// next report says `present: false` as of `observed_at`. False when it already was.
    pub fn set_removed(
        &mut self,
        external_id: &str,
        removed_at_scale_at: Option<&str>,
        observed_at: &str,
        now: DateTime<Utc>,
    ) -> StoreResult<bool> {
        let tx = self.conn.transaction()?;
        let changed = tx.execute(
            "UPDATE tickets SET removal_state = 'removed', removal_since = ?2,
               removed_at_scale_at = COALESCE(?3, removed_at_scale_at), presence_changed_at = ?4,
               state = 'cancelled', presence_refused = NULL, updated_at = ?2
             WHERE external_id = ?1 AND last_sent_fp IS NOT NULL AND presence_closed_at IS NULL
               AND (removal_state IS NULL OR removal_state <> 'removed')",
            params![external_id, ts(now), removed_at_scale_at, observed_at],
        )? > 0;
        if changed {
            if let Some(item) = open_item(&tx, external_id)?
                && item.state != ItemState::Sending
            {
                supersede(&tx, item.id, now)?;
            }
            supersede_presence(&tx, external_id, now)?;
        }
        tx.commit()?;
        Ok(changed)
    }

    /// The ticket was read at the scale: presence wins (AC-54). A removed ticket is back,
    /// and its next report says `present: true` as of `observed_at`. True when it was removed.
    pub fn mark_present(
        &mut self,
        external_id: &str,
        observed_at: &str,
        now: DateTime<Utc>,
    ) -> StoreResult<bool> {
        let tx = self.conn.transaction()?;
        let removal: Option<String> = tx
            .query_row(
                "SELECT removal_state FROM tickets WHERE external_id = ?1",
                [external_id],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        let back = removal.as_deref() == Some("removed");
        match removal.as_deref() {
            Some("removed") => {
                tx.execute(
                    "UPDATE tickets SET removal_state = NULL, removal_since = NULL, removed_at_scale_at = NULL,
                       presence_changed_at = ?2, presence_refused = NULL,
                       state = CASE WHEN state = 'cancelled' THEN 'sent' ELSE state END, updated_at = ?3
                     WHERE external_id = ?1",
                    params![external_id, observed_at, ts(now)],
                )?;
                supersede_presence(&tx, external_id, now)?;
            }
            Some("absent_once") => {
                tx.execute(
                    "UPDATE tickets SET removal_state = NULL, removal_since = NULL WHERE external_id = ?1",
                    [external_id],
                )?;
            }
            _ => {}
        }
        tx.commit()?;
        Ok(back)
    }

    /// Sent tickets still watched, with the second weighing on or after `since`, that the
    /// window rescan should return: candidates for the absence path.
    pub fn absence_candidates(&self, since: DateTime<Utc>) -> StoreResult<Vec<(String, bool)>> {
        let mut stmt = self.conn.prepare(
            "SELECT external_id, removal_state IS NOT NULL FROM tickets
             WHERE last_sent_fp IS NOT NULL AND presence_closed_at IS NULL
               AND (removal_state IS NULL OR removal_state = 'absent_once')
               AND second_weighing_at >= ?1 ORDER BY external_id",
        )?;
        let rows = stmt
            .query_map([ts(since)], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Tickets whose presence at the scale differs from what the system last accepted,
    /// with no report on the way and no failed report of the same value.
    pub fn presence_to_report(&self) -> StoreResult<Vec<PresenceDue>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.external_id, COALESCE(t.removal_state = 'removed', 0), t.presence_changed_at, t.removed_at_scale_at, t.first_sent_at
             FROM tickets t
             WHERE t.last_sent_fp IS NOT NULL AND t.presence_closed_at IS NULL AND t.presence_changed_at IS NOT NULL
               AND COALESCE(t.reported_presence, 'present') <> CASE WHEN t.removal_state = 'removed' THEN 'absent' ELSE 'present' END
               AND NOT EXISTS (SELECT 1 FROM presence_reports p WHERE p.external_id = t.external_id AND p.state IN ('pending', 'sending'))
               AND COALESCE(t.presence_refused, '') <> CASE WHEN t.removal_state = 'removed' THEN 'absent' ELSE 'present' END
             ORDER BY t.presence_changed_at, t.external_id",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, bool>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(
                |(external_id, removed, observed_at, removed_at, first_sent)| {
                    Ok(PresenceDue {
                        external_id,
                        present: !removed,
                        observed_at,
                        removed_at_scale_at: removed_at,
                        first_sent_at: first_sent.as_deref().map(parse_ts).transpose()?,
                    })
                },
            )
            .collect()
    }

    pub fn enqueue_presence(
        &self,
        external_id: &str,
        present: bool,
        observed_at: &str,
        removed_at_scale_at: Option<&str>,
        now: DateTime<Utc>,
    ) -> StoreResult<i64> {
        self.conn.execute(
            "INSERT INTO presence_reports (external_id, present, observed_at, removed_at_scale_at, state, next_attempt_at, enqueued_at)
             VALUES (?1, ?2, ?3, ?4, 'pending', ?5, ?5)",
            params![external_id, present, observed_at, removed_at_scale_at, ts(now)],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn next_presence_due(&self, now: DateTime<Utc>) -> StoreResult<Option<PresenceItem>> {
        let row = self
            .conn
            .query_row(
                &format!(
                    "SELECT p.id, p.external_id, t.scale_code, p.present, p.observed_at, p.removed_at_scale_at, t.first_sent_at,
                            p.refresh_observed, p.attempts, p.last_code
                     FROM presence_reports p LEFT JOIN tickets t ON t.external_id = p.external_id
                     WHERE p.state = 'pending' AND {NEXT_TRY} <= ?1 ORDER BY p.next_attempt_at, p.id LIMIT 1"
                ),
                [ts(now), ts(wait_limit(now))],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, bool>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, Option<String>>(5)?,
                        r.get::<_, Option<String>>(6)?,
                        r.get::<_, bool>(7)?,
                        r.get::<_, u32>(8)?,
                        r.get::<_, Option<String>>(9)?,
                    ))
                },
            )
            .optional()?;
        row.map(|r| {
            Ok(PresenceItem {
                id: r.0,
                external_id: r.1,
                scale_code: r.2,
                present: r.3,
                observed_at: r.4,
                removed_at_scale_at: r.5,
                first_sent_at: r.6.as_deref().map(parse_ts).transpose()?,
                refresh_observed: r.7,
                attempts: r.8,
                last_code: r.9,
            })
        })
        .transpose()
    }

    pub fn next_presence_at(&self, now: DateTime<Utc>) -> StoreResult<Option<DateTime<Utc>>> {
        let raw: Option<String> = self.conn.query_row(
            &format!("SELECT MIN({NEXT_TRY}) FROM presence_reports WHERE state = 'pending'"),
            [ts(now), ts(wait_limit(now))],
            |r| r.get(0),
        )?;
        raw.as_deref().map(parse_ts).transpose()
    }

    /// Marks the report in flight; a refreshed `observed_at` is stored first.
    pub fn presence_sending(&self, id: i64, observed_at: &str) -> StoreResult<()> {
        self.conn.execute(
            "UPDATE presence_reports SET state = 'sending', attempts = attempts + 1, observed_at = ?2, refresh_observed = 0 WHERE id = ?1",
            params![id, observed_at],
        )?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn presence_answered(
        &mut self,
        item: &PresenceItem,
        state: &str,
        answer: Option<&crate::answer::ApiAnswer>,
        shown_text: Option<&str>,
        next_attempt_at: DateTime<Utc>,
        refresh_observed: bool,
        now: DateTime<Utc>,
    ) -> StoreResult<()> {
        let tx = self.conn.transaction()?;
        let finished = matches!(state, "done" | "failed" | "closed").then(|| ts(now));
        tx.execute(
            "UPDATE presence_reports SET state = ?2, last_status = ?3, last_code = ?4, last_field = ?5, last_message = ?6,
               shown_text = ?7, next_attempt_at = ?8, refresh_observed = ?9, finished_at = ?10 WHERE id = ?1",
            params![
                item.id,
                state,
                answer.map(|a| a.status),
                answer.and_then(|a| a.code.as_deref()),
                answer.and_then(|a| a.field.as_deref()),
                answer.and_then(|a| a.message.as_deref()).map(clip_message),
                shown_text,
                ts(next_attempt_at),
                refresh_observed,
                finished
            ],
        )?;
        match state {
            "done" => {
                tx.execute(
                    "UPDATE tickets SET reported_presence = ?2 WHERE external_id = ?1",
                    params![
                        item.external_id,
                        if item.present { "present" } else { "absent" }
                    ],
                )?;
            }
            "failed" => {
                // Kept on the ticket, so the purge of failed rows never resends it.
                tx.execute(
                    "UPDATE tickets SET presence_refused = ?2 WHERE external_id = ?1",
                    params![
                        item.external_id,
                        if item.present { "present" } else { "absent" }
                    ],
                )?;
            }
            "closed" => {
                tx.execute(
                    "UPDATE tickets SET presence_closed_at = ?2, presence_closed_code = ?3 WHERE external_id = ?1",
                    params![item.external_id, ts(now), answer.and_then(|a| a.code.as_deref())],
                )?;
            }
            _ => {}
        }
        tx.commit()?;
        Ok(())
    }

    /// Every pending report waits at least until `until` (429 on the route).
    pub fn hold_presence(&self, until: DateTime<Utc>, now: DateTime<Utc>) -> StoreResult<()> {
        self.conn.execute(
            &format!("UPDATE presence_reports SET next_attempt_at = MAX({NEXT_TRY}, ?3) WHERE state = 'pending'"),
            [ts(now), ts(wait_limit(now)), ts(until)],
        )?;
        Ok(())
    }

    pub fn presence_counts(&self) -> StoreResult<PresenceCounts> {
        let count = |sql: &str| -> StoreResult<u64> {
            Ok(self.conn.query_row(sql, [], |r| r.get::<_, i64>(0))? as u64)
        };
        Ok(PresenceCounts {
            removed: count(&format!(
                "SELECT COUNT(*) FROM tickets WHERE {REMOVED_WITH_ALERT}"
            ))?,
            pending: count("SELECT COUNT(*) FROM presence_reports WHERE state IN ('pending', 'sending')")?,
            failed: count(&format!(
                "SELECT COUNT(*) FROM presence_reports p LEFT JOIN tickets t ON t.external_id = p.external_id WHERE {SHOWN_PRESENCE_FAILED}"
            ))?,
            closed: count("SELECT COUNT(*) FROM tickets WHERE presence_closed_at IS NOT NULL")?,
            clock_refused: count(
                "SELECT COUNT(*) FROM presence_reports WHERE state IN ('pending', 'sending') AND last_code = 'clock_skew'",
            )? > 0,
            floor_refused: count(&format!(
                "SELECT COUNT(*) FROM presence_reports p LEFT JOIN tickets t ON t.external_id = p.external_id
                 WHERE {SHOWN_PRESENCE_FAILED} AND p.last_code = 'invalid' AND p.last_field = 'observed_at'"
            ))? > 0,
            waiting_route: count(
                "SELECT COUNT(*) FROM presence_reports WHERE state IN ('pending', 'sending') AND (last_status = 405 OR (last_status = 404 AND (last_code IS NULL OR last_code IN ('not_found', 'route_not_found'))))",
            )? > 0,
        })
    }

    pub fn presence_failures(&self) -> StoreResult<Vec<PresenceFailure>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT p.external_id, t.scale_code, t.second_weighing_at, COALESCE(p.shown_text, '')
             FROM presence_reports p LEFT JOIN tickets t ON t.external_id = p.external_id
             WHERE {SHOWN_PRESENCE_FAILED} ORDER BY p.id"
        ))?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(external_id, scale_code, at, text)| {
                Ok(PresenceFailure {
                    external_id,
                    scale_code,
                    second_weighing_at: at.as_deref().map(parse_ts).transpose()?,
                    text,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_3_takes_the_first_send_from_the_last_one() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(MIGRATIONS[0]).unwrap();
        conn.execute_batch(MIGRATIONS[1]).unwrap();
        conn.pragma_update(None, "user_version", 2).unwrap();
        conn.execute_batch(
            "INSERT INTO tickets (external_id, state, last_sent_fp, sent_at, updated_at)
               VALUES ('1', 'sent', 'f', '2026-10-20T12:00:00.000Z', '2026-10-20T12:00:00.000Z');
             INSERT INTO tickets (external_id, state, updated_at)
               VALUES ('2', 'queued', '2026-10-20T12:00:00.000Z');",
        )
        .unwrap();
        let store = Store::init(conn).unwrap();
        assert_eq!(store.schema_version().unwrap(), MIGRATIONS.len() as i64);
        let row = |id: &str| -> (Option<String>, Option<String>, Option<String>) {
            store
                .conn
                .query_row(
                    "SELECT first_sent_at, removal_state, reported_presence FROM tickets WHERE external_id = ?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap()
        };
        assert_eq!(
            row("1"),
            (Some("2026-10-20T12:00:00.000Z".into()), None, None)
        );
        assert_eq!(row("2"), (None, None, None));
        assert!(store.presence_to_report().unwrap().is_empty());
        assert_eq!(store.presence_counts().unwrap(), PresenceCounts::default());
    }

    #[test]
    fn what_an_older_version_sent_anyway_passes_only_once_the_system_has_it() {
        let store = Store::open_in_memory().unwrap();
        let fp = Fingerprint::from_hex("f");
        store
            .conn
            .execute_batch(
                "INSERT INTO tickets (external_id, state, held_override_fp, updated_at)
                   VALUES ('1', 'queued', 'f', '2026-10-20T12:00:00.000Z');",
            )
            .unwrap();
        assert!(!store.held_passes("1", &fp).unwrap());
        store
            .conn
            .execute_batch("UPDATE tickets SET last_sent_fp = 'f', held_override_fp = NULL;")
            .unwrap();
        assert!(store.held_passes("1", &fp).unwrap());
        assert!(!store.held_passes("2", &fp).unwrap());
    }

    #[test]
    fn migration_5_keeps_the_rows_and_holds_nothing() {
        let conn = Connection::open_in_memory().unwrap();
        for sql in &MIGRATIONS[..4] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 4).unwrap();
        conn.execute_batch(
            "INSERT INTO tickets (external_id, scale_code, state, problem, updated_at)
               VALUES ('1', 'C1', 'invalid', 'Ticket C1: o peso final não bate.', '2026-10-20T12:00:00.000Z');
             INSERT INTO tickets (external_id, state, last_sent_fp, sent_at, updated_at)
               VALUES ('2', 'sent', 'f', '2026-10-20T12:00:00.000Z', '2026-10-20T12:00:00.000Z');
             INSERT INTO open_tickets (external_id, first_seen_at) VALUES ('3', '2026-10-20T12:00:00.000Z');",
        )
        .unwrap();
        let store = Store::init(conn).unwrap();
        assert_eq!(store.schema_version().unwrap(), 5);
        let counts = store.counts().unwrap();
        assert_eq!((counts.invalid, counts.held, counts.open), (1, 0, 1));
        let held: Vec<(bool, Option<String>)> = store
            .conn
            .prepare("SELECT held, held_override_fp FROM tickets ORDER BY external_id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(held, [(false, None), (false, None)]);
        let closing: Option<String> = store
            .conn
            .query_row("SELECT closing_since FROM open_tickets", [], |r| r.get(0))
            .unwrap();
        assert_eq!(closing, None);
        assert_eq!(store.closing_overdue(Utc::now()).unwrap(), 0);
        assert_eq!(store.open_ids().unwrap(), ["3"]);
    }
}
