use std::time::Duration;

use chrono::{DateTime, Utc};
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;
use uuid::Uuid;

use crate::answer::{self, ApiAnswer, Outcome, PauseCause, PresenceOutcome};
use crate::api::{TicketApi, TransportError};
use crate::body;
use crate::open_list::{self, OPEN_LIST_ROOM, OpenList};
use crate::presence;
use crate::source::{
    ChangeKind, ChangeMark, ReadNote, ScaleSource, SkipReason, SourceError, SourceRead,
};
use crate::start::{ReadPosition, StartPoint};
use crate::store::{
    Activity, Counts, GONE_CODE, ItemState, LastSent, ListKind, Offer, OfferResult, PresenceCounts,
    PresenceItem, Removal, Store, StoreError, TRANSPORT_DENIED, TRANSPORT_SINCE, ts, waits,
};
use crate::texts;

pub const PAGE_SIZE: u32 = 200;
pub const READ_EVERY: Duration = Duration::from_secs(10);
/// The last days are read again this often, for a change that leaves no row in the scale's log.
pub const RECENT_EVERY: Duration = Duration::from_secs(30);
pub const RECENT_DAYS: i64 = 2;
/// A read of the last days that takes longer than this skips the next one.
pub const RECENT_SLOW: Duration = Duration::from_secs(2);
pub const SCAN_EVERY: Duration = Duration::from_secs(5 * 60);
/// Also the wait before the first one, so an item already past the queue's limit when the app
/// starts is tried again before it leaves the queue.
pub const HOUSEKEEPING_EVERY: Duration = Duration::from_secs(60 * 60);
pub const DEFAULT_WINDOW_DAYS: i64 = 30;
/// An open ticket weighed this long ago that still waits for the scale to close it is
/// shown on the status screen (PROVISIONAL: the spec has no number).
pub const CLOSING_WARN_HOURS: i64 = 24;
pub const CLOCK_TOLERANCE_SECONDS: i64 = 5 * 60;
pub const SEND_ERROR_PAUSE: Duration = Duration::from_secs(5);
pub const SEND_ERROR_PAUSE_MAX: Duration = Duration::from_secs(5 * 60);
const BACKLOG_TOTAL: &str = "backlog_total";
/// Change-log pages read in one cycle at most; the rest waits for the next cycle.
pub const CHANGE_PAGES_PER_CYCLE: usize = 25;
/// An edit found by the rescan that no change-log mark announced in this time is counted
/// as "edição sem registro no log" (ADR 0006, Decision 16, item 4).
pub const EDIT_ANNOUNCED_MINUTES: i64 = 10;
/// The absence path skips tickets this close to the window's start, where the rescan
/// may stop returning a ticket only because the window moved.
pub const ABSENCE_MARGIN_DAYS: i64 = 1;
pub const COUNTER_OTHER_KIND: &str = "change_other_count";
pub const LAST_OTHER_KIND: &str = "change_other_last";
pub const COUNTER_EDIT_WITHOUT_LOG: &str = "edits_without_log";
pub const COUNTER_FUTURE_ROWS: &str = "change_future_rows";
const CHANGE_LOG: &str = "change_log";

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub scale_id: Uuid,
    pub start: StartPoint,
    pub window_days: i64,
    pub page_size: u32,
}

impl EngineConfig {
    pub fn new(scale_id: Uuid, start: StartPoint) -> Self {
        EngineConfig {
            scale_id,
            start,
            window_days: DEFAULT_WINDOW_DAYS,
            page_size: PAGE_SIZE,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Source(#[from] SourceError),
    #[error("ticket not found at the scale")]
    NotFound,
    #[error("{0}")]
    Refused(String),
}

impl EngineError {
    pub fn is_corrupt(&self) -> bool {
        matches!(self, EngineError::Store(e) if e.is_corrupt())
    }

    pub fn code(&self) -> String {
        match self {
            EngineError::Store(e) => format!("store_{}", e.code()),
            EngineError::Source(e) => format!("source_{}", e.kind()),
            EngineError::NotFound => "not_found".into(),
            EngineError::Refused(_) => "refused".into(),
        }
    }
}

pub type Fault = std::sync::Arc<std::sync::Mutex<Option<String>>>;

pub const LOCAL_DB_FAULT: &str = "Erro no banco local do aplicativo";
pub const CORRUPT_FAULT: &str = "store_sqlite_corrupt";

enum Handled {
    Nothing,
    Queued(String),
    /// A new version of a ticket that had one before (an edit).
    Edited,
    NotQueued(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendStep {
    Sent,
    Answered,
    Idle,
    Paused,
    Offline,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Overall {
    AllClear,
    Working,
    Offline,
    SourceDown(String),
    Paused(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorLine {
    pub external_id: String,
    pub scale_code: String,
    pub second_weighing_at: DateTime<Utc>,
    pub blocked: bool,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backlog {
    pub since: DateTime<Utc>,
    pub total: Option<u64>,
    pub sent: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CancelledLine {
    pub external_id: String,
    pub scale_code: Option<String>,
    pub second_weighing_at: Option<DateTime<Utc>>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub overall: Overall,
    pub counts: Counts,
    pub last_sent: Option<LastSent>,
    pub last_read_at: Option<DateTime<Utc>>,
    pub backlog: Option<Backlog>,
    pub clock_wrong: bool,
    pub manual_pause: bool,
    pub pause_cause: Option<PauseCause>,
    pub paused_until: Option<DateTime<Utc>>,
    pub low_disk: bool,
    pub recreated_at: Option<DateTime<Utc>>,
    pub expiring: Option<(u64, DateTime<Utc>)>,
    /// Open tickets weighed more than `CLOSING_WARN_HOURS` ago, still waiting for the scale to close them.
    pub closing_overdue: u64,
    pub errors: Vec<ErrorLine>,
    pub cancelled: Vec<CancelledLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListRow {
    pub external_id: String,
    pub scale_code: String,
    pub second_weighing_at: Option<DateTime<Utc>>,
    pub sent_at: Option<DateTime<Utc>>,
    pub text: Option<String>,
    /// What to do about a held ticket, under its text.
    pub hint: Option<String>,
    pub blocked: bool,
    pub next_try_at: Option<DateTime<Utc>>,
    pub corrected: bool,
    pub cancelled: bool,
    pub can_resend: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListPage {
    pub rows: Vec<ListRow>,
    pub total: u64,
}

pub fn list_of(
    store: &Store,
    kind: ListKind,
    offset: u32,
    limit: u32,
) -> Result<ListPage, EngineError> {
    let (entries, total) = store.list(kind, offset, limit)?;
    let rows = entries
        .into_iter()
        .map(|e| {
            let code = e
                .scale_code
                .clone()
                .unwrap_or_else(|| e.external_id.clone());
            let text = match kind {
                ListKind::Errors => Some(e.problem.clone().unwrap_or_else(|| {
                    texts::answer(
                        e.last_status.unwrap_or(0),
                        e.last_code.as_deref(),
                        e.last_message.as_deref(),
                        &code,
                    )
                })),
                ListKind::Sent => None,
                ListKind::Ignored if e.removed_at_scale => {
                    Some(texts::REMOVED_AT_SCALE.to_string())
                }
                ListKind::Ignored | ListKind::Held => e.problem.clone(),
            };
            let (text, hint) = match (kind, text) {
                (ListKind::Held, Some(stored)) => match stored.split_once('\n') {
                    Some((text, hint)) => (Some(text.to_string()), Some(hint.to_string())),
                    None if e.was_sent => (Some(stored), Some(texts::HELD_CHANGE.to_string())),
                    None => (Some(stored), Some(texts::HELD.to_string())),
                },
                (_, text) => (text, None),
            };
            ListRow {
                can_resend: matches!(kind, ListKind::Errors | ListKind::Sent),
                external_id: e.external_id,
                scale_code: code,
                second_weighing_at: e.second_weighing_at,
                sent_at: e.sent_at,
                text,
                hint,
                blocked: e.blocked,
                next_try_at: e.next_attempt_at,
                corrected: e.corrected,
                cancelled: e.cancelled,
            }
        })
        .collect();
    Ok(ListPage { rows, total })
}

pub enum Command {
    Resend {
        external_id: String,
        reply: oneshot::Sender<Result<String, String>>,
    },
    ResendCode {
        scale_code: String,
        reply: oneshot::Sender<Result<String, String>>,
    },
    SetPaused(bool),
    SetupSaved,
    TryNow,
    Shutdown,
}

pub struct Engine {
    store: Store,
    source: Box<dyn ScaleSource>,
    api: Box<dyn TicketApi>,
    config: EngineConfig,
    read_now: bool,
    fault: Fault,
    send_failures: u32,
    send_hold_until: Option<DateTime<Utc>>,
    space: Option<SpaceProbe>,
    stopped: bool,
    change_log: Option<bool>,
    open_list: OpenList,
}

pub type SpaceProbe = Box<dyn Fn() -> Option<u64> + Send + Sync>;

fn later(at: DateTime<Utc>, d: Duration) -> DateTime<Utc> {
    at + chrono::Duration::from_std(d).unwrap_or(chrono::Duration::MAX)
}

impl Engine {
    pub fn new(
        store: Store,
        source: Box<dyn ScaleSource>,
        api: Box<dyn TicketApi>,
        config: EngineConfig,
    ) -> Self {
        Engine {
            store,
            source,
            api,
            config,
            read_now: false,
            fault: Fault::default(),
            send_failures: 0,
            send_hold_until: None,
            space: None,
            stopped: false,
            change_log: None,
            open_list: OpenList::default(),
        }
    }

    pub fn with_space_probe(mut self, probe: SpaceProbe) -> Self {
        self.space = Some(probe);
        self
    }

    pub fn disk_low(&mut self, now: DateTime<Utc>) -> Result<bool, EngineError> {
        let Some(available) = self.space.as_ref().and_then(|probe| probe()) else {
            return Ok(false);
        };
        let was = self.store.low_disk()?;
        let low = crate::lifecycle::disk_low(was, available);
        if low != was {
            self.store.set_low_disk(low)?;
            let mb = available / (1024 * 1024);
            if low {
                tracing::warn!(available_mb = mb, "low disk space: reading stopped");
                self.activity(now, "disk", None, None, texts::LOW_DISK.to_string())?;
            } else {
                tracing::info!(available_mb = mb, "disk space back: reading resumed");
            }
        }
        Ok(low)
    }

    pub fn fault(&self) -> Fault {
        self.fault.clone()
    }

    fn note(&mut self, what: &str, result: Result<(), EngineError>, clears: bool) {
        let fault = match result {
            Ok(()) if clears => None,
            Ok(()) | Err(EngineError::Source(_)) => return,
            Err(e) => {
                let code = e.code();
                tracing::error!(error = %code, step = what, "engine step failed");
                if e.is_corrupt() {
                    self.stopped = true;
                }
                Some(code)
            }
        };
        if let Ok(mut slot) = self.fault.lock() {
            *slot = fault;
        }
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    fn activity(
        &self,
        now: DateTime<Utc>,
        kind: &str,
        external_id: Option<&str>,
        scale_code: Option<&str>,
        message: String,
    ) -> Result<(), StoreError> {
        self.store.log_activity(&Activity {
            at: now,
            kind: kind.into(),
            external_id: external_id.map(String::from),
            scale_code: scale_code.map(String::from),
            message,
        })
    }

    pub async fn read_cycle(&mut self, now: DateTime<Utc>) -> Result<(), EngineError> {
        self.open_list.read(None);
        if self.disk_low(now)? {
            return Ok(());
        }
        let (result, change_log) = match self.read_cycle_inner(now).await {
            Ok(()) => (self.removal_cycle(now).await, true),
            failed => (failed, false),
        };
        self.reconcile_presence(now)?;
        match &result {
            Ok(()) => self.store.record_read(now, None)?,
            Err(EngineError::Source(e)) => {
                tracing::warn!(error = e.kind(), change_log, "scale read failed");
                let text = if change_log {
                    texts::change_log_error(e)
                } else {
                    texts::source_error(e)
                };
                self.store.record_read(now, Some(&text))?;
            }
            Err(_) => {}
        }
        let cutoff = now - chrono::Duration::days(self.config.window_days);
        self.store.drop_open_older_than(cutoff)?;
        result
    }

    async fn read_cycle_inner(&mut self, now: DateTime<Utc>) -> Result<(), EngineError> {
        let since = self.config.start.since();
        if let Some(allowed) = self.source.transport_allowed().await? {
            self.transport_read(allowed, now)?;
        }
        let mut position = self.store.read_position()?;
        if position == ReadPosition::NotStarted {
            let follow = self.source.start_cursor(since).await?;
            let first_run = self.store.last_sent()?.is_none();
            let total = match self.source.count_window(since).await {
                Ok(total) => total.filter(|_| first_run),
                Err(e) => {
                    tracing::warn!(error = e.kind(), "backlog count failed");
                    None
                }
            };
            self.store.set_setting(
                BACKLOG_TOTAL,
                &total.map(|t| t.to_string()).unwrap_or_default(),
            )?;
            position = ReadPosition::Backlog {
                since,
                after: None,
                follow,
            };
            self.store.set_read_position(&position)?;
            tracing::info!(since = %since, "backlog started");
        }
        match position {
            ReadPosition::NotStarted => Ok(()),
            ReadPosition::Backlog {
                since,
                after,
                follow,
            } => {
                let page = self
                    .source
                    .read_window(since, self.config.page_size, after.as_deref())
                    .await?;
                let count = page.items.len();
                for item in page.items {
                    self.seen(item, now, false)?;
                }
                let next = match page.next_after {
                    Some(after) => ReadPosition::Backlog {
                        since,
                        after: Some(after),
                        follow,
                    },
                    None => {
                        tracing::info!("backlog finished");
                        ReadPosition::Following { cursor: follow }
                    }
                };
                self.store.set_read_position(&next)?;
                tracing::info!(read = count, "backlog page");
                Ok(())
            }
            ReadPosition::Following { cursor } => {
                let open = self.store.open_ids()?;
                let batch = self
                    .source
                    .read_since(&cursor, &open, self.config.page_size)
                    .await?;
                let count = batch.items.len();
                let returned: std::collections::HashSet<String> = batch
                    .items
                    .iter()
                    .map(|i| i.external_id().to_string())
                    .collect();
                self.open_list.read(Some(open_list::body(&batch.items)));
                for item in batch.items {
                    self.seen(item, now, false)?;
                }
                for gone in open.iter().filter(|id| !returned.contains(*id)) {
                    if self.accepted_absent(gone, now).await? {
                        continue;
                    }
                    self.handle(
                        SourceRead::Skipped {
                            external_id: gone.clone(),
                            scale_code: None,
                            reason: SkipReason::Cancelled,
                        },
                        now,
                        false,
                    )?;
                }
                self.store.set_read_position(&ReadPosition::Following {
                    cursor: batch.next_cursor,
                })?;
                tracing::debug!(read = count, open = open.len(), "read cycle");
                Ok(())
            }
        }
    }

    /// The first read that can take the driver and the carrier goes back to the start date, once:
    /// a ticket sent without them goes again, and one that has neither keeps its fingerprint.
    fn transport_read(&self, allowed: bool, now: DateTime<Utc>) -> Result<(), EngineError> {
        let value = match (allowed, self.store.setting(TRANSPORT_SINCE)?.as_deref()) {
            (true, None | Some(TRANSPORT_DENIED)) => {
                self.store.restart_backlog()?;
                ts(now)
            }
            (false, known) if known != Some(TRANSPORT_DENIED) => TRANSPORT_DENIED.to_string(),
            _ => return Ok(()),
        };
        Ok(self.store.set_setting(TRANSPORT_SINCE, &value)?)
    }

    /// The whole window again, and the only scan that looks for tickets deleted at the scale.
    pub async fn edit_scan(&mut self, now: DateTime<Utc>) -> Result<(), EngineError> {
        if !self.can_rescan()? {
            return Ok(());
        }
        let started = Instant::now();
        let since = self.days_back(now, self.config.window_days);
        let returned = match self.rescan(since, now).await {
            Ok(returned) => returned,
            Err(e) => {
                if let EngineError::Source(e) = &e {
                    self.store.record_read(now, Some(&texts::source_error(e)))?;
                }
                return Err(e);
            }
        };
        let elapsed_ms = started.elapsed().as_millis() as u64;
        tracing::info!(read = returned.len(), elapsed_ms, "edit scan");
        self.absence_scan(since, &returned, now).await?;
        self.reconcile_presence(now)?;
        Ok(())
    }

    /// The last `RECENT_DAYS` again. It sees only part of the window, so a ticket it does not
    /// return is never taken as deleted. A failure is not shown: the 10-second read and the scan
    /// of the whole window say when the scale can't be read.
    pub async fn recent_scan(&mut self, now: DateTime<Utc>) -> Result<(), EngineError> {
        if !self.can_rescan()? {
            return Ok(());
        }
        let since = self.days_back(now, RECENT_DAYS.min(self.config.window_days));
        let returned = self.rescan(since, now).await?;
        tracing::debug!(read = returned.len(), "recent scan");
        self.reconcile_presence(now)
    }

    /// No rescan with the disk low or before the first backlog is read.
    fn can_rescan(&self) -> Result<bool, EngineError> {
        Ok(!self.store.low_disk()?
            && matches!(self.store.read_position()?, ReadPosition::Following { .. }))
    }

    fn days_back(&self, now: DateTime<Utc>, days: i64) -> DateTime<Utc> {
        (now - chrono::Duration::days(days)).max(self.config.start.since())
    }

    /// Reads again every ticket finished since `since`, queues the edited ones, and returns the
    /// ids it read.
    async fn rescan(
        &mut self,
        since: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<std::collections::HashSet<String>, EngineError> {
        let mut after: Option<String> = None;
        let mut returned = std::collections::HashSet::new();
        let count_edits = self.change_log == Some(true);
        loop {
            let page = self
                .source
                .read_window(since, self.config.page_size, after.as_deref())
                .await
                .inspect_err(|e| tracing::warn!(error = e.kind(), "edit scan failed"))?;
            for item in page.items {
                let id = item.external_id().to_string();
                let handled = self.seen(item, now, false)?;
                if count_edits
                    && matches!(handled, Handled::Edited)
                    && !self.store.edit_announced(
                        &id,
                        now - chrono::Duration::minutes(EDIT_ANNOUNCED_MINUTES),
                    )?
                {
                    self.store.bump_counter(COUNTER_EDIT_WITHOUT_LOG)?;
                    tracing::info!(external_id = %id, "edit without a change-log mark");
                }
                returned.insert(id);
            }
            match page.next_after {
                Some(next) => after = Some(next),
                None => return Ok(returned),
            }
        }
    }

    fn handle(
        &mut self,
        item: SourceRead,
        now: DateTime<Utc>,
        manual: bool,
    ) -> Result<Handled, EngineError> {
        match item {
            SourceRead::Open {
                external_id,
                closing_since,
                ..
            } => {
                self.store.mark_open(
                    &external_id,
                    closing_since.map(|at| at.with_timezone(&Utc)),
                    now,
                )?;
                Ok(Handled::Nothing)
            }
            SourceRead::Held {
                ticket,
                notes,
                problem,
            } => {
                if self
                    .store
                    .held_passes(&ticket.external_id, &body::fingerprint(&ticket))?
                    || self.store.held_passes(
                        &ticket.external_id,
                        &body::fingerprint_without_transport(&ticket),
                    )?
                {
                    return self.handle(SourceRead::Finished { ticket, notes }, now, manual);
                }
                self.store.clear_open(&ticket.external_id)?;
                let second = ticket.second_weighing_at.with_timezone(&Utc);
                if !self.config.start.includes(second) {
                    return Ok(Handled::Nothing);
                }
                let mut text =
                    texts::problem(&problem, Some(&ticket.scale_code), &ticket.external_id);
                let unknown = notes.iter().find_map(|n| match n {
                    ReadNote::DiscountNotSent {
                        discount_id,
                        percentage,
                    } if !percentage.is_zero() => Some(discount_id),
                    _ => None,
                });
                if let Some(discount_id) = unknown {
                    text = format!("{text}\n{}", texts::unknown_discount(discount_id));
                }
                let shown = text.replace('\n', " ");
                if self.store.hold(
                    &ticket.external_id,
                    Some(&ticket.scale_code),
                    second,
                    &text,
                    now,
                )? {
                    tracing::warn!(external_id = %ticket.external_id, "ticket held: final weight");
                    self.activity(
                        now,
                        "held",
                        Some(&ticket.external_id),
                        Some(&ticket.scale_code),
                        shown.clone(),
                    )?;
                }
                Ok(Handled::NotQueued(shown))
            }
            SourceRead::Skipped {
                external_id,
                scale_code,
                reason,
            } => {
                self.store.clear_open(&external_id)?;
                let text = texts::skipped(&reason, scale_code.as_deref(), &external_id);
                let state = match reason {
                    SkipReason::Cancelled => "cancelled",
                    SkipReason::ExcludedProduct { .. }
                    | SkipReason::UnsupportedTicketType { .. } => "skipped",
                };
                if self
                    .store
                    .withdraw(&external_id, scale_code.as_deref(), state, None, now)?
                {
                    tracing::info!(external_id = %external_id, "ticket skipped");
                    self.activity(
                        now,
                        "skipped",
                        Some(&external_id),
                        scale_code.as_deref(),
                        text.clone(),
                    )?;
                }
                Ok(Handled::NotQueued(text))
            }
            SourceRead::Invalid {
                external_id,
                scale_code,
                problem,
            } => {
                self.store.clear_open(&external_id)?;
                let text = texts::problem(&problem, scale_code.as_deref(), &external_id);
                self.invalid(&external_id, scale_code.as_deref(), &text, now)?;
                Ok(Handled::NotQueued(text))
            }
            SourceRead::Finished { ticket, notes } => {
                self.store.clear_open(&ticket.external_id)?;
                if !self
                    .config
                    .start
                    .includes(ticket.second_weighing_at.with_timezone(&Utc))
                {
                    return Ok(Handled::Nothing);
                }
                if let Err(problem) = body::validate(&ticket) {
                    let text =
                        texts::problem(&problem, Some(&ticket.scale_code), &ticket.external_id);
                    self.invalid(&ticket.external_id, Some(&ticket.scale_code), &text, now)?;
                    return Ok(Handled::NotQueued(text));
                }
                let content = body::content(&ticket);
                let fp = body::fingerprint(&ticket);
                let result = self.store.offer(
                    &Offer {
                        brand: self.source.brand(),
                        external_id: &ticket.external_id,
                        scale_code: &ticket.scale_code,
                        second_weighing_at: ticket.second_weighing_at.with_timezone(&Utc),
                        content: &content,
                        fingerprint: &fp,
                        manual,
                    },
                    now,
                )?;
                let edited = matches!(result, OfferResult::Enqueued { version, .. } if version > 1);
                if let OfferResult::Enqueued { event_id, version } = &result {
                    tracing::info!(external_id = %ticket.external_id, event_id = %event_id, version, "ticket queued");
                    for n in &notes {
                        let kind = match n {
                            ReadNote::ProductIgnored { .. } => "ignored",
                            _ => "note",
                        };
                        self.activity(
                            now,
                            kind,
                            Some(&ticket.external_id),
                            Some(&ticket.scale_code),
                            texts::note(n, &ticket.scale_code),
                        )?;
                    }
                }
                Ok(match result {
                    OfferResult::Enqueued { .. } if edited && !manual => Handled::Edited,
                    OfferResult::Enqueued { .. } => Handled::Queued(format!(
                        "Ticket {}: na fila para envio.",
                        ticket.scale_code
                    )),
                    _ => Handled::Nothing,
                })
            }
        }
    }

    /// A ticket read at the scale: presence wins (AC-54), then the read is handled.
    fn seen(
        &mut self,
        item: SourceRead,
        now: DateTime<Utc>,
        manual: bool,
    ) -> Result<Handled, EngineError> {
        if let Some(observed) = presence::observed_now(now, self.config.start.zone)
            && self.store.mark_present(
                item.external_id(),
                &presence::format_time(&observed),
                now,
            )?
        {
            let code = self.store.ticket_scale_code(item.external_id())?;
            tracing::info!(external_id = %item.external_id(), "ticket back at the scale");
            self.activity(
                now,
                "back",
                Some(item.external_id()),
                code.as_deref(),
                texts::back_at_scale(code.as_deref(), item.external_id()),
            )?;
        }
        self.handle(item, now, manual)
    }

    /// The change log and the "suspeito" tickets (ADR 0006, Decision 16), after a
    /// successful read. A failed log read is a source error: never "no changes".
    async fn removal_cycle(&mut self, now: DateTime<Utc>) -> Result<(), EngineError> {
        if self.change_log != Some(false) {
            let since = self.config.start.since();
            let mut future_rows: Option<u64> = None;
            for _ in 0..CHANGE_PAGES_PER_CYCLE {
                let cursor = self.store.change_cursor()?;
                let page = match self
                    .source
                    .read_changes(cursor.as_ref(), since, self.config.page_size)
                    .await
                {
                    Ok(Some(page)) => page,
                    Ok(None) => {
                        self.set_change_log(false)?;
                        break;
                    }
                    Err(e) => {
                        tracing::warn!(error = e.kind(), "change log read failed");
                        return Err(e.into());
                    }
                };
                self.set_change_log(true)?;
                *future_rows.get_or_insert(0) += u64::from(page.future_rows);
                let count = page.marks.len();
                let mut all_handled = true;
                for mark in page.marks {
                    all_handled &= self.change_mark(mark, now).await?;
                }
                if !all_handled {
                    // The cursor stays before the page: the handled marks are dropped
                    // by their key next cycle, the others are handled again.
                    tracing::warn!("change log mark not handled: cursor kept");
                    break;
                }
                self.store.set_change_cursor(&page.next)?;
                tracing::debug!(marks = count, "change log page");
                if !page.more {
                    break;
                }
            }
            if let Some(rows) = future_rows {
                // A gauge: the adapter's distinct future rows of this cycle, not a sum.
                // Logged only when it changes, not every 10 s.
                if self.store.counter(COUNTER_FUTURE_ROWS)? != rows
                    || self.store.setting(COUNTER_FUTURE_ROWS)?.is_none()
                {
                    self.store
                        .set_setting(COUNTER_FUTURE_ROWS, &rows.to_string())?;
                    if rows > 0 {
                        tracing::warn!(rows, "change log rows dated in the future");
                    }
                }
            }
        }
        for (id, since) in self.store.suspects()? {
            match self.source.read_one(&id).await? {
                None => {
                    self.confirm_removed(&id, None, now)?;
                }
                Some(read) => {
                    self.seen(read, now, false)?;
                    if now.fixed_offset() - since
                        > chrono::Duration::minutes(presence::SUSPECT_MINUTES)
                    {
                        self.store.clear_suspect(&id)?;
                        tracing::info!(external_id = %id, "delete mark not confirmed: ticket present");
                    }
                }
            }
        }
        Ok(())
    }

    fn set_change_log(&mut self, present: bool) -> Result<(), EngineError> {
        if self.change_log != Some(present) {
            self.change_log = Some(present);
            self.store
                .set_setting(CHANGE_LOG, if present { "yes" } else { "no" })?;
        }
        Ok(())
    }

    /// False when the mark could not be handled now (the clock can't be read).
    async fn change_mark(
        &mut self,
        mark: ChangeMark,
        now: DateTime<Utc>,
    ) -> Result<bool, EngineError> {
        let kind = match &mark.kind {
            ChangeKind::Updated => "updated",
            ChangeKind::Deleted => "deleted",
            ChangeKind::Other(_) => "other",
        };
        let at = mark.at.to_rfc3339();
        if self.store.mark_handled(&mark.external_id, kind, &at)? {
            return Ok(true);
        }
        if let ChangeKind::Other(value) = &mark.kind {
            self.store.bump_counter(COUNTER_OTHER_KIND)?;
            self.store
                .set_setting(LAST_OTHER_KIND, &diagnostic_value(value))?;
            tracing::warn!(external_id = %mark.external_id, "unknown change kind in the scale's log");
        }
        let watched = self.store.watched(&mark.external_id)?;
        let handled = match (&mark.kind, watched) {
            (_, None) => true,
            (_, Some(w)) if w.closed => true,
            (ChangeKind::Updated | ChangeKind::Other(_), Some(_)) => {
                if let Some(read) = self.source.read_one(&mark.external_id).await? {
                    self.seen(read, now, false)?;
                }
                true
            }
            (ChangeKind::Deleted, Some(w)) => {
                match self.source.read_one(&mark.external_id).await? {
                    Some(read) => {
                        if w.sent
                            && self.store.set_suspect(
                                &mark.external_id,
                                &presence::format_time(&mark.at),
                                now,
                            )?
                        {
                            tracing::info!(external_id = %mark.external_id, "delete mark on a present ticket: suspect");
                        }
                        self.seen(read, now, false)?;
                        true
                    }
                    None => self.confirm_removed(&mark.external_id, Some(mark.at), now)?,
                }
            }
        };
        if handled {
            self.store.note_mark(&mark.external_id, kind, &at, now)?;
        }
        Ok(handled)
    }

    /// A ticket confirmed absent at the scale. Never sent: taken out of the queue (AC-57).
    /// Sent: the alert is reported to the system (AC-48, AC-49). False when the clock
    /// can't be read, so the mark is handled again next cycle.
    fn confirm_removed(
        &mut self,
        external_id: &str,
        removed_at: Option<chrono::DateTime<chrono::FixedOffset>>,
        now: DateTime<Utc>,
    ) -> Result<bool, EngineError> {
        let Some(watched) = self.store.watched(external_id)? else {
            return Ok(true);
        };
        if watched.closed {
            return Ok(true);
        }
        let code = watched.scale_code.clone();
        if !watched.sent {
            self.store.clear_open(external_id)?;
            if self
                .store
                .withdraw(external_id, None, "cancelled", None, now)?
            {
                tracing::info!(external_id = %external_id, "deleted at the scale before its first send");
                self.activity(
                    now,
                    "skipped",
                    Some(external_id),
                    code.as_deref(),
                    texts::cancelled(code.as_deref(), external_id),
                )?;
            }
            return Ok(true);
        }
        let Some(observed) = presence::observed_now(now, self.config.start.zone) else {
            return Ok(false);
        };
        let removed_at = removed_at.map(|at| presence::format_time(&at));
        self.store.clear_open(external_id)?;
        if self.store.set_removed(
            external_id,
            removed_at.as_deref(),
            &presence::format_time(&observed),
            now,
        )? {
            tracing::info!(external_id = %external_id, by_log = removed_at.is_some(), "ticket removed at the scale");
            self.activity(
                now,
                "removed",
                Some(external_id),
                code.as_deref(),
                texts::removed_at_scale(code.as_deref(), external_id),
            )?;
        }
        Ok(true)
    }

    /// An open ticket that `read_since` no longer returns. One the system never accepted
    /// is cancelled as before (AC-57). One it accepted follows Decision 16: two checks
    /// in a row (or a delete row) confirm the removal; it stays open in between.
    async fn accepted_absent(&mut self, id: &str, now: DateTime<Utc>) -> Result<bool, EngineError> {
        let Some(watched) = self.store.watched(id)? else {
            return Ok(false);
        };
        if !watched.sent {
            return Ok(false);
        }
        if watched.closed {
            self.store.clear_open(id)?;
            return Ok(true);
        }
        match self.source.read_one(id).await? {
            Some(read) => {
                self.seen(read, now, false)?;
            }
            None if watched.removal == Some(Removal::AbsentOnce) => {
                self.confirm_removed(id, None, now)?;
            }
            None if watched.removal == Some(Removal::Removed) => {
                self.store.clear_open(id)?;
            }
            None => {
                if self.store.set_absent_once(id, now)? {
                    tracing::info!(external_id = %id, "sent open ticket absent once");
                }
            }
        }
        Ok(true)
    }

    /// Absence without a log row (AC-48): a sent ticket of the window that the full
    /// rescan did not return and `read_one` does not find, twice in a row. Removed
    /// tickets of any age are read again, so one that comes back is seen (AC-54).
    async fn absence_scan(
        &mut self,
        since: DateTime<Utc>,
        returned: &std::collections::HashSet<String>,
        now: DateTime<Utc>,
    ) -> Result<(), EngineError> {
        let from = since + chrono::Duration::days(ABSENCE_MARGIN_DAYS);
        for (id, absent_before) in self.store.absence_candidates(from)? {
            if returned.contains(&id) {
                continue;
            }
            match self.source.read_one(&id).await? {
                Some(read) => {
                    self.seen(read, now, false)?;
                }
                None if absent_before => {
                    self.confirm_removed(&id, None, now)?;
                }
                None => {
                    if self.store.set_absent_once(&id, now)? {
                        tracing::info!(external_id = %id, "sent ticket absent once");
                    }
                }
            }
        }
        for (id, _) in self.store.in_removal("removed")? {
            if let Some(read) = self.source.read_one(&id).await? {
                self.seen(read, now, false)?;
            }
        }
        Ok(())
    }

    /// Queues a report for every ticket whose presence differs from what the system
    /// last accepted (one at a time per ticket; the newest state wins).
    fn reconcile_presence(&mut self, now: DateTime<Utc>) -> Result<(), EngineError> {
        for due in self.store.presence_to_report()? {
            let Some(observed) = presence::parse_time(&due.observed_at).filter(presence::sane)
            else {
                tracing::warn!(external_id = %due.external_id, "presence time unreadable: not reported");
                continue;
            };
            let removed_at = presence::removed_at_to_send(
                due.removed_at_scale_at
                    .as_deref()
                    .and_then(presence::parse_time),
                observed,
                due.first_sent_at,
            )
            .filter(|_| !due.present)
            .map(|at| presence::format_time(&at));
            let id = self.store.enqueue_presence(
                &due.external_id,
                due.present,
                &due.observed_at,
                removed_at.as_deref(),
                now,
            )?;
            if !presence::external_id_ok(&due.external_id) {
                // The server's rule for the path (ADR 0008): refused here, as a defect.
                tracing::error!(external_id = %due.external_id, "defect: presence id can't be sent");
                let answer = crate::api::unsendable_id();
                let code = self.store.ticket_scale_code(&due.external_id)?;
                let text = texts::presence_failed(
                    answer.field.as_deref(),
                    answer.message.as_deref(),
                    code.as_deref(),
                    &due.external_id,
                );
                let item = PresenceItem {
                    id,
                    external_id: due.external_id.clone(),
                    scale_code: code.clone(),
                    present: due.present,
                    observed_at: due.observed_at.clone(),
                    removed_at_scale_at: removed_at,
                    first_sent_at: due.first_sent_at,
                    refresh_observed: false,
                    attempts: 0,
                    last_code: None,
                };
                self.store.presence_answered(
                    &item,
                    "failed",
                    Some(&answer),
                    Some(&text),
                    now,
                    false,
                    now,
                )?;
                self.activity(now, "error", Some(&due.external_id), code.as_deref(), text)?;
                continue;
            }
            tracing::info!(external_id = %due.external_id, present = due.present, "presence report queued");
        }
        Ok(())
    }

    async fn send_presence(
        &mut self,
        item: PresenceItem,
        state: &crate::store::SenderState,
        now: DateTime<Utc>,
    ) -> Result<SendStep, EngineError> {
        let observed = if item.refresh_observed {
            presence::observed_now(now, self.config.start.zone)
        } else {
            presence::parse_time(&item.observed_at).filter(presence::sane)
        };
        let Some(observed) = observed else {
            tracing::warn!(external_id = %item.external_id, "presence time unreadable: report held");
            self.store.presence_answered(
                &item,
                "pending",
                None,
                None,
                later(now, READ_EVERY),
                true,
                now,
            )?;
            return Ok(SendStep::Answered);
        };
        let removed_at = presence::removed_at_to_send(
            item.removed_at_scale_at
                .as_deref()
                .and_then(presence::parse_time),
            observed,
            item.first_sent_at,
        );
        let body = presence::body(item.present, &observed, removed_at.as_ref());
        let observed_text = presence::format_time(&observed);
        self.store.presence_sending(item.id, &observed_text)?;
        let item = PresenceItem {
            observed_at: observed_text,
            ..item
        };
        let started = std::time::Instant::now();
        let result = self
            .api
            .put_presence(self.config.scale_id, &item.external_id, &body)
            .await;
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let answer = match result {
            Ok(answer) => answer,
            Err(error) => {
                tracing::warn!(external_id = %item.external_id, error = %error, elapsed_ms, "presence report failed");
                self.store
                    .presence_answered(&item, "pending", None, None, now, false, now)?;
                self.link_down(state, now, None, PauseCause::Offline)?;
                return Ok(SendStep::Offline);
            }
        };
        let skew = answer.server_date.map(|d| (now - d).num_seconds());
        self.store.record_send(now, skew)?;
        tracing::info!(
            external_id = %item.external_id,
            present = item.present,
            status = answer.status,
            code = answer.code.as_deref().unwrap_or(""),
            field = answer.field.as_deref().unwrap_or(""),
            elapsed_ms,
            "presence answered"
        );
        let code = item.scale_code.clone();
        let link_was_down = matches!(
            state.pause_cause,
            Some(PauseCause::Offline | PauseCause::ServerError)
        );
        let outcome = answer::classify_presence(&answer);
        if link_was_down
            && !matches!(
                outcome,
                PresenceOutcome::Offline | PresenceOutcome::ServerError
            )
        {
            self.store.set_pause(None, None, 0)?;
        }
        match outcome {
            PresenceOutcome::Done => {
                self.store.presence_answered(
                    &item,
                    "done",
                    Some(&answer),
                    None,
                    now,
                    false,
                    now,
                )?;
                self.activity(
                    now,
                    "presence",
                    Some(&item.external_id),
                    code.as_deref(),
                    texts::presence_reported(item.present, code.as_deref(), &item.external_id),
                )?;
                Ok(SendStep::Sent)
            }
            PresenceOutcome::Closed => {
                self.store.presence_answered(
                    &item,
                    "closed",
                    Some(&answer),
                    None,
                    now,
                    false,
                    now,
                )?;
                self.activity(
                    now,
                    "closed",
                    Some(&item.external_id),
                    code.as_deref(),
                    texts::presence_closed(code.as_deref(), &item.external_id),
                )?;
                Ok(SendStep::Answered)
            }
            PresenceOutcome::Failed => {
                if answer.status == 400 || answer.field.as_deref() == Some("external_id") {
                    tracing::error!(external_id = %item.external_id, status = answer.status, "defect: presence report refused");
                }
                let text = texts::presence_failed(
                    answer.field.as_deref(),
                    answer.message.as_deref(),
                    code.as_deref(),
                    &item.external_id,
                );
                self.store.presence_answered(
                    &item,
                    "failed",
                    Some(&answer),
                    Some(&text),
                    now,
                    false,
                    now,
                )?;
                self.activity(now, "error", Some(&item.external_id), code.as_deref(), text)?;
                Ok(SendStep::Answered)
            }
            PresenceOutcome::Retry(wait) => {
                self.store.presence_answered(
                    &item,
                    "pending",
                    Some(&answer),
                    None,
                    later(now, wait),
                    false,
                    now,
                )?;
                Ok(SendStep::Answered)
            }
            PresenceOutcome::RetryBackoff => {
                let wait = answer::backoff(item.attempts, rand::random());
                self.store.presence_answered(
                    &item,
                    "pending",
                    Some(&answer),
                    None,
                    later(now, wait),
                    false,
                    now,
                )?;
                Ok(SendStep::Answered)
            }
            PresenceOutcome::ClockSkew => {
                self.store.presence_answered(
                    &item,
                    "pending",
                    Some(&answer),
                    None,
                    later(now, answer::PRESENCE_RETRY),
                    true,
                    now,
                )?;
                if item.last_code.as_deref() != Some("clock_skew") {
                    self.activity(
                        now,
                        "clock",
                        Some(&item.external_id),
                        code.as_deref(),
                        texts::CLOCK_FAST_REFUSED.to_string(),
                    )?;
                }
                Ok(SendStep::Answered)
            }
            PresenceOutcome::RouteLimited(_) | PresenceOutcome::NoRoute => {
                let wait = match outcome {
                    PresenceOutcome::RouteLimited(wait) => wait,
                    _ => answer::PRESENCE_RETRY,
                };
                let until = later(now, wait);
                self.store.presence_answered(
                    &item,
                    "pending",
                    Some(&answer),
                    None,
                    until,
                    false,
                    now,
                )?;
                self.store.hold_presence(until, now)?;
                Ok(SendStep::Answered)
            }
            PresenceOutcome::PauseQueue(cause) => {
                self.store.presence_answered(
                    &item,
                    "pending",
                    Some(&answer),
                    None,
                    now,
                    false,
                    now,
                )?;
                let until = later(now, answer::pause_duration(cause, answer.retry_after));
                if state.pause_cause != Some(cause) {
                    tracing::warn!(status = answer.status, "sending paused: setup invalid");
                    self.activity(now, "paused", None, None, texts::pause(cause).to_string())?;
                }
                self.store.set_pause(Some(cause), Some(until), 0)?;
                Ok(SendStep::Paused)
            }
            PresenceOutcome::Offline | PresenceOutcome::ServerError => {
                let cause = if outcome == PresenceOutcome::Offline {
                    PauseCause::Offline
                } else {
                    PauseCause::ServerError
                };
                self.store.presence_answered(
                    &item,
                    "pending",
                    Some(&answer),
                    None,
                    now,
                    false,
                    now,
                )?;
                self.link_down(state, now, Some(answer.status), cause)?;
                Ok(SendStep::Offline)
            }
        }
    }

    /// The queue waits with the offline backoff (Decision 5), as for a ticket.
    fn link_down(
        &mut self,
        state: &crate::store::SenderState,
        now: DateTime<Utc>,
        status: Option<u16>,
        cause: PauseCause,
    ) -> Result<(), EngineError> {
        let step = state.backoff_step.saturating_add(1);
        let until = later(now, answer::backoff(step - 1, rand::random()));
        if state.pause_cause != Some(cause) {
            if cause == PauseCause::ServerError {
                tracing::warn!(status, "unexpected answer from the system");
            }
            self.activity(now, "offline", None, None, texts::pause(cause).to_string())?;
        }
        self.store.set_pause(Some(cause), Some(until), step)?;
        Ok(())
    }

    fn invalid(
        &mut self,
        external_id: &str,
        scale_code: Option<&str>,
        text: &str,
        now: DateTime<Utc>,
    ) -> Result<(), EngineError> {
        if self
            .store
            .withdraw(external_id, scale_code, "invalid", Some(text), now)?
        {
            tracing::warn!(external_id = %external_id, "ticket not sent: invalid at the scale");
            self.activity(
                now,
                "error",
                Some(external_id),
                scale_code,
                text.to_string(),
            )?;
        }
        Ok(())
    }

    pub async fn send_next(&mut self, now: DateTime<Utc>) -> Result<SendStep, EngineError> {
        let state = self.store.sender_state()?;
        if state.manual_pause || state.paused_until.is_some_and(|until| waits(until, now)) {
            return Ok(SendStep::Paused);
        }
        if let Some(report) = self.store.next_presence_due(now)? {
            return self.send_presence(report, &state, now).await;
        }
        let Some(item) = self.store.next_due(now)? else {
            return Ok(SendStep::Idle);
        };
        let content: Value = item
            .body
            .as_deref()
            .map(serde_json::from_str)
            .transpose()
            .map_err(|e| StoreError::Corrupt(e.to_string()))?
            .ok_or_else(|| StoreError::Corrupt(format!("outbox item {} has no body", item.id)))?;
        let request = body::request_body(&content, self.config.scale_id, &item.event_id);
        self.store.mark_sending(item.id)?;
        let started = std::time::Instant::now();
        let result = self.api.post_ticket(&request).await;
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let answer = match result {
            Ok(answer) => answer,
            Err(error) => {
                tracing::warn!(external_id = %item.external_id, event_id = %item.event_id, error = %error, elapsed_ms, "send failed");
                return self
                    .offline(&item, &state, now, None, PauseCause::Offline)
                    .map(|_| SendStep::Offline);
            }
        };
        let skew = answer.server_date.map(|d| (now - d).num_seconds());
        self.store.record_send(now, skew)?;
        tracing::info!(
            external_id = %item.external_id,
            event_id = %item.event_id,
            status = answer.status,
            code = answer.code.as_deref().unwrap_or(""),
            field = answer.field.as_deref().unwrap_or(""),
            elapsed_ms,
            "ticket answered"
        );
        let text = || {
            texts::answer(
                answer.status,
                answer.code.as_deref(),
                answer.message.as_deref(),
                &item.scale_code,
            )
        };
        if answer.status == 409
            && answer.code.as_deref() == Some(GONE_CODE)
            && !item.manual
            && self
                .store
                .watched(&item.external_id)?
                .is_some_and(|ticket| ticket.sent)
        {
            self.store.mark_gone(&item, now)?;
            self.store.set_pause(None, None, 0)?;
            self.activity(
                now,
                "closed",
                Some(&item.external_id),
                Some(&item.scale_code),
                texts::presence_closed(Some(&item.scale_code), &item.external_id),
            )?;
            return Ok(SendStep::Answered);
        }
        match answer::classify(&answer) {
            Outcome::Done => {
                self.store
                    .mark_done(&item, answer.status, answer.ticket_id.as_deref(), now)?;
                self.store.set_pause(None, None, 0)?;
                self.activity(
                    now,
                    "sent",
                    Some(&item.external_id),
                    Some(&item.scale_code),
                    format!("Ticket {} enviado.", item.scale_code),
                )?;
                Ok(SendStep::Sent)
            }
            Outcome::Blocked => {
                self.answered(
                    &item,
                    ItemState::Blocked,
                    &answer,
                    later(now, answer::BLOCKED_RETRY),
                    now,
                )?;
                if item.last_code.as_deref() != Some("ticket_in_stock") {
                    self.activity(
                        now,
                        "error",
                        Some(&item.external_id),
                        Some(&item.scale_code),
                        text(),
                    )?;
                }
                Ok(SendStep::Answered)
            }
            Outcome::Failed => {
                if answer.code.as_deref() == Some("event_id_reused") || answer.status == 400 {
                    tracing::error!(external_id = %item.external_id, event_id = %item.event_id, status = answer.status, "defect: request refused");
                }
                self.answered(&item, ItemState::Failed, &answer, now, now)?;
                self.activity(
                    now,
                    "error",
                    Some(&item.external_id),
                    Some(&item.scale_code),
                    text(),
                )?;
                Ok(SendStep::Answered)
            }
            Outcome::RetryItem => {
                let wait = answer::backoff(item.attempts, rand::random());
                self.answered(&item, ItemState::Pending, &answer, later(now, wait), now)?;
                Ok(SendStep::Answered)
            }
            Outcome::PauseQueue(cause) => {
                self.answered(&item, ItemState::Pending, &answer, now, now)?;
                let until = later(now, answer::pause_duration(cause, answer.retry_after));
                if state.pause_cause != Some(cause) && cause != PauseCause::RateLimited {
                    tracing::warn!(status = answer.status, "sending paused: setup invalid");
                    self.activity(now, "paused", None, None, texts::pause(cause).to_string())?;
                }
                self.store.set_pause(Some(cause), Some(until), 0)?;
                Ok(SendStep::Paused)
            }
            Outcome::Offline => self
                .offline(&item, &state, now, Some(&answer), PauseCause::Offline)
                .map(|_| SendStep::Offline),
            Outcome::ServerError => self
                .offline(&item, &state, now, Some(&answer), PauseCause::ServerError)
                .map(|_| SendStep::Offline),
        }
    }

    fn answered(
        &mut self,
        item: &crate::store::OutboxItem,
        state: ItemState,
        answer: &answer::ApiAnswer,
        next: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<(), EngineError> {
        self.store.mark_answered(
            item,
            state,
            Some(answer.status),
            answer.code.as_deref(),
            answer.field.as_deref(),
            answer.message.as_deref(),
            next,
            now,
        )?;
        let link_was_down = matches!(
            self.store.sender_state()?.pause_cause,
            Some(PauseCause::Offline | PauseCause::ServerError)
        );
        if link_was_down || (state != ItemState::Pending && state != ItemState::Blocked) {
            self.store.set_pause(None, None, 0)?;
        }
        Ok(())
    }

    fn offline(
        &mut self,
        item: &crate::store::OutboxItem,
        state: &crate::store::SenderState,
        now: DateTime<Utc>,
        answer: Option<&answer::ApiAnswer>,
        cause: PauseCause,
    ) -> Result<(), EngineError> {
        let step = state.backoff_step.saturating_add(1);
        let until = later(now, answer::backoff(step - 1, rand::random()));
        self.store.mark_answered(
            item,
            ItemState::Pending,
            answer.map(|a| a.status),
            answer.and_then(|a| a.code.as_deref()),
            None,
            None,
            now,
            now,
        )?;
        if state.pause_cause != Some(cause) {
            if cause == PauseCause::ServerError {
                tracing::warn!(
                    status = answer.map(|a| a.status),
                    "unexpected answer from the system"
                );
            }
            self.activity(now, "offline", None, None, texts::pause(cause).to_string())?;
        }
        self.store.set_pause(Some(cause), Some(until), step)?;
        Ok(())
    }

    pub async fn resend(
        &mut self,
        external_id: &str,
        now: DateTime<Utc>,
    ) -> Result<String, EngineError> {
        if self.store.in_queue(external_id)? {
            return Err(EngineError::Refused(texts::ALREADY_QUEUED.into()));
        }
        let read = self
            .source
            .read_one(external_id)
            .await?
            .ok_or(EngineError::NotFound)?;
        let code = match &read {
            SourceRead::Skipped { scale_code, .. } | SourceRead::Invalid { scale_code, .. } => {
                scale_code.clone()
            }
            SourceRead::Finished { ticket, .. } | SourceRead::Held { ticket, .. } => {
                Some(ticket.scale_code.clone())
            }
            SourceRead::Open { .. } => None,
        }
        .or(self.store.ticket_scale_code(external_id)?)
        .unwrap_or_else(|| external_id.to_string());
        if let SourceRead::Skipped {
            reason: SkipReason::ExcludedProduct { product_id },
            ..
        } = &read
        {
            let text = format!("O ticket {code} é do produto {product_id} e não é enviado.");
            self.seen(read, now, true)?;
            return Err(EngineError::Refused(text));
        }
        if let SourceRead::Finished { ticket, .. } | SourceRead::Held { ticket, .. } = &read
            && !self
                .config
                .start
                .includes(ticket.second_weighing_at.with_timezone(&Utc))
        {
            return Err(EngineError::Refused(format!(
                "Ticket {}: é anterior à data de início do envio.",
                ticket.scale_code
            )));
        }
        if let SourceRead::Open { .. } = &read {
            self.seen(read, now, true)?;
            return Err(EngineError::Refused(format!(
                "O ticket {code} ainda não foi finalizado na balança."
            )));
        }
        match self.seen(read, now, true)? {
            Handled::Queued(text) => {
                self.store.set_pause(None, None, 0)?;
                Ok(text)
            }
            Handled::NotQueued(text) => Err(EngineError::Refused(text)),
            Handled::Nothing | Handled::Edited => Err(EngineError::NotFound),
        }
    }

    pub async fn resend_code(
        &mut self,
        scale_code: &str,
        now: DateTime<Utc>,
    ) -> Result<String, EngineError> {
        let code = scale_code.trim();
        let not_found =
            || EngineError::Refused(format!("Não encontramos o ticket {code} na balança."));
        let external_id = self
            .store
            .ticket_external_id_by_code(code)?
            .ok_or_else(not_found)?;
        match self.resend(&external_id, now).await {
            Err(EngineError::NotFound) => Err(not_found()),
            other => other,
        }
    }

    pub fn housekeeping(&mut self, now: DateTime<Utc>) -> Result<(), EngineError> {
        let done = self.store.housekeeping(now)?;
        for (external_id, scale_code) in &done.expired {
            tracing::warn!(external_id = %external_id, "queue item expired");
            self.activity(
                now,
                "expired",
                Some(external_id),
                Some(scale_code),
                texts::answer(0, Some(crate::store::EXPIRED_CODE), None, scale_code),
            )?;
        }
        Ok(())
    }

    pub fn try_now(&mut self) -> Result<(), EngineError> {
        let state = self.store.sender_state()?;
        if matches!(
            state.pause_cause,
            Some(PauseCause::Offline | PauseCause::ServerError)
        ) {
            self.store.set_pause(None, None, state.backoff_step)?;
        }
        Ok(())
    }

    pub fn setup_saved(&mut self) -> Result<(), EngineError> {
        self.store.set_pause(None, None, 0)?;
        Ok(())
    }

    pub fn status(&self, now: DateTime<Utc>) -> Result<Status, EngineError> {
        status_of(&self.store, now)
    }

    /// The pace never follows the computer's date and time: with a clock set back the reads
    /// would stop until it reached the old time again.
    pub async fn run(mut self, mut commands: mpsc::Receiver<Command>) {
        let started = Instant::now();
        let mut next_read = started;
        let mut next_recent = started + RECENT_EVERY;
        let mut next_scan = started + SCAN_EVERY;
        let mut next_housekeeping = started + HOUSEKEEPING_EVERY;
        loop {
            if self.stopped {
                tracing::error!("sender stopped: local database corrupt");
                return;
            }
            if std::mem::take(&mut self.read_now) {
                next_read = Instant::now();
            }
            let now = Utc::now();
            let tick = Instant::now();
            let mut read = false;
            if tick >= next_read {
                let result = self.read_cycle(now).await;
                read = result.is_ok();
                self.note("read", result, true);
                next_read = Instant::now() + READ_EVERY;
            }
            if tick >= next_scan {
                let result = self.edit_scan(now).await;
                self.note("edit_scan", result, false);
                next_scan = Instant::now() + SCAN_EVERY;
                next_recent = Instant::now() + RECENT_EVERY;
            } else if read && Instant::now() >= next_recent {
                let began = Instant::now();
                let result = self.recent_scan(now).await;
                self.note("recent_scan", result, false);
                let took = began.elapsed();
                next_recent = if took > RECENT_SLOW {
                    let elapsed_ms = took.as_millis() as u64;
                    tracing::info!(elapsed_ms, "slow recent scan: the next one is skipped");
                    Instant::now() + RECENT_EVERY * 2
                } else {
                    began + RECENT_EVERY
                };
            }
            if tick >= next_housekeeping {
                let result = self.housekeeping(now);
                self.note("housekeeping", result, false);
                next_housekeeping = Instant::now() + HOUSEKEEPING_EVERY;
            }
            loop {
                match commands.try_recv() {
                    Ok(command) => {
                        if !self.command(command).await {
                            return;
                        }
                        if self.read_now {
                            break;
                        }
                    }
                    Err(mpsc::error::TryRecvError::Empty) => {}
                    Err(mpsc::error::TryRecvError::Disconnected) => return,
                }
                let now = Utc::now();
                if self.stopped
                    || Instant::now() >= next_read
                    || self.send_hold_until.is_some_and(|h| h > now)
                {
                    break;
                }
                let step = self.send_next(now).await;
                let flow = match &step {
                    Ok(SendStep::Sent | SendStep::Answered) => true,
                    Ok(_) => false,
                    Err(_) => false,
                };
                self.after_send(now, step.map(|_| ()));
                if !flow {
                    break;
                }
            }
            if self.stopped {
                tracing::error!("sender stopped: local database corrupt");
                return;
            }
            let wait = self.wait_until(next_read);
            let list = if wait >= OPEN_LIST_ROOM {
                self.open_list_due(Utc::now())
            } else {
                None
            };
            let (api, scale_id) = (&self.api, self.config.scale_id);
            let sending = list.clone();
            tokio::select! {
                command = commands.recv() => match command {
                    Some(command) => {
                        if !self.command(command).await {
                            return;
                        }
                    }
                    None => return,
                },
                result = async {
                    match &sending {
                        Some(list) => api.put_open_tickets(scale_id, list).await,
                        None => std::future::pending().await,
                    }
                } => {
                    if let Some(list) = list {
                        self.open_list_answered(list, Some(result), Utc::now());
                    }
                }
                _ = tokio::time::sleep(wait) => {
                    if let Some(list) = list {
                        self.open_list_answered(list, None, Utc::now());
                    }
                }
            }
        }
    }

    /// The list of open tickets to send now, only while nothing else holds the sending.
    pub fn open_list_due(&self, now: DateTime<Utc>) -> Option<Value> {
        let state = self.store.sender_state().ok()?;
        if state.manual_pause || state.paused_until.is_some_and(|until| waits(until, now)) {
            return None;
        }
        self.open_list.due(now).cloned()
    }

    /// Takes the answer (`None`: cut by the next read or the next ticket). It never touches the
    /// queue, its pauses, or the status screen.
    pub fn open_list_answered(
        &mut self,
        list: Value,
        result: Option<Result<ApiAnswer, TransportError>>,
        now: DateTime<Utc>,
    ) {
        let answer = result.and_then(Result::ok);
        tracing::info!(
            tickets = list["tickets"].as_array().map_or(0, Vec::len),
            status = answer.as_ref().map_or(0, |answer| answer.status),
            "open list answered"
        );
        self.open_list.answered(list, answer.as_ref(), now);
    }

    fn after_send(&mut self, now: DateTime<Utc>, result: Result<(), EngineError>) {
        match result {
            Ok(()) => {
                if self.send_failures > 0 {
                    self.note("send", Ok(()), true);
                }
                self.send_failures = 0;
                self.send_hold_until = None;
            }
            Err(e) => {
                self.send_failures = self.send_failures.saturating_add(1);
                let wait = SEND_ERROR_PAUSE
                    .saturating_mul(2u32.saturating_pow(self.send_failures.min(16) - 1))
                    .min(SEND_ERROR_PAUSE_MAX);
                self.send_hold_until = Some(later(now, wait));
                self.note("send", Err(e), false);
            }
        }
    }

    pub fn send_hold_until(&self) -> Option<DateTime<Utc>> {
        self.send_hold_until
    }

    pub fn record_send_result(&mut self, now: DateTime<Utc>, result: Result<(), EngineError>) {
        self.after_send(now, result);
    }

    fn wait_until(&self, next_read: Instant) -> Duration {
        let now = Utc::now();
        let mut wait = next_read.saturating_duration_since(Instant::now());
        if let Ok(state) = self.store.sender_state()
            && !state.manual_pause
        {
            let after_pause = state.paused_until.filter(|u| waits(*u, now));
            let ticket = self.store.next_attempt_at(now).ok().flatten();
            let report = self.store.next_presence_at(now).ok().flatten();
            if let Some(due) = ticket.into_iter().chain(report).min() {
                let due = after_pause.map_or(due, |p| p.max(due));
                let due = self.send_hold_until.map_or(due, |h| h.max(due));
                wait = wait.min((due - now).to_std().unwrap_or_default());
            }
        }
        wait.max(Duration::from_millis(50))
    }

    async fn command(&mut self, command: Command) -> bool {
        let now = Utc::now();
        match command {
            Command::Resend { external_id, reply } => {
                let result = self
                    .resend(&external_id, now)
                    .await
                    .map_err(|e| self.error_text(e));
                let _ = reply.send(result);
            }
            Command::ResendCode { scale_code, reply } => {
                let result = self
                    .resend_code(&scale_code, now)
                    .await
                    .map_err(|e| self.error_text(e));
                let _ = reply.send(result);
            }
            Command::SetPaused(paused) => {
                if let Err(e) = self.store.set_manual_pause(paused) {
                    tracing::error!(error = %e, "pause failed");
                }
            }
            Command::SetupSaved => {
                if let Err(e) = self.setup_saved() {
                    tracing::error!(error = %e, "resume failed");
                }
            }
            Command::TryNow => {
                if let Err(e) = self.try_now() {
                    tracing::error!(error = %e, "try now failed");
                }
                self.read_now = true;
            }
            Command::Shutdown => return false,
        }
        true
    }

    fn error_text(&self, error: EngineError) -> String {
        match error {
            EngineError::NotFound => "Ticket não encontrado no programa da balança.".into(),
            EngineError::Refused(text) => text,
            EngineError::Source(e) => texts::source_error(&e),
            EngineError::Store(e) => {
                tracing::error!(error = %e, "local database error");
                "Erro no banco local do aplicativo.".into()
            }
        }
    }
}

pub fn status_of(store: &Store, now: DateTime<Utc>) -> Result<Status, EngineError> {
    let state = store.sender_state()?;
    let counts = store.counts()?;
    let position = store.read_position()?;
    let mut errors: Vec<ErrorLine> = store
        .items(&[ItemState::Failed, ItemState::Blocked])?
        .into_iter()
        .map(|i| ErrorLine {
            text: texts::answer(
                i.last_status.unwrap_or(0),
                i.last_code.as_deref(),
                i.last_message.as_deref(),
                &i.scale_code,
            ),
            blocked: i.state == ItemState::Blocked,
            external_id: i.external_id,
            scale_code: i.scale_code,
            second_weighing_at: i.second_weighing_at,
        })
        .collect();
    let presence = store.presence_counts()?;
    for failure in store.presence_failures()? {
        errors.push(ErrorLine {
            scale_code: failure
                .scale_code
                .unwrap_or_else(|| failure.external_id.clone()),
            external_id: failure.external_id,
            second_weighing_at: failure.second_weighing_at.unwrap_or(now),
            blocked: false,
            text: failure.text,
        });
    }
    errors.reverse();
    let paused = state.paused_until.is_some_and(|until| waits(until, now));
    let pause_cause = state.pause_cause.filter(|_| paused);
    let overall = if state.manual_pause {
        Overall::Paused(texts::pause(PauseCause::Manual).into())
    } else if let Some(error) = &state.last_read_error {
        Overall::SourceDown(error.clone())
    } else {
        match (pause_cause, paused) {
            (Some(PauseCause::Offline | PauseCause::ServerError), _) => Overall::Offline,
            (
                Some(
                    cause @ (PauseCause::KeyRejected
                    | PauseCause::KeyForbidden
                    | PauseCause::ScaleNotFound),
                ),
                _,
            ) => Overall::Paused(texts::pause(cause).into()),
            _ if counts.pending == 0
                && counts.failed == 0
                && counts.blocked == 0
                && counts.invalid == 0
                && counts.held == 0
                && presence.pending == 0
                && presence.failed == 0 =>
            {
                Overall::AllClear
            }
            _ => Overall::Working,
        }
    };
    Ok(Status {
        overall,
        counts,
        last_sent: store.last_sent()?,
        last_read_at: state.last_read_at,
        backlog: match position {
            ReadPosition::Backlog { since, .. } => Some(Backlog {
                since,
                total: store.setting(BACKLOG_TOTAL)?.and_then(|t| t.parse().ok()),
                sent: store.sent_since(since)?,
            }),
            _ => None,
        },
        clock_wrong: state
            .clock_skew_seconds
            .is_some_and(|s| s.abs() > CLOCK_TOLERANCE_SECONDS),
        manual_pause: state.manual_pause,
        pause_cause,
        paused_until: state.paused_until.filter(|until| waits(*until, now)),
        low_disk: store.low_disk()?,
        recreated_at: store.recreated_at()?,
        expiring: store.ageing(now)?,
        closing_overdue: store
            .closing_overdue(now - chrono::Duration::hours(CLOSING_WARN_HOURS))?,
        errors,
        cancelled: store
            .cancelled_tickets()?
            .into_iter()
            .map(|c| CancelledLine {
                text: texts::REMOVED_AT_SCALE.to_string(),
                external_id: c.external_id,
                scale_code: c.scale_code,
                second_weighing_at: c.second_weighing_at,
            })
            .collect(),
    })
}

/// Slice 3 on the status screen (ADR 0006 Decision 16, ADR 0008): the removed tickets,
/// the reports on their way, and the clock warnings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovalStatus {
    pub counts: PresenceCounts,
    /// The PC's clock against the API's `Date` header, more than 5 minutes either way.
    pub clock_warning: Option<String>,
    /// The texts the status screen shows, besides the error list, for the reports and for the
    /// permission missing to read the driver and the carrier.
    pub notices: Vec<&'static str>,
}

pub fn removal_status_of(store: &Store) -> Result<RemovalStatus, EngineError> {
    let counts = store.presence_counts()?;
    let clock_warning = store
        .sender_state()?
        .clock_skew_seconds
        .and_then(texts::clock_skew);
    let mut notices = Vec::new();
    if counts.clock_refused {
        notices.push(texts::CLOCK_FAST_REFUSED);
    }
    if counts.floor_refused {
        notices.push(texts::CLOCK_SLOW);
    }
    if counts.waiting_route {
        notices.push(texts::PRESENCE_ROUTE_MISSING);
    }
    if store.setting(TRANSPORT_SINCE)?.as_deref() == Some(TRANSPORT_DENIED) {
        notices.push(texts::TRANSPORT_NOT_ALLOWED);
    }
    Ok(RemovalStatus {
        counts,
        clock_warning,
        notices,
    })
}

/// The change log for "Copiar diagnóstico": whether the brand has one, the unknown
/// kinds (with the last raw value, not personal data), and the rescan edits that no
/// mark announced (ADR 0006, Decision 16, items 2 and 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeLogDiagnostics {
    pub available: Option<bool>,
    pub other_kinds: u64,
    pub last_other_kind: Option<String>,
    pub edits_without_log: u64,
    /// Log rows dated after the PC's clock, as the adapter counted them.
    pub future_rows: u64,
}

pub fn change_log_diagnostics(store: &Store) -> Result<ChangeLogDiagnostics, StoreError> {
    Ok(ChangeLogDiagnostics {
        available: store.setting(CHANGE_LOG)?.map(|v| v == "yes"),
        other_kinds: store.counter(COUNTER_OTHER_KIND)?,
        last_other_kind: store
            .setting(LAST_OTHER_KIND)?
            .map(|v| diagnostic_value(&v)),
        edits_without_log: store.counter(COUNTER_EDIT_WITHOUT_LOG)?,
        future_rows: store.counter(COUNTER_FUTURE_ROWS)?,
    })
}

/// A raw value from the scale for "Copiar diagnóstico": control and bidirectional
/// characters become U+FFFD before it is cut at 40 characters (QA Security LOW-1).
fn diagnostic_value(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            let hidden = c.is_control()
                || matches!(
                    c,
                    '\u{2028}' | '\u{2029}' | '\u{200E}' | '\u{200F}' | '\u{061C}'
                        | '\u{202A}'..='\u{202E}'
                        | '\u{2066}'..='\u{2069}'
                );
            if hidden { '\u{FFFD}' } else { c }
        })
        .take(40)
        .collect()
}
