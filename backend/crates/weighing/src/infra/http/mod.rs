mod aliases;
mod enums;
mod scales;
mod tickets;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post};
use sqlx::PgPool;
use utoipa::OpenApi;

use crate::application::ports::harvest_catalog::HarvestCatalog;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::usecases::{
    discount_alias, participant_alias, product_alias, scale, ticket,
};
use crate::infra::database::{PgAliasRepository, PgScaleRepository, PgTicketRepository};

#[derive(OpenApi)]
#[openapi(
    paths(
        scales::register,
        scales::list,
        scales::get,
        scales::update,
        scales::remove,
        scales::purge,
        tickets::register,
        tickets::list,
        tickets::summary,
        tickets::get,
        tickets::remove,
        tickets::purge,
        tickets::repost,
        tickets::revert,
        aliases::list_participants,
        aliases::get_participant,
        aliases::update_participant,
        aliases::list_products,
        aliases::get_product,
        aliases::update_product,
        aliases::list_discounts,
        aliases::get_discount,
    ),
    components(schemas(shared_kernel::http::ErrorBody, shared_kernel::PageMeta)),
    tags((name = "weighing", description = "Balanças, tickets e códigos das balanças"))
)]
pub struct ApiDoc;

pub(crate) struct UseCases {
    register_scale: scale::register::RegisterScaleUseCase,
    list_scales: scale::list::ListScalesUseCase,
    get_scale: scale::get::GetScaleUseCase,
    update_scale: scale::update::UpdateScaleUseCase,
    remove_scale: scale::remove::RemoveScaleUseCase,
    purge_scale: scale::purge::PurgeScaleUseCase,
    register_ticket: ticket::register::RegisterTicketUseCase,
    list_tickets: ticket::list::ListTicketsUseCase,
    summarize_tickets: ticket::summary::SummarizeTicketsUseCase,
    get_ticket: ticket::get::GetTicketUseCase,
    remove_ticket: ticket::remove::RemoveTicketUseCase,
    purge_ticket: ticket::purge::PurgeTicketUseCase,
    repost_ticket: ticket::repost::RepostTicketUseCase,
    revert_ticket: ticket::revert::RevertTicketUseCase,
    list_participant_aliases: participant_alias::list::ListParticipantAliasesUseCase,
    get_participant_alias: participant_alias::get::GetParticipantAliasUseCase,
    update_participant_alias: participant_alias::update::UpdateParticipantAliasUseCase,
    list_product_aliases: product_alias::list::ListProductAliasesUseCase,
    get_product_alias: product_alias::get::GetProductAliasUseCase,
    update_product_alias: product_alias::update::UpdateProductAliasUseCase,
    list_discount_aliases: discount_alias::list::ListDiscountAliasesUseCase,
    get_discount_alias: discount_alias::get::GetDiscountAliasUseCase,
}

pub(crate) type State = axum::extract::State<Arc<UseCases>>;

pub(crate) fn router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    products: Arc<dyn ProductCatalog>,
    memberships: Arc<dyn MembershipDirectory>,
    harvests: Arc<dyn HarvestCatalog>,
) -> Router {
    let scales = Arc::new(PgScaleRepository::new(pool.clone()));
    let tickets = Arc::new(PgTicketRepository::new(pool.clone()));
    let aliases = Arc::new(PgAliasRepository::new(pool));

    let usecases = Arc::new(UseCases {
        register_scale: scale::register::RegisterScaleUseCase::new(
            scales.clone(),
            memberships.clone(),
        ),
        list_scales: scale::list::ListScalesUseCase::new(scales.clone()),
        get_scale: scale::get::GetScaleUseCase::new(scales.clone()),
        update_scale: scale::update::UpdateScaleUseCase::new(scales.clone(), memberships),
        remove_scale: scale::remove::RemoveScaleUseCase::new(scales.clone()),
        purge_scale: scale::purge::PurgeScaleUseCase::new(scales),
        register_ticket: ticket::register::RegisterTicketUseCase::new(tickets.clone()),
        list_tickets: ticket::list::ListTicketsUseCase::new(tickets.clone()),
        summarize_tickets: ticket::summary::SummarizeTicketsUseCase::new(
            tickets.clone(),
            products.clone(),
        ),
        get_ticket: ticket::get::GetTicketUseCase::new(tickets.clone()),
        remove_ticket: ticket::remove::RemoveTicketUseCase::new(tickets.clone()),
        purge_ticket: ticket::purge::PurgeTicketUseCase::new(tickets.clone()),
        repost_ticket: ticket::repost::RepostTicketUseCase::new(tickets.clone(), harvests),
        revert_ticket: ticket::revert::RevertTicketUseCase::new(tickets),
        list_participant_aliases: participant_alias::list::ListParticipantAliasesUseCase::new(
            aliases.clone(),
        ),
        get_participant_alias: participant_alias::get::GetParticipantAliasUseCase::new(
            aliases.clone(),
        ),
        update_participant_alias: participant_alias::update::UpdateParticipantAliasUseCase::new(
            aliases.clone(),
            partners,
        ),
        list_product_aliases: product_alias::list::ListProductAliasesUseCase::new(aliases.clone()),
        get_product_alias: product_alias::get::GetProductAliasUseCase::new(aliases.clone()),
        update_product_alias: product_alias::update::UpdateProductAliasUseCase::new(
            aliases.clone(),
            products,
        ),
        list_discount_aliases: discount_alias::list::ListDiscountAliasesUseCase::new(
            aliases.clone(),
        ),
        get_discount_alias: discount_alias::get::GetDiscountAliasUseCase::new(aliases),
    });

    Router::new()
        .route("/scales", post(scales::register).get(scales::list))
        .route(
            "/scales/{id}",
            get(scales::get)
                .patch(scales::update)
                .delete(scales::remove),
        )
        .route("/scales/{id}/purge", post(scales::purge))
        .route("/tickets", post(tickets::register).get(tickets::list))
        .route("/tickets/summary", get(tickets::summary))
        .route("/tickets/{id}", get(tickets::get).delete(tickets::remove))
        .route("/tickets/{id}/purge", post(tickets::purge))
        .route("/tickets/{id}/repost", post(tickets::repost))
        .route("/tickets/{id}/revert", post(tickets::revert))
        .route("/participant-aliases", get(aliases::list_participants))
        .route(
            "/participant-aliases/{id}",
            get(aliases::get_participant).patch(aliases::update_participant),
        )
        .route("/product-aliases", get(aliases::list_products))
        .route(
            "/product-aliases/{id}",
            get(aliases::get_product).patch(aliases::update_product),
        )
        .route("/discount-aliases", get(aliases::list_discounts))
        .route("/discount-aliases/{id}", get(aliases::get_discount))
        .with_state(usecases)
}
