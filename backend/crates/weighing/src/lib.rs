mod application;
mod enterprise;
mod infra;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

pub use application::ports::closed_harvests::{ClosedHarvests, HarvestRef};
pub use application::ports::closed_months::ClosedMonths;
pub use application::ports::harvest_catalog::{
    HarvestCatalog, LoadBalance, MovedStock, TicketLoad,
};
pub use application::ports::membership_directory::MembershipDirectory;
pub use application::ports::note_supplies::{NoteSupplies, TicketNote};
pub use application::ports::partner_directory::PartnerDirectory;
pub use application::ports::product_catalog::{CatalogProduct, ProductCatalog};
pub use application::ports::scale_program_source::{
    MAX_MANIFEST_BYTES, SCALE_PROGRAM_SERVICE, ScaleProgramManifest, ScaleProgramSource,
};
pub use application::ports::ticket_link_directory::TicketLinkDirectory;
pub use application::queries::ticket::ExitTicketSummary;
pub use application::queries::ticket::InboundTotal;
pub use application::queries::ticket::RefusedExitSummary;
pub use application::queries::ticket::TicketSummary;
pub use application::queries::ticket::WeighedMonth;
pub use application::queries::ticket::{
    MAX_SERVICE_TICKET_PAGE, ServiceTicketCursor, ServiceTicketSearch, ServiceTicketSummary,
};
pub use application::usecases::ticket::linked_undo::LinkedUndo;
pub use enterprise::value_objects::awaiting_alert::AwaitingAlertMode;
pub use enterprise::value_objects::ticket_link::{
    TicketLink, TicketLinkDetail, TicketLinkKind, TitleRole,
};
pub use infra::database::export::export_company;
pub use infra::database::manual_exits::{ManualExit, ManualExits};
pub use infra::database::open_ticket_repository::sweep_open_tickets;
pub use infra::database::queries::{
    count_manual_tickets_awaiting_approval, find_exit_tickets, find_inbound_totals,
    find_owner_tickets, find_refused_own_stock_exits, find_service_tickets,
    find_ticket_covered_by_movement, find_tickets, find_weighed_by_month, search_service_tickets,
};
pub use infra::database::write_idempotency::sweep_write_idempotency;
pub use infra::events::subscribers;
pub use infra::http::{ApiDoc, manual_ticket_router, router, ticket_links_router};
pub use infra::jobs::{
    ScaleChangesCursor, alert_awaiting_tickets, dispatch_awaiting_alerts, repost_due_tickets,
    request_ticket_stock, resolve_scale_removals, summarize_scale_auto_reversals,
};

pub const PERMISSIONS: &[&str] = &[
    "scale:create",
    "scale:read",
    "scale:update",
    "scale:delete",
    "ticket:create",
    "ticket:read",
    "ticket:update",
    "ticket:delete",
    "participant_alias:read",
    "participant_alias:update",
    "product_alias:read",
    "product_alias:update",
    "discount_alias:read",
    "discount_alias:update",
    "manual_ticket:create",
    "manual_ticket:manage",
    "linked_ticket:manage",
];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::GrainMerchant];

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    sqlx::migrate!().run(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Permission;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;

    #[test]
    fn exports_exactly_the_permissions_the_module_doc_lists() {
        assert_eq!(
            PERMISSIONS,
            [
                "scale:create",
                "scale:read",
                "scale:update",
                "scale:delete",
                "ticket:create",
                "ticket:read",
                "ticket:update",
                "ticket:delete",
                "participant_alias:read",
                "participant_alias:update",
                "product_alias:read",
                "product_alias:update",
                "discount_alias:read",
                "discount_alias:update",
                "manual_ticket:create",
                "manual_ticket:manage",
                "linked_ticket:manage",
            ]
        );
    }

    #[test]
    fn every_exported_permission_is_valid_in_its_own_catalog() {
        for permission in PERMISSIONS {
            assert!(
                Permission::new(permission, PERMISSIONS).is_ok(),
                "{permission}"
            );
        }
    }

    #[test]
    fn serves_only_grain_merchants() {
        assert_eq!(COMPANY_KINDS, [CompanyKind::GrainMerchant]);
    }

    #[sqlx::test(migrations = false)]
    async fn migrate_keeps_its_history_in_the_weighing_schema(pool: PgPool) {
        migrate(&pool).await.unwrap();

        let table: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('weighing._sqlx_migrations')::text")
                .fetch_one(&pool)
                .await
                .unwrap();

        assert_eq!(table.as_deref(), Some("weighing._sqlx_migrations"));
    }

    async fn refused_by(
        statement: sqlx::query::Query<'_, Postgres, sqlx::postgres::PgArguments>,
        pool: &PgPool,
    ) -> String {
        match statement.execute(pool).await {
            Err(sqlx::Error::Database(error)) => error.constraint().unwrap_or("none").to_string(),
            Err(other) => panic!("expected a constraint, got {other:?}"),
            Ok(_) => "accepted".to_string(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ticket<'q>(
        scale: Uuid,
        external_id: &'q str,
        direction: &'q str,
        tare: i32,
        gross: i32,
        discount_grams: i64,
        first: &'q str,
        second: &'q str,
    ) -> sqlx::query::Query<'q, Postgres, sqlx::postgres::PgArguments> {
        sqlx::query(
            "INSERT INTO weighing.tickets
               (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
                gross_weight_kg, discount_weight_grams, first_weighing_at, second_weighing_at,
                sent_fingerprint, created_at)
             VALUES ($1, $2, $3, $4, '1', $5, $6, $7, $8, $9::timestamptz, $10::timestamptz,
                     'f', now())",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::nil())
        .bind(scale)
        .bind(external_id)
        .bind(direction)
        .bind(tare)
        .bind(gross)
        .bind(discount_grams)
        .bind(first)
        .bind(second)
    }

    #[sqlx::test(migrations = false)]
    async fn the_schema_refuses_what_the_entities_refuse(pool: PgPool) {
        migrate(&pool).await.unwrap();
        let scale = Uuid::now_v7();
        let other_scale = Uuid::now_v7();
        for (id, name) in [(scale, "Matriz"), (other_scale, "Filial")] {
            sqlx::query(
                "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
                 VALUES ($1, $2, $3, $4, now())",
            )
            .bind(id)
            .bind(Uuid::nil())
            .bind(name)
            .bind(Uuid::now_v7())
            .execute(&pool)
            .await
            .unwrap();
        }
        let (first, second) = ("2026-10-13T14:20:00-03:00", "2026-10-13T14:55:00-03:00");

        let refused = [
            ticket(scale, "1", "inbound", 0, 10, 0, first, second),
            ticket(scale, "2", "inbound", 100, 99, 0, first, second),
            ticket(scale, "3", "inbound", 100, 200, 100_001, first, second),
            ticket(scale, "4", "inbound", 100, 200, 0, second, first),
            ticket(scale, "5", "entrada", 100, 200, 0, first, second),
            ticket(scale, "6", "inbound", 100, 200, -1, first, second),
        ];
        let mut constraints = Vec::new();
        for statement in refused {
            constraints.push(refused_by(statement, &pool).await);
        }
        assert_eq!(
            constraints,
            [
                "tickets_tare_weight_kg_check",
                "tickets_discount_weight_grams_net_check",
                "tickets_discount_weight_grams_net_check",
                "tickets_weighings_check",
                "tickets_direction_check",
                "tickets_discount_weight_grams_check",
            ]
        );
        assert_eq!(
            refused_by(
                ticket(scale, "7", "inbound", 100, 200, 100_000, first, first),
                &pool
            )
            .await,
            "accepted"
        );
        assert_eq!(
            refused_by(
                ticket(scale, "7", "outbound", 100, 200, 0, first, second),
                &pool
            )
            .await,
            "tickets_external_id_key"
        );
        assert_eq!(
            refused_by(
                ticket(other_scale, "7", "outbound", 100, 200, 0, first, second),
                &pool
            )
            .await,
            "accepted"
        );
        let net: (i32, i64) = sqlx::query_as(
            "SELECT net_weight_kg, final_weight_grams FROM weighing.tickets
             WHERE scale_id = $1 AND external_id = '7'",
        )
        .bind(scale)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(net, (100, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn the_schema_ties_the_stock_state_to_its_status(pool: PgPool) {
        migrate(&pool).await.unwrap();
        let scale = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
             VALUES ($1, $2, 'Matriz', $3, now())",
        )
        .bind(scale)
        .bind(Uuid::nil())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        let (first, second) = ("2026-10-13T14:20:00-03:00", "2026-10-13T14:55:00-03:00");
        let mut ids = Vec::new();
        for index in 0..10 {
            let code = format!("T{index}");
            ticket(scale, &code, "inbound", 100, 200, 0, first, second)
                .execute(&pool)
                .await
                .unwrap();
            let id: Uuid =
                sqlx::query_scalar("SELECT id FROM weighing.tickets WHERE external_id = $1")
                    .bind(code)
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            ids.push(id);
        }
        let stock = |ticket_id: Uuid,
                     status: &'static str,
                     movement: bool,
                     rejection: Option<&'static str>| {
            sqlx::query(
                "INSERT INTO weighing.ticket_stock
                   (ticket_id, stock_status, stock_movement_id, stock_rejection)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(ticket_id)
            .bind(status)
            .bind(movement.then(Uuid::now_v7))
            .bind(rejection)
        };

        let cases = [
            (
                stock(ids[0], "posted", false, None),
                "ticket_stock_movement_check",
            ),
            (
                stock(ids[1], "requested", true, None),
                "ticket_stock_movement_check",
            ),
            (
                stock(ids[2], "reversal_requested", false, None),
                "ticket_stock_movement_check",
            ),
            (
                stock(ids[3], "rejected", false, None),
                "ticket_stock_rejection_check",
            ),
            (
                stock(ids[4], "awaiting_links", false, Some("insufficient_stock")),
                "ticket_stock_rejection_check",
            ),
            (
                stock(ids[5], "lancado", false, None),
                "ticket_stock_rejection_check",
            ),
            (
                stock(ids[6], "posted", true, Some("insufficient_stock")),
                "accepted",
            ),
            (
                stock(ids[7], "rejected", false, Some("invalid")),
                "accepted",
            ),
            (stock(ids[8], "reverted", false, None), "accepted"),
        ];
        for (statement, expected) in cases {
            assert_eq!(refused_by(statement, &pool).await, expected);
        }
        let weighed = |weight_grams: i64| {
            sqlx::query(
                "INSERT INTO weighing.ticket_stock (ticket_id, stock_status, stock_weight_grams)
                 VALUES ($1, 'requested', $2)",
            )
            .bind(ids[9])
            .bind(weight_grams)
        };
        assert_eq!(
            refused_by(weighed(0), &pool).await,
            "ticket_stock_stock_weight_grams_check"
        );
        assert_eq!(refused_by(weighed(33_442_500), &pool).await, "accepted");
    }

    #[sqlx::test(migrations = false)]
    async fn the_schema_guards_aliases_discounts_corrections_and_deletions(pool: PgPool) {
        migrate(&pool).await.unwrap();
        let scale = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
             VALUES ($1, $2, 'Matriz', $3, now())",
        )
        .bind(scale)
        .bind(Uuid::nil())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        let participant = |partner_type: &'static str,
                           code: &'static str,
                           partner: bool,
                           own_stock: bool| {
            sqlx::query(
                "INSERT INTO weighing.participant_aliases
                   (id, company_id, scale_id, partner_type, external_id, normalized_name, partner_id,
                    own_stock, created_at)
                 VALUES ($1, $2, $3, $4, $5, '', $6, $7, now())",
            )
            .bind(Uuid::now_v7())
            .bind(Uuid::nil())
            .bind(scale)
            .bind(partner_type)
            .bind(code)
            .bind(partner.then(Uuid::now_v7))
            .bind(own_stock)
        };

        let cases = [
            (
                participant("producer", "1", true, true),
                "participant_aliases_own_stock_check",
            ),
            (
                participant("driver", "2", false, true),
                "participant_aliases_own_stock_check",
            ),
            (
                participant("vizinho", "3", false, false),
                "participant_aliases_partner_type_check",
            ),
            (participant("producer", "4", false, true), "accepted"),
            (
                participant("producer", "4", false, false),
                "participant_aliases_key",
            ),
            (participant("customer", "4", false, false), "accepted"),
        ];
        for (statement, expected) in cases {
            assert_eq!(refused_by(statement, &pool).await, expected);
        }

        let ticket_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.tickets
               (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
                gross_weight_kg, first_weighing_at, second_weighing_at, sent_fingerprint, created_at)
             VALUES ($1, $2, $3, '1', '1', 'inbound', 100, 200, now(), now(), 'f', now())",
        )
        .bind(ticket_id)
        .bind(Uuid::nil())
        .bind(scale)
        .execute(&pool)
        .await
        .unwrap();
        let alias = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.discount_aliases
               (id, company_id, scale_id, external_id, normalized_name, created_at)
             VALUES ($1, $2, $3, '1', '', now())",
        )
        .bind(alias)
        .bind(Uuid::nil())
        .bind(scale)
        .execute(&pool)
        .await
        .unwrap();
        let discount = |position: i16,
                        weight: i64,
                        percentage: &'static str,
                        measured: &'static str| {
            sqlx::query(
                    "INSERT INTO weighing.ticket_discounts
                   (ticket_id, alias_id, position, measured_value, discount_percentage, weight_grams)
                 VALUES ($1, $2, $3, $4::numeric, $5::numeric, $6)",
                )
                .bind(ticket_id)
                .bind(alias)
                .bind(position)
                .bind(measured)
                .bind(percentage)
                .bind(weight)
        };
        let cases = [
            (
                discount(0, -1, "3", "18"),
                "ticket_discounts_weight_grams_check",
            ),
            (
                discount(0, 10, "101", "18"),
                "ticket_discounts_discount_percentage_check",
            ),
            (
                discount(0, 10, "3", "-1"),
                "ticket_discounts_measured_value_check",
            ),
            (
                discount(-1, 10, "3", "18"),
                "ticket_discounts_position_check",
            ),
            (discount(0, 10, "100", "999999.999"), "accepted"),
            (discount(1, 10, "3", "18"), "ticket_discounts_pkey"),
        ];
        for (statement, expected) in cases {
            assert_eq!(refused_by(statement, &pool).await, expected);
        }

        let correction = |fields: Vec<&'static str>| {
            sqlx::query(
                "INSERT INTO weighing.ticket_corrections
                   (ticket_id, corrected_at, user_id, reason, fields)
                 VALUES ($1, now(), $2, 'Placa errada', $3)",
            )
            .bind(ticket_id)
            .bind(Uuid::now_v7())
            .bind(fields)
        };
        assert_eq!(
            refused_by(correction(Vec::new()), &pool).await,
            "ticket_corrections_fields_check"
        );
        assert_eq!(
            refused_by(correction(vec!["tractor_plate"]), &pool).await,
            "accepted"
        );

        let scale_with_tickets = sqlx::query("DELETE FROM weighing.scales WHERE id = $1")
            .bind(scale)
            .execute(&pool)
            .await;
        assert!(matches!(
            scale_with_tickets,
            Err(sqlx::Error::Database(error)) if error.constraint() == Some("tickets_scale_id_fkey")
        ));
        sqlx::query("DELETE FROM weighing.tickets WHERE id = $1")
            .bind(ticket_id)
            .execute(&pool)
            .await
            .unwrap();
        let children: i64 = sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM weighing.ticket_discounts)
                  + (SELECT count(*) FROM weighing.ticket_corrections)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(children, 0);
    }
}
