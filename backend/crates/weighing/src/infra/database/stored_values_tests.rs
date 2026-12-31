use shared_kernel::events::ResidueSkipped;
use shared_kernel::value_objects::PartnerType;
use sqlx::PgPool;

use super::testing::migrate;
use crate::enterprise::entities::scale::ScaleKind;
use crate::enterprise::value_objects::awaiting_alert::{AlertReason, AlertStatus};
use crate::enterprise::value_objects::correction_source::CorrectionSource;
use crate::enterprise::value_objects::deletion_reason::DeletionReasonCode;
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::do_not_post::CoveringExitKind;
use crate::enterprise::value_objects::manual_ticket::ManualReason;
use crate::enterprise::value_objects::open_ticket::OpenTicketSituation;
use crate::enterprise::value_objects::residue::skipped_code;
use crate::enterprise::value_objects::scale_review::{
    EventActorKind, RedoStatus, RemovalEventKind, RemovalOrigin, RemovalOutcome, ScaleChangeStatus,
    ScaleRemovalStatus,
};
use crate::enterprise::value_objects::stock_status::StockStatus;

include!("../../../../shared_kernel/testing/stored_values.rs");

#[sqlx::test(migrations = false)]
async fn every_value_the_code_writes_passes_its_check(pool: PgPool) {
    migrate(&pool).await;
    let mut stored = StoredValues::new(pool);
    stored
        .column("weighing.open_tickets.direction", all!(Direction))
        .await;
    stored
        .column("weighing.open_tickets.situation", all!(OpenTicketSituation))
        .await;
    stored
        .column("weighing.ticket_alerts.reason", all!(AlertReason))
        .await;
    stored
        .column("weighing.ticket_alerts.status", all!(AlertStatus))
        .await;
    stored
        .column("weighing.ticket_corrections.source", all!(CorrectionSource))
        .await;
    stored
        .column(
            "weighing.ticket_scale_changes.status",
            all!(ScaleChangeStatus),
        )
        .await;
    stored
        .column("weighing.ticket_scale_redos.status", all!(RedoStatus))
        .await;
    stored
        .column(
            "weighing.ticket_scale_removal_events.kind",
            all!(RemovalEventKind),
        )
        .await;
    stored
        .column("weighing.ticket_scale_removals.origin", all!(RemovalOrigin))
        .await;
    stored
        .column(
            "weighing.ticket_scale_removals.outcome",
            all!(RemovalOutcome),
        )
        .await;
    stored
        .column(
            "weighing.ticket_scale_removals.reason",
            all!(DeletionReasonCode),
        )
        .await;
    stored
        .column(
            "weighing.ticket_scale_removals.status",
            all!(ScaleRemovalStatus),
        )
        .await;
    stored
        .column("weighing.ticket_stock.covered_by", all!(CoveringExitKind))
        .await;
    stored
        .column("weighing.ticket_stock.stock_status", all!(StockStatus))
        .await;
    stored
        .column("weighing.tickets.direction", all!(Direction))
        .await;
    stored
        .column(
            "weighing.manual_tickets.reason",
            variants!(ManualReason: ScaleDown, OtherScale, PaperTicket, Other(String::new()))
                .map(|value| value.code()),
        )
        .await;
    stored
        .column(
            "weighing.participant_aliases.partner_type",
            all!(PartnerType),
        )
        .await;
    stored
        .column(
            "weighing.ticket_participants.partner_type",
            all!(PartnerType),
        )
        .await;
    stored
        .column(
            "weighing.scales.kind",
            variants!(ScaleKind: Scale, Manual).map(|kind| match kind {
                ScaleKind::Scale => "scale",
                ScaleKind::Manual => "manual",
            }),
        )
        .await;
    stored
        .row(
            "weighing.ticket_stock.residue_skipped",
            variants!(ResidueSkipped: NoResidueProduct, ResidueProductUnavailable)
                .map(skipped_code),
            &[
                ("residue_movement_id", None),
                ("stock_status", Some("posted")),
            ],
        )
        .await;
    for kind in EventActorKind::ALL {
        let user = matches!(kind, EventActorKind::User).then_some("x");
        stored
            .row(
                "weighing.ticket_scale_removal_events.actor_kind",
                [kind.as_str()],
                &[("user_id", user)],
            )
            .await;
    }
    stored
        .column(
            "weighing.write_idempotency.caller_kind",
            ["user", "integration"],
        )
        .await;
    stored.assert();
}
