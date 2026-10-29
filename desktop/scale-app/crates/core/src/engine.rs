use std::time::Duration;

use chrono::{DateTime, Utc};
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

use crate::answer::{self, Outcome, PauseCause};
use crate::api::TicketApi;
use crate::body;
use crate::source::{ReadNote, ScaleSource, SkipReason, SourceError, SourceRead};
use crate::start::{ReadPosition, StartPoint};
use crate::store::{Activity, Counts, ItemState, LastSent, Offer, OfferResult, Store, StoreError};
use crate::texts;

pub const PAGE_SIZE: u32 = 200;
pub const READ_EVERY: Duration = Duration::from_secs(10);
pub const SCAN_EVERY: Duration = Duration::from_secs(5 * 60);
pub const HOUSEKEEPING_EVERY: Duration = Duration::from_secs(60 * 60);
pub const DEFAULT_WINDOW_DAYS: i64 = 30;
pub const CLOCK_TOLERANCE_SECONDS: i64 = 5 * 60;
const BACKLOG_TOTAL: &str = "backlog_total";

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
    pub was_sent: bool,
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
    pub errors: Vec<ErrorLine>,
    pub cancelled: Vec<CancelledLine>,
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
    Shutdown,
}

pub struct Engine {
    store: Store,
    source: Box<dyn ScaleSource>,
    api: Box<dyn TicketApi>,
    config: EngineConfig,
}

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
        let result = self.read_cycle_inner(now).await;
        match &result {
            Ok(()) => self.store.record_read(now, None)?,
            Err(EngineError::Source(e)) => {
                tracing::warn!(error = %e, "scale read failed");
                self.store.record_read(now, Some(texts::source_error(e)))?;
            }
            Err(_) => {}
        }
        let cutoff = now - chrono::Duration::days(self.config.window_days);
        self.store.drop_open_older_than(cutoff)?;
        result
    }

    async fn read_cycle_inner(&mut self, now: DateTime<Utc>) -> Result<(), EngineError> {
        let since = self.config.start.since();
        let mut position = self.store.read_position()?;
        if position == ReadPosition::NotStarted {
            let follow = self.source.start_cursor(since).await?;
            let total = match self.source.count_window(since).await {
                Ok(total) => total,
                Err(e) => {
                    tracing::warn!(error = %e, "backlog count failed");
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
                    self.handle(item, now, false)?;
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
                for item in batch.items {
                    self.handle(item, now, false)?;
                }
                for gone in open.iter().filter(|id| !returned.contains(*id)) {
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

    pub async fn edit_scan(&mut self, now: DateTime<Utc>) -> Result<(), EngineError> {
        if !matches!(self.store.read_position()?, ReadPosition::Following { .. }) {
            return Ok(());
        }
        let since =
            (now - chrono::Duration::days(self.config.window_days)).max(self.config.start.since());
        let mut after: Option<String> = None;
        let mut total = 0usize;
        loop {
            let page = match self
                .source
                .read_window(since, self.config.page_size, after.as_deref())
                .await
            {
                Ok(page) => page,
                Err(e) => {
                    tracing::warn!(error = %e, "edit scan failed");
                    self.store.record_read(now, Some(texts::source_error(&e)))?;
                    return Err(e.into());
                }
            };
            total += page.items.len();
            for item in page.items {
                self.handle(item, now, false)?;
            }
            match page.next_after {
                Some(next) => after = Some(next),
                None => break,
            }
        }
        tracing::info!(read = total, "edit scan");
        Ok(())
    }

    fn handle(
        &mut self,
        item: SourceRead,
        now: DateTime<Utc>,
        manual: bool,
    ) -> Result<Option<String>, EngineError> {
        match item {
            SourceRead::Open { external_id } => {
                self.store.mark_open(&external_id, now)?;
                Ok(None)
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
                Ok(Some(text))
            }
            SourceRead::Invalid {
                external_id,
                scale_code,
                problem,
            } => {
                self.store.clear_open(&external_id)?;
                let text = texts::problem(&problem, scale_code.as_deref(), &external_id);
                self.invalid(&external_id, scale_code.as_deref(), &text, now)?;
                Ok(Some(text))
            }
            SourceRead::Finished { ticket, notes } => {
                self.store.clear_open(&ticket.external_id)?;
                if !self
                    .config
                    .start
                    .includes(ticket.second_weighing_at.with_timezone(&Utc))
                {
                    return Ok(None);
                }
                if let Err(problem) = body::validate(&ticket) {
                    let text =
                        texts::problem(&problem, Some(&ticket.scale_code), &ticket.external_id);
                    self.invalid(&ticket.external_id, Some(&ticket.scale_code), &text, now)?;
                    return Ok(Some(text));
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
                    OfferResult::Enqueued { .. } => {
                        Some(format!("Ticket {}: na fila para envio.", ticket.scale_code))
                    }
                    _ => None,
                })
            }
        }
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
        if state.manual_pause || state.paused_until.is_some_and(|until| until > now) {
            return Ok(SendStep::Paused);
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
                    .offline(&item, &state, now, None)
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
                .offline(&item, &state, now, Some(&answer))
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
        if state != ItemState::Pending && state != ItemState::Blocked {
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
        if state.pause_cause != Some(PauseCause::Offline) {
            self.activity(
                now,
                "offline",
                None,
                None,
                texts::pause(PauseCause::Offline).to_string(),
            )?;
        }
        self.store
            .set_pause(Some(PauseCause::Offline), Some(until), step)?;
        Ok(())
    }

    pub async fn resend(
        &mut self,
        external_id: &str,
        now: DateTime<Utc>,
    ) -> Result<String, EngineError> {
        let read = self
            .source
            .read_one(external_id)
            .await?
            .ok_or(EngineError::NotFound)?;
        if let SourceRead::Finished { ticket, .. } = &read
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
            self.handle(read, now, true)?;
            return Err(EngineError::Refused(
                "O ticket ainda não foi finalizado na balança.".into(),
            ));
        }
        let finished = matches!(read, SourceRead::Finished { .. });
        let text = self.handle(read, now, true)?;
        match (finished, text) {
            (true, Some(text)) if text.ends_with("na fila para envio.") => {
                self.store.set_pause(None, None, 0)?;
                Ok(text)
            }
            (_, Some(text)) => Err(EngineError::Refused(text)),
            (_, None) => Err(EngineError::NotFound),
        }
    }

    pub async fn resend_code(
        &mut self,
        scale_code: &str,
        now: DateTime<Utc>,
    ) -> Result<String, EngineError> {
        let external_id = self
            .store
            .ticket_external_id_by_code(scale_code.trim())?
            .ok_or(EngineError::NotFound)?;
        self.resend(&external_id, now).await
    }

    pub fn setup_saved(&mut self) -> Result<(), EngineError> {
        self.store.set_pause(None, None, 0)?;
        Ok(())
    }

    pub fn status(&self, now: DateTime<Utc>) -> Result<Status, EngineError> {
        let state = self.store.sender_state()?;
        let counts = self.store.counts()?;
        let position = self.store.read_position()?;
        let mut errors: Vec<ErrorLine> = self
            .store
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
        errors.reverse();
        let paused = state.paused_until.is_some_and(|until| until > now);
        let overall = if state.manual_pause {
            Overall::Paused(texts::pause(PauseCause::Manual).into())
        } else if let Some(error) = &state.last_read_error {
            Overall::SourceDown(error.clone())
        } else {
            match (state.pause_cause, paused) {
                (Some(PauseCause::Offline), _) => Overall::Offline,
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
                    && counts.invalid == 0 =>
                {
                    Overall::AllClear
                }
                _ => Overall::Working,
            }
        };
        Ok(Status {
            overall,
            counts,
            last_sent: self.store.last_sent()?,
            last_read_at: state.last_read_at,
            backlog: match position {
                ReadPosition::Backlog { since, .. } => Some(Backlog {
                    since,
                    total: self
                        .store
                        .setting(BACKLOG_TOTAL)?
                        .and_then(|t| t.parse().ok()),
                    sent: self.store.sent_since(since)?,
                }),
                _ => None,
            },
            clock_wrong: state
                .clock_skew_seconds
                .is_some_and(|s| s.abs() > CLOCK_TOLERANCE_SECONDS),
            errors,
            cancelled: self
                .store
                .cancelled_tickets()?
                .into_iter()
                .map(|c| CancelledLine {
                    text: if c.was_sent {
                        texts::CANCELLED_KEPT.to_string()
                    } else {
                        texts::cancelled(c.scale_code.as_deref(), &c.external_id)
                    },
                    external_id: c.external_id,
                    scale_code: c.scale_code,
                    second_weighing_at: c.second_weighing_at,
                    was_sent: c.was_sent,
                })
                .collect(),
        })
    }

    pub async fn run(mut self, mut commands: mpsc::Receiver<Command>) {
        let mut next_read = Utc::now();
        let mut next_scan = later(Utc::now(), SCAN_EVERY);
        let mut next_housekeeping = Utc::now();
        loop {
            let now = Utc::now();
            if now >= next_read {
                let _ = self.read_cycle(now).await;
                next_read = later(Utc::now(), READ_EVERY);
            }
            if now >= next_scan {
                let _ = self.edit_scan(now).await;
                next_scan = later(Utc::now(), SCAN_EVERY);
            }
            if now >= next_housekeeping {
                if let Err(e) = self.store.housekeeping(now) {
                    tracing::error!(error = %e, "housekeeping failed");
                }
                next_housekeeping = later(now, HOUSEKEEPING_EVERY);
            }
            loop {
                match commands.try_recv() {
                    Ok(command) => {
                        if !self.command(command).await {
                            return;
                        }
                    }
                    Err(mpsc::error::TryRecvError::Empty) => {}
                    Err(mpsc::error::TryRecvError::Disconnected) => return,
                }
                if Utc::now() >= next_read {
                    break;
                }
                match self.send_next(Utc::now()).await {
                    Ok(SendStep::Sent | SendStep::Answered) => continue,
                    Ok(_) => break,
                    Err(e) => {
                        tracing::error!(error = %e, "send step failed");
                        break;
                    }
                }
            }
            let wait = self.wait_until(next_read);
            tokio::select! {
                command = commands.recv() => match command {
                    Some(command) => {
                        if !self.command(command).await {
                            return;
                        }
                    }
                    None => return,
                },
                _ = tokio::time::sleep(wait) => {}
            }
        }
    }

    fn wait_until(&self, next_read: DateTime<Utc>) -> Duration {
        let now = Utc::now();
        let mut target = next_read;
        if let Ok(state) = self.store.sender_state()
            && !state.manual_pause
        {
            let after_pause = state.paused_until.filter(|u| *u > now);
            if let Ok(Some(due)) = self.store.next_attempt_at() {
                let due = after_pause.map_or(due, |p| p.max(due));
                target = target.min(due);
            }
        }
        (target - now)
            .to_std()
            .unwrap_or(Duration::from_millis(50))
            .max(Duration::from_millis(50))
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
            Command::Shutdown => return false,
        }
        true
    }

    fn error_text(&self, error: EngineError) -> String {
        match error {
            EngineError::NotFound => "Ticket não encontrado no programa da balança.".into(),
            EngineError::Refused(text) => text,
            EngineError::Source(e) => texts::source_error(&e).into(),
            EngineError::Store(e) => {
                tracing::error!(error = %e, "local database error");
                "Erro no banco local do aplicativo.".into()
            }
        }
    }
}
