macro_rules! normalized_code {
    () => {
        "btrim(regexp_replace(regexp_replace(lower(normalize(external_id, NFD)),
                '[^[:alnum:][:space:]]', '', 'g'), '[[:space:]]+', ' ', 'g'))"
    };
}

/// Whether the ticket `n` may be the redo of `o`, deleted at the scale; the 48 hours around the
/// deletion are the caller's.
macro_rules! may_redo {
    () => {
        "n.scale_id = o.scale_id AND n.direction = o.direction AND n.id <> o.id
               AND (SELECT p.alias_id FROM weighing.ticket_participants p
                    WHERE p.ticket_id = n.id AND p.partner_type = 'producer')
                   IS NOT DISTINCT FROM
                   (SELECT p.alias_id FROM weighing.ticket_participants p
                    WHERE p.ticket_id = o.id AND p.partner_type = 'producer')
               AND (SELECT p.alias_id FROM weighing.ticket_products p WHERE p.ticket_id = n.id)
                   IS NOT DISTINCT FROM
                   (SELECT p.alias_id FROM weighing.ticket_products p WHERE p.ticket_id = o.id)
               AND NOT EXISTS (
                 SELECT 1 FROM weighing.ticket_scale_redos d
                 WHERE d.new_ticket_id = n.id AND d.status <> 'rejected')
               AND NOT EXISTS (
                 SELECT 1 FROM weighing.ticket_scale_redos d
                 WHERE d.old_ticket_id = o.id AND d.new_ticket_id = n.id)"
    };
}

/// The tickets `o` deleted at the scale that a person has yet to review, still in the stock, that
/// the ticket `t` may redo: the two would count the same load.
macro_rules! old_one_in_review {
    () => {
        concat!(
            " FROM weighing.tickets n
               JOIN weighing.tickets o ON o.company_id = n.company_id AND o.deleted_at IS NULL
               JOIN weighing.ticket_stock ok ON ok.ticket_id = o.id
                AND ok.stock_status IN ('requested', 'posted', 'reversal_requested')
               JOIN weighing.ticket_scale_removals r ON r.ticket_id = o.id
                AND r.status IN ('open', 'reverting', 'in_review')
               WHERE n.id = t.id
                 AND (EXISTS (
                        SELECT 1 FROM weighing.ticket_scale_redos d
                        WHERE d.old_ticket_id = o.id AND d.new_ticket_id = n.id
                          AND d.status <> 'rejected')
                      OR (NOT EXISTS (
                            SELECT 1 FROM weighing.ticket_scale_redos d
                            WHERE d.old_ticket_id = o.id AND d.status <> 'rejected')
                          AND n.created_at
                              BETWEEN coalesce(r.removed_at_scale_at, r.detected_at)
                                      - interval '48 hours'
                                  AND coalesce(r.removed_at_scale_at, r.detected_at)
                                      + interval '48 hours'
                          AND ",
            may_redo!(),
            "))"
        )
    };
}

macro_rules! no_old_one_in_review {
    () => {
        concat!(" AND NOT EXISTS (SELECT 1", old_one_in_review!(), ")")
    };
}

/// Whether the code `da` was marked as moisture when the ticket `t` arrived: marking or unmarking it
/// counts only for the tickets received afterwards, unless the person asks for the others too: then
/// the code's changes are forgotten and every ticket reads its mark.
macro_rules! moisture_on_arrival {
    () => {
        "COALESCE((
                    SELECT c.moisture_before FROM weighing.discount_moisture_changes c
                    WHERE c.alias_id = da.id AND c.changed_at > t.created_at
                    ORDER BY c.changed_at
                    LIMIT 1
                  ), da.moisture)"
    };
}

#[cfg(test)]
mod auto_reversal_tests;
pub mod company_data_repository;
pub mod discount_alias_repository;
mod do_not_post;
#[cfg(test)]
mod do_not_post_tests;
pub mod export;
pub mod field_changes;
pub mod manual_exits;
#[cfg(test)]
mod manual_ticket_tests;
mod manual_tickets;
#[cfg(test)]
mod mark_tests;
#[cfg(test)]
mod migration_tests;
#[cfg(test)]
mod note_supplies_tests;
pub mod open_ticket_repository;
pub mod participant_alias_repository;
#[cfg(test)]
mod possible_duplicate_tests;
#[cfg(test)]
mod presence_tests;
pub mod product_alias_repository;
pub mod queries;
#[cfg(test)]
mod scale_change_notified_migration_tests;
#[cfg(test)]
mod scale_change_tests;
pub mod scale_repository;
#[cfg(test)]
mod stored_values_tests;
pub mod ticket_alerts;
mod ticket_links;
pub mod ticket_repository;
pub mod write_idempotency;

use shared_kernel::{DomainError, RepositoryError};

const INBOX: &str = "weighing.inbox";
const FOREIGN_KEY_VIOLATION: &str = "23503";

fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

fn foreign_key_conflict(error: RepositoryError) -> RepositoryError {
    let constraint = match &error {
        RepositoryError::Unexpected(source) => source
            .downcast_ref::<sqlx::Error>()
            .and_then(sqlx::Error::as_database_error)
            .filter(|database| database.code().as_deref() == Some(FOREIGN_KEY_VIOLATION))
            .map(|database| database.constraint().unwrap_or("foreign_key").to_string()),
        RepositoryError::Conflict(_) | RepositoryError::PeriodClosed { .. } => None,
    };
    constraint.map_or(error, RepositoryError::Conflict)
}

fn like_pattern(text: &str) -> String {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

#[cfg(test)]
pub(crate) mod testing {
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use chrono::{DateTime, NaiveDate, Utc};
    use shared_kernel::events::{ActionPerformed, Event, EventEnvelope, InboxEntry};
    use shared_kernel::idempotency::{Attempt, Stored};
    use shared_kernel::{Caller, Page, PageRequest, RepositoryError, UseCaseError};
    use sqlx::PgPool;
    use uuid::Uuid;

    use crate::application::ports::fakes::closed_months::FakeClosedMonths;
    use crate::application::ports::fakes::note_supplies::FakeNoteSupplies;
    use crate::application::ports::note_supplies::TicketNote;
    use crate::application::repositories::traits::scale_repository::ScaleRepository;
    use crate::application::repositories::traits::ticket_repository::{
        Admission, Admit, AlertBatch, AutoReversalDigest, AwaitingScale, CapNotice, Decide,
        DueRemoval, PresenceVerdict, Recorded, RedoView, RedoWrite, ReversalCap, ScaleEvent,
        ScaleReviewSummary, StockAnswer, TicketAliases, TicketFilter, TicketKey, TicketRepository,
    };
    use crate::application::repositories::traits::ticket_repository::{
        AdmitManual, CoveringExit, DecideMark, Duplicates, ExitChoice, HeldTicket, ManualChoices,
        NearestExits, PossibleDuplicate,
    };
    use crate::application::usecases::fixtures::{World, integration};
    use crate::application::usecases::ticket::TicketSources;
    use crate::application::usecases::ticket::register::{
        RegisterTicketRequest, RegisterTicketUseCase,
    };
    use crate::enterprise::entities::scale_redo::ScaleRedo;
    use crate::enterprise::entities::scale_removal::ScaleRemoval;
    use crate::enterprise::entities::ticket::Ticket;
    use crate::enterprise::value_objects::direction::Direction;
    use crate::enterprise::value_objects::plate::Plate;
    use crate::infra::database::scale_repository::PgScaleRepository;
    use crate::infra::database::ticket_repository::PgTicketRepository;

    pub async fn migrate(pool: &PgPool) {
        let mut outbox = sqlx::migrate!("../../app/migrations");
        outbox.dangerous_set_table_name("outbox._sqlx_migrations");
        outbox.create_schema("outbox");
        outbox.run(pool).await.unwrap();
        crate::migrate(pool).await.unwrap();
    }

    pub fn open_months() -> Arc<FakeClosedMonths> {
        Arc::default()
    }

    pub fn no_supplies() -> Arc<FakeNoteSupplies> {
        Arc::default()
    }

    pub async fn outbox_types(pool: &PgPool) -> Vec<String> {
        sqlx::query_scalar("SELECT event_type FROM outbox.events ORDER BY created_at, id")
            .fetch_all(pool)
            .await
            .unwrap()
    }

    pub fn action(entity_id: Uuid) -> ActionPerformed {
        ActionPerformed::new(&Caller::system(None), "weighing.test", "test", entity_id)
    }

    pub async fn published<E: Event>(pool: &PgPool) -> Vec<E> {
        let rows: Vec<serde_json::Value> = sqlx::query_scalar(
            "SELECT payload FROM outbox.events WHERE event_type = $1 ORDER BY created_at, id",
        )
        .bind(E::TYPE)
        .fetch_all(pool)
        .await
        .unwrap();
        rows.into_iter()
            .map(|row| {
                serde_json::from_value::<EventEnvelope>(row)
                    .unwrap()
                    .decode()
                    .unwrap()
            })
            .collect()
    }

    pub async fn actions(pool: &PgPool, action: &str) -> Vec<serde_json::Value> {
        sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events
             WHERE event_type = 'ActionPerformed' AND payload->'payload'->>'action' = $1
             ORDER BY created_at, id",
        )
        .bind(action)
        .fetch_all(pool)
        .await
        .unwrap()
    }

    pub struct PgWorld {
        pub pool: PgPool,
        pub world: World,
        pub closed_months: Arc<FakeClosedMonths>,
        pub supplies: Arc<FakeNoteSupplies>,
    }

    impl PgWorld {
        pub async fn new(pool: PgPool) -> Self {
            migrate(&pool).await;
            let world = World::new();
            PgScaleRepository::new(pool.clone())
                .register(&world.scale, &action(world.scale.id()))
                .await
                .unwrap();
            Self {
                pool,
                world,
                closed_months: Arc::default(),
                supplies: Arc::default(),
            }
        }

        pub fn sources(&self) -> TicketSources {
            crate::infra::ticket_sources(
                &self.pool,
                Arc::new(self.world.partners()),
                Arc::new(self.world.products()),
                Arc::new(self.world.harvests()),
                Arc::new(self.world.memberships()),
                Arc::new(
                    crate::application::ports::fakes::closed_harvests::FakeClosedHarvests::default(
                    ),
                ),
                self.closed_months.clone(),
            )
        }

        pub fn tickets(&self) -> Arc<PgTicketRepository> {
            Arc::new(
                PgTicketRepository::new(self.pool.clone())
                    .with_note_supplies(self.supplies.clone()),
            )
        }

        pub fn company_id(&self) -> Uuid {
            self.world.company_id
        }

        pub fn request(&self) -> RegisterTicketRequest {
            self.world.request()
        }

        pub async fn import(&self, request: RegisterTicketRequest) -> Ticket {
            RegisterTicketUseCase::new(self.tickets(), self.sources())
                .handle(&integration(self.company_id(), &["ticket:create"]), request)
                .await
                .unwrap()
                .data
        }

        pub async fn link(&self) {
            sqlx::query(
                "UPDATE weighing.product_aliases SET product_id = $2
                 WHERE scale_id = $1 AND external_id = '3'",
            )
            .bind(self.world.scale.id())
            .bind(self.world.soybean)
            .execute(&self.pool)
            .await
            .unwrap();
            sqlx::query(
                "UPDATE weighing.participant_aliases SET partner_id = $2
                 WHERE scale_id = $1 AND partner_type = 'producer' AND external_id = '15'",
            )
            .bind(self.world.scale.id())
            .bind(self.world.magno)
            .execute(&self.pool)
            .await
            .unwrap();
        }

        pub async fn stored(&self, id: Uuid) -> Ticket {
            self.tickets()
                .find_any(self.company_id(), id)
                .await
                .unwrap()
                .unwrap()
        }
    }

    pub struct RacingTickets {
        inner: Arc<PgTicketRepository>,
        hook: Mutex<Option<Pin<Box<dyn Future<Output = ()> + Send>>>>,
    }

    impl RacingTickets {
        pub fn new(
            inner: Arc<PgTicketRepository>,
            rival: impl Future<Output = ()> + Send + 'static,
        ) -> Arc<Self> {
            Arc::new(Self {
                inner,
                hook: Mutex::new(Some(Box::pin(rival))),
            })
        }

        async fn rival_writes_first(&self) {
            let rival = self.hook.lock().unwrap().take();
            if let Some(rival) = rival {
                rival.await;
            }
        }
    }

    #[async_trait]
    impl TicketRepository for RacingTickets {
        async fn find_by_id(
            &self,
            company_id: Uuid,
            id: Uuid,
        ) -> Result<Option<Ticket>, RepositoryError> {
            self.inner.find_by_id(company_id, id).await
        }

        async fn find_any(
            &self,
            company_id: Uuid,
            id: Uuid,
        ) -> Result<Option<Ticket>, RepositoryError> {
            self.inner.find_any(company_id, id).await
        }

        async fn find_by_external_id(
            &self,
            company_id: Uuid,
            scale_id: Uuid,
            external_id: &str,
        ) -> Result<Option<Ticket>, RepositoryError> {
            self.inner
                .find_by_external_id(company_id, scale_id, external_id)
                .await
        }

        async fn list(
            &self,
            company_id: Uuid,
            filter: &TicketFilter,
            page: &PageRequest,
        ) -> Result<Page<Ticket>, RepositoryError> {
            self.inner.list(company_id, filter, page).await
        }

        async fn register(
            &self,
            candidates: &TicketAliases,
            admit: &Admit<'_>,
        ) -> Result<Ticket, RepositoryError> {
            self.rival_writes_first().await;
            self.inner.register(candidates, admit).await
        }

        async fn resend(
            &self,
            candidates: &TicketAliases,
            apply: &Admit<'_>,
        ) -> Result<Ticket, RepositoryError> {
            self.rival_writes_first().await;
            self.inner.resend(candidates, apply).await
        }

        async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
            self.inner.find_attempt(attempt).await
        }

        async fn register_manual(
            &self,
            choices: &ManualChoices,
            claim: Option<(&Attempt, Uuid)>,
            admit: &AdmitManual<'_>,
        ) -> Result<Ticket, RepositoryError> {
            self.rival_writes_first().await;
            self.inner.register_manual(choices, claim, admit).await
        }

        async fn manual_aliases(
            &self,
            choices: &ManualChoices,
        ) -> Result<TicketAliases, RepositoryError> {
            self.inner.manual_aliases(choices).await
        }

        async fn duplicates(
            &self,
            company_id: Uuid,
            direction: Direction,
            plate: &Plate,
            day: NaiveDate,
        ) -> Result<Duplicates, RepositoryError> {
            self.inner
                .duplicates(company_id, direction, plate, day)
                .await
        }

        async fn possible_duplicates(
            &self,
            company_id: Uuid,
            ticket_ids: &[Uuid],
        ) -> Result<Vec<PossibleDuplicate>, RepositoryError> {
            self.inner.possible_duplicates(company_id, ticket_ids).await
        }

        async fn covered_ticket(
            &self,
            company_id: Uuid,
            id: Uuid,
        ) -> Result<Option<(Uuid, String)>, RepositoryError> {
            self.inner.covered_ticket(company_id, id).await
        }

        async fn note_with_supplies(
            &self,
            company_id: Uuid,
            id: Uuid,
        ) -> Result<Option<TicketNote>, RepositoryError> {
            self.inner.note_with_supplies(company_id, id).await
        }

        async fn begin_alert_dispatch(
            &self,
            now: DateTime<Utc>,
            tried_scales: &mut Vec<Uuid>,
        ) -> Result<Option<Box<dyn AlertBatch>>, RepositoryError> {
            self.inner.begin_alert_dispatch(now, tried_scales).await
        }

        async fn covering_exits(
            &self,
            company_id: Uuid,
            product_id: Uuid,
            near: DateTime<Utc>,
        ) -> Result<NearestExits, RepositoryError> {
            self.inner
                .covering_exits(company_id, product_id, near)
                .await
        }

        async fn exits_by_ids(
            &self,
            company_id: Uuid,
            ids: &[Uuid],
        ) -> Result<Vec<CoveringExit>, RepositoryError> {
            self.inner.exits_by_ids(company_id, ids).await
        }

        async fn mark_do_not_post(
            &self,
            choice: &ExitChoice,
            decide: &DecideMark<'_>,
        ) -> Result<Ticket, UseCaseError> {
            self.rival_writes_first().await;
            self.inner.mark_do_not_post(choice, decide).await
        }

        async fn find_event(
            &self,
            company_id: Uuid,
            scale_id: Uuid,
            event_id: &str,
        ) -> Result<Option<ScaleEvent>, RepositoryError> {
            self.inner.find_event(company_id, scale_id, event_id).await
        }

        async fn record_event(
            &self,
            event: &ScaleEvent,
            ticket: Option<&Ticket>,
        ) -> Result<(), RepositoryError> {
            self.rival_writes_first().await;
            self.inner.record_event(event, ticket).await
        }

        async fn save(
            &self,
            ticket: &Ticket,
            action: &ActionPerformed,
            events: &[EventEnvelope],
        ) -> Result<Option<Ticket>, RepositoryError> {
            self.rival_writes_first().await;
            self.inner.save(ticket, action, events).await
        }

        async fn report_presence(
            &self,
            company_id: Uuid,
            scale_id: Uuid,
            external_id: &str,
            decide: &Decide<'_>,
        ) -> Result<Option<PresenceVerdict>, UseCaseError> {
            self.rival_writes_first().await;
            self.inner
                .report_presence(company_id, scale_id, external_id, decide)
                .await
        }

        async fn save_scale_removal(
            &self,
            ticket: &Ticket,
            removal: &ScaleRemoval,
            records: &[Recorded],
        ) -> Result<Option<Ticket>, RepositoryError> {
            self.rival_writes_first().await;
            self.inner
                .save_scale_removal(ticket, removal, records)
                .await
        }

        async fn save_scale_resolution(
            &self,
            ticket: &Ticket,
            removal: &ScaleRemoval,
            records: &[Recorded],
            cap_notice: Option<CapNotice>,
            reversal_cap: Option<ReversalCap>,
        ) -> Result<Option<Ticket>, RepositoryError> {
            self.rival_writes_first().await;
            self.inner
                .save_scale_resolution(ticket, removal, records, cap_notice, reversal_cap)
                .await
        }

        async fn scale_removals_due(
            &self,
            after: Option<DueRemoval>,
            limit: i64,
        ) -> Result<Vec<DueRemoval>, RepositoryError> {
            self.inner.scale_removals_due(after, limit).await
        }

        async fn save_scale_change_resolution(
            &self,
            ticket: &Ticket,
            records: &[Recorded],
            cap_notice: Option<CapNotice>,
            reversal_cap: Option<ReversalCap>,
        ) -> Result<Option<Ticket>, RepositoryError> {
            self.rival_writes_first().await;
            self.inner
                .save_scale_change_resolution(ticket, records, cap_notice, reversal_cap)
                .await
        }

        async fn scale_changes_due(
            &self,
            after: Option<DueRemoval>,
            limit: i64,
        ) -> Result<Vec<DueRemoval>, RepositoryError> {
            self.inner.scale_changes_due(after, limit).await
        }

        async fn find_redos(
            &self,
            company_id: Uuid,
            ticket_id: Uuid,
        ) -> Result<Vec<RedoView>, RepositoryError> {
            self.inner.find_redos(company_id, ticket_id).await
        }

        async fn find_open_redos(
            &self,
            company_id: Uuid,
            ticket_ids: &[Uuid],
        ) -> Result<Vec<RedoView>, RepositoryError> {
            self.inner.find_open_redos(company_id, ticket_ids).await
        }

        async fn find_redo(
            &self,
            company_id: Uuid,
            id: Uuid,
        ) -> Result<Option<ScaleRedo>, RepositoryError> {
            self.inner.find_redo(company_id, id).await
        }

        async fn save_redos(
            &self,
            company_id: Uuid,
            ticket: Option<(&Ticket, &ScaleRemoval)>,
            redos: &[RedoWrite],
            records: &[Recorded],
        ) -> Result<Option<Ticket>, RepositoryError> {
            self.rival_writes_first().await;
            self.inner
                .save_redos(company_id, ticket, redos, records)
                .await
        }

        async fn auto_reversals_between(
            &self,
            day: NaiveDate,
            from: DateTime<Utc>,
            to: DateTime<Utc>,
        ) -> Result<Vec<AutoReversalDigest>, RepositoryError> {
            self.inner.auto_reversals_between(day, from, to).await
        }

        async fn record_auto_reversal_summary(
            &self,
            scale_id: Uuid,
            day: NaiveDate,
            action: &ActionPerformed,
            event: &EventEnvelope,
        ) -> Result<bool, RepositoryError> {
            self.inner
                .record_auto_reversal_summary(scale_id, day, action, event)
                .await
        }

        async fn scale_review_summary(
            &self,
            company_id: Uuid,
            discounted_product_ids: &[Uuid],
        ) -> Result<ScaleReviewSummary, RepositoryError> {
            self.inner
                .scale_review_summary(company_id, discounted_product_ids)
                .await
        }

        async fn answer(
            &self,
            entry: &InboxEntry,
            change: Option<StockAnswer<'_>>,
        ) -> Result<bool, RepositoryError> {
            self.rival_writes_first().await;
            self.inner.answer(entry, change).await
        }

        async fn answer_reposts(
            &self,
            entry: &InboxEntry,
            reposts: &[Admission],
        ) -> Result<bool, RepositoryError> {
            self.rival_writes_first().await;
            self.inner.answer_reposts(entry, reposts).await
        }

        async fn awaiting_complete(
            &self,
            after: Option<TicketKey>,
            limit: i64,
        ) -> Result<Vec<TicketKey>, RepositoryError> {
            self.inner.awaiting_complete(after, limit).await
        }

        async fn repost_due(&self, limit: i64) -> Result<Vec<TicketKey>, RepositoryError> {
            self.inner.repost_due(limit).await
        }

        async fn clear_repost_due(
            &self,
            company_id: Uuid,
            id: Uuid,
        ) -> Result<(), RepositoryError> {
            self.inner.clear_repost_due(company_id, id).await
        }

        async fn months_awaited(&self) -> Result<Vec<(Uuid, NaiveDate)>, RepositoryError> {
            self.inner.months_awaited().await
        }

        async fn awaiting_months(
            &self,
            months: &[(Uuid, NaiveDate)],
            after: Option<&TicketKey>,
            limit: i64,
        ) -> Result<Vec<TicketKey>, RepositoryError> {
            self.inner.awaiting_months(months, after, limit).await
        }

        async fn old_ones_in_review(
            &self,
            company_id: Uuid,
            ids: &[Uuid],
        ) -> Result<Vec<HeldTicket>, RepositoryError> {
            self.inner.old_ones_in_review(company_id, ids).await
        }

        async fn awaiting_alerts(
            &self,
            arrived_before: DateTime<Utc>,
        ) -> Result<Vec<AwaitingScale>, RepositoryError> {
            self.inner.awaiting_alerts(arrived_before).await
        }

        async fn mark_alerted(
            &self,
            ticket_ids: &[Uuid],
            at: DateTime<Utc>,
            action: &ActionPerformed,
            event: &EventEnvelope,
        ) -> Result<(), RepositoryError> {
            self.rival_writes_first().await;
            self.inner.mark_alerted(ticket_ids, at, action, event).await
        }
    }
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::enterprise::value_objects::normalized_name::NormalizedName;

    #[test]
    fn a_like_pattern_escapes_its_wildcards() {
        assert_eq!(like_pattern("48%_1\\"), "%48\\%\\_1\\\\%");
    }

    #[sqlx::test(migrations = false)]
    async fn the_sql_normalization_of_a_code_equals_the_normalized_name(pool: PgPool) {
        let codes = [
            "PRD-087",
            "GRÃO-01",
            "  Magno   ANTÔNIO, Jr. ",
            "ÀÁÂÃÄÅÈÉÊËÌÍÎÏÒÓÔÕÖÙÚÛÜÝ",
            "àáâãäåèéêëìíîïòóôõöùúûüýÿ",
            "ÇçÑñ",
            "e\u{0301}",
            "José D'Ávila",
            "SOJA/GM",
            "MILHO EM GRÃO",
            "UMD.2",
            "a_b%c",
            "12.345,67",
            "Nº 5",
            "1ª",
            "A\tB",
            "A\nB",
            "A \t\n B",
            "R$ 10,00",
            "A+B=C",
            "(X)",
            "[Y]",
            "x\\y",
            "a|b",
            "a~b",
            "#1",
            "@z",
            "A–B",
            "A—B",
            "“A”",
            "A…B",
            "!",
            "--",
            "   ",
            "",
        ];

        for code in codes {
            let normalized: String = sqlx::query_scalar(concat!(
                "SELECT ",
                normalized_code!(),
                " FROM (SELECT $1::text AS external_id) AS codes"
            ))
            .bind(code)
            .fetch_one(&pool)
            .await
            .unwrap();

            assert_eq!(normalized, NormalizedName::new(code).as_str(), "{code:?}");
        }
    }
}
