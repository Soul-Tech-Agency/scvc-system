mod db;
mod mapping;
mod queries;
pub mod schema;

use std::collections::{BTreeMap, HashMap};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDateTime, Utc};
use chrono_tz::Tz;
use scale_core::{
    DEFAULT_TIME_ZONE, ScaleSource, SourceBatch, SourceCursor, SourceError, SourceRead, WindowPage,
};
use tiberius::ToSql;

pub use db::{Connection, SqlAuth};
pub use mapping::{
    MapOptions, RawDiscount, RawProduct, RawTicket, Related, is_finished, map_ticket,
};

const IN_LIST_CHUNK: usize = 500;
const AFTER_FORMAT: &str = "%Y-%m-%dT%H:%M:%S%.3f";

#[derive(Debug, Clone)]
pub struct BjConfig {
    pub connection: Connection,
    pub zone: Tz,
    pub skip_product_ids: Vec<String>,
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
        }
    }
}

#[derive(Debug, Clone)]
pub struct BjSource {
    config: BjConfig,
}

impl BjSource {
    pub fn new(config: BjConfig) -> Self {
        BjSource { config }
    }

    fn options(&self) -> MapOptions {
        MapOptions {
            zone: self.config.zone,
            skip_product_ids: self.config.skip_product_ids.clone(),
        }
    }

    fn local(&self, at: DateTime<Utc>) -> NaiveDateTime {
        at.with_timezone(&self.config.zone).naive_local()
    }

    async fn load_related(
        &self,
        session: &mut db::Session,
        tickets: &[RawTicket],
    ) -> Result<HashMap<i32, Related>, SourceError> {
        let mut related: HashMap<i32, Related> =
            tickets.iter().map(|t| (t.id, Related::default())).collect();
        let ids: Vec<i32> = tickets.iter().map(|t| t.id).collect();

        for chunk in ids.chunks(IN_LIST_CHUNK) {
            let params: Vec<&dyn ToSql> = chunk.iter().map(|v| v as &dyn ToSql).collect();
            for row in session
                .rows(&queries::products(chunk.len()), &params)
                .await?
            {
                let ticket = db::required_int(&row, "TicketId")?;
                if let Some(entry) = related.get_mut(&ticket)
                    && entry.product.is_none()
                {
                    entry.product = Some(RawProduct {
                        product_id: db::required_int(&row, "ProductId")?,
                        name: db::text(&row, "ProductName")?,
                    });
                }
            }
            for row in session
                .rows(&queries::discounts(chunk.len()), &params)
                .await?
            {
                let ticket = db::required_int(&row, "TicketId")?;
                if let (Some(entry), Some(percentage)) =
                    (related.get_mut(&ticket), db::decimal(&row, "Percentage")?)
                {
                    entry.discounts.push(RawDiscount {
                        kind: db::required_int(&row, "Kind")?,
                        percentage,
                    });
                }
            }
        }

        let mut person_ids: Vec<i32> = tickets
            .iter()
            .flat_map(|t| [t.producer_id, t.customer_id])
            .flatten()
            .collect();
        person_ids.sort_unstable();
        person_ids.dedup();
        let mut names: HashMap<i32, Option<String>> = HashMap::new();
        for chunk in person_ids.chunks(IN_LIST_CHUNK) {
            let params: Vec<&dyn ToSql> = chunk.iter().map(|v| v as &dyn ToSql).collect();
            for row in session.rows(&queries::people(chunk.len()), &params).await? {
                names.insert(
                    db::required_int(&row, "PersonId")?,
                    db::text(&row, "PersonName")?,
                );
            }
        }
        for ticket in tickets {
            if let Some(entry) = related.get_mut(&ticket.id) {
                for id in [ticket.producer_id, ticket.customer_id]
                    .into_iter()
                    .flatten()
                {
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
        tickets: &[RawTicket],
    ) -> Result<Vec<SourceRead>, SourceError> {
        let related = self.load_related(session, tickets).await?;
        let options = self.options();
        Ok(tickets
            .iter()
            .map(|t| map_ticket(t, &related[&t.id], &options))
            .collect())
    }
}

fn parse_cursor(cursor: &SourceCursor) -> Result<i32, SourceError> {
    cursor
        .as_str()
        .parse::<i32>()
        .map_err(|_| SourceError::Config("posição de leitura inválida".to_owned()))
}

fn after_token(ticket: &RawTicket, zone_second: Option<NaiveDateTime>) -> Option<String> {
    zone_second.map(|s| format!("{}|{}", s.format(AFTER_FORMAT), ticket.id))
}

fn second_weighing(ticket: &RawTicket) -> Option<NaiveDateTime> {
    if ticket.ticket_type == schema::TYPE_INBOUND {
        ticket.tare_at
    } else {
        ticket.gross_at
    }
}

fn parse_after(after: &str) -> Result<(NaiveDateTime, i32), SourceError> {
    let bad = || SourceError::Config("página de leitura inválida".to_owned());
    let (moment, id) = after.split_once('|').ok_or_else(bad)?;
    Ok((
        NaiveDateTime::parse_from_str(moment, AFTER_FORMAT).map_err(|_| bad())?,
        id.parse().map_err(|_| bad())?,
    ))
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
        let since = self.local(since);
        let lowest = session
            .rows(&queries::start_lowest_id(), &[&since])
            .await?
            .first()
            .map(|r| db::int(r, "Lowest"))
            .transpose()?
            .flatten();
        let id = match lowest {
            Some(lowest) => lowest.saturating_sub(1),
            None => session
                .rows(&queries::highest_id(), &[])
                .await?
                .first()
                .map(|r| db::int(r, "Highest"))
                .transpose()?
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
        let limit = i32::try_from(limit).unwrap_or(i32::MAX);
        let mut session = self.config.connection.open().await?;
        let mut tickets: BTreeMap<i32, RawTicket> = BTreeMap::new();
        for row in session
            .rows(&queries::tickets_after(1, 2), &[&limit, &after])
            .await?
        {
            let ticket = db::ticket_row(&row)?;
            tickets.insert(ticket.id, ticket);
        }
        let mut open_ids: Vec<i32> = open
            .iter()
            .filter_map(|v| v.parse().ok())
            .filter(|id| !tickets.contains_key(id))
            .collect();
        open_ids.sort_unstable();
        open_ids.dedup();
        for chunk in open_ids.chunks(IN_LIST_CHUNK) {
            let params: Vec<&dyn ToSql> = chunk.iter().map(|v| v as &dyn ToSql).collect();
            for row in session
                .rows(&queries::tickets_by_ids(chunk.len()), &params)
                .await?
            {
                let ticket = db::ticket_row(&row)?;
                tickets.insert(ticket.id, ticket);
            }
        }
        let next = tickets
            .keys()
            .next_back()
            .copied()
            .unwrap_or(after)
            .max(after);
        let ordered: Vec<RawTicket> = tickets.into_values().collect();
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
        let fetch = i32::try_from(limit.saturating_add(1)).unwrap_or(i32::MAX);
        let since = self.local(since);
        let mut session = self.config.connection.open().await?;
        let rows = match after {
            None => {
                session
                    .rows(&queries::window_first_page(), &[&fetch, &since])
                    .await?
            }
            Some(token) => {
                let (moment, id) = parse_after(token)?;
                session
                    .rows(
                        &queries::window_next_page(),
                        &[&fetch, &since, &moment, &id],
                    )
                    .await?
            }
        };
        let mut tickets = rows
            .iter()
            .map(db::ticket_row)
            .collect::<Result<Vec<_>, _>>()?;
        let more = tickets.len() > limit as usize;
        tickets.truncate(limit as usize);
        let next_after = if more {
            tickets
                .last()
                .and_then(|t| after_token(t, second_weighing(t)))
        } else {
            None
        };
        let items = self.map_all(&mut session, &tickets).await?;
        Ok(WindowPage { items, next_after })
    }

    async fn read_one(&self, external_id: &str) -> Result<Option<SourceRead>, SourceError> {
        let Ok(id) = external_id.parse::<i32>() else {
            return Ok(None);
        };
        let mut session = self.config.connection.open().await?;
        let rows = session.rows(&queries::tickets_by_ids(1), &[&id]).await?;
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        let ticket = db::ticket_row(row)?;
        let mut items = self.map_all(&mut session, &[ticket]).await?;
        Ok(items.pop())
    }
}
