pub mod database;
pub mod events;
pub mod http;
pub mod jobs;

use std::sync::Arc;

use sqlx::PgPool;

use crate::application::ports::closed_harvests::ClosedHarvests;
use crate::application::ports::closed_months::ClosedMonths;
use crate::application::ports::harvest_catalog::HarvestCatalog;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::usecases::ticket::{AliasReaders, TicketSources};
use crate::infra::database::discount_alias_repository::PgDiscountAliasRepository;
use crate::infra::database::participant_alias_repository::PgParticipantAliasRepository;
use crate::infra::database::product_alias_repository::PgProductAliasRepository;
use crate::infra::database::scale_repository::PgScaleRepository;

fn alias_readers(pool: &PgPool, closed_months: Arc<dyn ClosedMonths>) -> AliasReaders {
    AliasReaders {
        products: Arc::new(PgProductAliasRepository::new(pool.clone())),
        participants: Arc::new(PgParticipantAliasRepository::new(pool.clone())),
        discounts: Arc::new(PgDiscountAliasRepository::new(pool.clone())),
        closed_months,
    }
}

fn ticket_sources(
    pool: &PgPool,
    partners: Arc<dyn PartnerDirectory>,
    products: Arc<dyn ProductCatalog>,
    harvests: Arc<dyn HarvestCatalog>,
    memberships: Arc<dyn MembershipDirectory>,
    closed_harvests: Arc<dyn ClosedHarvests>,
    closed_months: Arc<dyn ClosedMonths>,
) -> TicketSources {
    TicketSources {
        scales: Arc::new(PgScaleRepository::new(pool.clone())),
        aliases: alias_readers(pool, closed_months),
        partners,
        products,
        harvests,
        memberships,
        closed_harvests,
    }
}
