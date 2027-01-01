mod discount_alias;
mod manual_ticket;
#[cfg(test)]
mod manual_ticket_retry_tests;
mod open_ticket;
mod participant_alias;
mod product_alias;
mod scale;
mod scale_program;
mod ticket;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post, put};
use serde::{Deserialize, Deserializer};
use sqlx::PgPool;
use utoipa::openapi::{Ref, RefOr};
use utoipa::{Modify, OpenApi};

use crate::application::ports::closed_harvests::ClosedHarvests;
use crate::application::ports::closed_months::ClosedMonths;
use crate::application::ports::harvest_catalog::HarvestCatalog;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::note_supplies::NoteSupplies;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::ports::scale_program_source::ScaleProgramSource;
use crate::application::repositories::traits::discount_alias_repository::DiscountAliasRepository;
use crate::application::repositories::traits::open_ticket_repository::OpenTicketRepository;
use crate::application::repositories::traits::participant_alias_repository::ParticipantAliasRepository;
use crate::application::repositories::traits::product_alias_repository::ProductAliasRepository;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::application::usecases::discount_alias::get::GetDiscountAliasUseCase;
use crate::application::usecases::discount_alias::list::ListDiscountAliasesUseCase;
use crate::application::usecases::discount_alias::received_tickets::ReceivedTicketsUseCase;
use crate::application::usecases::discount_alias::update::UpdateDiscountAliasUseCase;
use crate::application::usecases::open_ticket::list::ListOpenTicketsUseCase;
use crate::application::usecases::open_ticket::report::ReportOpenTicketsUseCase;
use crate::application::usecases::participant_alias::get::GetParticipantAliasUseCase;
use crate::application::usecases::participant_alias::list::ListParticipantAliasesUseCase;
use crate::application::usecases::participant_alias::update::UpdateParticipantAliasUseCase;
use crate::application::usecases::product_alias::get::GetProductAliasUseCase;
use crate::application::usecases::product_alias::list::ListProductAliasesUseCase;
use crate::application::usecases::product_alias::update::UpdateProductAliasUseCase;
use crate::application::usecases::scale::get::GetScaleUseCase;
use crate::application::usecases::scale::list::ListScalesUseCase;
use crate::application::usecases::scale::purge::PurgeScaleUseCase;
use crate::application::usecases::scale::register::RegisterScaleUseCase;
use crate::application::usecases::scale::remove::RemoveScaleUseCase;
use crate::application::usecases::scale::set_auto_reversal::SetScaleAutoReversalUseCase;
use crate::application::usecases::scale::update::UpdateScaleUseCase;
use crate::application::usecases::scale_program::get::GetScaleProgramUseCase;
use crate::application::usecases::ticket::approve_single_discount::ApproveSingleDiscountUseCase;
use crate::application::usecases::ticket::check_duplicates::CheckManualDuplicatesUseCase;
use crate::application::usecases::ticket::check_weight::CheckWeightUseCase;
use crate::application::usecases::ticket::covering_exits::ListCoveringExitsUseCase;
use crate::application::usecases::ticket::decide_manual::DecideManualTicketUseCase;
use crate::application::usecases::ticket::decide_scale_change::{
    DecideScaleChangeUseCase, ScaleChangeDecision,
};
use crate::application::usecases::ticket::get::GetTicketUseCase;
use crate::application::usecases::ticket::keep_scale_removal::KeepScaleRemovalUseCase;
use crate::application::usecases::ticket::linked_undo::LinkedUndo;
use crate::application::usecases::ticket::links::ListTicketLinksUseCase;
use crate::application::usecases::ticket::list::ListTicketsUseCase;
use crate::application::usecases::ticket::list_refused::ListRefusedTicketsUseCase;
use crate::application::usecases::ticket::mark_do_not_post::MarkDoNotPostUseCase;
use crate::application::usecases::ticket::redo::RejectScaleRedoUseCase;
use crate::application::usecases::ticket::register::RegisterTicketUseCase;
use crate::application::usecases::ticket::register_manual::RegisterManualTicketUseCase;
use crate::application::usecases::ticket::remove::RemoveTicketUseCase;
use crate::application::usecases::ticket::report_presence::ReportScalePresenceUseCase;
use crate::application::usecases::ticket::repost::RepostTicketUseCase;
use crate::application::usecases::ticket::revert::RevertTicketUseCase;
use crate::application::usecases::ticket::revert_scale_removal::RevertScaleRemovalUseCase;
use crate::application::usecases::ticket::scale_review_summary::ScaleReviewSummaryUseCase;
use crate::application::usecases::ticket::set_scale_removal_reason::SetScaleRemovalReasonUseCase;
use crate::application::usecases::ticket::undo_do_not_post::UndoDoNotPostUseCase;
use crate::application::usecases::ticket::update::UpdateTicketUseCase;
use crate::application::usecases::ticket::without_harvest::ChooseWithoutHarvestUseCase;
use crate::enterprise::value_objects::awaiting_alert::AwaitingAlertMode;
use crate::infra::database::discount_alias_repository::PgDiscountAliasRepository;
use crate::infra::database::manual_exits::ManualExits;
use crate::infra::database::open_ticket_repository::PgOpenTicketRepository;
use crate::infra::database::participant_alias_repository::PgParticipantAliasRepository;
use crate::infra::database::product_alias_repository::PgProductAliasRepository;
use crate::infra::database::scale_repository::PgScaleRepository;
use crate::infra::database::ticket_repository::PgTicketRepository;
use crate::infra::ticket_sources;

struct UseCases {
    register_scale: RegisterScaleUseCase,
    list_scales: ListScalesUseCase,
    get_scale: GetScaleUseCase,
    update_scale: UpdateScaleUseCase,
    remove_scale: RemoveScaleUseCase,
    purge_scale: PurgeScaleUseCase,
    set_scale_auto_reversal: SetScaleAutoReversalUseCase,
    get_scale_program: GetScaleProgramUseCase,
    report_open_tickets: ReportOpenTicketsUseCase,
    list_open_tickets: ListOpenTicketsUseCase,
    register_ticket: RegisterTicketUseCase,
    list_tickets: ListTicketsUseCase,
    list_refused_tickets: ListRefusedTicketsUseCase,
    get_ticket: GetTicketUseCase,
    update_ticket: UpdateTicketUseCase,
    remove_ticket: RemoveTicketUseCase,
    repost_ticket: RepostTicketUseCase,
    revert_ticket: RevertTicketUseCase,
    list_covering_exits: ListCoveringExitsUseCase,
    mark_do_not_post: MarkDoNotPostUseCase,
    undo_do_not_post: UndoDoNotPostUseCase,
    approve_single_discount: ApproveSingleDiscountUseCase,
    check_weight: CheckWeightUseCase,
    choose_without_harvest: ChooseWithoutHarvestUseCase,
    report_presence: ReportScalePresenceUseCase,
    keep_scale_removal: KeepScaleRemovalUseCase,
    revert_scale_removal: RevertScaleRemovalUseCase,
    apply_scale_change: DecideScaleChangeUseCase,
    decline_scale_change: DecideScaleChangeUseCase,
    reject_scale_redo: RejectScaleRedoUseCase,
    set_scale_removal_reason: SetScaleRemovalReasonUseCase,
    scale_review_summary: ScaleReviewSummaryUseCase,
    list_participant_aliases: ListParticipantAliasesUseCase,
    get_participant_alias: GetParticipantAliasUseCase,
    update_participant_alias: UpdateParticipantAliasUseCase,
    list_product_aliases: ListProductAliasesUseCase,
    get_product_alias: GetProductAliasUseCase,
    update_product_alias: UpdateProductAliasUseCase,
    list_discount_aliases: ListDiscountAliasesUseCase,
    get_discount_alias: GetDiscountAliasUseCase,
    discount_alias_received_tickets: ReceivedTicketsUseCase,
    update_discount_alias: UpdateDiscountAliasUseCase,
}

type WeighingState = axum::extract::State<Arc<UseCases>>;

fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

#[allow(clippy::too_many_arguments)]
pub fn router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    products: Arc<dyn ProductCatalog>,
    harvests: Arc<dyn HarvestCatalog>,
    memberships: Arc<dyn MembershipDirectory>,
    alert_mode: AwaitingAlertMode,
    scale_program: Arc<dyn ScaleProgramSource>,
    closed_harvests: Arc<dyn ClosedHarvests>,
    manual_exits: Arc<dyn ManualExits>,
    closed_months: Arc<dyn ClosedMonths>,
    note_supplies: Arc<dyn NoteSupplies>,
    linked_undo: LinkedUndo,
) -> Router {
    let sources = ticket_sources(
        &pool,
        partners.clone(),
        products.clone(),
        harvests,
        memberships.clone(),
        closed_harvests,
        closed_months,
    );
    let scales: Arc<dyn ScaleRepository> = Arc::new(PgScaleRepository::new(pool.clone()));
    let tickets: Arc<dyn TicketRepository> = Arc::new(
        PgTicketRepository::new(pool.clone())
            .with_manual_exits(manual_exits)
            .with_note_supplies(note_supplies),
    );
    let open_tickets: Arc<dyn OpenTicketRepository> =
        Arc::new(PgOpenTicketRepository::new(pool.clone()));
    let participant_aliases: Arc<dyn ParticipantAliasRepository> =
        Arc::new(PgParticipantAliasRepository::new(pool.clone()));
    let product_aliases: Arc<dyn ProductAliasRepository> =
        Arc::new(PgProductAliasRepository::new(pool.clone()));
    let discount_aliases: Arc<dyn DiscountAliasRepository> =
        Arc::new(PgDiscountAliasRepository::new(pool));

    let usecases = UseCases {
        register_scale: RegisterScaleUseCase::new(scales.clone(), memberships.clone()),
        list_scales: ListScalesUseCase::new(scales.clone(), memberships.clone()),
        get_scale: GetScaleUseCase::new(scales.clone(), memberships.clone()),
        update_scale: UpdateScaleUseCase::new(scales.clone(), memberships.clone()),
        remove_scale: RemoveScaleUseCase::new(scales.clone(), memberships.clone()),
        purge_scale: PurgeScaleUseCase::new(scales.clone(), memberships.clone()),
        set_scale_auto_reversal: SetScaleAutoReversalUseCase::new(scales.clone(), memberships),
        get_scale_program: GetScaleProgramUseCase::new(scale_program),
        report_open_tickets: ReportOpenTicketsUseCase::new(open_tickets.clone()),
        list_open_tickets: ListOpenTicketsUseCase::new(open_tickets),
        register_ticket: RegisterTicketUseCase::new(tickets.clone(), sources.clone())
            .with_alert_mode(alert_mode),
        list_tickets: ListTicketsUseCase::new(tickets.clone(), sources.clone()),
        list_refused_tickets: ListRefusedTicketsUseCase::new(tickets.clone(), sources.clone()),
        get_ticket: GetTicketUseCase::new(tickets.clone(), sources.clone()),
        update_ticket: UpdateTicketUseCase::new(tickets.clone(), sources.clone()),
        remove_ticket: RemoveTicketUseCase::new(tickets.clone(), sources.clone()),
        repost_ticket: RepostTicketUseCase::new(tickets.clone(), sources.clone()),
        revert_ticket: RevertTicketUseCase::new(
            tickets.clone(),
            sources.clone(),
            linked_undo.clone(),
        ),
        list_covering_exits: ListCoveringExitsUseCase::new(tickets.clone(), sources.clone()),
        mark_do_not_post: MarkDoNotPostUseCase::new(tickets.clone(), sources.clone()),
        undo_do_not_post: UndoDoNotPostUseCase::new(tickets.clone(), sources.clone()),
        approve_single_discount: ApproveSingleDiscountUseCase::new(
            tickets.clone(),
            sources.clone(),
        ),
        check_weight: CheckWeightUseCase::new(tickets.clone(), sources.clone()),
        choose_without_harvest: ChooseWithoutHarvestUseCase::new(tickets.clone(), sources.clone()),
        report_presence: ReportScalePresenceUseCase::new(tickets.clone(), sources.clone()),
        keep_scale_removal: KeepScaleRemovalUseCase::new(tickets.clone(), sources.clone()),
        revert_scale_removal: RevertScaleRemovalUseCase::new(
            tickets.clone(),
            sources.clone(),
            linked_undo.clone(),
        ),
        apply_scale_change: DecideScaleChangeUseCase::new(
            tickets.clone(),
            sources.clone(),
            linked_undo.clone(),
            ScaleChangeDecision::Apply,
        ),
        decline_scale_change: DecideScaleChangeUseCase::new(
            tickets.clone(),
            sources.clone(),
            linked_undo,
            ScaleChangeDecision::Decline,
        ),
        reject_scale_redo: RejectScaleRedoUseCase::new(tickets.clone(), sources.clone()),
        set_scale_removal_reason: SetScaleRemovalReasonUseCase::new(
            tickets.clone(),
            sources.clone(),
        ),
        scale_review_summary: ScaleReviewSummaryUseCase::new(tickets, sources),
        list_participant_aliases: ListParticipantAliasesUseCase::new(
            participant_aliases.clone(),
            scales.clone(),
            partners.clone(),
        ),
        get_participant_alias: GetParticipantAliasUseCase::new(
            participant_aliases.clone(),
            scales.clone(),
            partners.clone(),
        ),
        update_participant_alias: UpdateParticipantAliasUseCase::new(
            participant_aliases,
            scales.clone(),
            partners,
        ),
        list_product_aliases: ListProductAliasesUseCase::new(
            product_aliases.clone(),
            scales.clone(),
            products.clone(),
        ),
        get_product_alias: GetProductAliasUseCase::new(
            product_aliases.clone(),
            scales.clone(),
            products.clone(),
        ),
        update_product_alias: UpdateProductAliasUseCase::new(
            product_aliases,
            scales.clone(),
            products,
        ),
        list_discount_aliases: ListDiscountAliasesUseCase::new(
            discount_aliases.clone(),
            scales.clone(),
        ),
        get_discount_alias: GetDiscountAliasUseCase::new(discount_aliases.clone(), scales.clone()),
        discount_alias_received_tickets: ReceivedTicketsUseCase::new(discount_aliases.clone()),
        update_discount_alias: UpdateDiscountAliasUseCase::new(discount_aliases, scales),
    };

    Router::new()
        .route("/scales", post(scale::register).get(scale::list))
        .route(
            "/scales/{id}",
            get(scale::get).patch(scale::update).delete(scale::remove),
        )
        .route("/scales/{id}/purge", post(scale::purge))
        .route("/scales/{id}/auto-reversal", put(scale::set_auto_reversal))
        .route("/scales/{id}/open-tickets", put(open_ticket::report))
        .route("/open-tickets", get(open_ticket::list))
        .route("/scale-program", get(scale_program::get))
        .route("/tickets", post(ticket::register).get(ticket::list))
        .route("/tickets/refused", get(ticket::list_refused))
        .route(
            "/tickets/without-harvest",
            post(ticket::choose_without_harvest),
        )
        .route(
            "/tickets/{id}",
            get(ticket::get)
                .patch(ticket::update)
                .delete(ticket::remove),
        )
        .route("/tickets/{id}/purge", post(ticket::purge))
        .route("/tickets/{id}/repost", post(ticket::repost))
        .route("/tickets/{id}/revert", post(ticket::revert))
        .route("/tickets/{id}/covering-exits", get(ticket::covering_exits))
        .route("/tickets/{id}/do-not-post", post(ticket::mark_do_not_post))
        .route(
            "/tickets/{id}/do-not-post/undo",
            post(ticket::undo_do_not_post),
        )
        .route(
            "/tickets/{id}/single-discount/approve",
            post(ticket::approve_single_discount),
        )
        .route("/tickets/{id}/weight-check", post(ticket::check_weight))
        .route(
            "/tickets/{id}/scale-removal/keep",
            post(ticket::keep_scale_removal),
        )
        .route(
            "/tickets/{id}/scale-removal/revert",
            post(ticket::revert_scale_removal),
        )
        .route(
            "/tickets/{id}/scale-removal/reason",
            put(ticket::set_scale_removal_reason),
        )
        .route(
            "/tickets/{id}/scale-change/apply",
            post(ticket::apply_scale_change),
        )
        .route(
            "/tickets/{id}/scale-change/decline",
            post(ticket::decline_scale_change),
        )
        .route("/scale-redos/{id}/reject", post(ticket::reject_scale_redo))
        .route(
            "/scales/{scale_id}/tickets/{external_id}/presence",
            put(ticket::report_presence),
        )
        .route("/scale-reviews/summary", get(ticket::scale_review_summary))
        .route("/participant-aliases", get(participant_alias::list))
        .route(
            "/participant-aliases/{id}",
            get(participant_alias::get).patch(participant_alias::update),
        )
        .route("/product-aliases", get(product_alias::list))
        .route(
            "/product-aliases/{id}",
            get(product_alias::get).patch(product_alias::update),
        )
        .route("/discount-aliases", get(discount_alias::list))
        .route(
            "/discount-aliases/{id}",
            get(discount_alias::get).patch(discount_alias::update),
        )
        .route(
            "/discount-aliases/{id}/received-tickets",
            get(discount_alias::received_tickets),
        )
        .with_state(Arc::new(usecases))
}

/// The manual tickets' routes (ADR 0049): creating, checking the duplicates, approving and
/// refusing, on their own router because they need the `ClosedHarvests` port.
#[allow(clippy::too_many_arguments)]
pub fn manual_ticket_router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    products: Arc<dyn ProductCatalog>,
    harvests: Arc<dyn HarvestCatalog>,
    memberships: Arc<dyn MembershipDirectory>,
    closed_harvests: Arc<dyn ClosedHarvests>,
    closed_months: Arc<dyn ClosedMonths>,
    note_supplies: Arc<dyn NoteSupplies>,
) -> Router {
    let sources = ticket_sources(
        &pool,
        partners,
        products,
        harvests,
        memberships,
        closed_harvests,
        closed_months,
    );
    let tickets: Arc<dyn TicketRepository> =
        Arc::new(PgTicketRepository::new(pool).with_note_supplies(note_supplies));
    let usecases = manual_ticket::ManualTicketUseCases {
        register: RegisterManualTicketUseCase::new(tickets.clone(), sources.clone()),
        check_duplicates: CheckManualDuplicatesUseCase::new(tickets.clone()),
        decide: DecideManualTicketUseCase::new(tickets, sources),
    };
    Router::new()
        .route("/manual-tickets", post(manual_ticket::register))
        .route(
            "/manual-tickets/duplicate-check",
            post(manual_ticket::check_duplicates),
        )
        .route("/manual-tickets/{id}/approve", post(manual_ticket::approve))
        .route("/manual-tickets/{id}/refuse", post(manual_ticket::refuse))
        .with_state(Arc::new(usecases))
}

/// `GET /tickets/{id}/links`, on its own router because it needs the `TicketLinkDirectory` port.
pub fn ticket_links_router(pool: PgPool, linked_undo: LinkedUndo) -> Router {
    let tickets: Arc<dyn TicketRepository> = Arc::new(PgTicketRepository::new(pool));
    Router::new()
        .route("/tickets/{id}/links", get(ticket::links))
        .with_state(Arc::new(ListTicketLinksUseCase::new(tickets, linked_undo)))
}

#[derive(OpenApi)]
#[openapi(
    paths(
        scale::register,
        scale::list,
        scale::get,
        scale::update,
        scale::remove,
        scale::purge,
        scale::set_auto_reversal,
        scale_program::get,
        open_ticket::report,
        open_ticket::list,
        ticket::register,
        ticket::list,
        ticket::list_refused,
        ticket::get,
        ticket::update,
        ticket::remove,
        ticket::purge,
        ticket::repost,
        ticket::revert,
        ticket::links,
        ticket::covering_exits,
        ticket::mark_do_not_post,
        ticket::undo_do_not_post,
        ticket::approve_single_discount,
        ticket::check_weight,
        ticket::choose_without_harvest,
        ticket::report_presence,
        ticket::set_scale_removal_reason,
        ticket::keep_scale_removal,
        ticket::revert_scale_removal,
        ticket::apply_scale_change,
        ticket::decline_scale_change,
        ticket::reject_scale_redo,
        ticket::scale_review_summary,
        participant_alias::list,
        participant_alias::get,
        participant_alias::update,
        product_alias::list,
        product_alias::get,
        product_alias::update,
        discount_alias::list,
        discount_alias::get,
        discount_alias::received_tickets,
        discount_alias::update,
        manual_ticket::register,
        manual_ticket::check_duplicates,
        manual_ticket::approve,
        manual_ticket::refuse,
    ),
    components(schemas(
        manual_ticket::ManualPartnersBody,
        manual_ticket::ManualDiscountsBody,
        manual_ticket::RegisterManualTicketBody,
        manual_ticket::DuplicateCheckBody,
        manual_ticket::DuplicateMatchData,
        manual_ticket::DuplicateCheckData,
        manual_ticket::DuplicateCheckBodyData,
        manual_ticket::ApproveManualTicketBody,
        manual_ticket::RefuseManualTicketBody,
        ticket::TicketOriginData,
        ticket::ManualReasonData,
        ticket::ManualApprovalStatusData,
        ticket::ManualApprovalData,
        ticket::TicketManualData,
        shared_kernel::value_objects::PartnerType,
        scale::RegisterScaleBody,
        scale::UpdateScaleBody,
        scale::AutoReversalBody,
        scale::AutoReversalData,
        scale::ScaleData,
        scale::ScaleBody,
        scale::ScaleListBody,
        scale_program::ScaleProgramStatusData,
        scale_program::ScaleProgramData,
        scale_program::ScaleProgramBody,
        open_ticket::OpenTicketBody,
        open_ticket::ReportOpenTicketsBody,
        open_ticket::OpenTicketSituationData,
        open_ticket::OpenTicketData,
        open_ticket::OpenTicketListBody,
        ticket::DirectionData,
        ticket::StockStatusData,
        ticket::ImportedCodeBody,
        ticket::ImportedParticipantBody,
        ticket::ImportedDiscountBody,
        ticket::RegisterTicketBody,
        ticket::ParticipantChoicesBody,
        ticket::DiscountChoiceBody,
        ticket::UpdateTicketBody,
        ticket::RepostTicketBody,
        ticket::TicketPossibleDuplicateData,
        ticket::OldTicketInReviewData,
        ticket::TicketDoNotPostData,
        ticket::TicketDoNotPostExitData,
        ticket::CoveringExitKindData,
        ticket::CoveringExitListBody,
        ticket::CoveringExitData,
        ticket::CoveredTicketData,
        ticket::MarkDoNotPostBody,
        ticket::UndoDoNotPostBody,
        ticket::RevertTicketBody,
        ticket::ApproveSingleDiscountBody,
        ticket::TicketSingleDiscountData,
        ticket::TicketSingleDiscountApprovalData,
        ticket::CheckTicketWeightBody,
        ticket::TicketWeightCheckData,
        ticket::TicketWeightCheckedData,
        ticket::TicketProductData,
        ticket::TicketParticipantData,
        ticket::TicketDiscountData,
        ticket::TicketCorrectionData,
        ticket::CorrectionSourceData,
        ticket::FieldChangeData,
        ticket::ScaleChangeStatusData,
        ticket::ScaleChangeData,
        ticket::RedoStatusData,
        ticket::RedoMatchData,
        ticket::RedoRoleData,
        ticket::ScaleRedoData,
        ticket::ScaleRemovalStatusData,
        ticket::ScaleReviewReasonData,
        ticket::ScaleChangeDecisionBody,
        ticket::RemovalOriginData,
        ticket::RemovalOutcomeData,
        ticket::RemovalEventKindData,
        ticket::EventActorKindData,
        ticket::RemovalActorData,
        ticket::RemovalPersonData,
        ticket::ScaleRemovalEventData,
        ticket::DeletionReasonData,
        ticket::ScaleRemovalData,
        ticket::TicketLinkKindData,
        ticket::TitleRoleData,
        ticket::TicketLinkDetailData,
        ticket::TicketLinkData,
        ticket::TicketLinkListBody,
        ticket::PresenceBody,
        ticket::ScaleRemovalReasonBody,
        ticket::ScaleReviewSummaryData,
        ticket::ScaleReviewTicketIdsData,
        ticket::ScaleReviewSummaryBody,
        ticket::TicketNegativeBalanceData,
        ticket::NegativeBalanceOfData,
        ticket::TicketResidueData,
        ticket::ResidueSkippedData,
        ticket::TicketData,
        ticket::TicketBody,
        ticket::TicketListBody,
        ticket::BalanceHarvestData,
        ticket::RefusedTicketData,
        ticket::RefusedTicketListBody,
        participant_alias::UpdateParticipantAliasBody,
        participant_alias::ParticipantAliasData,
        participant_alias::ParticipantAliasBody,
        participant_alias::ParticipantAliasListBody,
        product_alias::UpdateProductAliasBody,
        product_alias::ProductAliasData,
        product_alias::ProductAliasBody,
        product_alias::ProductAliasListBody,
        discount_alias::UpdateDiscountAliasBody,
        discount_alias::DiscountAliasData,
        discount_alias::DiscountAliasBody,
        discount_alias::DiscountAliasListBody,
        discount_alias::ReceivedTicketsData,
        discount_alias::ReceivedTicketsBody,
    )),
    modifiers(&ActiveCompanyHeader),
    tags((name = "weighing", description = "Scales, scale tickets, their codes, and their stock"))
)]
pub struct ApiDoc;

const COMPANY_HEADER: &str = "#/components/parameters/XCompanyId";

struct ActiveCompanyHeader;

impl Modify for ActiveCompanyHeader {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        for item in openapi.paths.paths.values_mut() {
            let operations = [
                &mut item.get,
                &mut item.post,
                &mut item.put,
                &mut item.patch,
                &mut item.delete,
            ];
            for operation in operations.into_iter().flatten() {
                operation
                    .parameters
                    .get_or_insert_with(Vec::new)
                    .insert(0, RefOr::Ref(Ref::new(COMPANY_HEADER)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashSet};

    use axum::body::{Body, to_bytes};
    use axum::http::{Method, Request, StatusCode};
    use serde_json::{Value, json};
    use shared_kernel::events::{EventEnvelope, TicketStockPosted, TicketStockRequested};
    use shared_kernel::{Actor, Caller, CallerKind};
    use tower::ServiceExt;
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
    use crate::application::ports::fakes::scale_program_source::FakeScaleProgramSource;
    use crate::application::ports::fakes::ticket_link_directory::FakeTicketLinkDirectory;
    use crate::application::ports::product_catalog::CatalogProduct;
    use crate::application::ports::scale_program_source::ScaleProgramManifest;
    use crate::application::usecases::fixtures::{World, nota, nothing_linked};
    use crate::enterprise::value_objects::ticket_link::{
        TicketLink, TicketLinkDetail, TicketLinkKind,
    };
    use crate::infra::database::manual_exits::fakes::FakeManualExits;
    use crate::infra::database::testing::{migrate, published};

    enum As {
        Owner,
        Member(&'static [&'static str]),
        Key(&'static [&'static str]),
        Stranger,
    }

    struct Api {
        router: Router,
        world: World,
        user_id: Uuid,
    }

    async fn api(pool: &PgPool) -> Api {
        api_undoing(pool, nothing_linked()).await
    }

    async fn api_undoing(pool: &PgPool, linked_undo: LinkedUndo) -> Api {
        migrate(pool).await;
        let world = World::new();
        Api {
            router: router(
                pool.clone(),
                Arc::new(world.partners()),
                Arc::new(world.products()),
                Arc::new(world.harvests()),
                Arc::new(world.memberships()),
                AwaitingAlertMode::Hourly,
                Arc::new(FakeScaleProgramSource::answering(
                    ScaleProgramManifest::NotConfigured,
                )),
                Arc::new(
                    crate::application::ports::fakes::closed_harvests::FakeClosedHarvests::default(
                    ),
                ),
                Arc::new(FakeManualExits::default()),
                world.closed_months.clone(),
                crate::infra::database::testing::no_supplies(),
                linked_undo,
            )
            .merge(manual_ticket_router(
                pool.clone(),
                Arc::new(world.partners()),
                Arc::new(world.products()),
                Arc::new(world.harvests()),
                Arc::new(world.memberships()),
                Arc::new(
                    crate::application::ports::fakes::closed_harvests::FakeClosedHarvests::default(
                    ),
                ),
                world.closed_months.clone(),
                crate::infra::database::testing::no_supplies(),
            )),
            user_id: Uuid::now_v7(),
            world,
        }
    }

    async fn api_with_products(
        pool: &PgPool,
        products: impl FnOnce(&World) -> FakeProductCatalog,
    ) -> Api {
        migrate(pool).await;
        let world = World::new();
        Api {
            router: router(
                pool.clone(),
                Arc::new(world.partners()),
                Arc::new(products(&world)),
                Arc::new(world.harvests()),
                Arc::new(world.memberships()),
                AwaitingAlertMode::Hourly,
                Arc::new(FakeScaleProgramSource::answering(
                    ScaleProgramManifest::NotConfigured,
                )),
                Arc::new(
                    crate::application::ports::fakes::closed_harvests::FakeClosedHarvests::default(
                    ),
                ),
                Arc::new(FakeManualExits::default()),
                world.closed_months.clone(),
                crate::infra::database::testing::no_supplies(),
                nothing_linked(),
            ),
            user_id: Uuid::now_v7(),
            world,
        }
    }

    fn product_details(product: &Value) -> Value {
        let fields = product.as_object().unwrap();
        json!({
            "name": fields["product_name"],
            "category": fields["product_category"],
            "subcategory": fields["product_subcategory"],
            "unit": fields["product_unit"],
        })
    }

    impl Api {
        async fn call(
            &self,
            who: As,
            method: Method,
            uri: &str,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            self.call_with(who, method, uri, body, &[]).await
        }

        async fn call_with(
            &self,
            who: As,
            method: Method,
            uri: &str,
            body: Option<Value>,
            headers: &[(&str, &str)],
        ) -> (StatusCode, Value) {
            let mut builder = Request::builder()
                .method(method)
                .uri(uri)
                .header("content-type", "application/json");
            for (name, value) in headers {
                builder = builder.header(*name, *value);
            }
            let mut request = builder
                .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
                .unwrap();
            let granted = |values: &[&str]| -> BTreeSet<String> {
                values.iter().map(|value| value.to_string()).collect()
            };
            let (caller, actor) = match who {
                As::Owner => (
                    Caller::new(None, CallerKind::User(self.user_id)),
                    Actor::user(
                        None,
                        self.user_id,
                        self.world.company_id,
                        true,
                        BTreeSet::new(),
                    ),
                ),
                As::Member(permissions) => (
                    Caller::new(None, CallerKind::User(self.user_id)),
                    Actor::user(
                        None,
                        self.user_id,
                        self.world.company_id,
                        false,
                        granted(permissions),
                    ),
                ),
                As::Key(permissions) => {
                    let key_id = Uuid::now_v7();
                    (
                        Caller::new(None, CallerKind::Integration(key_id)),
                        Actor::integration(
                            None,
                            key_id,
                            self.world.company_id,
                            granted(permissions),
                        ),
                    )
                }
                As::Stranger => (
                    Caller::new(None, CallerKind::User(self.user_id)),
                    Actor::user(None, self.user_id, Uuid::now_v7(), true, BTreeSet::new()),
                ),
            };
            request.extensions_mut().insert(caller);
            request.extensions_mut().insert(actor);
            let response = self.router.clone().oneshot(request).await.unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (
                status,
                serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            )
        }

        async fn owner(
            &self,
            method: Method,
            uri: &str,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            self.call(As::Owner, method, uri, body).await
        }

        fn ticket(&self) -> Value {
            json!({
                "scale_id": self.world.scale.id(),
                "external_id": "9001",
                "scale_code": "48213",
                "direction": "inbound",
                "tare_weight_kg": 15000,
                "gross_weight_kg": 33000,
                "first_weighing_at": "2026-10-13T14:20:00-03:00",
                "second_weighing_at": "2026-10-13T14:55:00-03:00",
                "tractor_plate": "ABC-1D23",
                "trailer_plates": ["DEF4G56"],
                "product": { "external_id": "3", "name": "SOJA" },
                "participants": [
                    { "partner_type": "producer", "external_id": "15", "name": "Magno" },
                    { "partner_type": "driver", "external_id": "7", "name": "José" }
                ],
                "discounts": [
                    { "external_id": "1", "name": "Umidade", "measured_value": 18.0, "discount_percentage": "3", "weight_kg": 540 }
                ]
            })
        }

        async fn scale(&self) -> Value {
            let (status, body) = self
                .owner(
                    Method::POST,
                    "/scales",
                    Some(json!({
                        "name": "Balança da matriz",
                        "responsible_user_id": self.world.scale.responsible_user_id()
                    })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{body}");
            body["data"].clone()
        }

        async fn send(&self, scale_id: &Value, ticket: Value) -> (StatusCode, Value) {
            let mut ticket = ticket;
            ticket["scale_id"] = scale_id.clone();
            self.call(
                As::Key(&["ticket:create"]),
                Method::POST,
                "/tickets",
                Some(ticket),
            )
            .await
        }

        async fn link(&self, ticket: &Value) {
            let product = ticket["data"]["product"]["alias_id"].as_str().unwrap();
            let producer = ticket["data"]["participants"][0]["alias_id"]
                .as_str()
                .unwrap();
            let (status, body) = self
                .owner(
                    Method::PATCH,
                    &format!("/product-aliases/{product}"),
                    Some(json!({ "product_id": self.world.soybean })),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{body}");
            assert_eq!(body["data"]["product_name"], "Soja");
            let (status, body) = self
                .owner(
                    Method::PATCH,
                    &format!("/participant-aliases/{producer}"),
                    Some(json!({ "partner_id": self.world.magno })),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{body}");
            assert_eq!(body["data"]["partner_name"], "Magno Antonio da Silva");
        }
    }

    const PROGRAM_BASE: &str = "https://github.com/Lv--Ex/scvc-balanca-releases/releases";

    fn program_manifest() -> Value {
        json!({
            "schema": 1,
            "version": "1.2.0",
            "file": "scvc-balanca_1.2.0_x64-setup.exe",
            "url": "https://github.com/Lv--Ex/scvc-balanca-releases/releases/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe",
            "sha256": "2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881"
        })
    }

    async fn scale_program(
        source: Arc<FakeScaleProgramSource>,
        caller: Caller,
        actor: Option<Actor>,
    ) -> (StatusCode, Option<String>, Value) {
        let world = World::new();
        let router = router(
            PgPool::connect_lazy("postgres://localhost/unused").unwrap(),
            Arc::new(world.partners()),
            Arc::new(world.products()),
            Arc::new(world.harvests()),
            Arc::new(world.memberships()),
            AwaitingAlertMode::Hourly,
            source,
            Arc::new(
                crate::application::ports::fakes::closed_harvests::FakeClosedHarvests::default(),
            ),
            Arc::new(FakeManualExits::default()),
            world.closed_months.clone(),
            crate::infra::database::testing::no_supplies(),
            nothing_linked(),
        );
        let mut request = Request::builder()
            .method(Method::GET)
            .uri("/scale-program")
            .body(Body::empty())
            .unwrap();
        request.extensions_mut().insert(caller);
        if let Some(actor) = actor {
            request.extensions_mut().insert(actor);
        }
        let response = router.oneshot(request).await.unwrap();
        let status = response.status();
        let cache = response
            .headers()
            .get("cache-control")
            .map(|value| value.to_str().unwrap().to_string());
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            cache,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn scale_program_as(
        source: Arc<FakeScaleProgramSource>,
        owner: bool,
        permissions: &[&str],
    ) -> (StatusCode, Option<String>, Value) {
        let user_id = Uuid::now_v7();
        scale_program(
            source,
            Caller::new(None, CallerKind::User(user_id)),
            Some(Actor::user(
                None,
                user_id,
                Uuid::now_v7(),
                owner,
                permissions.iter().map(|value| value.to_string()).collect(),
            )),
        )
        .await
    }

    #[tokio::test]
    async fn the_scale_program_is_available_to_scale_read_and_never_cached() {
        let source = Arc::new(FakeScaleProgramSource::published(
            PROGRAM_BASE,
            &program_manifest().to_string(),
        ));

        let (status, cache, body) = scale_program_as(source.clone(), false, &["scale:read"]).await;

        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(cache.as_deref(), Some("no-store"));
        let mut expected = program_manifest();
        expected.as_object_mut().unwrap().remove("schema");
        expected["status"] = json!("available");
        assert_eq!(body, json!({ "data": expected }));
        assert_eq!(source.calls(), 1);
    }

    #[tokio::test]
    async fn not_configured_and_not_published_answer_200_with_only_the_status() {
        for (answer, status_text) in [
            (ScaleProgramManifest::NotConfigured, "not_configured"),
            (ScaleProgramManifest::NotPublished, "not_published"),
        ] {
            let source = Arc::new(FakeScaleProgramSource::answering(answer));

            let (status, cache, body) = scale_program_as(source, true, &[]).await;

            assert_eq!(status, StatusCode::OK, "{body}");
            assert_eq!(cache.as_deref(), Some("no-store"));
            assert_eq!(body, json!({ "data": { "status": status_text } }));
        }
    }

    #[tokio::test]
    async fn a_failing_host_or_an_invalid_manifest_answers_502_without_the_reason() {
        let mut outside = program_manifest();
        outside["url"] = json!(
            "https://evil.example.com/Lv--Ex/scvc-balanca-releases/releases/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe"
        );
        let sources = [
            FakeScaleProgramSource::failing(),
            FakeScaleProgramSource::published(PROGRAM_BASE, "not json"),
            FakeScaleProgramSource::published(PROGRAM_BASE, &outside.to_string()),
        ];
        for source in sources {
            let (status, cache, body) = scale_program_as(Arc::new(source), true, &[]).await;

            assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
            assert_eq!(cache.as_deref(), Some("no-store"));
            assert_eq!(body["error"]["code"], "gateway_error");
            let text = body.to_string();
            assert!(!text.contains("download.json"), "{text}");
            assert!(!text.contains("evil"), "{text}");
            assert!(!text.contains("host"), "{text}");
        }
    }

    #[tokio::test]
    async fn without_scale_read_the_scale_program_is_forbidden_and_the_host_is_not_called() {
        let source = Arc::new(FakeScaleProgramSource::published(
            PROGRAM_BASE,
            &program_manifest().to_string(),
        ));

        let (status, _, body) = scale_program_as(source.clone(), false, &["ticket:read"]).await;

        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        assert_eq!(body["error"]["code"], "forbidden");
        assert_eq!(source.calls(), 0);
    }

    #[tokio::test]
    async fn an_integration_key_with_scale_read_is_forbidden_the_scale_program() {
        let source = Arc::new(FakeScaleProgramSource::published(
            PROGRAM_BASE,
            &program_manifest().to_string(),
        ));
        let key_id = Uuid::now_v7();

        let (status, _, body) = scale_program(
            source.clone(),
            Caller::new(None, CallerKind::Integration(key_id)),
            Some(Actor::integration(
                None,
                key_id,
                Uuid::now_v7(),
                ["scale:read".to_string()].into(),
            )),
        )
        .await;

        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        assert_eq!(body["error"]["code"], "forbidden");
        assert_eq!(source.calls(), 0);
    }

    #[tokio::test]
    async fn the_scale_program_needs_a_session_and_an_active_company() {
        let cases = [
            (
                CallerKind::User(Uuid::now_v7()),
                StatusCode::BAD_REQUEST,
                "company_required",
            ),
            (
                CallerKind::Anonymous,
                StatusCode::UNAUTHORIZED,
                "unauthenticated",
            ),
        ];
        for (kind, expected, code) in cases {
            let source = Arc::new(FakeScaleProgramSource::published(
                PROGRAM_BASE,
                &program_manifest().to_string(),
            ));

            let (status, _, body) =
                scale_program(source.clone(), Caller::new(None, kind), None).await;

            assert_eq!(status, expected, "{body}");
            assert_eq!(body["error"]["code"], code);
            assert_eq!(source.calls(), 0);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_scale_sends_an_event_id_once_and_its_reuse_or_bad_form_is_refused(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let mut first = api.ticket();
        first["event_id"] = json!(" e-1 ");

        let (created, ticket) = api.send(&scale["id"], first.clone()).await;
        let (repeated, again) = api.send(&scale["id"], first.clone()).await;
        let mut other = first.clone();
        other["gross_weight_kg"] = json!(33100);
        let (reused, error) = api.send(&scale["id"], other).await;
        let mut blank = first;
        blank["event_id"] = json!("  ");
        let (invalid, refused) = api.send(&scale["id"], blank).await;

        assert_eq!(created, StatusCode::CREATED, "{ticket}");
        assert_eq!(repeated, StatusCode::OK, "{again}");
        assert_eq!(again["data"], ticket["data"]);
        assert_eq!(reused, StatusCode::CONFLICT);
        assert_eq!(error["error"]["code"], "event_id_reused");
        assert_eq!(
            error["error"]["message"],
            "Este evento da balança já foi recebido com outros dados."
        );
        assert_eq!(invalid, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused["error"]["field"], "event_id");
    }

    #[sqlx::test(migrations = false)]
    async fn the_scale_sends_a_ticket_that_reaches_the_stock_once_its_codes_are_linked(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let scale = api.scale().await;

        let (status, created) = api.send(&scale["id"], api.ticket()).await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        assert_eq!(created["data"]["stock_status"], "awaiting_links");
        assert_eq!(created["data"]["tractor_plate"], "ABC1D23");
        assert_eq!(created["data"]["net_weight_kg"], 18000);
        assert_eq!(created["data"]["final_weight_kg"], "17460");
        assert_eq!(created["data"]["discounts"][0]["measured_value"], "18");
        api.link(&created).await;
        crate::infra::jobs::request_ticket_stock(
            pool.clone(),
            crate::infra::database::testing::open_months(),
            crate::infra::database::testing::no_supplies(),
            None,
        )
        .await
        .unwrap();
        let id = created["data"]["id"].as_str().unwrap();

        let (status, ticket) = api
            .owner(Method::GET, &format!("/tickets/{id}"), None)
            .await;
        let (again, resent) = api.send(&scale["id"], api.ticket()).await;
        let mut other = api.ticket();
        other["gross_weight_kg"] = json!(33100);
        let (conflict, error) = api.send(&scale["id"], other).await;
        let mut plate = api.ticket();
        plate["tractor_plate"] = json!("XYZ9A87");
        let (updated, by_scale) = api.send(&scale["id"], plate).await;
        let (_, corrected) = api
            .owner(Method::GET, &format!("/tickets/{id}"), None)
            .await;
        let (_, scales) = api.owner(Method::GET, "/scales", None).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(ticket["data"]["stock_status"], "requested");
        assert_eq!(ticket["data"]["scale_name"], "Balança da matriz");
        assert_eq!(ticket["data"]["scale_responsible_name"], "Ana Souza");
        assert_eq!(ticket["data"]["product"]["product_name"], "Soja");
        assert_eq!(ticket["data"]["product"]["external_id"], "3");
        assert_eq!(
            ticket["data"]["participants"][0]["partner_name"],
            "Magno Antonio da Silva"
        );
        assert_eq!(again, StatusCode::OK);
        assert_eq!(resent["data"]["id"], ticket["data"]["id"]);
        assert_eq!(conflict, StatusCode::CONFLICT);
        assert_eq!(error["error"]["code"], "ticket_in_stock");
        assert_eq!(
            error["error"]["message"],
            "Desfaça o lançamento do ticket no estoque antes de reenviá-lo."
        );
        assert_eq!(updated, StatusCode::OK, "{by_scale}");
        assert_eq!(by_scale["data"]["tractor_plate"], "XYZ9A87");
        assert_eq!(by_scale["data"]["corrected"], true);
        let correction = &corrected["data"]["corrections"][0];
        assert_eq!(correction["user_id"], Value::Null);
        assert_eq!(correction["user_name"], Value::Null);
        assert_eq!(correction["reason"], "Corrigido pela balança");
        assert!(scales["data"][0]["last_ticket_at"].is_string());
        assert_eq!(published::<TicketStockRequested>(&pool).await.len(), 1);
    }

    /// The answers of the same resend to a key that only sends tickets and to one that also reads
    /// them.
    async fn resent_by_both(api: &Api, scale: &Value, mut ticket: Value) -> (Value, Value) {
        ticket["scale_id"] = scale["id"].clone();
        let resend = async |permissions: &'static [&'static str]| {
            let (status, answer) = api
                .call(
                    As::Key(permissions),
                    Method::POST,
                    "/tickets",
                    Some(ticket.clone()),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{answer}");
            answer["data"].clone()
        };
        (
            resend(&["ticket:create"]).await,
            resend(&["ticket:create", "ticket:read"]).await,
        )
    }

    fn assert_only_the_reader_gets(fields: &[&str], (sender, reader): &(Value, Value)) {
        for field in fields {
            assert!(sender[*field].is_null(), "{field}: {sender}");
            assert!(!reader[*field].is_null(), "{field}: {reader}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_key_that_only_sends_gets_no_name_and_nothing_people_wrote(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let mut sent = api.ticket();
        sent["gross_weight_kg"] = json!(60_000);
        let (_, created) = api.send(&scale["id"], sent.clone()).await;
        api.link(&created).await;
        let id = &created["data"]["id"];
        let (status, corrected) = api
            .owner(
                Method::PATCH,
                &format!("/tickets/{}", id.as_str().unwrap()),
                Some(json!({ "reason": "Placa digitada errada", "tractor_plate": "XYZ9A87" })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{corrected}");

        let answers = resent_by_both(&api, &scale, sent).await;

        assert_only_the_reader_gets(
            &[
                "scale_name",
                "scale_responsible_name",
                "scale_removals",
                "scale_changes",
                "single_discount",
                "weight_check",
            ],
            &answers,
        );
        let (sender, reader) = answers;
        assert_eq!(sender["id"], *id);
        assert_eq!(sender["stock_status"], reader["stock_status"]);
        assert_eq!(sender["product"]["external_id"], "3");
        assert_eq!(sender["corrected"], true);
        assert_eq!(sender["corrections"], json!([]));
        assert_eq!(reader["corrections"][0]["reason"], "Placa digitada errada");
        for pointer in [
            "/product/product_name",
            "/participants/0/name",
            "/participants/0/partner_name",
        ] {
            assert_eq!(sender.pointer(pointer), Some(&Value::Null), "{pointer}");
            assert!(reader.pointer(pointer).unwrap().is_string(), "{pointer}");
        }
    }

    /// The answers of a correction by who can't read tickets and of the next one by who can.
    async fn corrected_by_both(api: &Api, id: &str) -> (Value, Value) {
        let correct = async |permissions: &'static [&'static str], plate: &'static str| {
            let (status, answer) = api
                .call(
                    As::Member(permissions),
                    Method::PATCH,
                    &format!("/tickets/{id}"),
                    Some(json!({ "reason": "Placa digitada errada", "tractor_plate": plate })),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{answer}");
            answer["data"].clone()
        };
        (
            correct(&["ticket:update"], "XYZ9A87").await,
            correct(&["ticket:read", "ticket:update"], "XYZ9A88").await,
        )
    }

    #[sqlx::test(migrations = false)]
    async fn who_corrects_a_ticket_without_reading_it_gets_no_name_and_nothing_people_wrote(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let mut heavy = api.ticket();
        heavy["gross_weight_kg"] = json!(60_000);
        let (_, sent) = api.send(&scale["id"], heavy).await;
        api.link(&sent).await;
        let typed = manual_ticket_id(&api).await;

        let weighed = corrected_by_both(&api, sent["data"]["id"].as_str().unwrap()).await;
        let manual = corrected_by_both(&api, &typed).await;

        assert_only_the_reader_gets(
            &[
                "scale_name",
                "scale_responsible_name",
                "scale_removals",
                "scale_changes",
                "single_discount",
                "weight_check",
            ],
            &weighed,
        );
        assert!(weighed.0["participants"][0]["name"].is_null());
        assert!(weighed.1["participants"][0]["name"].is_string());
        for (writer, reader) in [&weighed, &manual] {
            assert_eq!(writer["id"], reader["id"]);
            assert_eq!(writer["tractor_plate"], "XYZ9A87");
            assert_eq!(writer["corrected"], true);
            assert_eq!(writer["corrections"], json!([]));
            assert_eq!(reader["corrections"].as_array().unwrap().len(), 2);
            for pointer in ["/product/product_name", "/participants/0/partner_name"] {
                assert_eq!(writer.pointer(pointer), Some(&Value::Null), "{pointer}");
                assert!(reader.pointer(pointer).unwrap().is_string(), "{pointer}");
            }
        }
        assert_eq!(
            manual.0["manual"],
            json!({ "number": 1, "reason": "other", "source_document": "000123" })
        );
        assert_eq!(manual.1["manual"]["approval"]["status"], "waiting");
    }

    #[sqlx::test(migrations = false)]
    async fn a_key_that_only_sends_gets_no_deletion_nor_change_at_the_scale(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        send_ticket(&api, &scale, "9001").await;
        send_ticket(&api, &scale, "9002").await;
        put_presence(&api, &scale, "9001", presence(false, 30)).await;
        let mut second = api.ticket();
        second["external_id"] = json!("9002");
        let mut swap = second.clone();
        swap["third_party"] = json!(true);
        let (status, held) = api.send(&scale["id"], swap).await;
        assert_eq!(status, StatusCode::CONFLICT, "{held}");

        let deleted = resent_by_both(&api, &scale, api.ticket()).await;
        let changed = resent_by_both(&api, &scale, second).await;

        assert_only_the_reader_gets(&["scale_removal"], &deleted);
        assert_only_the_reader_gets(&["scale_change"], &changed);
    }

    #[sqlx::test(migrations = false)]
    async fn a_ticket_with_blank_names_codes_and_odd_plates_is_never_refused(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let mut ticket = api.ticket();
        ticket["tractor_plate"] = json!("abc.1234");
        ticket["trailer_plates"] = json!([" - ", "def/4g56"]);
        ticket["product"] = json!({ "external_id": "3" });
        ticket["participants"] = json!([
            { "partner_type": "producer", "external_id": "15", "name": null },
            { "partner_type": "driver", "name": "José" }
        ]);
        ticket["discounts"] = json!([
            { "external_id": "1", "weight_kg": 540 },
            { "name": "Impureza", "weight_kg": 100 }
        ]);

        let (status, created) = api.send(&scale["id"], ticket).await;

        assert_eq!(status, StatusCode::CREATED, "{created}");
        let uri = format!("/tickets/{}", created["data"]["id"].as_str().unwrap());
        let (_, shown) = api.owner(Method::GET, &uri, None).await;
        let data = &shown["data"];
        assert_eq!(data["tractor_plate"], "ABC1234");
        assert_eq!(data["trailer_plates"], json!(["DEF4G56"]));
        assert!(data["product"]["name"].is_null());
        assert_eq!(data["product"]["external_id"], "3");
        assert_eq!(data["participants"].as_array().unwrap().len(), 1);
        assert!(data["participants"][0]["name"].is_null());
        assert_eq!(data["participants"][0]["external_id"], "15");
        assert_eq!(data["discounts"].as_array().unwrap().len(), 1);
        assert!(data["discounts"][0]["name"].is_null());
        assert_eq!(data["final_weight_kg"], "17460");
    }

    #[sqlx::test(migrations = false)]
    async fn a_user_corrects_a_ticket_with_a_reason_and_the_list_marks_it(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let (_, created) = api.send(&scale["id"], api.ticket()).await;
        let id = created["data"]["id"].as_str().unwrap();
        let uri = format!("/tickets/{id}");

        let (corrected, body) = api
            .call(
                As::Member(&["ticket:read", "ticket:update"]),
                Method::PATCH,
                &uri,
                Some(json!({ "reason": "Placa digitada errada", "tractor_plate": "XYZ9A87" })),
            )
            .await;
        let (missing, no_reason) = api
            .owner(Method::PATCH, &uri, Some(json!({ "tractor_plate": null })))
            .await;
        let (unchanged, same) = api
            .owner(
                Method::PATCH,
                &uri,
                Some(json!({ "reason": "Nada", "tractor_plate": "XYZ9A87" })),
            )
            .await;
        let (unknown, _) = api
            .owner(
                Method::PATCH,
                &uri,
                Some(json!({ "reason": "Trocar", "external_id": "1" })),
            )
            .await;
        let (key, _) = api
            .call(
                As::Key(&["ticket:update"]),
                Method::PATCH,
                &uri,
                Some(json!({ "reason": "Pela chave", "tractor_plate": null })),
            )
            .await;
        let (_, marked) = api
            .owner(Method::GET, "/tickets?corrected=true", None)
            .await;
        let (_, unmarked) = api
            .owner(Method::GET, "/tickets?corrected=false", None)
            .await;

        assert_eq!(corrected, StatusCode::OK, "{body}");
        assert_eq!(body["data"]["corrected"], true);
        assert_eq!(
            body["data"]["corrections"][0]["fields"],
            json!(["tractor_plate"])
        );
        assert_eq!(
            body["data"]["corrections"][0]["reason"],
            "Placa digitada errada"
        );
        assert_eq!(missing, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(no_reason["error"]["field"], "reason");
        assert_eq!(unchanged, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(same["error"]["code"], "ticket_unchanged");
        assert_eq!(unknown, StatusCode::BAD_REQUEST);
        assert_eq!(key, StatusCode::FORBIDDEN);
        assert_eq!(marked["meta"]["total"], 1);
        assert_eq!(unmarked["meta"]["total"], 0);
    }

    #[sqlx::test(migrations = false)]
    async fn deciding_a_scale_change_asks_for_a_reason_before_anything(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let (_, created) = api.send(&scale["id"], api.ticket()).await;
        let id = created["data"]["id"].as_str().unwrap();

        for decision in ["apply", "decline"] {
            let route = format!("/tickets/{id}/scale-change/{decision}");
            let (missing, no_reason) = api.owner(Method::POST, &route, Some(json!({}))).await;
            let (unknown, _) = api
                .owner(Method::POST, &route, Some(json!({ "note": "x" })))
                .await;
            let (nothing, no_change) = api
                .owner(
                    Method::POST,
                    &route,
                    Some(json!({ "reason": "Conferido no papel" })),
                )
                .await;

            assert_eq!(missing, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(no_reason["error"]["field"], "reason");
            assert_eq!(unknown, StatusCode::BAD_REQUEST);
            assert_eq!(nothing, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(no_change["error"]["code"], "scale_change_not_in_review");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_third_party_weighing_stays_out_of_the_stock_until_a_user_unmarks_it(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let (_, first) = api.send(&scale["id"], api.ticket()).await;
        api.link(&first).await;
        let mut avulsa = api.ticket();
        avulsa["external_id"] = json!("9002");
        avulsa["third_party"] = json!(true);

        let (status, created) = api.send(&scale["id"], avulsa).await;
        let id = created["data"]["id"].as_str().unwrap();
        let (_, listed) = api
            .owner(Method::GET, "/tickets?third_party=true", None)
            .await;
        let (_, unmarked) = api
            .owner(
                Method::PATCH,
                &format!("/tickets/{id}"),
                Some(json!({ "reason": "Não era avulsa", "third_party": false })),
            )
            .await;

        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(created["data"]["third_party"], true);
        assert_eq!(created["data"]["stock_status"], "skipped");
        assert_eq!(listed["meta"]["total"], 1);
        assert_eq!(listed["data"][0]["id"], created["data"]["id"]);
        assert_eq!(unmarked["data"]["stock_status"], "requested");
        let requested = published::<TicketStockRequested>(&pool).await;
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0].ticket_id.to_string(), id);
    }

    #[sqlx::test(migrations = false)]
    async fn the_bill_that_kept_a_ticket_in_the_stock_needs_the_bills_permission(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let (_, sent) = api.send(&scale["id"], api.ticket()).await;
        let uri = format!("/tickets/{}", sent["data"]["id"].as_str().unwrap());
        let title_id = Uuid::now_v7();
        sqlx::query(
            "UPDATE weighing.ticket_stock
             SET stock_status = 'posted', stock_movement_id = $1, stock_weight_grams = 17460000,
                 stock_rejection = 'title_has_settlements', stock_rejection_title_id = $1",
        )
        .bind(title_id)
        .execute(&pool)
        .await
        .unwrap();

        for (who, shown) in [
            (As::Member(&["ticket:read"]), json!(null)),
            (As::Member(&["ticket:read", "title:read"]), json!(title_id)),
            (As::Owner, json!(title_id)),
        ] {
            let (status, read) = api.call(who, Method::GET, &uri, None).await;
            assert_eq!(status, StatusCode::OK, "{read}");
            assert_eq!(read["data"]["stock_rejection"], "title_has_settlements");
            assert_eq!(read["data"]["stock_rejection_title_id"], shown);
        }
        let (_, listed) = api
            .call(As::Member(&["ticket:read"]), Method::GET, "/tickets", None)
            .await;
        assert!(listed["data"][0]["stock_rejection_title_id"].is_null());
    }

    #[sqlx::test(migrations = false)]
    async fn a_single_discount_is_shown_filtered_and_approved_only_by_a_person(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let (_, sent) = api.send(&scale["id"], api.ticket()).await;
        let uri = format!("/tickets/{}", sent["data"]["id"].as_str().unwrap());
        let approve = format!("{uri}/single-discount/approve");
        let waiting = "/tickets?single_discount_waiting=true";
        let reason = json!({ "reason": "Só umidade mesmo" });

        let (_, before) = api.owner(Method::GET, waiting, None).await;
        let (key, _) = api
            .call(
                As::Key(&["ticket:update"]),
                Method::POST,
                &approve,
                Some(reason.clone()),
            )
            .await;
        let (empty, _) = api.owner(Method::POST, &approve, Some(json!({}))).await;
        let (status, approved) = api
            .owner(Method::POST, &approve, Some(reason.clone()))
            .await;
        let (_, read) = api.owner(Method::GET, &uri, None).await;
        let (_, after) = api.owner(Method::GET, waiting, None).await;
        let (_, others) = api
            .owner(Method::GET, "/tickets?single_discount_waiting=false", None)
            .await;
        let (again, body) = api.owner(Method::POST, &approve, Some(reason)).await;

        assert_eq!(before["meta"]["total"], 1);
        assert_eq!(
            before["data"][0]["single_discount"],
            json!({ "approval": null })
        );
        assert_eq!(key, StatusCode::FORBIDDEN);
        assert_eq!(empty, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(status, StatusCode::OK, "{approved}");
        assert_eq!(
            approved["data"]["stock_status"],
            sent["data"]["stock_status"]
        );
        let approval = &read["data"]["single_discount"]["approval"];
        assert_eq!(approval["reason"], "Só umidade mesmo");
        assert!(approval["user_id"].is_string());
        assert_eq!(after["meta"]["total"], 0);
        assert_eq!(others["meta"]["total"], 1);
        assert_eq!(again, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "single_discount_not_waiting");
    }

    #[sqlx::test(migrations = false)]
    async fn an_entry_of_soybean_without_discount_is_shown_filtered_and_approved(pool: PgPool) {
        let api = api(&pool).await;
        let waiting = "/tickets?single_discount_waiting=true";
        let id = manual_ticket_id(&api).await;
        let mut exit = manual_body(&api);
        exit["direction"] = json!("outbound");
        exit["tractor_plate"] = json!("XYZ9A87");
        let (status, sent) = api.owner(Method::POST, "/manual-tickets", Some(exit)).await;
        assert_eq!(status, StatusCode::CREATED, "{sent}");
        assert!(sent["data"]["single_discount"].is_null());

        let (_, before) = api.owner(Method::GET, waiting, None).await;
        assert_eq!(before["meta"]["total"], 1, "{before}");
        assert_eq!(before["data"][0]["id"], id);
        assert_eq!(
            before["data"][0]["single_discount"],
            json!({ "approval": null })
        );
        let (_, counted) = api.owner(Method::GET, "/scale-reviews/summary", None).await;
        assert_eq!(counted["data"]["single_discounts"], 1);
        assert_eq!(
            counted["data"]["ticket_ids"]["single_discounts"],
            json!([id])
        );

        let (status, approved) = api
            .owner(
                Method::POST,
                &format!("/tickets/{id}/single-discount/approve"),
                Some(json!({ "reason": "Grão seco e limpo" })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{approved}");
        assert_eq!(
            approved["data"]["single_discount"]["approval"]["reason"],
            "Grão seco e limpo"
        );
        let (_, after) = api.owner(Method::GET, waiting, None).await;
        assert_eq!(after["meta"]["total"], 0);
        let (_, counted) = api.owner(Method::GET, "/scale-reviews/summary", None).await;
        assert_eq!(counted["data"]["single_discounts"], 0);
        assert_eq!(counted["data"]["ticket_ids"]["single_discounts"], json!([]));
        let (_, others) = api
            .owner(Method::GET, "/tickets?single_discount_waiting=false", None)
            .await;
        assert_eq!(others["meta"]["total"], 2);
    }

    #[sqlx::test(migrations = false)]
    async fn a_heavy_ticket_enters_is_listed_and_leaves_the_list_when_a_person_checks_it(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let mut heavy = api.ticket();
        heavy["gross_weight_kg"] = json!(120000);
        let (status, sent) = api.send(&scale["id"], heavy).await;
        assert!(status.is_success(), "{sent}");
        let uri = format!("/tickets/{}", sent["data"]["id"].as_str().unwrap());
        let check = format!("{uri}/weight-check");
        let waiting = "/tickets?weight_check_waiting=true";
        let seen = json!({ "gross_weight_kg": 120000 });

        let (_, before) = api.owner(Method::GET, waiting, None).await;
        let (key, _) = api
            .call(
                As::Key(&["ticket:update"]),
                Method::POST,
                &check,
                Some(seen.clone()),
            )
            .await;
        let (_, other) = api
            .owner(
                Method::POST,
                &check,
                Some(json!({ "gross_weight_kg": 12000 })),
            )
            .await;
        let (status, checked) = api.owner(Method::POST, &check, Some(seen.clone())).await;
        let (_, read) = api.owner(Method::GET, &uri, None).await;
        let (_, after) = api.owner(Method::GET, waiting, None).await;
        let (_, others) = api
            .owner(Method::GET, "/tickets?weight_check_waiting=false", None)
            .await;
        let (again, body) = api.owner(Method::POST, &check, Some(seen)).await;

        assert_eq!(before["meta"]["total"], 1);
        assert_eq!(
            before["data"][0]["weight_check"],
            json!({ "checked": null })
        );
        assert_eq!(key, StatusCode::FORBIDDEN);
        assert_eq!(other["error"]["code"], "weight_changed");
        assert_eq!(status, StatusCode::OK, "{checked}");
        assert_eq!(
            checked["data"]["stock_status"],
            sent["data"]["stock_status"]
        );
        assert!(read["data"]["weight_check"]["checked"]["user_id"].is_string());
        assert_eq!(after["meta"]["total"], 0);
        assert_eq!(others["meta"]["total"], 1);
        assert_eq!(again, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "weight_check_not_waiting");
    }

    #[sqlx::test(migrations = false)]
    async fn sem_safra_is_shown_only_when_chosen_and_the_choice_waits_for_the_stock(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let (_, sent) = api.send(&scale["id"], api.ticket()).await;
        let uri = format!("/tickets/{}", sent["data"]["id"].as_str().unwrap());
        let choose = "/tickets/without-harvest";
        let body = json!({ "ticket_ids": [sent["data"]["id"]], "without_harvest": true });

        let (key, _) = api
            .call(
                As::Key(&["ticket:update"]),
                Method::POST,
                choose,
                Some(body.clone()),
            )
            .await;
        let (status, refused) = api.owner(Method::POST, choose, Some(body)).await;
        let (_, before) = api.owner(Method::GET, &uri, None).await;
        sqlx::query("UPDATE weighing.ticket_stock SET without_harvest = true")
            .execute(&pool)
            .await
            .unwrap();
        let (_, chosen) = api.owner(Method::GET, &uri, None).await;

        assert_eq!(key, StatusCode::FORBIDDEN);
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(refused["error"]["code"], "without_harvest_unavailable");
        assert_eq!(before["data"].get("without_harvest"), None);
        assert_eq!(chosen["data"]["without_harvest"], true);
    }

    #[sqlx::test(migrations = false)]
    async fn a_possible_duplicate_is_shown_filtered_and_posted_only_by_a_person(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let (_, first) = api.send(&scale["id"], api.ticket()).await;
        api.link(&first).await;
        sqlx::query(
            "UPDATE weighing.ticket_stock
             SET stock_status = 'skipped', not_posted_at = now(), not_posted_by_user_id = $1,
                 not_posted_reason = 'Venda digitada', covered_by = 'movement', covered_by_id = $1",
        )
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        let mut second = api.ticket();
        second["external_id"] = json!("9002");
        second["scale_code"] = json!("1240");
        let (_, sent) = api.send(&scale["id"], second).await;
        let uri = format!("/tickets/{}", sent["data"]["id"].as_str().unwrap());
        let repost = format!("{uri}/repost");
        let warning = json!([{
            "ticket_id": first["data"]["id"],
            "scale_code": "48213",
            "do_not_post": true,
            "removed_at_scale": false
        }]);

        let (_, read) = api.owner(Method::GET, &uri, None).await;
        let (_, listed) = api
            .owner(Method::GET, "/tickets?possible_duplicate=true", None)
            .await;
        let (refused, body) = api.owner(Method::POST, &repost, Some(json!({}))).await;
        let confirmed = json!({ "post_anyway": true });
        let (key, _) = api
            .call(
                As::Key(&["ticket:update"]),
                Method::POST,
                &repost,
                Some(confirmed.clone()),
            )
            .await;
        let (posted, answer) = api.owner(Method::POST, &repost, Some(confirmed)).await;
        let (_, after) = api.owner(Method::GET, &uri, None).await;

        assert_eq!(sent["data"]["stock_status"], "rejected");
        assert_eq!(sent["data"]["stock_rejection"], "possible_duplicate");
        assert_eq!(read["data"]["possible_duplicates"], warning);
        assert_eq!(listed["meta"]["total"], 1);
        assert_eq!(listed["data"][0]["possible_duplicates"], warning);
        assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "possible_duplicate");
        assert_eq!(key, StatusCode::FORBIDDEN);
        assert_eq!(posted, StatusCode::OK);
        assert_eq!(answer["data"]["stock_status"], "requested");
        assert_eq!(after["data"]["possible_duplicates"], json!([]));
    }

    #[sqlx::test(migrations = false)]
    async fn a_ticket_is_marked_do_not_post_against_a_manual_ticket_and_undone(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let mut outbound = api.ticket();
        outbound["direction"] = json!("outbound");
        outbound["gross_weight_kg"] = json!(45_040);
        let (_, sent) = api.send(&scale["id"], outbound.clone()).await;
        api.link(&sent).await;
        sqlx::query(
            "UPDATE weighing.participant_aliases SET partner_id = NULL, own_stock = true
             WHERE partner_type = 'producer'",
        )
        .execute(&pool)
        .await
        .unwrap();
        let mut body = manual_body(&api);
        body["direction"] = json!("outbound");
        body["partners"] = json!({ "customer": api.world.joao });
        body["own_stock"] = json!(true);
        let (status, manual) = api.owner(Method::POST, "/manual-tickets", Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{manual}");
        let manual_id: Uuid = manual["data"]["id"].as_str().unwrap().parse().unwrap();
        sqlx::query(
            "UPDATE weighing.ticket_stock
             SET stock_status = 'posted', stock_movement_id = $2, stock_rejection = NULL
             WHERE ticket_id = $1",
        )
        .bind(manual_id)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        let uri = format!("/tickets/{}", sent["data"]["id"].as_str().unwrap());
        let mark = format!("{uri}/do-not-post");
        let undo = format!("{mark}/undo");
        let mut request = json!({
            "covered_by": "manual_ticket",
            "covered_by_id": manual_id,
            "reason": "Venda digitada antes"
        });

        let (listing, exits) = api
            .owner(Method::GET, &format!("{uri}/covering-exits"), None)
            .await;
        let (refused, difference) = api.owner(Method::POST, &mark, Some(request.clone())).await;
        request["confirmed_difference_kg"] = exits["data"][0]["difference_kg"].clone();
        let (key, _) = api
            .call(
                As::Key(&["ticket:update"]),
                Method::POST,
                &mark,
                Some(request.clone()),
            )
            .await;
        let (stranger, _) = api
            .call(As::Stranger, Method::POST, &mark, Some(request.clone()))
            .await;
        let (marked, _) = api.owner(Method::POST, &mark, Some(request)).await;
        let (_, read) = api.owner(Method::GET, &uri, None).await;
        let (_, listed) = api
            .owner(Method::GET, "/tickets?do_not_post=true", None)
            .await;
        let answers = resent_by_both(&api, &scale, outbound).await;
        let (covers, covered) = api
            .owner(
                Method::POST,
                &format!("/tickets/{manual_id}/revert"),
                Some(json!({ "reason": "Peso errado" })),
            )
            .await;
        let reason = json!({ "reason": "Era outra carga" });
        let (undone, answer) = api.owner(Method::POST, &undo, Some(reason.clone())).await;
        let (again, body) = api.owner(Method::POST, &undo, Some(reason)).await;

        assert_eq!(listing, StatusCode::OK, "{exits}");
        assert_eq!(exits["data"][0]["covered_by"], "manual_ticket");
        assert_eq!(exits["data"][0]["code"], "M-1");
        assert_eq!(exits["data"][0]["partner_name"], "João da Silva");
        assert_eq!(exits["data"][0]["difference_kg"], "-500");
        assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(difference["error"]["code"], "covering_exit_difference");
        assert_eq!(
            difference["error"]["details"],
            json!([{ "path": "confirmed_difference_kg", "message": "-500" }])
        );
        assert_eq!(key, StatusCode::FORBIDDEN);
        assert_ne!(stranger, StatusCode::OK);
        assert_eq!(marked, StatusCode::OK);
        assert_eq!(read["data"]["stock_status"], "skipped");
        let shown = &read["data"]["do_not_post"];
        assert_eq!(shown["covered_by_id"], manual_id.to_string());
        assert_eq!(shown["reason"], "Venda digitada antes");
        assert_eq!(shown["covered_quantity_kg"], "30000");
        assert!(shown["difference_kg"].is_null());
        assert_eq!(shown["exit_free_kg"], "500");
        assert_eq!(shown["exit"]["code"], "M-1");
        assert_eq!(shown["exit"]["partner_name"], "João da Silva");
        assert_eq!(shown["exit"]["quantity_kg"], "30000");
        assert_eq!(listed["meta"]["total"], 1);
        assert_eq!(listed["data"][0]["do_not_post"], *shown);
        assert_only_the_reader_gets(&["do_not_post"], &answers);
        assert_eq!(covers, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(covered["error"]["code"], "exit_covers_ticket");
        assert_eq!(
            covered["error"]["details"],
            json!([
                { "path": "ticket_id", "message": sent["data"]["id"] },
                { "path": "scale_code", "message": "48213" }
            ])
        );
        assert_eq!(undone, StatusCode::OK, "{answer}");
        assert_eq!(answer["data"]["stock_status"], "rejected");
        assert_eq!(answer["data"]["stock_rejection"], "possible_duplicate");
        assert!(answer["data"]["do_not_post"].is_null());
        assert_eq!(again, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "ticket_not_marked");
    }

    #[sqlx::test(migrations = false)]
    async fn the_buyer_and_quantities_of_a_manual_exit_need_the_movements_permission(pool: PgPool) {
        let api = api(&pool).await;
        let exits = Arc::new(FakeManualExits::default());
        let api = Api {
            router: router(
                pool.clone(),
                Arc::new(api.world.partners()),
                Arc::new(api.world.products()),
                Arc::new(api.world.harvests()),
                Arc::new(api.world.memberships()),
                AwaitingAlertMode::Hourly,
                Arc::new(FakeScaleProgramSource::answering(
                    ScaleProgramManifest::NotConfigured,
                )),
                Arc::new(
                    crate::application::ports::fakes::closed_harvests::FakeClosedHarvests::default(
                    ),
                ),
                exits.clone(),
                api.world.closed_months.clone(),
                crate::infra::database::testing::no_supplies(),
                nothing_linked(),
            ),
            ..api
        };
        let scale = api.scale().await;
        let mut outbound = api.ticket();
        outbound["direction"] = json!("outbound");
        let (_, sent) = api.send(&scale["id"], outbound).await;
        api.link(&sent).await;
        sqlx::query(
            "UPDATE weighing.participant_aliases SET partner_id = NULL, own_stock = true
             WHERE partner_type = 'producer'",
        )
        .execute(&pool)
        .await
        .unwrap();
        let exit_id = Uuid::now_v7();
        exits.add(
            api.world.company_id,
            crate::infra::database::manual_exits::ManualExit {
                id: exit_id,
                product_id: api.world.soybean,
                partner_id: Some(api.world.joao),
                occurred_at: api.world.request().second_weighing_at,
                quantity_grams: 60_000_000,
            },
        );
        let uri = format!("/tickets/{}", sent["data"]["id"].as_str().unwrap());
        let listing = format!("{uri}/covering-exits");
        const CLERK: As = As::Member(&["ticket:read", "ticket:update"]);
        const STOCK: As = As::Member(&["ticket:read", "ticket:update", "movement:read"]);

        let (_, hidden) = api.call(CLERK, Method::GET, &listing, None).await;
        let (_, seen) = api.call(STOCK, Method::GET, &listing, None).await;
        let (marked, answer) = api
            .owner(
                Method::POST,
                &format!("{uri}/do-not-post"),
                Some(json!({
                    "covered_by": "movement",
                    "covered_by_id": exit_id,
                    "reason": "Venda digitada antes",
                    "confirmed_difference_kg": seen["data"][0]["difference_kg"]
                })),
            )
            .await;
        let (_, hidden_ticket) = api.call(CLERK, Method::GET, &uri, None).await;
        let (_, seen_ticket) = api.call(STOCK, Method::GET, &uri, None).await;

        assert_eq!(marked, StatusCode::OK, "{answer}");
        assert_eq!(hidden["has_more"], false);
        assert_eq!(hidden["data"][0]["covered_by_id"], exit_id.to_string());
        for field in [
            "partner_id",
            "partner_name",
            "quantity_kg",
            "free_kg",
            "difference_kg",
        ] {
            assert!(hidden["data"][0][field].is_null(), "{field}");
            assert!(!seen["data"][0][field].is_null(), "{field}");
        }
        let (hidden, seen) = (
            &hidden_ticket["data"]["do_not_post"],
            &seen_ticket["data"]["do_not_post"],
        );
        assert_eq!(hidden["exit"]["occurred_at"], seen["exit"]["occurred_at"]);
        for field in ["partner_id", "partner_name", "quantity_kg"] {
            assert!(hidden["exit"][field].is_null(), "{field}");
            assert!(!seen["exit"][field].is_null(), "{field}");
        }
        for field in ["covered_quantity_kg", "exit_free_kg"] {
            assert!(hidden[field].is_null(), "{field}");
            assert!(!seen[field].is_null(), "{field}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_posted_ticket_is_reverted_and_only_then_corrected_and_reposted(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let (_, first) = api.send(&scale["id"], api.ticket()).await;
        api.link(&first).await;
        crate::infra::jobs::request_ticket_stock(
            pool.clone(),
            crate::infra::database::testing::open_months(),
            crate::infra::database::testing::no_supplies(),
            None,
        )
        .await
        .unwrap();
        let id: Uuid = first["data"]["id"].as_str().unwrap().parse().unwrap();
        let subscribers = crate::infra::events::subscribers(
            pool.clone(),
            crate::infra::database::testing::open_months(),
            crate::infra::database::testing::no_supplies(),
        );
        let deliver = |event: EventEnvelope| {
            let subscriber = subscribers
                .iter()
                .find(|subscriber| subscriber.event_type() == event.event_type)
                .unwrap()
                .clone();
            async move { subscriber.handle(&event).await.unwrap() }
        };
        let residue_movement = Uuid::now_v7();
        deliver(EventEnvelope::new(
            &Caller::system(None),
            &TicketStockPosted {
                residue: Some(shared_kernel::events::TicketStockResidue {
                    movement_id: residue_movement,
                    product_id: api.world.soybean,
                    quantity_grams: 600_500,
                }),
                residue_skipped: None,
                ticket_id: id,
                company_id: api.world.company_id,
                movement_id: Uuid::now_v7(),
                negative_balance: None,
                harvest_id: None,
            },
        ))
        .await;
        let uri = format!("/tickets/{id}");

        let (in_stock, refused) = api
            .owner(
                Method::PATCH,
                &uri,
                Some(json!({ "reason": "Peso errado", "gross_weight_kg": 34000 })),
            )
            .await;
        let (not_repostable, _) = api
            .owner(Method::POST, &format!("{uri}/repost"), Some(json!({})))
            .await;
        let (without_body, no_body) = api
            .owner(Method::POST, &format!("{uri}/revert"), None)
            .await;
        let (without_reason, why) = api
            .owner(Method::POST, &format!("{uri}/revert"), Some(json!({})))
            .await;
        let (reverted, reverting) = api
            .owner(
                Method::POST,
                &format!("{uri}/revert"),
                Some(json!({ "reason": "Peso errado" })),
            )
            .await;

        assert_eq!(in_stock, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused["error"]["code"], "ticket_in_stock");
        assert_eq!(
            refused["error"]["message"],
            "Desfaça o lançamento do ticket no estoque antes de corrigir este campo."
        );
        assert_eq!(not_repostable, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(without_body, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(no_body["error"]["field"], "reason");
        assert_eq!(without_reason, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(why["error"]["field"], "reason");
        assert_eq!(reverted, StatusCode::OK);
        assert_eq!(reverting["data"]["stock_status"], "reversal_requested");
        assert_eq!(
            reverting["data"]["residue"],
            json!({
                "weight_kg": "600.5",
                "product_id": api.world.soybean,
                "product_name": "Soja",
                "movement_id": residue_movement,
            })
        );
        assert!(reverting["data"].get("residue_skipped").is_none());
        let asked = published::<shared_kernel::events::TicketStockReversalRequested>(&pool).await;
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].residue_movement_id, Some(residue_movement));
    }

    #[sqlx::test(migrations = false)]
    async fn a_ticket_that_left_the_producer_negative_shows_the_balance_only_to_who_reads_balances(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let mut ticket = api.ticket();
        ticket["direction"] = json!("outbound");
        let (_, first) = api.send(&scale["id"], ticket).await;
        api.link(&first).await;
        crate::infra::jobs::request_ticket_stock(
            pool.clone(),
            crate::infra::database::testing::open_months(),
            crate::infra::database::testing::no_supplies(),
            None,
        )
        .await
        .unwrap();
        let id: Uuid = first["data"]["id"].as_str().unwrap().parse().unwrap();
        let mut other = api.ticket();
        other["external_id"] = json!("9002");
        api.send(&scale["id"], other).await;
        let subscriber = crate::infra::events::subscribers(
            pool.clone(),
            crate::infra::database::testing::open_months(),
            crate::infra::database::testing::no_supplies(),
        )
        .into_iter()
        .find(|subscriber| subscriber.event_type() == "TicketStockPosted")
        .unwrap();
        subscriber
            .handle(&EventEnvelope::new(
                &Caller::system(None),
                &TicketStockPosted {
                    residue: None,
                    residue_skipped: None,
                    ticket_id: id,
                    company_id: api.world.company_id,
                    movement_id: Uuid::now_v7(),
                    negative_balance: Some(shared_kernel::events::TicketNegativeBalance {
                        harvest_id: Some(api.world.harvest),
                        quantity: -2_540_500,
                    }),
                    harvest_id: Some(api.world.harvest),
                },
            ))
            .await
            .unwrap();
        let uri = format!("/tickets/{id}");

        let (_, by_owner) = api.owner(Method::GET, &uri, None).await;
        let (_, by_stock_reader) = api
            .call(
                As::Member(&["ticket:read", "stock_balance:read"]),
                Method::GET,
                &uri,
                None,
            )
            .await;
        let (_, by_ticket_reader) = api
            .call(As::Member(&["ticket:read"]), Method::GET, &uri, None)
            .await;
        let (_, negative) = api
            .call(
                As::Member(&["ticket:read"]),
                Method::GET,
                "/tickets?negative_balance=true",
                None,
            )
            .await;
        let (_, others) = api
            .owner(Method::GET, "/tickets?negative_balance=false", None)
            .await;

        let shown = json!({
            "harvest_id": api.world.harvest,
            "harvest_name": "Soja 2025/26",
            "quantity_kg": "-2540.5",
        });
        assert_eq!(by_owner["data"]["stock_status"], "posted");
        assert_eq!(by_owner["data"]["stock_negative_balance"], shown);
        assert_eq!(by_stock_reader["data"]["stock_negative_balance"], shown);
        assert_eq!(
            by_ticket_reader["data"]["stock_negative_balance"],
            json!({
                "harvest_id": api.world.harvest,
                "harvest_name": "Soja 2025/26",
                "quantity_kg": null,
            })
        );
        assert_eq!(negative["meta"]["total"], 1);
        assert_eq!(negative["data"][0]["id"], id.to_string());
        assert_eq!(
            negative["data"][0]["stock_negative_balance"]["quantity_kg"],
            Value::Null
        );
        assert_eq!(others["meta"]["total"], 1);
        assert_eq!(others["data"][0]["external_id"], "9002");
        assert_eq!(others["data"][0]["stock_negative_balance"], Value::Null);
    }

    /// The ticket's detail once the stock answered with the harvest it used; `None` is an answer
    /// from before the stock told it.
    async fn posted_in(
        api: &Api,
        pool: &PgPool,
        direction: &str,
        harvest_id: Option<Option<Uuid>>,
    ) -> Value {
        let scale = api.scale().await;
        let mut ticket = api.ticket();
        ticket["direction"] = json!(direction);
        let (_, sent) = api.send(&scale["id"], ticket).await;
        api.link(&sent).await;
        let months = crate::infra::database::testing::open_months;
        crate::infra::jobs::request_ticket_stock(
            pool.clone(),
            months(),
            crate::infra::database::testing::no_supplies(),
            None,
        )
        .await
        .unwrap();
        let id: Uuid = sent["data"]["id"].as_str().unwrap().parse().unwrap();
        let mut answer = EventEnvelope::new(
            &Caller::system(None),
            &TicketStockPosted {
                residue: None,
                residue_skipped: None,
                ticket_id: id,
                company_id: api.world.company_id,
                movement_id: Uuid::now_v7(),
                negative_balance: None,
                harvest_id: harvest_id.flatten(),
            },
        );
        if harvest_id.is_none() {
            answer.payload.as_object_mut().unwrap().remove("harvest_id");
        }
        crate::infra::events::subscribers(
            pool.clone(),
            months(),
            crate::infra::database::testing::no_supplies(),
        )
        .into_iter()
        .find(|subscriber| subscriber.event_type() == answer.event_type)
        .unwrap()
        .handle(&answer)
        .await
        .unwrap();
        let (_, read) = api
            .owner(Method::GET, &format!("/tickets/{id}"), None)
            .await;
        assert_eq!(read["data"]["stock_status"], "posted", "{read}");
        assert_eq!(read["data"]["harvest_id"], Value::Null);
        read["data"].clone()
    }

    #[sqlx::test(migrations = false)]
    async fn a_posted_ticket_shows_the_harvest_the_stock_picked_until_it_is_undone(pool: PgPool) {
        let api = api(&pool).await;

        let posted = posted_in(&api, &pool, "inbound", Some(Some(api.world.harvest))).await;
        let (status, undoing) = api
            .owner(
                Method::POST,
                &format!("/tickets/{}/revert", posted["id"].as_str().unwrap()),
                Some(json!({ "reason": "Peso errado" })),
            )
            .await;

        assert_eq!(posted["posted_harvest_id"], json!(api.world.harvest));
        assert_eq!(posted.get("posted_without_harvest"), None);
        assert_eq!(status, StatusCode::OK, "{undoing}");
        assert_eq!(undoing["data"].get("posted_harvest_id"), None);
    }

    #[sqlx::test(migrations = false)]
    async fn an_inbound_ticket_posted_without_harvest_says_so(pool: PgPool) {
        let api = api(&pool).await;

        let posted = posted_in(&api, &pool, "inbound", Some(None)).await;

        assert_eq!(posted["posted_without_harvest"], true);
        assert_eq!(posted.get("posted_harvest_id"), None);
    }

    #[sqlx::test(migrations = false)]
    async fn an_entry_of_a_product_that_is_not_grain_says_nothing_of_a_harvest(pool: PgPool) {
        let api = api_with_products(&pool, |world| {
            FakeProductCatalog::default().with(
                world.company_id,
                CatalogProduct {
                    id: world.soybean,
                    name: "Soja".to_string(),
                    measured_in_kilograms: true,
                    category: "seed".to_string(),
                    subcategory: Some("soybean".to_string()),
                    unit: "kilogram".to_string(),
                },
            )
        })
        .await;

        let posted = posted_in(&api, &pool, "inbound", Some(None)).await;

        assert_eq!(posted["product"]["product_category"], "seed");
        assert_eq!(posted.get("posted_harvest_id"), None);
        assert_eq!(posted.get("posted_without_harvest"), None);
    }

    #[sqlx::test(migrations = false)]
    async fn a_ticket_posted_before_the_stock_told_the_harvest_shows_none(pool: PgPool) {
        let api = api(&pool).await;

        let posted = posted_in(&api, &pool, "inbound", None).await;

        assert_eq!(posted.get("posted_harvest_id"), None);
        assert_eq!(posted.get("posted_without_harvest"), None);
    }

    #[sqlx::test(migrations = false)]
    async fn an_exit_that_may_have_taken_from_several_harvests_is_never_said_to_be_sem_safra(
        pool: PgPool,
    ) {
        let api = api(&pool).await;

        let posted = posted_in(&api, &pool, "outbound", Some(None)).await;

        assert_eq!(posted.get("posted_harvest_id"), None);
        assert_eq!(posted.get("posted_without_harvest"), None);
    }

    #[sqlx::test(migrations = false)]
    async fn another_company_never_reaches_the_scale_its_tickets_or_codes(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let (_, ticket) = api.send(&scale["id"], api.ticket()).await;
        let scale_id = scale["id"].as_str().unwrap();
        let ticket_id = ticket["data"]["id"].as_str().unwrap();
        let alias_id = ticket["data"]["product"]["alias_id"].as_str().unwrap();

        for uri in [
            format!("/scales/{scale_id}"),
            format!("/tickets/{ticket_id}"),
            format!("/product-aliases/{alias_id}"),
        ] {
            let (status, _) = api.call(As::Stranger, Method::GET, &uri, None).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        }
        let (_, listed) = api.call(As::Stranger, Method::GET, "/tickets", None).await;
        assert_eq!(listed["meta"]["total"], 0);
        let mut elsewhere = api.ticket();
        elsewhere["external_id"] = json!("777");
        let (status, _) = api
            .call(
                As::Stranger,
                Method::POST,
                "/tickets",
                Some({
                    elsewhere["scale_id"] = scale["id"].clone();
                    elsewhere
                }),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[sqlx::test(migrations = false)]
    async fn codes_are_listed_searched_and_linked_through_the_api(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        api.send(&scale["id"], api.ticket()).await;

        let (_, unlinked) = api
            .owner(
                Method::GET,
                "/participant-aliases?linked=false&partner_type=producer",
                None,
            )
            .await;
        let (_, products) = api
            .owner(Method::GET, "/product-aliases?search=soja", None)
            .await;
        let (_, discounts) = api.owner(Method::GET, "/discount-aliases", None).await;
        let producer = unlinked["data"][0]["id"].as_str().unwrap();
        let (own, owned) = api
            .owner(
                Method::PATCH,
                &format!("/participant-aliases/{producer}"),
                Some(json!({ "own_stock": true })),
            )
            .await;
        let product = products["data"][0]["id"].as_str().unwrap();
        let (liters, not_kg) = api
            .owner(
                Method::PATCH,
                &format!("/product-aliases/{product}"),
                Some(json!({ "product_id": api.world.diesel })),
            )
            .await;
        let (forbidden, _) = api
            .call(
                As::Member(&["product_alias:read"]),
                Method::PATCH,
                &format!("/product-aliases/{product}"),
                Some(json!({ "product_id": null })),
            )
            .await;

        assert_eq!(unlinked["meta"]["total"], 1);
        assert_eq!(unlinked["data"][0]["scale_name"], "Balança da matriz");
        assert_eq!(products["meta"]["total"], 1);
        assert_eq!(discounts["data"][0]["name"], "Umidade");
        assert_eq!(own, StatusCode::OK);
        assert_eq!(owned["data"]["own_stock"], true);
        assert_eq!(liters, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(not_kg["error"]["code"], "product_not_in_kilograms");
        assert_eq!(forbidden, StatusCode::FORBIDDEN);
    }

    #[sqlx::test(migrations = false)]
    async fn a_ticket_reader_sees_the_linked_product_category_subcategory_and_unit(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let (_, created) = api.send(&scale["id"], api.ticket()).await;
        let id = created["data"]["id"].as_str().unwrap();
        let path = format!("/tickets/{id}");
        let (_, unlinked) = api
            .call(As::Member(&["ticket:read"]), Method::GET, &path, None)
            .await;
        api.link(&created).await;

        let (status, ticket) = api
            .call(As::Member(&["ticket:read"]), Method::GET, &path, None)
            .await;
        let (_, tickets) = api
            .call(As::Member(&["ticket:read"]), Method::GET, "/tickets", None)
            .await;
        let (_, aliases) = api
            .call(
                As::Member(&["product_alias:read"]),
                Method::GET,
                "/product-aliases?search=3",
                None,
            )
            .await;

        for field in ["product_category", "product_subcategory", "product_unit"] {
            assert!(
                unlinked["data"]["product"]
                    .as_object()
                    .unwrap()
                    .get(field)
                    .is_some_and(Value::is_null),
                "{field}"
            );
        }
        assert_eq!(status, StatusCode::OK, "{ticket}");
        assert_eq!(aliases["meta"]["total"], 1);
        for product in [
            &ticket["data"]["product"],
            &tickets["data"][0]["product"],
            &aliases["data"][0],
        ] {
            assert_eq!(product["product_name"], "Soja");
            assert_eq!(product["product_category"], "grain");
            assert_eq!(product["product_subcategory"], "soybean");
            assert_eq!(product["product_unit"], "kilogram");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_product_details_follow_the_link_on_every_answer(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let (_, created) = api.send(&scale["id"], api.ticket()).await;
        let alias = created["data"]["product"]["alias_id"].as_str().unwrap();
        let alias_uri = format!("/product-aliases/{alias}");
        let ticket_uri = format!("/tickets/{}", created["data"]["id"].as_str().unwrap());
        let soybean = json!({
            "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram"
        });
        let nothing = json!({
            "name": null, "category": null, "subcategory": null, "unit": null
        });

        let (_, linked) = api
            .owner(
                Method::PATCH,
                &alias_uri,
                Some(json!({ "product_id": api.world.soybean })),
            )
            .await;
        let mut again = api.ticket();
        again["scale_id"] = scale["id"].clone();
        let (resent_status, resent) = api
            .call(
                As::Key(&["ticket:create", "ticket:read"]),
                Method::POST,
                "/tickets",
                Some(again),
            )
            .await;
        let (_, corrected) = api
            .call(
                As::Member(&["ticket:read", "ticket:update"]),
                Method::PATCH,
                &ticket_uri,
                Some(json!({ "reason": "Placa digitada errada", "tractor_plate": "XYZ9A87" })),
            )
            .await;
        let (_, fetched) = api
            .call(
                As::Member(&["product_alias:read"]),
                Method::GET,
                &alias_uri,
                None,
            )
            .await;
        let (_, unlinked) = api
            .owner(
                Method::PATCH,
                &alias_uri,
                Some(json!({ "product_id": null })),
            )
            .await;
        let (_, ticket_after) = api
            .call(As::Member(&["ticket:read"]), Method::GET, &ticket_uri, None)
            .await;

        assert_eq!(product_details(&created["data"]["product"]), nothing);
        assert_eq!(product_details(&linked["data"]), soybean);
        assert_eq!(resent_status, StatusCode::OK, "{resent}");
        assert_eq!(product_details(&resent["data"]["product"]), soybean);
        assert_eq!(product_details(&corrected["data"]["product"]), soybean);
        assert_eq!(product_details(&fetched["data"]), soybean);
        assert_eq!(product_details(&unlinked["data"]), nothing);
        assert_eq!(product_details(&ticket_after["data"]["product"]), nothing);
    }

    #[sqlx::test(migrations = false)]
    async fn a_product_without_subcategory_answers_it_null_next_to_its_category_and_unit(
        pool: PgPool,
    ) {
        let api = api_with_products(&pool, |world| {
            FakeProductCatalog::default().with(
                world.company_id,
                CatalogProduct {
                    id: world.soybean,
                    name: "Grão misto".to_string(),
                    measured_in_kilograms: true,
                    category: "grain".to_string(),
                    subcategory: None,
                    unit: "kilogram".to_string(),
                },
            )
        })
        .await;
        let scale = api.scale().await;
        let (_, created) = api.send(&scale["id"], api.ticket()).await;
        let path = format!("/tickets/{}", created["data"]["id"].as_str().unwrap());
        let alias = created["data"]["product"]["alias_id"].as_str().unwrap();
        let (status, linked) = api
            .owner(
                Method::PATCH,
                &format!("/product-aliases/{alias}"),
                Some(json!({ "product_id": api.world.soybean })),
            )
            .await;

        let (_, ticket) = api
            .call(As::Member(&["ticket:read"]), Method::GET, &path, None)
            .await;
        let (_, tickets) = api
            .call(As::Member(&["ticket:read"]), Method::GET, "/tickets", None)
            .await;
        let (_, aliases) = api
            .call(
                As::Member(&["product_alias:read"]),
                Method::GET,
                "/product-aliases",
                None,
            )
            .await;

        let expected = json!({
            "name": "Grão misto", "category": "grain", "subcategory": null, "unit": "kilogram"
        });
        assert_eq!(status, StatusCode::OK, "{linked}");
        for product in [
            &linked["data"],
            &ticket["data"]["product"],
            &tickets["data"][0]["product"],
            &aliases["data"][0],
        ] {
            assert_eq!(product_details(product), expected);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_linked_product_gone_from_the_catalog_answers_every_detail_null_and_keeps_the_link(
        pool: PgPool,
    ) {
        let api = api_with_products(&pool, |_| FakeProductCatalog::default()).await;
        let scale = api.scale().await;
        let (_, created) = api.send(&scale["id"], api.ticket()).await;
        let path = format!("/tickets/{}", created["data"]["id"].as_str().unwrap());
        let alias = created["data"]["product"]["alias_id"].as_str().unwrap();
        sqlx::query("UPDATE weighing.product_aliases SET product_id = $2 WHERE id = $1::uuid")
            .bind(alias)
            .bind(api.world.soybean)
            .execute(&pool)
            .await
            .unwrap();

        let (_, ticket) = api
            .call(As::Member(&["ticket:read"]), Method::GET, &path, None)
            .await;
        let (_, tickets) = api
            .call(As::Member(&["ticket:read"]), Method::GET, "/tickets", None)
            .await;
        let (_, one) = api
            .call(
                As::Member(&["product_alias:read"]),
                Method::GET,
                &format!("/product-aliases/{alias}"),
                None,
            )
            .await;
        let (_, aliases) = api
            .call(
                As::Member(&["product_alias:read"]),
                Method::GET,
                "/product-aliases",
                None,
            )
            .await;

        let nothing = json!({
            "name": null, "category": null, "subcategory": null, "unit": null
        });
        for product in [
            &ticket["data"]["product"],
            &tickets["data"][0]["product"],
            &one["data"],
            &aliases["data"][0],
        ] {
            assert_eq!(product["product_id"], json!(api.world.soybean));
            assert_eq!(product_details(product), nothing);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_alias_lists_search_the_scale_code_for_members_with_only_their_read_permission(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let mut ticket = api.ticket();
        ticket["product"] = json!({ "external_id": "GRÃO-01" });
        ticket["participants"] = json!([{ "partner_type": "producer", "external_id": "PRD-087" }]);
        ticket["discounts"] = json!([{ "external_id": "UMD.2", "weight_kg": 10 }]);
        let (status, created) = api.send(&scale["id"], ticket).await;
        assert_eq!(status, StatusCode::CREATED, "{created}");

        let search = |who: As, resource: &'static str, text: &'static str| {
            let api = &api;
            async move {
                api.call(
                    who,
                    Method::GET,
                    &format!("/{resource}?search={text}"),
                    None,
                )
                .await
            }
        };
        let (_, participants) = search(
            As::Member(&["participant_alias:read"]),
            "participant-aliases",
            "prd087",
        )
        .await;
        let (_, products) = search(
            As::Member(&["product_alias:read"]),
            "product-aliases",
            "Gr%C3%83O-01",
        )
        .await;
        let (_, discounts) = search(
            As::Member(&["discount_alias:read"]),
            "discount-aliases",
            "umd.2",
        )
        .await;
        let (_, elsewhere_participants) =
            search(As::Stranger, "participant-aliases", "prd087").await;
        let (_, elsewhere_products) = search(As::Stranger, "product-aliases", "grao01").await;
        let (_, elsewhere_discounts) = search(As::Stranger, "discount-aliases", "umd2").await;

        assert_eq!(participants["meta"]["total"], 1);
        assert_eq!(participants["data"][0]["external_id"], "PRD-087");
        assert_eq!(participants["data"][0]["name"], Value::Null);
        assert_eq!(products["meta"]["total"], 1);
        assert_eq!(products["data"][0]["external_id"], "GRÃO-01");
        assert_eq!(discounts["meta"]["total"], 1);
        assert_eq!(discounts["data"][0]["external_id"], "UMD.2");
        for elsewhere in [
            &elsewhere_participants,
            &elsewhere_products,
            &elsewhere_discounts,
        ] {
            assert_eq!(elsewhere["meta"]["total"], 0);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_scale_is_renamed_removed_and_purged_only_without_tickets(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let id = scale["id"].as_str().unwrap();
        let uri = format!("/scales/{id}");

        let (renamed, body) = api
            .owner(Method::PATCH, &uri, Some(json!({ "name": "Balança nova" })))
            .await;
        let (unknown, _) = api
            .owner(
                Method::PATCH,
                &uri,
                Some(json!({ "company_id": Uuid::now_v7() })),
            )
            .await;
        let (responsible, invalid) = api
            .owner(
                Method::PATCH,
                &uri,
                Some(json!({ "responsible_user_id": Uuid::now_v7() })),
            )
            .await;
        api.send(&scale["id"], api.ticket()).await;
        let (has_tickets, refused) = api.owner(Method::POST, &format!("{uri}/purge"), None).await;
        let (removed, gone) = api.owner(Method::DELETE, &uri, None).await;
        let (closed, _) = api
            .send(&scale["id"], {
                let mut ticket = api.ticket();
                ticket["external_id"] = json!("9002");
                ticket
            })
            .await;

        assert_eq!(renamed, StatusCode::OK);
        assert_eq!(body["data"]["name"], "Balança nova");
        assert_eq!(unknown, StatusCode::BAD_REQUEST);
        assert_eq!(responsible, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(invalid["error"]["code"], "invalid_responsible");
        assert_eq!(has_tickets, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused["error"]["code"], "scale_has_tickets");
        assert_eq!(removed, StatusCode::OK);
        assert!(gone["data"]["deleted_at"].is_string());
        assert_eq!(closed, StatusCode::NOT_FOUND);
    }

    #[sqlx::test(migrations = false)]
    async fn the_automatic_reversal_is_only_turned_off_and_by_an_owner(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let id = scale["id"].as_str().unwrap();
        let uri = format!("/scales/{id}/auto-reversal");

        let (member, _) = api
            .call(
                As::Member(&["scale:update", "ticket:update"]),
                Method::PUT,
                &uri,
                Some(json!({ "enabled": true })),
            )
            .await;
        let (key, _) = api
            .call(
                As::Key(&["scale:update"]),
                Method::PUT,
                &uri,
                Some(json!({ "enabled": true })),
            )
            .await;
        let (unknown, _) = api
            .owner(
                Method::PUT,
                &uri,
                Some(json!({ "enabled": true, "since": "2026-01-01T00:00:00Z" })),
            )
            .await;
        let (on, body) = api
            .owner(Method::PUT, &uri, Some(json!({ "enabled": true })))
            .await;
        let (_, read) = api.owner(Method::GET, &format!("/scales/{id}"), None).await;
        let (off, off_body) = api
            .owner(Method::PUT, &uri, Some(json!({ "enabled": false })))
            .await;

        assert_eq!(scale["auto_reversal"]["enabled"], false);
        assert_eq!(scale["auto_reversal"]["daily_cap"], 3);
        assert_eq!(member, StatusCode::FORBIDDEN);
        assert_eq!(key, StatusCode::FORBIDDEN);
        assert_eq!(unknown, StatusCode::BAD_REQUEST);
        assert_eq!(on, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "auto_reversal_ended");
        assert_eq!(read["data"]["auto_reversal"]["enabled"], false);
        assert_eq!(read["data"]["auto_reversal"]["used_last_24h"], 0);
        assert_eq!(off, StatusCode::OK);
        assert_eq!(off_body["data"]["auto_reversal"]["enabled"], false);
        assert!(off_body["data"]["auto_reversal"]["since"].is_null());
    }

    fn spec() -> Value {
        serde_json::to_value(ApiDoc::openapi()).unwrap()
    }

    #[test]
    fn every_operation_has_a_unique_weighing_id_and_the_company_header() {
        let spec = spec();
        let mut ids = HashSet::new();
        for (path, methods) in spec["paths"].as_object().unwrap() {
            for (method, operation) in methods.as_object().unwrap() {
                let id = operation["operationId"].as_str().unwrap();
                assert!(id.starts_with("weighing_"), "{method} {path}: {id}");
                assert!(ids.insert(id.to_string()), "{id} repeats");
                assert_eq!(
                    operation["parameters"][0]["$ref"], COMPANY_HEADER,
                    "{method} {path}"
                );
                assert!(operation["responses"]["500"].is_object(), "{method} {path}");
            }
        }
        assert_eq!(ids.len(), 48);
    }

    #[test]
    fn always_present_nullable_fields_are_required_and_nullable() {
        let spec = spec();
        let expected: [(&str, &[&str]); 6] = [
            (
                "ScaleData",
                &["responsible_name", "last_ticket_at", "deleted_at"],
            ),
            (
                "TicketData",
                &[
                    "scale_id",
                    "manual",
                    "scale_name",
                    "tractor_plate",
                    "product",
                    "stock_movement_id",
                    "stock_rejection",
                    "stock_rejection_title_id",
                    "harvest_id",
                    "harvest_name",
                    "alerted_at",
                    "deleted_at",
                ],
            ),
            ("RefusedTicketData", &["balance_kg", "balance_after_kg"]),
            (
                "TicketParticipantData",
                &["name", "external_id", "partner_id", "partner_name"],
            ),
            (
                "TicketProductData",
                &[
                    "product_id",
                    "product_name",
                    "product_category",
                    "product_subcategory",
                    "product_unit",
                ],
            ),
            (
                "ProductAliasData",
                &[
                    "name",
                    "product_id",
                    "product_name",
                    "product_category",
                    "product_subcategory",
                    "product_unit",
                ],
            ),
        ];

        for (name, fields) in expected {
            let schema = &spec["components"]["schemas"][name];
            let required = schema["required"].as_array().unwrap();
            for field in fields {
                assert!(
                    required.contains(&json!(field)),
                    "{name}.{field} is not required"
                );
                assert!(
                    schema["properties"][field].to_string().contains("null"),
                    "{name}.{field} is not nullable"
                );
            }
        }
    }

    #[test]
    fn only_users_correct_a_ticket_and_only_owners_purge() {
        let spec = spec();
        for (path, method) in [
            ("/tickets/{id}", "patch"),
            ("/tickets/{id}/purge", "post"),
            ("/scales/{id}/purge", "post"),
        ] {
            assert_eq!(
                spec["paths"][path][method]["security"],
                json!([{ "session": [] }]),
                "{method} {path}"
            );
        }
    }

    type Case = (
        &'static str,
        Box<dyn Fn(&mut Value)>,
        StatusCode,
        &'static str,
    );

    struct Seeded {
        scale: String,
        ticket: String,
        product_alias: String,
        producer_alias: String,
        discount_alias: String,
    }

    async fn seeded(api: &Api) -> Seeded {
        let scale = api.scale().await;
        let (status, created) = api.send(&scale["id"], api.ticket()).await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        let data = &created["data"];
        Seeded {
            scale: scale["id"].as_str().unwrap().to_string(),
            ticket: data["id"].as_str().unwrap().to_string(),
            product_alias: data["product"]["alias_id"].as_str().unwrap().to_string(),
            producer_alias: data["participants"][0]["alias_id"]
                .as_str()
                .unwrap()
                .to_string(),
            discount_alias: data["discounts"][0]["alias_id"]
                .as_str()
                .unwrap()
                .to_string(),
        }
    }

    #[sqlx::test(migrations = false)]
    async fn every_route_asks_for_its_own_permission(pool: PgPool) {
        let api = api(&pool).await;
        let seed = seeded(&api).await;
        let Seeded {
            scale,
            ticket,
            product_alias,
            producer_alias,
            discount_alias,
        } = &seed;
        let responsible = api.world.scale.responsible_user_id();
        let routes: Vec<(&str, Method, String, Option<Value>)> = vec![
            (
                "scale:create",
                Method::POST,
                "/scales".to_string(),
                Some(json!({ "name": "Outra", "responsible_user_id": responsible })),
            ),
            ("scale:read", Method::GET, "/scales".to_string(), None),
            ("scale:read", Method::GET, format!("/scales/{scale}"), None),
            (
                "scale:update",
                Method::PATCH,
                format!("/scales/{scale}"),
                Some(json!({ "name": "Renomeada" })),
            ),
            ("ticket:read", Method::GET, "/tickets".to_string(), None),
            (
                "ticket:read",
                Method::GET,
                "/tickets/refused".to_string(),
                None,
            ),
            (
                "ticket:read",
                Method::GET,
                format!("/tickets/{ticket}"),
                None,
            ),
            (
                "ticket:update",
                Method::PATCH,
                format!("/tickets/{ticket}"),
                Some(json!({ "reason": "Placa errada", "tractor_plate": "XYZ9A87" })),
            ),
            (
                "ticket:update",
                Method::POST,
                format!("/tickets/{ticket}/repost"),
                Some(json!({})),
            ),
            (
                "ticket:update",
                Method::POST,
                format!("/tickets/{ticket}/revert"),
                Some(json!({ "reason": "Peso errado" })),
            ),
            (
                "participant_alias:read",
                Method::GET,
                "/participant-aliases".to_string(),
                None,
            ),
            (
                "participant_alias:read",
                Method::GET,
                format!("/participant-aliases/{producer_alias}"),
                None,
            ),
            (
                "participant_alias:update",
                Method::PATCH,
                format!("/participant-aliases/{producer_alias}"),
                Some(json!({ "own_stock": true })),
            ),
            (
                "product_alias:read",
                Method::GET,
                "/product-aliases".to_string(),
                None,
            ),
            (
                "product_alias:read",
                Method::GET,
                format!("/product-aliases/{product_alias}"),
                None,
            ),
            (
                "product_alias:update",
                Method::PATCH,
                format!("/product-aliases/{product_alias}"),
                Some(json!({ "product_id": null })),
            ),
            (
                "discount_alias:read",
                Method::GET,
                "/discount-aliases".to_string(),
                None,
            ),
            (
                "discount_alias:read",
                Method::GET,
                format!("/discount-aliases/{discount_alias}"),
                None,
            ),
            (
                "discount_alias:update",
                Method::GET,
                format!("/discount-aliases/{discount_alias}/received-tickets?moisture=true"),
                None,
            ),
            (
                "discount_alias:update",
                Method::PATCH,
                format!("/discount-aliases/{discount_alias}"),
                Some(json!({ "moisture": true })),
            ),
            (
                "ticket:delete",
                Method::DELETE,
                format!("/tickets/{ticket}"),
                None,
            ),
            (
                "scale:delete",
                Method::DELETE,
                format!("/scales/{scale}"),
                None,
            ),
        ];

        for (permission, method, uri, body) in routes {
            let unrelated: &'static [&'static str] = if permission.starts_with("discount_alias") {
                &["scale:read"]
            } else {
                &["discount_alias:read"]
            };
            let granted: &'static [&'static str] = crate::PERMISSIONS
                .iter()
                .find(|candidate| **candidate == permission)
                .map(std::slice::from_ref)
                .unwrap();
            let (nobody, _) = api
                .call(As::Member(&[]), method.clone(), &uri, body.clone())
                .await;
            let (unrelated, _) = api
                .call(As::Member(unrelated), method.clone(), &uri, body.clone())
                .await;
            let (allowed, answer) = api
                .call(As::Member(granted), method.clone(), &uri, body.clone())
                .await;

            assert_eq!(nobody, StatusCode::FORBIDDEN, "{method} {uri}");
            assert_eq!(unrelated, StatusCode::FORBIDDEN, "{method} {uri}");
            assert_ne!(allowed, StatusCode::FORBIDDEN, "{method} {uri}: {answer}");
            assert_ne!(allowed, StatusCode::UNAUTHORIZED, "{method} {uri}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn marks_a_discount_code_as_moisture_and_filters_the_list_by_the_mark(pool: PgPool) {
        let api = api(&pool).await;
        let seed = seeded(&api).await;
        let uri = format!("/discount-aliases/{}", seed.discount_alias);

        let (_, before) = api.owner(Method::GET, &uri, None).await;
        let (status, marked) = api
            .call(
                As::Member(&["discount_alias:update"]),
                Method::PATCH,
                &uri,
                Some(json!({ "moisture": true })),
            )
            .await;
        let (_, listed) = api
            .owner(Method::GET, "/discount-aliases?moisture=true", None)
            .await;
        let (_, unmarked) = api
            .owner(Method::GET, "/discount-aliases?moisture=false", None)
            .await;
        let (unknown, _) = api
            .owner(Method::PATCH, &uri, Some(json!({ "name": "UMIDADE" })))
            .await;

        assert_eq!(before["data"]["moisture"], false);
        assert_eq!(status, StatusCode::OK, "{marked}");
        assert_eq!(marked["data"]["moisture"], true);
        assert_eq!(listed["meta"]["total"], 1);
        assert_eq!(listed["data"][0]["id"], seed.discount_alias.to_string());
        assert!(
            unmarked["data"]
                .as_array()
                .unwrap()
                .iter()
                .all(|alias| alias["id"] != json!(seed.discount_alias))
        );
        assert_eq!(unknown, StatusCode::BAD_REQUEST);
        assert_eq!(marked["data"]["impurity"], false);

        let (both, refusal) = api
            .owner(Method::PATCH, &uri, Some(json!({ "impurity": true })))
            .await;
        let (_, swapped) = api
            .owner(
                Method::PATCH,
                &uri,
                Some(json!({ "moisture": false, "impurity": true })),
            )
            .await;
        let (_, impurities) = api
            .owner(Method::GET, "/discount-aliases?impurity=true", None)
            .await;
        assert_eq!(both, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refusal["error"]["code"], "discount_mark_conflict");
        assert_eq!(swapped["data"]["impurity"], true);
        assert_eq!(impurities["meta"]["total"], 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_moisture_mark_counts_only_for_the_tickets_received_after_the_change(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let (status, first) = api.send(&scale["id"], api.ticket()).await;
        assert_eq!(status, StatusCode::CREATED, "{first}");
        api.link(&first).await;
        let uri = format!(
            "/discount-aliases/{}",
            first["data"]["discounts"][0]["alias_id"].as_str().unwrap()
        );
        let mut received: Vec<Uuid> = vec![first["data"]["id"].as_str().unwrap().parse().unwrap()];
        for (external_id, moisture) in [("9002", true), ("9003", false), ("9004", true)] {
            let (status, marked) = api
                .owner(Method::PATCH, &uri, Some(json!({ "moisture": moisture })))
                .await;
            assert_eq!(status, StatusCode::OK, "{marked}");
            let ticket = send_ticket(&api, &scale, external_id).await;
            received.push(ticket.parse().unwrap());
        }

        let company_id = api.world.company_id;
        let service = crate::find_service_tickets(&pool, company_id, &received)
            .await
            .unwrap();
        let measured: Vec<usize> = received
            .iter()
            .map(|id| {
                let ticket = service.iter().find(|ticket| ticket.id == *id).unwrap();
                ticket.moisture_values.len()
            })
            .collect();
        let day = "2026-10-13".parse().unwrap();
        let totals = crate::find_inbound_totals(&pool, company_id, day, day)
            .await
            .unwrap();

        assert_eq!(measured, [0, 1, 0, 1]);
        assert_eq!(totals.len(), 1);
        assert_eq!(totals[0].final_kg, 4 * 17_460);
        assert_eq!(totals[0].final_kg_with_moisture, 2 * 17_460);
    }

    async fn moistures(pool: &PgPool, company_id: Uuid, tickets: &[Uuid]) -> Vec<usize> {
        let read = crate::find_service_tickets(pool, company_id, tickets)
            .await
            .unwrap();
        tickets
            .iter()
            .map(|id| {
                let ticket = read.iter().find(|ticket| ticket.id == *id).unwrap();
                ticket.moisture_values.len()
            })
            .collect()
    }

    #[sqlx::test(migrations = false)]
    async fn a_moisture_mark_reaches_the_received_tickets_with_the_number_the_person_saw(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let (_, first) = api.send(&scale["id"], api.ticket()).await;
        api.link(&first).await;
        let uri = format!(
            "/discount-aliases/{}",
            first["data"]["discounts"][0]["alias_id"].as_str().unwrap()
        );
        let counted = |moisture: bool| {
            let uri = format!("{uri}/received-tickets?moisture={moisture}");
            let api = &api;
            async move { api.owner(Method::GET, &uri, None).await.1["data"].clone() }
        };
        let mark = |body: Value| api.owner(Method::PATCH, &uri, Some(body));
        let mut received: Vec<Uuid> = vec![first["data"]["id"].as_str().unwrap().parse().unwrap()];

        assert_eq!(
            counted(true).await,
            json!({ "tickets": 1, "with_two_moistures": 0 })
        );
        let arrived = send_ticket(&api, &scale, "9002").await;
        received.push(arrived.parse().unwrap());
        let (half, refused) = mark(json!({ "moisture": true, "received_tickets": 2 })).await;
        assert_eq!(half, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused["error"]["field"], "received_with_two_moistures");
        let (late, refused) = mark(
            json!({ "moisture": true, "received_tickets": 1, "received_with_two_moistures": 0 }),
        )
        .await;
        assert_eq!(late, StatusCode::CONFLICT);
        assert_eq!(refused["error"]["code"], "received_tickets_changed");
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(message.contains("a taxa de 2 tickets"), "{message}");
        let (_, unchanged) = api.owner(Method::GET, &uri, None).await;
        assert_eq!(unchanged["data"]["moisture"], false);

        let company_id = api.world.company_id;
        let (status, next_only) = mark(json!({ "moisture": true })).await;
        assert_eq!(status, StatusCode::OK, "{next_only}");
        assert_eq!(moistures(&pool, company_id, &received).await, [0, 0]);
        assert_eq!(counted(true).await["tickets"], 2);
        let (status, reached) =
            mark(json!({ "received_tickets": 2, "received_with_two_moistures": 0 })).await;
        assert_eq!(status, StatusCode::OK, "{reached}");
        assert_eq!(moistures(&pool, company_id, &received).await, [1, 1]);
        let day = "2026-10-13".parse().unwrap();
        let totals = crate::find_inbound_totals(&pool, company_id, day, day)
            .await
            .unwrap();
        assert_eq!(totals[0].final_kg_with_moisture, 2 * 17_460);

        let (_, unmarked) = mark(json!({ "moisture": false })).await;
        assert_eq!(unmarked["data"]["moisture"], false);
        let last = send_ticket(&api, &scale, "9003").await;
        received.push(last.parse().unwrap());
        assert_eq!(moistures(&pool, company_id, &received).await, [1, 1, 0]);
        assert_eq!(counted(false).await["tickets"], 2);
        let (status, repaired) = mark(
            json!({ "moisture": false, "received_tickets": 2, "received_with_two_moistures": 0 }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{repaired}");
        assert_eq!(moistures(&pool, company_id, &received).await, [0, 0, 0]);

        let written =
            crate::infra::database::testing::actions(&pool, "weighing.discount_alias.update").await;
        let recorded: Vec<&Value> = written
            .iter()
            .map(|action| &action["after"]["received_tickets"])
            .collect();
        assert_eq!(recorded, [&Value::Null, &json!(2), &Value::Null, &json!(2)]);
    }

    #[sqlx::test(migrations = false)]
    async fn only_owners_purge_a_scale_whatever_permissions_a_user_or_a_key_holds(pool: PgPool) {
        let api = api(&pool).await;
        let seed = seeded(&api).await;
        let everything: &'static [&'static str] = crate::PERMISSIONS;
        let uri = format!("/scales/{}/purge", seed.scale);

        let (member, _) = api
            .call(As::Member(everything), Method::POST, &uri, None)
            .await;
        let (key, _) = api
            .call(As::Key(everything), Method::POST, &uri, None)
            .await;
        let (owner, refused) = api.owner(Method::POST, &uri, None).await;

        assert_eq!(member, StatusCode::FORBIDDEN);
        assert_eq!(key, StatusCode::FORBIDDEN);
        assert_eq!(owner, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused["error"]["code"], "scale_has_tickets");
    }

    #[sqlx::test(migrations = false)]
    async fn no_ticket_is_deleted_for_good_whoever_asks(pool: PgPool) {
        let api = api(&pool).await;
        let seed = seeded(&api).await;
        let everything: &'static [&'static str] = crate::PERMISSIONS;
        let uri = format!("/tickets/{}/purge", seed.ticket);

        for (who, answer) in [
            ("owner", api.owner(Method::POST, &uri, None).await),
            (
                "member",
                api.call(As::Member(everything), Method::POST, &uri, None)
                    .await,
            ),
            (
                "another company",
                api.call(As::Stranger, Method::POST, &uri, None).await,
            ),
        ] {
            let (status, body) = answer;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{who}");
            assert_eq!(body["error"]["code"], "ticket_never_purged", "{who}");
        }
        let (_, still) = api
            .owner(Method::GET, &format!("/tickets/{}", seed.ticket), None)
            .await;
        assert_eq!(still["data"]["id"], json!(seed.ticket));
    }

    #[sqlx::test(migrations = false)]
    async fn removing_asks_for_a_reason_and_the_removed_filter_shows_it(pool: PgPool) {
        let api = api(&pool).await;
        let seed = seeded(&api).await;
        let uri = format!("/tickets/{}", seed.ticket);

        for body in [None, Some(json!({ "reason": " " }))] {
            let (status, refused) = api.owner(Method::DELETE, &uri, body).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
            assert_eq!(refused["error"]["code"], "invalid");
            assert_eq!(refused["error"]["field"], "reason");
        }
        let (status, removed) = api
            .owner(
                Method::DELETE,
                &uri,
                Some(json!({ "reason": "Pesagem repetida" })),
            )
            .await;
        let (_, usual) = api.owner(Method::GET, "/tickets", None).await;
        let (_, hidden) = api.owner(Method::GET, "/tickets?removed=false", None).await;
        let (_, shown) = api.owner(Method::GET, "/tickets?removed=true", None).await;
        let (_, elsewhere) = api
            .call(As::Stranger, Method::GET, "/tickets?removed=true", None)
            .await;

        assert_eq!(status, StatusCode::OK, "{removed}");
        assert_eq!(removed["data"]["removal"]["reason"], "Pesagem repetida");
        assert_eq!(usual["meta"]["total"], 0);
        assert_eq!(hidden["meta"]["total"], 0);
        assert_eq!(shown["meta"]["total"], 1);
        assert_eq!(shown["data"][0]["id"], json!(seed.ticket));
        assert_eq!(shown["data"][0]["removal"]["reason"], "Pesagem repetida");
        assert!(shown["data"][0]["removal"]["user_id"].is_string());
        assert_eq!(elsewhere["meta"]["total"], 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_person_sends_a_ticket_as_the_scale_only_with_the_approver_s_permission(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let seed = seeded(&api).await;
        let sent = |external_id: &str| {
            let mut ticket = api.ticket();
            ticket["scale_id"] = json!(seed.scale);
            ticket["external_id"] = json!(external_id);
            Some(ticket)
        };

        for who in [
            As::Member(&["ticket:create", "ticket:read", "ticket:update"]),
            As::Member(&["manual_ticket:manage"]),
        ] {
            let (status, refused) = api.call(who, Method::POST, "/tickets", sent("7777")).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
        }
        let (_, list) = api.owner(Method::GET, "/tickets", None).await;
        assert_eq!(list["meta"]["total"], 1);

        for (who, external_id) in [
            (
                As::Member(&["ticket:create", "manual_ticket:manage"]),
                "7777",
            ),
            (As::Owner, "7778"),
            (As::Key(&["ticket:create"]), "7779"),
        ] {
            let (status, created) = api
                .call(who, Method::POST, "/tickets", sent(external_id))
                .await;
            assert_eq!(status, StatusCode::CREATED, "{created}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_integration_key_sends_tickets_and_only_does_what_its_permissions_allow(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let seed = seeded(&api).await;
        let uri = format!("/tickets/{}", seed.ticket);
        let mut next = api.ticket();
        next["scale_id"] = json!(seed.scale);
        next["external_id"] = json!("7777");

        let (sent, _) = api
            .call(
                As::Key(&["ticket:create"]),
                Method::POST,
                "/tickets",
                Some(next.clone()),
            )
            .await;
        let (resent, _) = api
            .call(
                As::Key(&["ticket:create"]),
                Method::POST,
                "/tickets",
                Some(next),
            )
            .await;
        let (no_create, _) = api
            .call(
                As::Key(&["ticket:read"]),
                Method::POST,
                "/tickets",
                Some(api.ticket()),
            )
            .await;
        let mut denied = Vec::new();
        for (method, route, body) in [
            (Method::GET, "/tickets".to_string(), None),
            (Method::GET, uri.clone(), None),
            (Method::DELETE, uri.clone(), None),
            (
                Method::POST,
                format!("{uri}/revert"),
                Some(json!({ "reason": "Peso errado" })),
            ),
            (Method::POST, format!("{uri}/repost"), Some(json!({}))),
            (Method::GET, "/scales".to_string(), None),
            (
                Method::PATCH,
                uri.clone(),
                Some(json!({ "reason": "Pela chave", "tractor_plate": null })),
            ),
        ] {
            let (status, _) = api
                .call(As::Key(&["ticket:create"]), method.clone(), &route, body)
                .await;
            denied.push((method, route, status));
        }
        let (key_reverts, _) = api
            .call(
                As::Key(&["ticket:update"]),
                Method::POST,
                &format!("{uri}/revert"),
                Some(json!({ "reason": "Peso errado" })),
            )
            .await;
        let (key_corrects, _) = api
            .call(
                As::Key(crate::PERMISSIONS),
                Method::PATCH,
                &uri,
                Some(json!({ "reason": "Pela chave", "tractor_plate": null })),
            )
            .await;

        assert_eq!(sent, StatusCode::CREATED);
        assert_eq!(resent, StatusCode::OK);
        assert_eq!(no_create, StatusCode::FORBIDDEN);
        for (method, route, status) in denied {
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {route}");
        }
        assert_eq!(key_reverts, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(key_corrects, StatusCode::FORBIDDEN);
    }

    #[sqlx::test(migrations = false)]
    async fn another_company_changes_nothing_through_any_route(pool: PgPool) {
        let api = api(&pool).await;
        let seed = seeded(&api).await;
        let ticket = format!("/tickets/{}", seed.ticket);
        let scale = format!("/scales/{}", seed.scale);
        let attempts: Vec<(Method, String, Option<Value>)> = vec![
            (
                Method::PATCH,
                ticket.clone(),
                Some(json!({ "reason": "Invasão", "tractor_plate": "ZZZ9Z99" })),
            ),
            (
                Method::DELETE,
                ticket.clone(),
                Some(json!({ "reason": "Invasão" })),
            ),
            (Method::POST, format!("{ticket}/repost"), Some(json!({}))),
            (
                Method::POST,
                format!("{ticket}/revert"),
                Some(json!({ "reason": "Invasão" })),
            ),
            (
                Method::PATCH,
                scale.clone(),
                Some(json!({ "name": "Invasora" })),
            ),
            (Method::DELETE, scale.clone(), None),
            (Method::POST, format!("{scale}/purge"), None),
            (
                Method::PATCH,
                format!("/participant-aliases/{}", seed.producer_alias),
                Some(json!({ "own_stock": true })),
            ),
            (
                Method::PATCH,
                format!("/product-aliases/{}", seed.product_alias),
                Some(json!({ "product_id": api.world.soybean })),
            ),
            (
                Method::GET,
                format!("/discount-aliases/{}", seed.discount_alias),
                None,
            ),
            (
                Method::GET,
                format!(
                    "/discount-aliases/{}/received-tickets?moisture=true",
                    seed.discount_alias
                ),
                None,
            ),
            (
                Method::PATCH,
                format!("/discount-aliases/{}", seed.discount_alias),
                Some(json!({ "moisture": true })),
            ),
            (
                Method::GET,
                format!("/participant-aliases/{}", seed.producer_alias),
                None,
            ),
        ];

        for (method, uri, body) in attempts {
            let (status, answer) = api.call(As::Stranger, method.clone(), &uri, body).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}: {answer}");
        }
        for uri in [
            "/tickets",
            "/scales",
            "/participant-aliases",
            "/product-aliases",
            "/discount-aliases",
        ] {
            let (_, listed) = api.call(As::Stranger, Method::GET, uri, None).await;
            assert_eq!(listed["meta"]["total"], 0, "{uri}");
        }

        let (_, kept) = api.owner(Method::GET, &ticket, None).await;
        let (_, scale_kept) = api.owner(Method::GET, &scale, None).await;
        let (_, alias_kept) = api
            .owner(
                Method::GET,
                &format!("/participant-aliases/{}", seed.producer_alias),
                None,
            )
            .await;
        assert_eq!(kept["data"]["tractor_plate"], "ABC1D23");
        assert_eq!(kept["data"]["corrected"], false);
        assert!(kept["data"]["deleted_at"].is_null());
        assert_eq!(kept["data"]["stock_status"], "awaiting_links");
        assert_eq!(scale_kept["data"]["name"], "Balança da matriz");
        assert_eq!(alias_kept["data"]["own_stock"], false);
        assert!(alias_kept["data"]["partner_id"].is_null());
        let actions: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events
             WHERE event_type = 'ActionPerformed'
               AND payload->'payload'->>'action' <> ALL($1)",
        )
        .bind(vec!["weighing.scale.register", "weighing.ticket.register"])
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(actions, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_correction_never_reaches_a_code_of_another_company_or_scale(pool: PgPool) {
        let api = api(&pool).await;
        let seed = seeded(&api).await;
        let ticket_uri = format!("/tickets/{}", seed.ticket);
        let (_, other_scale) = api
            .owner(
                Method::POST,
                "/scales",
                Some(json!({
                    "name": "Balança da filial",
                    "responsible_user_id": api.world.scale.responsible_user_id()
                })),
            )
            .await;
        let (_, elsewhere) = api
            .send(&other_scale["data"]["id"], {
                let mut ticket = api.ticket();
                ticket["external_id"] = json!("5001");
                ticket
            })
            .await;
        let foreign_product = elsewhere["data"]["product"]["alias_id"].clone();
        let foreign_producer = elsewhere["data"]["participants"][0]["alias_id"].clone();
        let foreign_discount = elsewhere["data"]["discounts"][0]["alias_id"].clone();

        for body in [
            json!({ "reason": "Outra balança", "product": foreign_product }),
            json!({ "reason": "Outra balança", "participants": { "producer": foreign_producer } }),
            json!({
                "reason": "Outra balança",
                "discounts": [{ "alias_id": foreign_discount, "weight_kg": 100 }]
            }),
            json!({ "reason": "Não existe", "product": Uuid::now_v7() }),
        ] {
            let (status, answer) = api.owner(Method::PATCH, &ticket_uri, Some(body)).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{answer}");
            assert_eq!(answer["error"]["code"], "not_found");
        }
        let (_, kept) = api.owner(Method::GET, &ticket_uri, None).await;
        assert_eq!(kept["data"]["corrected"], false);
        assert_eq!(
            kept["data"]["product"]["alias_id"],
            json!(seed.product_alias)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_import_refuses_what_the_contract_does_not_allow_and_stores_nothing(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let cases: Vec<Case> = vec![
            (
                "a time without an offset",
                Box::new(|ticket| ticket["first_weighing_at"] = json!("2026-10-13T14:20:00")),
                StatusCode::BAD_REQUEST,
                "bad_request",
            ),
            (
                "a fractional weight",
                Box::new(|ticket| ticket["gross_weight_kg"] = json!(33000.5)),
                StatusCode::BAD_REQUEST,
                "bad_request",
            ),
            (
                "a weight as text",
                Box::new(|ticket| ticket["gross_weight_kg"] = json!("33000")),
                StatusCode::BAD_REQUEST,
                "bad_request",
            ),
            (
                "a missing required field",
                Box::new(|ticket| {
                    ticket.as_object_mut().unwrap().remove("scale_code");
                }),
                StatusCode::BAD_REQUEST,
                "bad_request",
            ),
            (
                "an unknown direction",
                Box::new(|ticket| ticket["direction"] = json!("entrada")),
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid",
            ),
            (
                "a gross weight below the tare",
                Box::new(|ticket| ticket["gross_weight_kg"] = json!(14000)),
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid",
            ),
            (
                "a second weighing before the first",
                Box::new(|ticket| {
                    ticket["second_weighing_at"] = json!("2026-10-13T14:19:00-03:00")
                }),
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid",
            ),
            (
                "discounts above the net weight",
                Box::new(|ticket| ticket["discounts"][0]["weight_kg"] = json!(18001)),
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid",
            ),
            (
                "two producers",
                Box::new(|ticket| {
                    ticket["participants"].as_array_mut().unwrap().push(
                        json!({ "partner_type": "producer", "external_id": "87", "name": "Outro" }),
                    )
                }),
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid",
            ),
            (
                "an unknown role",
                Box::new(|ticket| ticket["participants"][0]["partner_type"] = json!("vizinho")),
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid",
            ),
            (
                "the broker role, which scales don't have",
                Box::new(|ticket| ticket["participants"][0]["partner_type"] = json!("broker")),
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid",
            ),
            (
                "a percentage above one hundred",
                Box::new(|ticket| ticket["discounts"][0]["discount_percentage"] = json!("100.5")),
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid",
            ),
            (
                "a name with a control character",
                Box::new(|ticket| ticket["participants"][0]["name"] = json!("Magno\u{0}")),
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid",
            ),
        ];

        for (label, mutate, status, code) in cases {
            let mut ticket = api.ticket();
            mutate(&mut ticket);
            let (actual, body) = api.send(&scale["id"], ticket).await;
            assert_eq!(actual, status, "{label}: {body}");
            assert_eq!(body["error"]["code"], code, "{label}: {body}");
        }

        let mut not_an_id = api.ticket();
        not_an_id["scale_id"] = json!("balança");
        let (status, body) = api
            .call(
                As::Key(&["ticket:create"]),
                Method::POST,
                "/tickets",
                Some(not_an_id),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["error"]["code"], "bad_request");

        let stored: (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM weighing.tickets),
                    (SELECT count(*) FROM weighing.product_aliases)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(stored, (0, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn the_import_rejects_a_broker_like_an_unknown_role(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;

        for role in ["vizinho", "broker"] {
            let mut ticket = api.ticket();
            ticket["participants"][0]["partner_type"] = json!(role);

            let (status, body) = api.send(&scale["id"], ticket).await;

            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{role}: {body}");
            assert_eq!(body["error"]["code"], "invalid", "{role}: {body}");
            assert_eq!(body["error"]["field"], "partner_type", "{role}: {body}");
            assert_eq!(
                body["error"]["message"], "Tipo de parceiro inválido.",
                "{role}: {body}"
            );
        }

        let stored: (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM weighing.tickets),
                    (SELECT count(*) FROM weighing.participant_aliases),
                    (SELECT count(*) FROM weighing.ticket_participants)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(stored, (0, 0, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn the_import_rejects_an_employee_or_a_supplier_like_an_unknown_role(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;

        for role in ["employee", "supplier"] {
            let mut ticket = api.ticket();
            ticket["participants"][0]["partner_type"] = json!(role);

            let (status, body) = api.send(&scale["id"], ticket).await;

            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{role}: {body}");
            assert_eq!(body["error"]["code"], "invalid", "{role}: {body}");
            assert_eq!(body["error"]["field"], "partner_type", "{role}: {body}");
            assert_eq!(
                body["error"]["message"], "Tipo de parceiro inválido.",
                "{role}: {body}"
            );
        }

        let stored: (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM weighing.tickets),
                    (SELECT count(*) FROM weighing.participant_aliases),
                    (SELECT count(*) FROM weighing.ticket_participants)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(stored, (0, 0, 0));
    }

    #[sqlx::test(migrations = false)]
    async fn the_participant_codes_filter_accepts_an_employee_or_a_supplier_and_finds_nothing(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        api.send(&scale["id"], api.ticket()).await;

        for role in ["employee", "supplier"] {
            let (status, body) = api
                .owner(
                    Method::GET,
                    &format!("/participant-aliases?partner_type={role}"),
                    None,
                )
                .await;

            assert_eq!(status, StatusCode::OK, "{role}: {body}");
            assert_eq!(body["data"], json!([]), "{role}: {body}");
            assert_eq!(body["meta"]["total"], 0, "{role}: {body}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_ticket_list_filters_by_an_employee_or_a_supplier_role_and_finds_nothing(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        api.send(&scale["id"], api.ticket()).await;
        let partner_id = Uuid::now_v7();

        for role in ["employee", "supplier"] {
            let (status, body) = api
                .owner(
                    Method::GET,
                    &format!("/tickets?partner_id={partner_id}&partner_type={role}"),
                    None,
                )
                .await;
            let (without_partner, error) = api
                .owner(Method::GET, &format!("/tickets?partner_type={role}"), None)
                .await;

            assert_eq!(status, StatusCode::OK, "{role}: {body}");
            assert_eq!(body["data"], json!([]), "{role}: {body}");
            assert_eq!(body["meta"]["total"], 0, "{role}: {body}");
            assert_eq!(
                without_partner,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{role}: {error}"
            );
            assert_eq!(error["error"]["field"], "partner_type", "{role}: {error}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn decimals_come_back_as_strings_without_trailing_zeros(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let mut ticket = api.ticket();
        ticket["discounts"] = json!([
            { "external_id": "1", "name": "Umidade", "measured_value": "18.500", "discount_percentage": 3.125, "weight_kg": 100 },
            { "external_id": "2", "name": "Impureza", "measured_value": 0, "discount_percentage": "0.50", "weight_kg": 50 },
            { "external_id": "3", "name": "Quebra", "weight_kg": 0 }
        ]);

        let (status, created) = api.send(&scale["id"], ticket).await;
        let id = created["data"]["id"].as_str().unwrap();
        let (_, fetched) = api
            .owner(Method::GET, &format!("/tickets/{id}"), None)
            .await;

        assert_eq!(status, StatusCode::CREATED, "{created}");
        for body in [&created, &fetched] {
            let discounts = &body["data"]["discounts"];
            let by_code = |code: &str| {
                discounts
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|discount| discount["external_id"] == code)
                    .unwrap()
            };
            assert_eq!(by_code("1")["measured_value"], "18.5");
            assert_eq!(by_code("1")["discount_percentage"], "3.125");
            assert_eq!(by_code("2")["measured_value"], "0");
            assert_eq!(by_code("2")["discount_percentage"], "0.5");
            assert!(by_code("3")["measured_value"].is_null());
            assert!(by_code("3")["discount_percentage"].is_null());
            assert_eq!(body["data"]["discount_weight_kg"], "150");
            assert_eq!(body["data"]["final_weight_kg"], "17850");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn ticket_250_goes_to_the_stock_at_its_final_weight_exact_to_the_gram(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let mut ticket = api.ticket();
        ticket["external_id"] = json!("250");
        ticket["scale_code"] = json!("250");
        ticket["gross_weight_kg"] = json!(49300);
        ticket["discounts"][0]["discount_percentage"] = json!("2.5");
        ticket["discounts"][0]["weight_kg"] = json!(857.5);

        let (status, created) = api.send(&scale["id"], ticket).await;
        api.link(&created).await;
        crate::infra::jobs::request_ticket_stock(
            pool.clone(),
            crate::infra::database::testing::open_months(),
            crate::infra::database::testing::no_supplies(),
            None,
        )
        .await
        .unwrap();
        let id = created["data"]["id"].as_str().unwrap();
        let (_, fetched) = api
            .owner(Method::GET, &format!("/tickets/{id}"), None)
            .await;

        assert_eq!(status, StatusCode::CREATED, "{created}");
        assert!(created["data"]["stock_weight_kg"].is_null());
        let data = &fetched["data"];
        assert_eq!(data["net_weight_kg"], 34300);
        assert_eq!(data["discounts"][0]["weight_kg"], "857.5");
        assert_eq!(data["discount_weight_kg"], "857.5");
        assert_eq!(data["final_weight_kg"], "33442.5");
        assert_eq!(data["stock_weight_kg"], "33442.5");
        let requested = published::<TicketStockRequested>(&pool).await;
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0].quantity_grams, 33_442_500);
    }

    #[sqlx::test(migrations = false)]
    async fn a_discount_weight_comes_with_up_to_three_decimals_as_a_number_or_a_string(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let sent = |external_id: &str, weight: Value| {
            let mut ticket = api.ticket();
            ticket["external_id"] = json!(external_id);
            ticket["discounts"][0]["weight_kg"] = weight;
            ticket
        };

        let (grams, kept) = api.send(&scale["id"], sent("1", json!("728.875"))).await;
        let (whole, whole_body) = api.send(&scale["id"], sent("2", json!(857))).await;
        let (too_fine, too_fine_body) = api.send(&scale["id"], sent("3", json!(857.55555))).await;
        let (negative, negative_body) = api.send(&scale["id"], sent("4", json!(-1))).await;

        assert_eq!(grams, StatusCode::CREATED, "{kept}");
        assert_eq!(kept["data"]["discounts"][0]["weight_kg"], "728.875");
        assert_eq!(kept["data"]["final_weight_kg"], "17271.125");
        assert_eq!(whole, StatusCode::CREATED, "{whole_body}");
        assert_eq!(whole_body["data"]["discounts"][0]["weight_kg"], "857");
        for (status, body) in [(too_fine, too_fine_body), (negative, negative_body)] {
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
            assert_eq!(body["error"]["code"], "invalid");
            assert_eq!(body["error"]["field"], "discounts.0.weight_kg");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_discount_weight_sent_as_a_json_number_is_kept_to_the_gram(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let cases = [
            (json!(857.001), "857.001"),
            (json!(0.001), "0.001"),
            (json!(1234.567), "1234.567"),
            (json!(857.50), "857.5"),
            (json!(0), "0"),
        ];

        for (index, (weight, kept)) in cases.into_iter().enumerate() {
            let mut ticket = api.ticket();
            ticket["external_id"] = json!(format!("n{index}"));
            ticket["discounts"][0]["weight_kg"] = weight.clone();

            let (status, body) = api.send(&scale["id"], ticket).await;

            assert_eq!(status, StatusCode::CREATED, "{weight}: {body}");
            assert_eq!(body["data"]["discounts"][0]["weight_kg"], kept, "{weight}");
            assert_eq!(body["data"]["discount_weight_kg"], kept, "{weight}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_discount_weight_beyond_the_grams_is_refused_whatever_its_json_type(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;

        for (index, weight) in [json!(857.0001), json!("857.0001"), json!("-0.001")]
            .into_iter()
            .enumerate()
        {
            let mut ticket = api.ticket();
            ticket["external_id"] = json!(format!("r{index}"));
            ticket["discounts"][0]["weight_kg"] = weight.clone();

            let (status, body) = api.send(&scale["id"], ticket).await;

            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{weight}: {body}");
            assert_eq!(body["error"]["code"], "invalid", "{weight}");
            assert_eq!(body["error"]["field"], "discounts.0.weight_kg", "{weight}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_discount_above_the_net_weight_by_one_gram_is_refused_at_the_import(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let mut ticket = api.ticket();
        ticket["discounts"][0]["weight_kg"] = json!("18000.001");

        let (status, body) = api.send(&scale["id"], ticket).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "invalid");
        assert_eq!(body["error"]["field"], "discounts");
    }

    #[sqlx::test(migrations = false)]
    async fn a_correction_takes_discount_weights_with_decimals_as_the_import_does(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let (_, created) = api.send(&scale["id"], api.ticket()).await;
        let id = created["data"]["id"].as_str().unwrap();
        let alias_id = created["data"]["discounts"][0]["alias_id"].clone();
        let correction = |weight: Value| {
            Some(json!({
                "reason": "Desconto digitado errado",
                "discounts": [{ "alias_id": alias_id, "weight_kg": weight }]
            }))
        };

        let (refused, error) = api
            .owner(
                Method::PATCH,
                &format!("/tickets/{id}"),
                correction(json!("450.0001")),
            )
            .await;
        let (status, corrected) = api
            .owner(
                Method::PATCH,
                &format!("/tickets/{id}"),
                correction(json!("450.125")),
            )
            .await;

        assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
        assert_eq!(error["error"]["field"], "discounts.0.weight_kg");
        assert_eq!(status, StatusCode::OK, "{corrected}");
        assert_eq!(corrected["data"]["discounts"][0]["weight_kg"], "450.125");
        assert_eq!(corrected["data"]["final_weight_kg"], "17549.875");
        assert_eq!(corrected["data"]["stock_status"], "awaiting_links");
    }

    #[test]
    fn every_operation_documents_the_answers_its_usecase_can_give() {
        let spec = spec();
        for (path, methods) in spec["paths"].as_object().unwrap() {
            if path == "/tickets/{id}/purge" {
                let refused = methods["post"]["responses"].as_object().unwrap();
                assert!(refused.contains_key("422"));
                assert!(!refused.contains_key("200"));
                continue;
            }
            for (method, operation) in methods.as_object().unwrap() {
                let responses = operation["responses"].as_object().unwrap();
                let documented = |status: &str| responses.contains_key(status);
                for status in ["400", "401", "403", "500"] {
                    assert!(documented(status), "{method} {path} lacks {status}");
                }
                if path.contains("{id}") {
                    assert!(documented("404"), "{method} {path} lacks 404");
                }
                let refusing = method == "post"
                    || (method == "patch" && path != "/discount-aliases/{id}")
                    || (method == "delete" && path.starts_with("/tickets"));
                let lists = method == "get"
                    && !path.contains("{id}")
                    && path != "/scale-program"
                    && path != "/scale-reviews/summary";
                if refusing || lists {
                    assert!(documented("422"), "{method} {path} lacks 422");
                }
                let changes_a_record = method != "get"
                    && path != "/manual-tickets/duplicate-check"
                    && path != "/scales/{id}/open-tickets"
                    && !(method == "post" && (path == "/tickets" || path == "/scales"));
                if changes_a_record {
                    assert!(documented("409"), "{method} {path} lacks 409");
                }
                let success = responses
                    .keys()
                    .filter(|status| status.starts_with('2'))
                    .count();
                assert!(success >= 1, "{method} {path} has no success");
                for (status, response) in responses.iter().filter(|(status, _)| *status != "204") {
                    assert!(
                        response["content"]["application/json"]["schema"]["$ref"].is_string(),
                        "{method} {path} {status} has no body schema"
                    );
                }
                let security = operation["security"].as_array().unwrap();
                assert!(!security.is_empty(), "{method} {path} has no security");
            }
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_catch_up_header_is_checked_for_an_integration_key_and_never_echoed(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let mut ticket = api.ticket();
        ticket["scale_id"] = scale["id"].clone();

        let send = |headers: &'static [(&'static str, &'static str)], who: As| {
            let api = &api;
            let ticket = ticket.clone();
            async move {
                api.call_with(who, Method::POST, "/tickets", Some(ticket), headers)
                    .await
            }
        };
        let (bad, body) = send(
            &[("x-scale-catch-up", "not valid!")],
            As::Key(&["ticket:create"]),
        )
        .await;
        let (empty, _) = send(&[("x-scale-catch-up", "")], As::Key(&["ticket:create"])).await;
        let (long, _) = send(
            &[(
                "x-scale-catch-up",
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            )],
            As::Key(&["ticket:create"]),
        )
        .await;
        let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM weighing.tickets")
            .fetch_one(&pool)
            .await
            .unwrap();
        let (by_user, _) = send(&[("x-scale-catch-up", "not valid!")], As::Owner).await;
        let (good, body_ok) = send(
            &[("x-scale-catch-up", "0192f4a8-7c1d-7b52-a3e0-5f1d2c9b8a47")],
            As::Key(&["ticket:create"]),
        )
        .await;

        assert_eq!(bad, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "bad_request");
        assert_eq!(
            (empty, long),
            (StatusCode::BAD_REQUEST, StatusCode::BAD_REQUEST)
        );
        assert_eq!(stored, 0);
        assert_eq!(by_user, StatusCode::CREATED);
        assert_eq!(good, StatusCode::OK);
        assert!(!body_ok.to_string().contains("0192f4a8"));
    }

    fn observed(seconds_ago: i64) -> String {
        (chrono::Utc::now() - chrono::Duration::seconds(seconds_ago)).to_rfc3339()
    }

    fn presence(present: bool, seconds_ago: i64) -> Value {
        json!({ "present": present, "observed_at": observed(seconds_ago) })
    }

    #[sqlx::test(migrations = false)]
    async fn the_scale_reports_its_open_tickets_and_they_never_become_tickets(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let uri = format!("/scales/{}/open-tickets", scale["id"].as_str().unwrap());
        let body = json!({ "tickets": [
            { "external_id": "9001", "situation": "weighing", "gross_weight_kg": 33_000 },
            { "external_id": "9002", "situation": "awaiting_final_weight", "direction": "inbound" },
        ] });
        let key = As::Key(&["ticket:create"]);

        let (_, never) = api.owner(Method::GET, "/open-tickets", None).await;
        let (reported, _) = api.call(key, Method::PUT, &uri, Some(body.clone())).await;
        let (listed, open) = api.owner(Method::GET, "/open-tickets", None).await;
        let (_, tickets) = api.owner(Method::GET, "/tickets", None).await;
        send_ticket(&api, &scale, "9001").await;
        let (_, after) = api.owner(Method::GET, "/open-tickets", None).await;
        let (stranger, _) = api.call(As::Stranger, Method::PUT, &uri, Some(body)).await;
        let (_, theirs) = api
            .call(As::Stranger, Method::GET, "/open-tickets", None)
            .await;
        let (denied, _) = api
            .call(
                As::Key(&["ticket:create"]),
                Method::GET,
                "/open-tickets",
                None,
            )
            .await;

        assert_eq!(never["last_reported_at"], Value::Null);
        assert_eq!(reported, StatusCode::NO_CONTENT);
        assert_eq!(listed, StatusCode::OK, "{open}");
        assert_eq!(open["last_reported_at"], open["data"][0]["reported_at"]);
        assert_eq!(open["meta"]["total"], 2);
        assert_eq!(open["data"][0]["external_id"], "9001");
        assert_eq!(open["data"][0]["situation"], "weighing");
        assert_eq!(open["data"][0]["gross_weight_kg"], 33_000);
        assert_eq!(open["data"][0]["tare_weight_kg"], Value::Null);
        assert_eq!(open["data"][1]["direction"], "inbound");
        assert_eq!(tickets["meta"]["total"], 0);
        assert_eq!(after["meta"]["total"], 1);
        assert_eq!(after["data"][0]["external_id"], "9002");
        assert_eq!(stranger, StatusCode::NOT_FOUND);
        assert_eq!(theirs["meta"]["total"], 0);
        assert_eq!(theirs["last_reported_at"], Value::Null);
        assert_eq!(denied, StatusCode::FORBIDDEN);
    }

    async fn send_ticket(api: &Api, scale: &Value, external_id: &str) -> String {
        let mut body = api.ticket();
        body["scale_id"] = scale["id"].clone();
        body["external_id"] = json!(external_id);
        let (status, ticket) = api
            .call(
                As::Key(&["ticket:create"]),
                Method::POST,
                "/tickets",
                Some(body),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{ticket}");
        ticket["data"]["id"].as_str().unwrap().to_string()
    }

    async fn put_presence(
        api: &Api,
        scale: &Value,
        segment: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        api.call(
            As::Key(&["ticket:create"]),
            Method::PUT,
            &format!(
                "/scales/{}/tickets/{segment}/presence",
                scale["id"].as_str().unwrap()
            ),
            Some(body),
        )
        .await
    }

    async fn listed(api: &Api, query: &str) -> Vec<String> {
        let (status, list) = api
            .owner(Method::GET, &format!("/tickets?{query}"), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{list}");
        let mut ids: Vec<String> = list["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|ticket| ticket["id"].as_str().unwrap().to_string())
            .collect();
        ids.sort();
        ids
    }

    #[sqlx::test(migrations = false)]
    async fn awaiting_month_keeps_or_leaves_out_the_tickets_of_a_closed_month(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let waiting = send_ticket(&api, &scale, "9001").await;
        let refused = send_ticket(&api, &scale, "9002").await;
        let unlinked = send_ticket(&api, &scale, "9003").await;
        for (id, rejection) in [
            (&waiting, "period_closed"),
            (&refused, "insufficient_stock"),
        ] {
            sqlx::query(
                "UPDATE weighing.ticket_stock
                 SET stock_status = 'rejected', stock_rejection = $2
                 WHERE ticket_id = $1::uuid",
            )
            .bind(id.as_str())
            .bind(rejection)
            .execute(&pool)
            .await
            .unwrap();
        }
        let sorted = |ids: &[&String]| {
            let mut ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
            ids.sort();
            ids
        };

        for (query, expected) in [
            ("", sorted(&[&waiting, &refused, &unlinked])),
            ("awaiting_month=true", sorted(&[&waiting])),
            ("awaiting_month=false", sorted(&[&refused, &unlinked])),
            ("stock_status=rejected", sorted(&[&waiting, &refused])),
            (
                "stock_status=rejected&awaiting_month=false",
                sorted(&[&refused]),
            ),
        ] {
            assert_eq!(listed(&api, query).await, expected, "{query}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_held_ticket_names_the_deleted_one_until_a_person_decides_it(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let (_, created) = api.send(&scale["id"], api.ticket()).await;
        api.link(&created).await;
        let old = created["data"]["id"].as_str().unwrap();
        let redo = send_ticket(&api, &scale, "9002").await;
        for (id, status, rejection) in [
            (old, "posted", None),
            (redo.as_str(), "rejected", Some("period_closed")),
        ] {
            sqlx::query(
                "UPDATE weighing.ticket_stock
                 SET stock_status = $2, stock_rejection = $3,
                     stock_movement_id = CASE WHEN $3 IS NULL THEN gen_random_uuid() END
                 WHERE ticket_id = $1::uuid",
            )
            .bind(id)
            .bind(status)
            .bind(rejection)
            .execute(&pool)
            .await
            .unwrap();
        }
        put_presence(&api, &scale, "9001", presence(false, 30)).await;
        let read = async || {
            let (_, one) = api
                .owner(Method::GET, &format!("/tickets/{redo}"), None)
                .await;
            let (_, list) = api
                .owner(Method::GET, "/tickets?stock_status=rejected", None)
                .await;
            let (_, refused) = api.owner(Method::GET, "/tickets/refused", None).await;
            let line = &refused["data"][0];
            let named = [&one["data"], &list["data"][0], &line["ticket"]]
                .map(|ticket| ticket["old_ticket_in_review"].clone());
            (named, line["repost_blocker"].clone())
        };

        let (named, blocker) = read().await;
        let (status, refusal) = api
            .owner(
                Method::POST,
                &format!("/tickets/{redo}/repost"),
                Some(json!({})),
            )
            .await;
        let (kept, answer) = api
            .owner(
                Method::POST,
                &format!("/tickets/{old}/scale-removal/keep"),
                Some(json!({ "reason": "duplicate" })),
            )
            .await;
        let (named_after, blocker_after) = read().await;

        for ticket in named {
            assert_eq!(ticket, json!({ "ticket_id": old, "scale_code": "48213" }));
        }
        assert_eq!(blocker, "old_ticket_in_review");
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refusal}");
        assert_eq!(refusal["error"]["code"], "old_ticket_in_review");
        let message = refusal["error"]["message"].as_str().unwrap();
        assert!(
            message.contains("Revise o ticket 48213 em “Para revisar”, na aba “Exclusões”"),
            "{message}"
        );
        assert_eq!(kept, StatusCode::OK, "{answer}");
        assert!(named_after.iter().all(Value::is_null), "{named_after:?}");
        assert!(blocker_after.is_null(), "{blocker_after}");
    }

    #[sqlx::test(migrations = false)]
    async fn an_exit_is_relaunched_in_another_harvest_only_with_a_reason(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let mut outbound = api.ticket();
        outbound["direction"] = json!("outbound");
        let (_, created) = api.send(&scale["id"], outbound).await;
        api.link(&created).await;
        sqlx::query(
            "UPDATE weighing.ticket_stock
             SET stock_status = 'rejected', stock_rejection = 'insufficient_stock'",
        )
        .execute(&pool)
        .await
        .unwrap();
        let id = created["data"]["id"].as_str().unwrap();
        let uri = format!("/tickets/{id}/repost");
        let mut body = json!({ "harvest_id": api.world.harvest });

        let (refused, why) = api.owner(Method::POST, &uri, Some(body.clone())).await;
        body["reason"] = json!("Preferência do produtor");
        let (sent, ticket) = api.owner(Method::POST, &uri, Some(body)).await;

        assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY, "{why}");
        assert_eq!(why["error"]["code"], "invalid");
        assert_eq!(why["error"]["field"], "reason");
        assert_eq!(
            why["error"]["message"],
            "Informe o motivo da troca de safra."
        );
        assert_eq!(sent, StatusCode::OK, "{ticket}");
        assert_eq!(ticket["data"]["harvest_id"], json!(api.world.harvest));
    }

    #[sqlx::test(migrations = false)]
    async fn the_refused_tickets_come_with_the_balance_only_for_who_reads_balances(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let mut outbound = api.ticket();
        outbound["direction"] = json!("outbound");
        let (_, created) = api.send(&scale["id"], outbound).await;
        api.link(&created).await;
        send_ticket(&api, &scale, "9002").await;
        let id = created["data"]["id"].as_str().unwrap();
        sqlx::query(
            "UPDATE weighing.ticket_stock
             SET stock_status = 'rejected', stock_rejection = 'insufficient_stock'
             WHERE ticket_id = $1::uuid",
        )
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
        api.world.closed_months.close(
            api.world.company_id,
            chrono::NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
        );
        let uri = "/tickets/refused";

        let (status, by_owner) = api.owner(Method::GET, uri, None).await;
        let (key, by_key) = api
            .call(As::Key(&["ticket:read"]), Method::GET, uri, None)
            .await;
        let (_, by_stock_reader) = api
            .call(
                As::Key(&["ticket:read", "stock_balance:read"]),
                Method::GET,
                uri,
                None,
            )
            .await;
        let (denied, _) = api
            .call(As::Member(&["stock_balance:read"]), Method::GET, uri, None)
            .await;
        let (_, elsewhere) = api.call(As::Stranger, Method::GET, uri, None).await;
        let (invalid, why) = api
            .owner(Method::GET, "/tickets/refused?per_page=101", None)
            .await;
        put_presence(&api, &scale, "9001", presence(false, 30)).await;
        let (_, deleted) = api.owner(Method::GET, uri, None).await;

        assert_eq!(status, StatusCode::OK, "{by_owner}");
        assert_eq!(by_owner["meta"]["total"], 1);
        let refused = &by_owner["data"][0];
        assert_eq!(refused["ticket"]["id"], id);
        assert_eq!(refused["ticket"]["scale_code"], "48213");
        assert_eq!(refused["ticket"]["direction"], "outbound");
        assert_eq!(refused["ticket"]["net_weight_kg"], 18_000);
        assert_eq!(refused["ticket"]["final_weight_kg"], "17460");
        assert_eq!(refused["ticket"]["stock_rejection"], "insufficient_stock");
        assert_eq!(refused["ticket"]["closed_month"], "2026-10");
        assert_eq!(refused["ticket"]["product"]["product_name"], "Soja");
        assert_eq!(
            refused["ticket"]["participants"][0]["partner_name"],
            "Magno Antonio da Silva"
        );
        assert_eq!(refused["ticket"]["possible_duplicates"], json!([]));
        assert_eq!(refused["balance_kg"], "10000");
        assert_eq!(refused["balance_after_kg"], "-7460");
        assert_eq!(
            refused["balance_harvests"],
            json!([
                { "harvest_id": null, "harvest_name": null },
                { "harvest_id": api.world.harvest, "harvest_name": "Soja 2025/26" }
            ])
        );
        assert_eq!(refused["can_repost"], true);
        assert_eq!(refused["repost_blocker"], Value::Null);
        assert_eq!(deleted["data"][0]["can_repost"], false);
        assert_eq!(
            deleted["data"][0]["repost_blocker"],
            "ticket_removed_at_scale"
        );
        assert_eq!(key, StatusCode::OK);
        for hidden in ["balance_kg", "balance_after_kg", "balance_harvests"] {
            assert_eq!(by_key["data"][0][hidden], Value::Null);
        }
        assert_eq!(by_stock_reader["data"][0]["balance_after_kg"], "-7460");
        assert_eq!(denied, StatusCode::FORBIDDEN);
        assert_eq!(elsewhere["meta"]["total"], 0);
        assert_eq!(invalid, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(why["error"]["field"], "per_page");
    }

    #[sqlx::test(migrations = false)]
    async fn the_summary_counts_the_refused_loads_the_list_shows(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let stays = send_ticket(&api, &scale, "9001").await;
        let deleted = send_ticket(&api, &scale, "9002").await;
        sqlx::query(
            "UPDATE weighing.ticket_stock
             SET stock_status = 'rejected', stock_rejection = 'insufficient_stock'",
        )
        .execute(&pool)
        .await
        .unwrap();
        let read = async || {
            let (_, summary) = api.owner(Method::GET, "/scale-reviews/summary", None).await;
            let (_, list) = api.owner(Method::GET, "/tickets/refused", None).await;
            let shown: Vec<Value> = list["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|line| line["ticket"]["id"].clone())
                .collect();
            let summary = &summary["data"];
            assert_eq!(summary["rejected"], list["meta"]["total"]);
            assert_eq!(summary["ticket_ids"]["rejected"], json!(shown));
            shown
        };

        put_presence(&api, &scale, "9002", presence(false, 30)).await;
        let to_review = read().await;
        let (status, accepted) = api
            .owner(
                Method::POST,
                &format!("/tickets/{deleted}/scale-removal/revert"),
                Some(json!({ "reason": "test" })),
            )
            .await;

        assert_eq!(status, StatusCode::OK, "{accepted}");
        assert_eq!(accepted["data"]["scale_removal"]["status"], "excluded");
        assert_eq!(to_review.len(), 2);
        assert_eq!(read().await, [json!(stays)]);
    }

    #[sqlx::test(migrations = false)]
    async fn an_encoded_segment_reaches_the_route_with_its_decoded_id_and_never_another_route(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let plain = send_ticket(&api, &scale, "a/b").await;
        let dots = send_ticket(&api, &scale, "..").await;
        let percent = send_ticket(&api, &scale, "%2F").await;
        let spaced = send_ticket(&api, &scale, "a b").await;
        let accented = send_ticket(&api, &scale, "ção").await;
        let decoy = send_ticket(&api, &scale, "a").await;

        for (segment, expected) in [
            ("a%2Fb", &plain),
            ("%2e%2e", &dots),
            ("%252F", &percent),
            ("a%20b", &spaced),
            ("%C3%A7%C3%A3o", &accented),
        ] {
            let (status, body) = put_presence(&api, &scale, segment, presence(false, 30)).await;
            assert_eq!(status, StatusCode::NO_CONTENT, "{segment}: {body}");
            assert!(
                listed(&api, "removed_at_scale=true")
                    .await
                    .contains(expected),
                "{segment}"
            );
        }

        let deleted = listed(&api, "removed_at_scale=true").await;
        assert!(!deleted.contains(&decoy));
        assert_eq!(deleted.len(), 5);
    }

    #[sqlx::test(migrations = false)]
    async fn a_slash_that_is_not_encoded_adds_a_segment_and_reaches_no_route(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        send_ticket(&api, &scale, "a/b").await;

        let (status, _) = put_presence(&api, &scale, "a/b", presence(false, 30)).await;

        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(listed(&api, "removed_at_scale=true").await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_bad_id_in_the_path_is_422_before_any_lookup_and_an_unknown_one_is_404(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let long = "x".repeat(201);

        for segment in ["%00", "%0A", "%1F", "%7F", "%20", long.as_str()] {
            let (status, body) = put_presence(&api, &scale, segment, presence(false, 30)).await;
            assert_eq!(
                status,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{segment}: {body}"
            );
            assert_eq!(body["error"]["code"], "invalid");
            assert_eq!(body["error"]["field"], "external_id");
        }
        let (status, body) = put_presence(&api, &scale, "never-sent", presence(false, 30)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"]["code"], "scale_ticket_not_found");
        assert_eq!(
            body["error"]["message"],
            "Este ticket da balança não está no sistema."
        );
    }

    #[sqlx::test(migrations = false)]
    async fn another_companys_missing_and_removed_scales_answer_the_same_404(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        send_ticket(&api, &scale, "9001").await;
        let path = |id: &str| format!("/scales/{id}/tickets/9001/presence");
        let scale_id = scale["id"].as_str().unwrap().to_string();

        let stranger = api
            .call(
                As::Stranger,
                Method::PUT,
                &path(&scale_id),
                Some(presence(false, 30)),
            )
            .await;
        let missing = api
            .call(
                As::Key(&["ticket:create"]),
                Method::PUT,
                &path(&Uuid::now_v7().to_string()),
                Some(presence(false, 30)),
            )
            .await;
        let (status, _) = api
            .owner(Method::DELETE, &format!("/scales/{scale_id}"), None)
            .await;
        assert!(status.is_success());
        let removed = put_presence(&api, &scale, "9001", presence(false, 30)).await;

        assert_eq!(stranger.0, StatusCode::NOT_FOUND);
        assert_eq!(stranger, missing);
        assert_eq!(stranger, removed);
        assert_eq!(stranger.1["error"]["code"], "not_found");
    }

    #[sqlx::test(migrations = false)]
    async fn link_amounts_are_shown_only_to_the_owner_and_title_readers(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let id = send_ticket(&api, &scale, "9001").await;
        put_presence(
            &api,
            &scale,
            "9001",
            json!({ "present": false, "observed_at": observed(5) }),
        )
        .await;
        sqlx::query(
            "UPDATE weighing.ticket_scale_removals SET links = $2::jsonb
             WHERE ticket_id = $1::uuid",
        )
        .bind(&id)
        .bind(json!([{
            "kind": "title",
            "reference": "T-9",
            "record_id": Uuid::now_v7(),
            "detail": {
                "title_id": Uuid::now_v7(),
                "title_role": "other",
                "title_amount_cents": 150000,
                "title_settled_cents": 50000,
                "title_advance_cents": 20000
            }
        }]))
        .execute(&pool)
        .await
        .unwrap();
        let uri = format!("/tickets/{id}");
        let link = |body: &Value| body["data"]["scale_removal"]["links"][0].clone();

        let (_, owner) = api.owner(Method::GET, &uri, None).await;
        let (_, reader) = api
            .call(
                As::Member(&["ticket:read", "title:read"]),
                Method::GET,
                &uri,
                None,
            )
            .await;
        let (_, member) = api
            .call(As::Member(&["ticket:read"]), Method::GET, &uri, None)
            .await;
        let (_, key) = api
            .call(
                As::Key(&["ticket:read", "title:read"]),
                Method::GET,
                &uri,
                None,
            )
            .await;
        let (_, listed) = api
            .call(As::Member(&["ticket:read"]), Method::GET, "/tickets", None)
            .await;

        for body in [&owner, &reader] {
            assert_eq!(link(body)["detail"]["title_amount_cents"], 150000);
            assert_eq!(link(body)["detail"]["title_settled_cents"], 50000);
        }
        assert_eq!(link(&owner)["detail"]["title_advance_cents"], 20000);
        assert_eq!(link(&reader)["detail"].get("title_advance_cents"), None);
        for shown in [
            link(&member),
            link(&key),
            listed["data"][0]["scale_removal"]["links"][0].clone(),
        ] {
            assert_eq!(shown["kind"], "title");
            assert_eq!(shown["reference"], "T-9");
            assert_eq!(shown["detail"]["title_role"], "other");
            assert!(shown["detail"]["title_amount_cents"].is_null());
            assert!(shown["detail"]["title_settled_cents"].is_null());
            assert_eq!(shown["detail"].get("title_advance_cents"), None);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_body_and_the_permission_of_a_report_are_checked(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        send_ticket(&api, &scale, "9001").await;
        let path = format!(
            "/scales/{}/tickets/9001/presence",
            scale["id"].as_str().unwrap()
        );

        for (body, code, field) in [
            (json!({ "present": false }), "invalid", Some("observed_at")),
            (
                json!({ "observed_at": observed(5) }),
                "invalid",
                Some("present"),
            ),
            (
                json!({ "present": false, "observed_at": "2026-10-29T14:00:00" }),
                "invalid",
                Some("observed_at"),
            ),
            (
                json!({ "present": false, "observed_at": observed(5000) }),
                "invalid",
                Some("observed_at"),
            ),
            (
                json!({ "present": false, "observed_at": observed(-400) }),
                "clock_skew",
                None,
            ),
            (
                json!({ "present": true, "observed_at": observed(5), "removed_at_scale_at": observed(9) }),
                "invalid",
                Some("removed_at_scale_at"),
            ),
            (
                json!({ "present": false, "observed_at": observed(5), "source": "manual" }),
                "invalid",
                Some("source"),
            ),
        ] {
            let (status, answer) = put_presence(&api, &scale, "9001", body.clone()).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}: {answer}");
            assert_eq!(answer["error"]["code"], code, "{body}");
            assert_eq!(answer["error"]["field"].as_str(), field, "{body}");
        }
        let (status, _) = api
            .call(
                As::Key(&["ticket:read"]),
                Method::PUT,
                &path,
                Some(presence(false, 5)),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = api
            .call(
                As::Member(&["ticket:create", "ticket:read"]),
                Method::PUT,
                &path,
                Some(presence(false, 5)),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = api
            .call(
                As::Key(&["ticket:create"]),
                Method::POST,
                &path,
                Some(presence(false, 5)),
            )
            .await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
        assert!(listed(&api, "removed_at_scale=true").await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_deletion_is_reviewed_given_a_reason_and_decided_through_the_screens_routes(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let id = send_ticket(&api, &scale, "9001").await;
        let other = send_ticket(&api, &scale, "9002").await;

        let (status, _) = put_presence(
            &api,
            &scale,
            "9001",
            json!({ "present": false, "observed_at": observed(30), "removed_at_scale_at": observed(40), "source": "log" }),
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);

        let (_, shown) = api
            .owner(Method::GET, &format!("/tickets/{id}"), None)
            .await;
        let removal = &shown["data"]["scale_removal"];
        assert_eq!(removal["status"], "in_review");
        assert_eq!(removal["outcome"], "pending");
        assert_eq!(removal["origin"], "app_report");
        assert_eq!(removal["reasons"], json!(["auto_off", "backlog"]));
        assert!(removal["reason"].is_null());
        assert!(removal["removed_at_scale_at"].is_string());
        assert_eq!(
            shown["data"]["scale_removals"][0]["events"][0]["kind"],
            "detected"
        );
        assert_eq!(
            shown["data"]["scale_removals"][0]["events"][0]["actor"]["kind"],
            "integration"
        );
        let (_, clean) = api
            .owner(Method::GET, &format!("/tickets/{other}"), None)
            .await;
        assert!(clean["data"]["scale_removal"].is_null());
        assert_eq!(
            listed(&api, "scale_review=removal").await,
            std::slice::from_ref(&id)
        );
        let (_, rows) = api
            .owner(Method::GET, "/tickets?scale_review=removal", None)
            .await;
        assert_eq!(rows["data"][0]["scale_removal"]["status"], "in_review");
        assert!(rows["data"][0].get("scale_removals").is_none());
        assert_eq!(
            listed(&api, "scale_redo_target=true").await,
            std::slice::from_ref(&other)
        );

        let (status, summary) = api
            .call(
                As::Member(&["ticket:read"]),
                Method::GET,
                "/scale-reviews/summary",
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{summary}");
        assert_eq!(
            summary["data"],
            json!({
                "removals": 1, "changes": 0, "reasons_pending": 1,
                "months_closed": 0, "awaiting_links": 2, "rejected": 0,
                "possible_duplicates": 0, "single_discounts": 2, "can_decide": false,
                "ticket_ids": {
                    "removals": [id], "changes": [], "reasons_pending": [id],
                    "months_closed": [], "awaiting_links": [other, id], "rejected": [],
                    "possible_duplicates": [], "awaiting_approval": [],
                    "single_discounts": [other, id]
                }
            })
        );

        let (status, refused) = api
            .owner(
                Method::POST,
                &format!("/tickets/{id}/scale-removal/keep"),
                Some(json!({})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused["error"]["code"], "scale_removal_reason_required");
        assert_eq!(
            refused["error"]["message"],
            "Informe o motivo da exclusão antes de confirmar."
        );
        let (status, patched) = api
            .owner(
                Method::PATCH,
                &format!("/tickets/{id}"),
                Some(json!({ "reason": "Placa errada", "tractor_plate": "XYZ9A87" })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(patched["error"]["code"], "ticket_removed_at_scale");
        let (status, plain) = api
            .owner(
                Method::POST,
                &format!("/tickets/{id}/revert"),
                Some(json!({ "reason": "Peso errado" })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(plain["error"]["code"], "ticket_removed_at_scale");

        let (status, denied) = api
            .call(
                As::Key(&["ticket:update"]),
                Method::PUT,
                &format!("/tickets/{id}/scale-removal/reason"),
                Some(json!({ "reason": "test" })),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");
        let (status, short) = api
            .owner(
                Method::PUT,
                &format!("/tickets/{id}/scale-removal/reason"),
                Some(json!({ "reason": "other", "note": "curto" })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(short["error"]["field"], "note");
        let (status, reasoned) = api
            .call(
                As::Member(&["ticket:read", "ticket:update"]),
                Method::PUT,
                &format!("/tickets/{id}/scale-removal/reason"),
                Some(json!({ "reason": "duplicate" })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{reasoned}");
        assert_eq!(reasoned["data"]["scale_removal"]["reason"], "duplicate");
        assert_eq!(
            reasoned["data"]["scale_removal"]["reason_set_by"]["kind"],
            "user"
        );
        assert!(listed(&api, "scale_review=reason_pending").await.is_empty());

        let (status, kept) = api
            .call(
                As::Member(&["ticket:read", "ticket:update"]),
                Method::POST,
                &format!("/tickets/{id}/scale-removal/keep"),
                Some(json!({})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{kept}");
        assert_eq!(kept["data"]["scale_removal"]["status"], "kept");
        assert_eq!(kept["data"]["scale_removal"]["outcome"], "kept");
        assert!(kept["data"]["scale_removal"]["resolved_by"]["user_id"].is_string());
        assert_eq!(
            listed(&api, "scale_kept=true").await,
            std::slice::from_ref(&id)
        );
        let (_, summary) = api.owner(Method::GET, "/scale-reviews/summary", None).await;
        assert_eq!(
            summary["data"],
            json!({
                "removals": 0, "changes": 0, "reasons_pending": 0,
                "months_closed": 0, "awaiting_links": 2, "rejected": 0,
                "possible_duplicates": 0, "single_discounts": 2, "can_decide": true,
                "ticket_ids": {
                    "removals": [], "changes": [], "reasons_pending": [],
                    "months_closed": [], "awaiting_links": [other, id], "rejected": [],
                    "possible_duplicates": [], "awaiting_approval": [],
                    "single_discounts": [other, id]
                }
            })
        );
        let (status, again) = api
            .owner(
                Method::POST,
                &format!("/tickets/{id}/scale-removal/revert"),
                Some(json!({})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(again["error"]["code"], "scale_removal_not_in_review");

        let (status, _) = put_presence(&api, &scale, "9001", presence(true, 10)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, back) = api
            .owner(Method::GET, &format!("/tickets/{id}"), None)
            .await;
        assert_eq!(back["data"]["scale_removal"]["status"], "returned");
        assert_eq!(back["data"]["scale_removal"]["outcome"], "returned");
        assert!(listed(&api, "removed_at_scale=true").await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_review_says_whether_its_links_were_read(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let deleted = send_ticket(&api, &scale, "9001").await;
        let changed = send_ticket(&api, &scale, "9002").await;
        put_presence(&api, &scale, "9001", presence(false, 30)).await;
        let mut swap = api.ticket();
        swap["external_id"] = json!("9002");
        swap["third_party"] = json!(true);
        let (status, held) = api.send(&scale["id"], swap).await;
        assert_eq!(status, StatusCode::CONFLICT, "{held}");
        let read = || async {
            let (_, removal) = api
                .owner(Method::GET, &format!("/tickets/{deleted}"), None)
                .await;
            let (_, change) = api
                .owner(Method::GET, &format!("/tickets/{changed}"), None)
                .await;
            (
                removal["data"]["scale_removal"].clone(),
                change["data"]["scale_change"].clone(),
            )
        };

        let (removal, change) = read().await;
        assert_eq!(removal.get("links_checked_at"), Some(&Value::Null));
        assert_eq!(change.get("links_checked_at"), Some(&Value::Null));

        crate::infra::jobs::resolve_scale_removals(
            pool.clone(),
            Arc::new(FakeTicketLinkDirectory::default()),
            crate::infra::database::testing::open_months(),
            crate::infra::database::testing::no_supplies(),
            None,
            Arc::default(),
        )
        .await
        .unwrap();

        let (removal, change) = read().await;
        assert!(removal["links_checked_at"].is_string(), "{removal}");
        assert!(change["links_checked_at"].is_string(), "{change}");
        assert_eq!(change["status"], "in_review");
    }

    #[sqlx::test(migrations = false)]
    async fn what_is_linked_shows_its_amounts_only_with_title_read(pool: PgPool) {
        let mut api = api(&pool).await;
        let scale = api.scale().await;
        let id = send_ticket(&api, &scale, "9001").await;
        let links = Arc::new(FakeTicketLinkDirectory::default());
        links.link(
            api.world.company_id,
            id.parse().unwrap(),
            TicketLink {
                kind: TicketLinkKind::Sale,
                reference: None,
                record_id: Some(Uuid::now_v7()),
                detail: Some(TicketLinkDetail {
                    title_id: Some(Uuid::now_v7()),
                    title_amount_cents: Some(150_000),
                    title_settled_cents: Some(50_000),
                    title_advance_cents: Some(20_000),
                    ..TicketLinkDetail::default()
                }),
                allocated: false,
            },
        );
        api.router = ticket_links_router(pool, LinkedUndo::switched_on(links));
        let uri = format!("/tickets/{id}/links");

        let (owner, all) = api.owner(Method::GET, &uri, None).await;
        let (_, both) = api
            .call(
                As::Member(&["ticket:read", "title:read", "contract:read"]),
                Method::GET,
                &uri,
                None,
            )
            .await;
        let (_, titles) = api
            .call(
                As::Member(&["ticket:read", "title:read"]),
                Method::GET,
                &uri,
                None,
            )
            .await;
        let (reader, bare) = api
            .call(As::Member(&["ticket:read"]), Method::GET, &uri, None)
            .await;
        let (denied, _) = api
            .call(As::Member(&["ticket:update"]), Method::GET, &uri, None)
            .await;
        let (stranger, _) = api.call(As::Stranger, Method::GET, &uri, None).await;

        assert_eq!(owner, StatusCode::OK, "{all}");
        assert_eq!(all["data"][0]["kind"], "sale");
        assert_eq!(all["data"][0]["detail"]["title_amount_cents"], 150_000);
        assert_eq!(all["data"][0]["detail"]["title_settled_cents"], 50_000);
        assert_eq!(all["data"][0]["detail"]["title_advance_cents"], 20_000);
        assert_eq!(both["data"][0]["detail"]["title_advance_cents"], 20_000);
        assert_eq!(titles["data"][0]["detail"]["title_settled_cents"], 50_000);
        for hidden in [&titles, &bare] {
            assert_eq!(hidden["data"][0]["detail"].get("title_advance_cents"), None);
        }
        assert_eq!(reader, StatusCode::OK, "{bare}");
        assert_eq!(bare.get("undo_refused"), Some(&Value::Null));
        assert_eq!(bare["data"][0]["kind"], "sale");
        assert_eq!(bare["data"][0]["detail"]["title_amount_cents"], Value::Null);
        assert_eq!(
            bare["data"][0]["detail"]["title_settled_cents"],
            Value::Null
        );
        assert_eq!(denied, StatusCode::FORBIDDEN);
        assert_eq!(stranger, StatusCode::NOT_FOUND);
    }

    #[sqlx::test(migrations = false)]
    async fn who_may_not_undo_a_linked_ticket_reads_before_it_the_words_of_the_refusal(
        pool: PgPool,
    ) {
        let links = Arc::new(FakeTicketLinkDirectory::default());
        let linked_undo = LinkedUndo::switched_on(links.clone());
        let mut api = api_undoing(&pool, linked_undo.clone()).await;
        api.router = api
            .router
            .merge(ticket_links_router(pool.clone(), linked_undo));
        let posted = posted_in(&api, &pool, "inbound", Some(None)).await;
        let id = posted["id"].as_str().unwrap();
        links.link(api.world.company_id, id.parse().unwrap(), nota("1234"));
        let uri = format!("/tickets/{id}");
        let revert = format!("{uri}/revert");
        let clerk = || As::Member(&["ticket:read", "ticket:update"]);
        let reason = || Some(json!({ "reason": "Peso errado" }));

        let (_, told) = api
            .call(clerk(), Method::GET, &format!("{uri}/links"), None)
            .await;
        let (refused, body) = api.call(clerk(), Method::POST, &revert, reason()).await;

        assert_eq!(refused, StatusCode::FORBIDDEN, "{body}");
        assert_eq!(body["error"]["code"], "forbidden");
        assert!(told["undo_refused"].is_string(), "{told}");
        assert_eq!(body["error"]["message"], told["undo_refused"]);

        links.fail_for(id.parse().unwrap());
        let (unread, body) = api.owner(Method::POST, &revert, reason()).await;
        let (_, kept) = api.owner(Method::GET, &uri, None).await;

        assert_eq!(unread, StatusCode::SERVICE_UNAVAILABLE, "{body}");
        assert_eq!(body["error"]["code"], "links_unavailable");
        assert_eq!(kept["data"]["stock_status"], "posted");
    }

    #[sqlx::test(migrations = false)]
    async fn estornar_with_the_reason_in_the_form_excludes_a_ticket_out_of_the_stock(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let id = send_ticket(&api, &scale, "9001").await;
        put_presence(&api, &scale, "9001", presence(false, 30)).await;

        let (status, denied) = api
            .call(
                As::Member(&["ticket:read"]),
                Method::POST,
                &format!("/tickets/{id}/scale-removal/revert"),
                Some(json!({ "reason": "test" })),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");
        let (status, unknown) = api
            .owner(
                Method::POST,
                &format!("/tickets/{id}/scale-removal/revert"),
                Some(json!({ "reason": "test", "extra": 1 })),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{unknown}");
        let (status, reverted) = api
            .owner(
                Method::POST,
                &format!("/tickets/{id}/scale-removal/revert"),
                Some(json!({ "reason": "test" })),
            )
            .await;

        assert_eq!(status, StatusCode::OK, "{reverted}");
        let removal = &reverted["data"]["scale_removal"];
        assert_eq!(removal["status"], "excluded");
        assert_eq!(removal["outcome"], "not_in_stock");
        assert_eq!(removal["reason"], "test");
        let (status, repost) = api
            .owner(
                Method::POST,
                &format!("/tickets/{id}/repost"),
                Some(json!({})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(repost["error"]["code"], "ticket_removed_at_scale");
        let (status, purge) = api
            .owner(Method::POST, &format!("/tickets/{id}/purge"), None)
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{purge}");
        assert_eq!(purge["error"]["code"], "ticket_never_purged");
    }

    #[sqlx::test(migrations = false)]
    async fn a_ticket_removed_in_the_system_conflicts_over_http(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let id = send_ticket(&api, &scale, "9001").await;
        api.owner(
            Method::DELETE,
            &format!("/tickets/{id}"),
            Some(json!({ "reason": "Pesagem repetida" })),
        )
        .await;

        let (status, body) = put_presence(&api, &scale, "9001", presence(false, 30)).await;

        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"]["code"], "ticket_conflict");
    }

    #[sqlx::test(migrations = false)]
    async fn the_sixth_episode_in_a_day_answers_429_with_its_own_code(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        send_ticket(&api, &scale, "9001").await;
        for index in 0..5 {
            put_presence(&api, &scale, "9001", presence(false, 200 - index * 40)).await;
            put_presence(&api, &scale, "9001", presence(true, 180 - index * 40)).await;
        }

        let (status, body) = put_presence(&api, &scale, "9001", presence(false, 5)).await;

        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(body["error"]["code"], "scale_removal_limit");
        assert_eq!(
            body["error"]["message"],
            "Este ticket mudou muitas vezes na balança hoje. Tente novamente mais tarde."
        );
    }

    fn manual_body(api: &Api) -> Value {
        json!({
            "direction": "inbound",
            "product_id": api.world.soybean,
            "partners": { "producer": api.world.magno, "driver": api.world.joao },
            "gross_weight_kg": 45000,
            "tare_weight_kg": 15000,
            "second_weighing_at": "2026-10-13T14:55:00-03:00",
            "tractor_plate": "abc-1d23",
            "trailer_plates": ["DEF2G34"],
            "reason": "other",
            "reason_text": "Balança da filial em manutenção",
            "source_document": "000123"
        })
    }

    #[sqlx::test(migrations = false)]
    async fn a_manual_ticket_answers_its_origin_and_manual_data_and_the_list_drops_the_reason_text(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let (_, scale_ticket) = api.send(&scale["id"], api.ticket()).await;
        let creator = As::Member(&["manual_ticket:create", "ticket:read"]);

        let (status, created) = api
            .call(
                creator,
                Method::POST,
                "/manual-tickets",
                Some(manual_body(&api)),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        let data = &created["data"];
        assert_eq!(data["origin"], "manual");
        assert_eq!(data["scale_code"], "M-1");
        assert_eq!(data["external_id"], "M-1");
        for field in [
            "scale_id",
            "scale_name",
            "scale_responsible_user_id",
            "scale_responsible_name",
        ] {
            assert!(data[field].is_null(), "{field}");
        }
        assert!(data["product"]["external_id"].is_null());
        assert!(data["product"]["name"].is_null());
        assert_eq!(data["product"]["product_name"], "Soja");
        assert!(data["participants"][0]["external_id"].is_null());
        assert_eq!(
            data["participants"][0]["partner_name"],
            "Magno Antonio da Silva"
        );
        assert_eq!(
            data["manual"],
            json!({
                "number": 1,
                "reason": "other",
                "source_document": "000123",
                "reason_text": "Balança da filial em manutenção",
                "created_by_user_id": api.user_id,
                "created_by_name": null,
                "via_assistant": false,
                "approval": {
                    "status": "waiting",
                    "version": 0,
                    "decided_at": null,
                    "decided_by_user_id": null,
                    "decided_by_name": null,
                    "reason": null,
                },
            })
        );
        assert_eq!(data["stock_status"], "rejected");
        assert_eq!(data["stock_rejection"], "awaiting_approval");

        let id = data["id"].as_str().unwrap();
        let (_, shown) = api
            .call(
                As::Member(&["ticket:read"]),
                Method::GET,
                &format!("/tickets/{id}"),
                None,
            )
            .await;
        assert_eq!(shown["data"]["manual"], data["manual"]);

        let (status, list) = api
            .call(
                As::Member(&["ticket:read"]),
                Method::GET,
                "/tickets?origin=manual",
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{list}");
        assert_eq!(list["meta"]["total"], 1);
        assert_eq!(
            list["data"][0]["manual"],
            json!({ "number": 1, "reason": "other", "source_document": "000123" })
        );

        let scale_id = scale_ticket["data"]["id"].as_str().unwrap();
        let (_, old) = api
            .owner(Method::GET, &format!("/tickets/{scale_id}"), None)
            .await;
        assert_eq!(old["data"]["origin"], "scale");
        assert!(old["data"]["manual"].is_null());
        assert_eq!(old["data"]["scale_id"], scale["id"]);
        assert_eq!(old["data"]["scale_name"], "Balança da matriz");
        assert_eq!(old["data"]["product"]["external_id"], "3");
    }

    #[sqlx::test(migrations = false)]
    async fn a_manual_ticket_needs_the_plate_and_takes_no_reason(pool: PgPool) {
        let api = api(&pool).await;
        let shortest = || {
            json!({
                "direction": "inbound",
                "product_id": api.world.soybean,
                "partners": { "producer": api.world.magno },
                "gross_weight_kg": 45000,
                "tare_weight_kg": 15000,
                "second_weighing_at": "2026-10-13T14:55:00-03:00",
                "tractor_plate": "ABC1D23"
            })
        };
        let mut absent = shortest();
        absent.as_object_mut().unwrap().remove("tractor_plate");
        let mut null = shortest();
        null["tractor_plate"] = Value::Null;
        let mut blank = shortest();
        blank["tractor_plate"] = json!(" - ");
        let mut words = shortest();
        words["tractor_plate"] = json!("SEM PLACA");
        for body in [absent, null, blank, words] {
            let (status, refused) = api.owner(Method::POST, "/manual-tickets", Some(body)).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
            assert_eq!(refused["error"]["code"], "invalid");
            assert_eq!(refused["error"]["field"], "tractor_plate");
            assert_eq!(refused["error"]["message"], "Informe a placa do cavalo.");
        }

        let mut null_reason = shortest();
        null_reason["reason"] = Value::Null;
        for body in [shortest(), null_reason] {
            let (status, created) = api.owner(Method::POST, "/manual-tickets", Some(body)).await;
            assert_eq!(status, StatusCode::CREATED, "{created}");
            let uri = format!("/tickets/{}", created["data"]["id"].as_str().unwrap());
            let (_, shown) = api.owner(Method::GET, &uri, None).await;
            assert_eq!(shown["data"]["manual"]["reason"], "other");
            assert_eq!(shown["data"]["manual"]["reason_text"], "Não informado");
            assert_eq!(shown["data"]["stock_rejection"], "awaiting_approval");
        }
        let (_, list) = api.owner(Method::GET, "/tickets", None).await;
        assert_eq!(list["meta"]["total"], 2);
    }

    #[sqlx::test(migrations = false)]
    async fn only_people_with_the_permission_create_or_check_and_unknown_roles_are_refused(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        for who in [
            As::Member(&["ticket:create", "ticket:read"]),
            As::Key(&["ticket:create", "manual_ticket:create"]),
        ] {
            let (status, _) = api
                .call(
                    who,
                    Method::POST,
                    "/manual-tickets",
                    Some(manual_body(&api)),
                )
                .await;
            assert_eq!(status, StatusCode::FORBIDDEN);
        }
        let (status, _) = api
            .call(
                As::Key(&["manual_ticket:create"]),
                Method::POST,
                "/manual-tickets/duplicate-check",
                Some(json!({ "direction": "inbound", "second_weighing_at": "2026-10-13T14:55:00-03:00", "tractor_plate": "ABC1D23" })),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let mut body = manual_body(&api);
        body["partners"]["broker"] = json!(api.world.joao);
        let (status, _) = api
            .call(As::Owner, Method::POST, "/manual-tickets", Some(body))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let mut heavy = manual_body(&api);
        heavy["gross_weight_kg"] = json!(60000);
        let (status, refused) = api
            .call(
                As::Owner,
                Method::POST,
                "/manual-tickets",
                Some(heavy.clone()),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused["error"]["code"], "weight_confirmation_required");
        heavy["weight_confirmed"] = json!(true);
        let (status, _) = api
            .call(As::Owner, Method::POST, "/manual-tickets", Some(heavy))
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }

    #[sqlx::test(migrations = false)]
    async fn the_duplicate_check_answers_matches_only_to_a_ticket_reader_and_never_a_plate(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        api.send(&scale["id"], api.ticket()).await;
        let body = json!({
            "tractor_plate": "abc1d23",
            "direction": "inbound",
            "second_weighing_at": "2026-10-13T20:00:00-03:00"
        });

        let (status, reader) = api
            .call(
                As::Member(&["manual_ticket:create", "ticket:read"]),
                Method::POST,
                "/manual-tickets/duplicate-check",
                Some(body.clone()),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{reader}");
        assert_eq!(reader["data"]["count"], 1);
        assert_eq!(reader["data"]["matches"][0]["code"], "48213");
        assert_eq!(reader["data"]["matches"][0]["origin"], "scale");
        assert!(!reader.to_string().contains("ABC1D23"));

        let (_, clerk) = api
            .call(
                As::Member(&["manual_ticket:create"]),
                Method::POST,
                "/manual-tickets/duplicate-check",
                Some(body),
            )
            .await;
        assert_eq!(clerk, json!({ "data": { "count": 1 } }));
    }

    #[sqlx::test(migrations = false)]
    async fn the_alias_routes_never_reach_a_manual_alias(pool: PgPool) {
        let api = api(&pool).await;
        let (_, created) = api
            .call(
                As::Owner,
                Method::POST,
                "/manual-tickets",
                Some(manual_body(&api)),
            )
            .await;
        let product = created["data"]["product"]["alias_id"].as_str().unwrap();
        let producer = created["data"]["participants"][0]["alias_id"]
            .as_str()
            .unwrap();

        for (uri, patch) in [
            (
                format!("/product-aliases/{product}"),
                json!({ "product_id": api.world.soybean }),
            ),
            (
                format!("/participant-aliases/{producer}"),
                json!({ "partner_id": api.world.magno }),
            ),
        ] {
            let (status, _) = api.owner(Method::GET, &uri, None).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
            let (status, body) = api.owner(Method::PATCH, &uri, Some(patch)).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri} {body}");
        }
        let (_, list) = api.owner(Method::GET, "/participant-aliases", None).await;
        assert_eq!(list["meta"]["total"], 0);
        let (_, scales) = api.owner(Method::GET, "/scales", None).await;
        assert_eq!(scales["meta"]["total"], 0);
    }

    async fn manual_ticket_id(api: &Api) -> String {
        let (status, created) = api
            .call(
                As::Owner,
                Method::POST,
                "/manual-tickets",
                Some(manual_body(api)),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        created["data"]["id"].as_str().unwrap().to_string()
    }

    #[sqlx::test(migrations = false)]
    async fn a_manual_ticket_is_corrected_over_http_with_registry_ids(pool: PgPool) {
        let api = api(&pool).await;
        let id = manual_ticket_id(&api).await;
        let uri = format!("/tickets/{id}");

        let (status, body) = api
            .call(
                As::Member(&["ticket:update"]),
                Method::PATCH,
                &uri,
                Some(json!({
                    "reason": "Motorista e documento errados",
                    "partners": { "driver": null, "carrier": api.world.joao },
                    "source_document": "NF 99",
                    "tractor_plate": "XYZ9A87"
                })),
            )
            .await;

        assert_eq!(status, StatusCode::OK, "{body}");
        let data = &body["data"];
        assert_eq!(data["origin"], "manual");
        assert_eq!(data["manual"]["source_document"], "NF 99");
        assert_eq!(data["manual"]["number"], 1);
        assert_eq!(data["scale_code"], "M-1");
        assert!(data["scale_id"].is_null());
        let roles: Vec<&str> = data["participants"]
            .as_array()
            .unwrap()
            .iter()
            .map(|participant| participant["partner_type"].as_str().unwrap())
            .collect();
        assert!(roles.contains(&"carrier") && !roles.contains(&"driver"));
        let (status, cleared) = api
            .owner(
                Method::PATCH,
                &uri,
                Some(json!({ "reason": "Sem documento", "source_document": null })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{cleared}");
        assert!(cleared["data"]["manual"]["source_document"].is_null());
    }

    #[sqlx::test(migrations = false)]
    async fn a_manual_ticket_waits_is_refused_and_approved_over_http(pool: PgPool) {
        const APPROVER: As = As::Member(&["manual_ticket:manage", "ticket:read"]);
        let api = api(&pool).await;
        let id = manual_ticket_id(&api).await;
        let uri = format!("/tickets/{id}");

        let (_, waiting) = api.owner(Method::GET, &uri, None).await;
        let approval = &waiting["data"]["manual"]["approval"];
        assert_eq!(approval["status"], "waiting");
        assert!(approval["decided_at"].is_null());
        let (_, summary) = api.owner(Method::GET, "/scale-reviews/summary", None).await;
        assert_eq!(summary["data"]["awaiting_approval"], 1);
        assert_eq!(summary["data"]["rejected"], 0);

        let refuse = format!("/manual-tickets/{id}/refuse");
        let approve = format!("/manual-tickets/{id}/approve");
        let version = json!({ "version": approval["version"] });
        for who in [
            As::Member(&["manual_ticket:create", "ticket:update", "ticket:read"]),
            As::Key(&["manual_ticket:manage", "ticket:read"]),
        ] {
            let (status, _) = api
                .call(who, Method::POST, &approve, Some(version.clone()))
                .await;
            assert_eq!(status, StatusCode::FORBIDDEN);
        }
        let (status, _) = api
            .call(As::Stranger, Method::POST, &approve, Some(version.clone()))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, body) = api
            .owner(
                Method::POST,
                &refuse,
                Some(json!({ "version": approval["version"], "reason": "" })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["field"], "reason");

        let (status, refused) = api
            .call(
                APPROVER,
                Method::POST,
                &refuse,
                Some(json!({ "version": approval["version"], "reason": "Peso não confere" })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{refused}");
        let approval = &refused["data"]["manual"]["approval"];
        assert_eq!(approval["status"], "refused");
        assert_eq!(approval["reason"], "Peso não confere");
        assert_eq!(approval["decided_by_user_id"], json!(api.user_id));

        let (status, body) = api.owner(Method::POST, &approve, Some(version)).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"]["code"], "conflict");
        let (status, approved) = api
            .call(
                APPROVER,
                Method::POST,
                &approve,
                Some(json!({ "version": approval["version"] })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{approved}");
        assert_eq!(approved["data"]["stock_status"], "requested");
        assert_eq!(approved["data"]["manual"]["approval"]["status"], "approved");
        let (_, summary) = api.owner(Method::GET, "/scale-reviews/summary", None).await;
        assert!(summary["data"].get("awaiting_approval").is_none());
        let (status, _) = api
            .owner(Method::GET, "/tickets?manual_approval=other", None)
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[sqlx::test(migrations = false)]
    async fn a_manual_ticket_takes_percentages_over_http_and_answers_the_kilograms(pool: PgPool) {
        let api = api(&pool).await;
        let mut body = manual_body(&api);
        body["manual_discounts"] = json!({ "moisture": "4", "impurity": 1 });

        let (status, created) = api.owner(Method::POST, "/manual-tickets", Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        let data = &created["data"];
        let shown: Vec<_> = data["discounts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|discount| {
                json!([
                    discount["external_id"],
                    discount["name"],
                    discount["discount_percentage"],
                    discount["weight_kg"]
                ])
            })
            .collect();
        assert_eq!(
            shown,
            [
                json!(["moisture", "Umidade", "4", "1200"]),
                json!(["impurity", "Impureza", "1", "300"])
            ]
        );
        assert_eq!(data["final_weight_kg"], "28500");

        let (_, listed) = api.owner(Method::GET, "/discount-aliases", None).await;
        assert_eq!(listed["meta"]["total"], 0, "a manual kind is no scale code");

        let uri = format!("/tickets/{}", data["id"].as_str().unwrap());
        let correction = |discounts: Value| json!({ "reason": "Desconto errado", "manual_discounts": discounts });
        for (discounts, status, code, field) in [
            (
                json!({ "burnt": "101" }),
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid",
                json!("manual_discounts.burnt"),
            ),
            (
                json!({ "shrinkage": "1" }),
                StatusCode::BAD_REQUEST,
                "bad_request",
                Value::Null,
            ),
        ] {
            let (answered, refused) = api
                .owner(Method::PATCH, &uri, Some(correction(discounts)))
                .await;
            assert_eq!(answered, status, "{refused}");
            assert_eq!(refused["error"]["code"], code);
            assert_eq!(refused["error"]["field"], field);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_manual_correction_answers_the_weight_confirmation_and_refuses_scale_fields(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let id = manual_ticket_id(&api).await;
        let uri = format!("/tickets/{id}");

        let (status, refused) = api
            .owner(
                Method::PATCH,
                &uri,
                Some(json!({ "reason": "Peso errado", "gross_weight_kg": 70000 })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(refused["error"]["code"], "weight_confirmation_required");
        assert_eq!(refused["error"]["field"], "gross_weight_kg");

        for (field, value) in [
            ("scale_code", json!("123")),
            ("third_party", json!(true)),
            ("gross_weight_kg", json!(100001)),
        ] {
            let mut patch = json!({ "reason": "Tentativa", "weight_confirmed": true });
            patch[field] = value;
            let (status, body) = api.owner(Method::PATCH, &uri, Some(patch)).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{field} {body}");
            assert_eq!(body["error"]["code"], "invalid", "{field}");
            assert_eq!(body["error"]["field"], field);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_manual_fields_are_refused_on_a_scale_ticket_and_by_another_company(pool: PgPool) {
        let api = api(&pool).await;
        let scale = api.scale().await;
        let (_, created) = api.send(&scale["id"], api.ticket()).await;
        let scale_uri = format!("/tickets/{}", created["data"]["id"].as_str().unwrap());
        let manual_id = manual_ticket_id(&api).await;

        for (field, value) in [
            ("product_id", json!(api.world.soybean)),
            ("partners", json!({ "driver": null })),
            ("own_stock", json!(true)),
            ("source_document", json!("1")),
        ] {
            let mut patch = json!({ "reason": "Tentativa" });
            patch[field] = value;
            let (status, body) = api.owner(Method::PATCH, &scale_uri, Some(patch)).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{field} {body}");
            assert_eq!(body["error"]["field"], field);
        }
        let (status, _) = api
            .call(
                As::Stranger,
                Method::PATCH,
                &format!("/tickets/{manual_id}"),
                Some(json!({ "reason": "Invasão", "tractor_plate": null })),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = api
            .call(
                As::Member(&["manual_ticket:create", "ticket:read"]),
                Method::PATCH,
                &format!("/tickets/{manual_id}"),
                Some(json!({ "reason": "Sem permissão", "tractor_plate": null })),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
}
