mod changes;
mod db;
mod mapping;
mod queries;
pub mod schema;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDateTime, Utc};
use chrono_tz::Tz;
use scale_core::{
    ChangePage, DEFAULT_TIME_ZONE, ScaleSource, SourceBatch, SourceCursor, SourceError, SourceRead,
    WindowPage, texts,
};
use tiberius::{Row, ToSql};

pub use db::{Connection, SqlAuth, is_loopback};
pub use mapping::{
    Decoded, MapOptions, RawDiscount, RawProduct, RawTicket, Related, is_finished, map_ticket,
    unreadable,
};

const UNREADABLE_LOG_ROW: &str = "linha do histórico da balança em formato inesperado";
const LOG_SERIES_TOO_LONG: &str = "série do histórico da balança longa demais";
const IN_LIST_CHUNK: usize = 500;
const MAX_PAGE: u32 = 500;
const AFTER_FORMAT: &str = "%Y-%m-%dT%H:%M:%S%.9f";
/// Parsing takes any number of fraction digits, so a token written with `%.3f` by an older build still reads.
const AFTER_PARSE_FORMAT: &str = "%Y-%m-%dT%H:%M:%S%.f";

#[derive(Debug, Clone)]
pub struct BjConfig {
    pub connection: Connection,
    pub zone: Tz,
    pub skip_product_ids: Vec<String>,
    /// Tickets weighed from here on follow the scale's final weight to the gram.
    pub exact_weight_since: DateTime<Utc>,
}

impl BjConfig {
    pub fn new(connection: Connection) -> Self {
        BjConfig {
            connection,
            zone: DEFAULT_TIME_ZONE,
            skip_product_ids: schema::DEFAULT_SKIPPED_PRODUCTS
                .iter()
                .map(|v| (*v).to_owned())
                .collect(),
            exact_weight_since: DateTime::<Utc>::MAX_UTC,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BjSource {
    config: BjConfig,
    lowest: Arc<Mutex<Option<LowestCache>>>,
    /// Whether the driver and the carrier can be read, asked once per start and again after a read
    /// refused for a column.
    transport: Arc<Mutex<Option<bool>>>,
    /// When the last "rows dated in the future" warning was logged (at most one an hour).
    future_warned: Arc<Mutex<Option<Instant>>>,
    /// When the last "delete without an id" warning was logged (at most one an hour).
    null_delete_warned: Arc<Mutex<Option<Instant>>>,
}

#[derive(Debug, Clone, Copy)]
struct LowestCache {
    since: DateTime<Utc>,
    lowest: Option<i64>,
    at: Instant,
}

const FUTURE_WARN_EVERY: Duration = Duration::from_secs(3600);
const LOWEST_TTL: Duration = Duration::from_secs(300);

fn decoded_rows(rows: &[Row]) -> Vec<Decoded> {
    rows.iter()
        .filter_map(|row| {
            let decoded = db::ticket_row(row);
            if decoded.is_none() {
                tracing::warn!("linha da balança ignorada: identificador ilegível");
            }
            decoded
        })
        .collect()
}

fn decode_log_rows(rows: &[Row]) -> Result<Vec<changes::LogRow>, SourceError> {
    rows.iter()
        .map(db::log_row)
        .collect::<Result<_, _>>()
        .map_err(|()| SourceError::Query(UNREADABLE_LOG_ROW.into()))
}

fn decoded_id(decoded: &Decoded) -> i64 {
    match decoded {
        Decoded::Ticket(ticket) => ticket.id,
        Decoded::Undecodable { id } => *id,
    }
}

/// The code of an error that means "not with these columns": not allowed (230) or no such column (207).
fn column_refusal(error: &SourceError) -> Option<u32> {
    let SourceError::Query(message) = error else {
        return None;
    };
    texts::sql_code(message.raw())
        .filter(|code| [db::COLUMN_DENIED_CODE, db::COLUMN_MISSING_CODE].contains(code))
}

impl BjSource {
    pub fn new(config: BjConfig) -> Self {
        BjSource {
            config,
            lowest: Arc::new(Mutex::new(None)),
            transport: Arc::new(Mutex::new(None)),
            future_warned: Arc::new(Mutex::new(None)),
            null_delete_warned: Arc::new(Mutex::new(None)),
        }
    }

    /// True at most once an hour: the future-dated rows are read again every cycle, the warning is not.
    fn should_warn_future(&self) -> bool {
        Self::due_hourly(&self.future_warned)
    }

    fn due_hourly(slot: &Mutex<Option<Instant>>) -> bool {
        let mut last = slot.lock().unwrap_or_else(|e| e.into_inner());
        let due = last.is_none_or(|at| at.elapsed() >= FUTURE_WARN_EVERY);
        if due {
            *last = Some(Instant::now());
        }
        due
    }

    fn options(&self) -> MapOptions {
        MapOptions {
            zone: self.config.zone,
            skip_product_ids: self.config.skip_product_ids.clone(),
            exact_weight_since: self.config.exact_weight_since,
        }
    }

    fn local(&self, at: DateTime<Utc>) -> NaiveDateTime {
        at.with_timezone(&self.config.zone).naive_local()
    }

    /// A refused column means "read without them"; any other error fails the read and is asked again.
    async fn transport(&self) -> Result<bool, SourceError> {
        let known = *self.transport.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(allowed) = known {
            return Ok(allowed);
        }
        let mut session = self.config.connection.open().await?;
        let allowed = match session.rows(&queries::transport_probe(), &[]).await {
            Ok(_) => true,
            Err(error) => {
                let Some(code) = column_refusal(&error) else {
                    return Err(error);
                };
                tracing::warn!(
                    code,
                    "motorista e transportadora não lidos: o banco da balança não permite"
                );
                false
            }
        };
        *self.transport.lock().unwrap_or_else(|e| e.into_inner()) = Some(allowed);
        Ok(allowed)
    }

    /// The permission can go away while the app runs (a `REVOKE`, an older copy of the database):
    /// the read that was refused fails, and the next one asks again and goes without the two.
    fn ask_again(&self, error: SourceError) -> SourceError {
        if column_refusal(&error).is_some() {
            *self.transport.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        error
    }

    async fn load_related(
        &self,
        session: &mut db::Session,
        tickets: &[&RawTicket],
    ) -> Result<HashMap<i64, Related>, SourceError> {
        let mut related: HashMap<i64, Related> =
            tickets.iter().map(|t| (t.id, Related::default())).collect();
        let ids: Vec<i64> = tickets.iter().map(|t| t.id).collect();

        for chunk in ids.chunks(IN_LIST_CHUNK) {
            let params: Vec<&dyn ToSql> = chunk.iter().map(|v| v as &dyn ToSql).collect();
            for row in session
                .rows(&queries::products(chunk.len()), &params)
                .await?
            {
                let Some(entry) = db::any_int(&row, "TicketId")
                    .ok()
                    .flatten()
                    .and_then(|id| related.get_mut(&id))
                else {
                    continue;
                };
                match (
                    db::any_int(&row, "ProductId"),
                    db::text(&row, "ProductName"),
                ) {
                    (Ok(Some(product_id)), Ok(name)) => {
                        entry.products.push(RawProduct { product_id, name })
                    }
                    _ => entry.undecodable = true,
                }
            }
            for row in session
                .rows(&queries::discounts(chunk.len()), &params)
                .await?
            {
                let Some(entry) = db::any_int(&row, "TicketId")
                    .ok()
                    .flatten()
                    .and_then(|id| related.get_mut(&id))
                else {
                    continue;
                };
                match (db::small_int(&row, "Kind"), db::decimal(&row, "Percentage")) {
                    (Ok(Some(kind)), Ok(Some(percentage))) => {
                        entry.discounts.push(RawDiscount { kind, percentage })
                    }
                    _ => entry.undecodable = true,
                }
            }
        }

        let mut person_ids: Vec<i64> = tickets
            .iter()
            .flat_map(|t| [t.producer_id, t.customer_id, t.driver_id, t.carrier_id])
            .flatten()
            .collect();
        person_ids.sort_unstable();
        person_ids.dedup();
        let mut names: HashMap<i64, Option<String>> = HashMap::new();
        let mut unreadable_names: HashSet<i64> = HashSet::new();
        for chunk in person_ids.chunks(IN_LIST_CHUNK) {
            let params: Vec<&dyn ToSql> = chunk.iter().map(|v| v as &dyn ToSql).collect();
            for row in session.rows(&queries::people(chunk.len()), &params).await? {
                if let Ok(Some(id)) = db::any_int(&row, "PersonId") {
                    match db::text(&row, "PersonName") {
                        Ok(name) => {
                            names.insert(id, name);
                        }
                        Err(()) => {
                            unreadable_names.insert(id);
                        }
                    }
                }
            }
        }
        for ticket in tickets {
            if let Some(entry) = related.get_mut(&ticket.id) {
                for id in [ticket.producer_id, ticket.customer_id]
                    .into_iter()
                    .flatten()
                {
                    if unreadable_names.contains(&id) {
                        entry.undecodable = true;
                    }
                }
                let people = [
                    ticket.producer_id,
                    ticket.customer_id,
                    ticket.driver_id,
                    ticket.carrier_id,
                ];
                for id in people.into_iter().flatten() {
                    if let Some(name) = names.get(&id) {
                        entry.people.insert(id, name.clone());
                    }
                }
            }
        }
        Ok(related)
    }

    async fn map_all(
        &self,
        session: &mut db::Session,
        decoded: &[Decoded],
    ) -> Result<Vec<SourceRead>, SourceError> {
        let tickets: Vec<&RawTicket> = decoded
            .iter()
            .filter_map(|d| match d {
                Decoded::Ticket(ticket) => Some(ticket.as_ref()),
                Decoded::Undecodable { .. } => None,
            })
            .collect();
        let related = self.load_related(session, &tickets).await?;
        let options = self.options();
        Ok(decoded
            .iter()
            .map(|d| match d {
                Decoded::Ticket(ticket) => map_ticket(ticket, &related[&ticket.id], &options),
                Decoded::Undecodable { id } => unreadable(*id),
            })
            .collect())
    }

    async fn lowest_id_since(
        &self,
        session: &mut db::Session,
        since: DateTime<Utc>,
        refresh: bool,
    ) -> Result<Option<i64>, SourceError> {
        if !refresh
            && let Ok(guard) = self.lowest.lock()
            && let Some(cached) = *guard
            && cached.since == since
            && cached.at.elapsed() < LOWEST_TTL
        {
            return Ok(cached.lowest);
        }
        let local = self.local(since);
        let rows = session.rows(&queries::lowest_id_since(), &[&local]).await?;
        let lowest = rows
            .first()
            .and_then(|r| db::any_int(r, "Lowest").ok())
            .flatten();
        if let Ok(mut guard) = self.lowest.lock() {
            *guard = Some(LowestCache {
                since,
                lowest,
                at: Instant::now(),
            });
        }
        Ok(lowest)
    }
}

fn parse_cursor(cursor: &SourceCursor) -> Result<i64, SourceError> {
    cursor
        .as_str()
        .parse::<i64>()
        .map_err(|_| SourceError::Config("posição de leitura inválida".to_owned()))
}

pub fn after_token(second_weighing: NaiveDateTime, id: i64) -> String {
    format!("{}|{}", second_weighing.format(AFTER_FORMAT), id)
}

pub fn parse_after(after: &str) -> Result<(NaiveDateTime, i64), SourceError> {
    let bad = || SourceError::Config("página de leitura inválida".to_owned());
    let (moment, id) = after.split_once('|').ok_or_else(bad)?;
    Ok((
        NaiveDateTime::parse_from_str(moment, AFTER_PARSE_FORMAT).map_err(|_| bad())?,
        id.parse().map_err(|_| bad())?,
    ))
}

pub fn clamp_limit(limit: u32) -> u32 {
    limit.clamp(1, MAX_PAGE)
}

#[async_trait]
impl ScaleSource for BjSource {
    fn brand(&self) -> &'static str {
        "bj"
    }

    async fn check(&self) -> Result<(), SourceError> {
        let mut session = self.config.connection.open().await?;
        session.rows(&queries::probe(), &[]).await?;
        Ok(())
    }

    async fn start_cursor(&self, since: DateTime<Utc>) -> Result<SourceCursor, SourceError> {
        let mut session = self.config.connection.open().await?;
        let id = match self.lowest_id_since(&mut session, since, true).await? {
            Some(lowest) => lowest.saturating_sub(1),
            None => session
                .rows(&queries::highest_id(), &[])
                .await?
                .first()
                .and_then(|r| db::any_int(r, "Highest").ok())
                .flatten()
                .unwrap_or(0),
        };
        Ok(SourceCursor::new(id.to_string()))
    }

    async fn read_since(
        &self,
        cursor: &SourceCursor,
        open: &[String],
        limit: u32,
    ) -> Result<SourceBatch, SourceError> {
        let after = parse_cursor(cursor)?;
        let limit = i64::from(clamp_limit(limit));
        let transport = self.transport().await?;
        let mut session = self.config.connection.open().await?;
        let mut tickets: BTreeMap<i64, Decoded> = BTreeMap::new();
        let page = decoded_rows(
            &session
                .rows(&queries::tickets_after(transport), &[&limit, &after])
                .await
                .map_err(|e| self.ask_again(e))?,
        );
        let tickets_after_cursor_max = page.iter().map(decoded_id).max();
        for decoded in page {
            tickets.insert(decoded_id(&decoded), decoded);
        }
        let mut open_ids: Vec<i64> = open
            .iter()
            .filter_map(|v| v.parse().ok())
            .filter(|id| !tickets.contains_key(id))
            .collect();
        open_ids.sort_unstable();
        open_ids.dedup();
        for chunk in open_ids.chunks(IN_LIST_CHUNK) {
            let params: Vec<&dyn ToSql> = chunk.iter().map(|v| v as &dyn ToSql).collect();
            let rows = session
                .rows(&queries::tickets_by_ids(chunk.len(), transport), &params)
                .await
                .map_err(|e| self.ask_again(e))?;
            for decoded in decoded_rows(&rows) {
                tickets.insert(decoded_id(&decoded), decoded);
            }
        }
        let next = tickets_after_cursor_max.unwrap_or(after).max(after);
        let ordered: Vec<Decoded> = tickets.into_values().collect();
        let items = self.map_all(&mut session, &ordered).await?;
        Ok(SourceBatch {
            items,
            next_cursor: SourceCursor::new(next.to_string()),
        })
    }

    async fn read_window(
        &self,
        since: DateTime<Utc>,
        limit: u32,
        after: Option<&str>,
    ) -> Result<WindowPage, SourceError> {
        let limit = clamp_limit(limit) as usize;
        let fetch = i64::try_from(limit + 1).unwrap_or(i64::MAX);
        let transport = self.transport().await?;
        let mut session = self.config.connection.open().await?;
        let Some(low) = self
            .lowest_id_since(&mut session, since, after.is_none())
            .await?
        else {
            return Ok(WindowPage {
                items: Vec::new(),
                next_after: None,
            });
        };
        let since_local = self.local(since);
        let rows = match after {
            None => {
                session
                    .rows(
                        &queries::window_first_page(transport),
                        &[&fetch, &low, &since_local],
                    )
                    .await
            }
            Some(token) => {
                let (moment, id) = parse_after(token)?;
                session
                    .rows(
                        &queries::window_next_page(transport),
                        &[&fetch, &low, &since_local, &moment, &id],
                    )
                    .await
            }
        }
        .map_err(|e| self.ask_again(e))?;
        let more = rows.len() > limit;
        let page = &rows[..rows.len().min(limit)];
        let mut next_after = None;
        let mut keep = page.len();
        if more {
            let token = page.iter().enumerate().rev().find_map(|(index, row)| {
                let id = db::any_int(row, schema::TICKET_ID).ok().flatten()?;
                let at = db::moment(row, "SecondAt").ok().flatten()?;
                Some((index, after_token(at, id)))
            });
            match token {
                Some((index, token)) => {
                    keep = index + 1;
                    next_after = Some(token);
                }
                None => {
                    return Err(SourceError::Query(
                        "não foi possível paginar a leitura da balança".into(),
                    ));
                }
            }
        }
        let decoded = decoded_rows(&page[..keep]);
        let items = self.map_all(&mut session, &decoded).await?;
        Ok(WindowPage { items, next_after })
    }

    async fn count_window(&self, since: DateTime<Utc>) -> Result<Option<u64>, SourceError> {
        let mut session = self.config.connection.open().await?;
        let Some(low) = self.lowest_id_since(&mut session, since, false).await? else {
            return Ok(Some(0));
        };
        let since_local = self.local(since);
        let rows = session
            .rows(&queries::count_window(), &[&low, &since_local])
            .await?;
        let total = rows
            .first()
            .and_then(|r| r.try_get::<i64, _>("Total").ok())
            .flatten()
            .and_then(|v| u64::try_from(v).ok());
        Ok(total)
    }

    async fn transport_allowed(&self) -> Result<Option<bool>, SourceError> {
        self.transport().await.map(Some)
    }

    async fn read_one(&self, external_id: &str) -> Result<Option<SourceRead>, SourceError> {
        let Ok(id) = external_id.parse::<i64>() else {
            return Ok(None);
        };
        let transport = self.transport().await?;
        let mut session = self.config.connection.open().await?;
        let rows = session
            .rows(&queries::tickets_by_ids(1, transport), &[&id])
            .await
            .map_err(|e| self.ask_again(e))?;
        let decoded = decoded_rows(&rows);
        if decoded.is_empty() {
            return Ok(None);
        }
        let mut items = self.map_all(&mut session, &decoded).await?;
        Ok(items.pop())
    }

    async fn read_changes(
        &self,
        cursor: Option<&SourceCursor>,
        since: DateTime<Utc>,
        limit: u32,
    ) -> Result<Option<ChangePage>, SourceError> {
        // A page of one row cannot tell "more rows" from "the rest of this key" (changes.rs).
        if limit < 2 {
            return Err(SourceError::Config(
                "limite de leitura do histórico inválido".to_owned(),
            ));
        }
        let now_local = self.local(Utc::now());
        let start = changes::start(cursor, self.local(since), now_local);
        let limit = clamp_limit(limit) as usize;
        let fetch = i64::try_from(limit + 1).unwrap_or(i64::MAX);
        let mut session = self.config.connection.open().await?;
        let rows = decode_log_rows(
            &session
                .rows(
                    &queries::log_page(),
                    &[&fetch, &start.from.0, &start.from.1],
                )
                .await?,
        )?;
        let without_id = changes::deletes_without_id(&rows);
        if without_id > 0 && Self::due_hourly(&self.null_delete_warned) {
            tracing::warn!(
                rows = without_id,
                "exclusão sem identificador no histórico da balança ignorada"
            );
        }
        let page = match changes::whole_page_series(&rows, limit) {
            Some(at) => {
                let series = decode_log_rows(
                    &session
                        .rows(
                            &queries::log_series(),
                            &[&(schema::LOG_SERIES_CAP + 1), &at.0, &at.1],
                        )
                        .await?,
                )?;
                if !changes::series_fits(&series) {
                    return Err(SourceError::Query(LOG_SERIES_TOO_LONG.into()));
                }
                changes::series_page(&series, at, &start, self.config.zone, now_local)
            }
            None => changes::page(&rows, limit, &start, self.config.zone, now_local),
        };
        if page.future_rows > 0 && self.should_warn_future() {
            tracing::warn!(
                future = page.future_rows,
                "linhas do histórico da balança com data no futuro"
            );
        }
        Ok(Some(page))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn after_token_roundtrips_with_100ns_precision() {
        let at =
            NaiveDateTime::parse_from_str("2026-10-16 08:20:00.0030003", "%Y-%m-%d %H:%M:%S%.f")
                .unwrap();
        let token = after_token(at, 11);
        assert_eq!(token, "2026-10-16T08:20:00.003000300|11");
        assert_eq!(parse_after(&token).unwrap(), (at, 11));
        let old = NaiveDateTime::parse_from_str("2026-10-16 08:20:00.003", "%Y-%m-%d %H:%M:%S%.f")
            .unwrap();
        assert_eq!(
            parse_after("2026-10-16T08:20:00.003|11").unwrap(),
            (old, 11)
        );
        assert!(parse_after("garbage").is_err());
        assert!(parse_after("2026-10-16T08:20:00.000|x").is_err());
    }

    #[test]
    fn only_a_read_refused_for_a_column_asks_for_the_permission_again() {
        let source = BjSource::new(BjConfig::new(Connection {
            host: "localhost".to_owned(),
            port: None,
            instance: None,
            database: "balanca".to_owned(),
            auth: SqlAuth::Windows,
            trust_server_certificate: true,
        }));
        let known_after = |error: SourceError| {
            *source.transport.lock().unwrap() = Some(true);
            assert_eq!(source.ask_again(error.clone()), error);
            *source.transport.lock().unwrap()
        };
        let query = |text: &str| SourceError::Query(text.into());
        assert_eq!(known_after(query("permission denied (230)")), None);
        assert_eq!(known_after(query("Invalid column name (207)")), None);
        for other in [query("Invalid object name (208)"), SourceError::LockTimeout] {
            assert_eq!(known_after(other), Some(true));
        }
    }

    #[test]
    fn limits_are_clamped() {
        assert_eq!(clamp_limit(0), 1);
        assert_eq!(clamp_limit(200), 200);
        assert_eq!(clamp_limit(u32::MAX), 500);
    }

    #[test]
    fn certificate_trust_is_loopback_only() {
        for host in ["localhost", "LOCALHOST", "127.0.0.1", "::1"] {
            assert!(is_loopback(host), "{host}");
        }
        for host in ["10.0.0.5", "sql.example.com", "127.0.0.1.evil.com", ""] {
            assert!(!is_loopback(host), "{host}");
        }
    }
}
