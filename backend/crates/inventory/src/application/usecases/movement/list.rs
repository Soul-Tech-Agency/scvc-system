use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, DomainError, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::movement_labels;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::movement_repository::{
    MovementFilter, MovementRepository,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::repositories::traits::scope::{HarvestScope, OwnerScope};
use crate::application::usecases::Labels;
use crate::enterprise::entities::movement::Movement;
use crate::enterprise::value_objects::movement::origin::OriginKind;
use crate::enterprise::value_objects::period::Period;

pub struct ListMovementsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub product_id: Option<Uuid>,
    pub owner_id: Option<Uuid>,
    pub company_stock: bool,
    pub harvest_id: Option<Uuid>,
    pub without_harvest: bool,
    pub kind: Option<MovementKind>,
    pub used_in_harvest_id: Option<Uuid>,
    pub origin: Option<OriginKind>,
    pub origin_id: Option<Uuid>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
}

pub struct ListMovementsResponse {
    pub data: Vec<Movement>,
    pub labels: Labels,
    pub meta: PageMeta,
}

pub struct ListMovementsUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    company_directory: Arc<dyn CompanyDirectory>,
}

impl ListMovementsUseCase {
    pub fn new(
        movement_repository: Arc<dyn MovementRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        company_directory: Arc<dyn CompanyDirectory>,
    ) -> Self {
        Self {
            movement_repository,
            product_repository,
            harvest_repository,
            partner_directory,
            company_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListMovementsRequest,
    ) -> Result<ListMovementsResponse, UseCaseError> {
        actor.require("movement:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;
        if request.origin_id.is_some() && request.origin.is_none() {
            return Err(DomainError::Invalid {
                field: "origin",
                message: "Informe a origem do registro.".to_string(),
            }
            .into());
        }
        let filter = MovementFilter {
            product_id: request.product_id,
            owner: OwnerScope::new(request.owner_id, request.company_stock)?,
            harvest: HarvestScope::new(request.harvest_id, request.without_harvest)?,
            kind: request.kind,
            used_in_harvest_id: request.used_in_harvest_id,
            origin: request.origin,
            origin_id: request.origin_id,
            period: Period::new(request.from, request.to)?,
        };

        let movements = self
            .movement_repository
            .list(actor.company_id(), &filter, &page)
            .await?;
        let labels = movement_labels(
            self.product_repository.as_ref(),
            self.harvest_repository.as_ref(),
            self.partner_directory.as_ref(),
            Some(self.company_directory.as_ref()),
            actor.company_id(),
            &movements.items,
        )
        .await?;

        Ok(ListMovementsResponse {
            data: movements.items,
            labels,
            meta: PageMeta::new(&page, movements.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::value_objects::TransferPurpose;

    use super::*;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{diesel, entry, member, soybean, soybean_harvest};
    use crate::enterprise::entities::movement::{MovementDraft, MovementLine};
    use crate::enterprise::value_objects::movement::line_cost::LineCost;
    use crate::enterprise::value_objects::movement::origin::MovementOrigin;

    struct Ledger {
        company_id: Uuid,
        joao: Uuid,
        harvest: Uuid,
        soybean_entry: Movement,
        diesel_entry: Movement,
        sale: Movement,
        incoming: Movement,
        usecase: ListMovementsUseCase,
    }

    fn ledger() -> Ledger {
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let diesel = diesel(company_id);
        let harvest = soybean_harvest(company_id);
        let joao = Uuid::now_v7();
        let soybean_entry = entry(&soybean, Some(joao), Some(harvest.id()), 10_000, 0);
        let diesel_entry = entry(&diesel, None, None, 2_000_000, 1_200_000);
        let sale = Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::Manual,
            transfer_purpose: Some(TransferPurpose::Sale),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now() - Duration::days(40),
            lines: vec![
                MovementLine::new(
                    company_id,
                    soybean.id(),
                    None,
                    Some(harvest.id()),
                    -500,
                    LineCost::Known(0),
                ),
                MovementLine::new(
                    company_id,
                    soybean.id(),
                    Some(joao),
                    Some(harvest.id()),
                    500,
                    LineCost::Known(0),
                ),
            ],
        })
        .unwrap();
        let other_company = Uuid::now_v7();
        let incoming = Movement::new(MovementDraft {
            company_id: other_company,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::Manual,
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![
                MovementLine::new(
                    other_company,
                    Uuid::now_v7(),
                    None,
                    None,
                    -500,
                    LineCost::Known(0),
                ),
                MovementLine::new(
                    company_id,
                    soybean.id(),
                    None,
                    None,
                    500,
                    LineCost::Known(0),
                ),
            ],
        })
        .unwrap();
        let elsewhere = entry(&diesel_of_another_company(), None, None, 1, 0);
        let movements = FakeMovementRepository::default()
            .with_movement(soybean_entry.clone())
            .with_movement(diesel_entry.clone())
            .with_movement(sale.clone())
            .with_movement(incoming.clone())
            .with_movement(elsewhere);
        let usecase = ListMovementsUseCase::new(
            Arc::new(movements),
            Arc::new(FakeProductRepository::with(vec![soybean, diesel])),
            Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])),
            Arc::new(FakePartnerDirectory::default().with(company_id, joao, "João")),
            Arc::new(FakeCompanyDirectory::default().named(other_company, "Cerealista Filial")),
        );
        Ledger {
            company_id,
            joao,
            harvest: harvest.id(),
            soybean_entry,
            diesel_entry,
            sale,
            incoming,
            usecase,
        }
    }

    fn diesel_of_another_company() -> crate::enterprise::entities::product::Product {
        diesel(Uuid::now_v7())
    }

    fn request() -> ListMovementsRequest {
        ListMovementsRequest {
            page: None,
            per_page: None,
            product_id: None,
            owner_id: None,
            company_stock: false,
            harvest_id: None,
            without_harvest: false,
            kind: None,
            used_in_harvest_id: None,
            origin: None,
            origin_id: None,
            from: None,
            to: None,
        }
    }

    async fn ids(ledger: &Ledger, request: ListMovementsRequest) -> Vec<Uuid> {
        ledger
            .usecase
            .handle(&member(ledger.company_id, &["movement:read"]), request)
            .await
            .unwrap()
            .data
            .iter()
            .map(Movement::id)
            .collect()
    }

    #[tokio::test]
    async fn lists_the_movements_with_a_line_in_the_company_newest_first() {
        let ledger = ledger();

        assert_eq!(
            ids(&ledger, request()).await,
            [
                ledger.incoming.id(),
                ledger.sale.id(),
                ledger.diesel_entry.id(),
                ledger.soybean_entry.id()
            ]
        );
    }

    #[tokio::test]
    async fn filters_the_lines_by_owner_harvest_and_company_stock() {
        let ledger = ledger();

        assert_eq!(
            ids(
                &ledger,
                ListMovementsRequest {
                    owner_id: Some(ledger.joao),
                    ..request()
                }
            )
            .await,
            [ledger.sale.id(), ledger.soybean_entry.id()]
        );
        assert_eq!(
            ids(
                &ledger,
                ListMovementsRequest {
                    harvest_id: Some(ledger.harvest),
                    company_stock: true,
                    ..request()
                }
            )
            .await,
            [ledger.sale.id()]
        );
        assert_eq!(
            ids(
                &ledger,
                ListMovementsRequest {
                    without_harvest: true,
                    ..request()
                }
            )
            .await,
            [ledger.incoming.id(), ledger.diesel_entry.id()]
        );
    }

    #[tokio::test]
    async fn filters_by_kind_and_period() {
        let ledger = ledger();

        assert_eq!(
            ids(
                &ledger,
                ListMovementsRequest {
                    kind: Some(MovementKind::Transfer),
                    ..request()
                }
            )
            .await,
            [ledger.incoming.id(), ledger.sale.id()]
        );
        assert_eq!(
            ids(
                &ledger,
                ListMovementsRequest {
                    from: Some(Utc::now() - Duration::days(30)),
                    to: Some(Utc::now()),
                    ..request()
                }
            )
            .await
            .len(),
            3
        );
    }

    #[tokio::test]
    async fn embeds_the_names_of_the_lines_in_the_company() {
        let ledger = ledger();

        let response = ledger
            .usecase
            .handle(&member(ledger.company_id, &["movement:read"]), request())
            .await
            .unwrap();

        assert_eq!(response.labels.partner(ledger.joao), Some("João"));
        assert!(response.labels.harvest(ledger.harvest).is_some());
        let foreign_product = ledger.incoming.lines()[0].product_id();
        assert!(response.labels.product(foreign_product).is_none());
        assert_eq!(
            response.labels.company(ledger.incoming.company_id()),
            Some("Cerealista Filial")
        );
        assert_eq!(response.labels.company(ledger.company_id), None);
    }

    #[tokio::test]
    async fn an_origin_id_needs_its_origin() {
        let ledger = ledger();

        assert!(matches!(
            ledger
                .usecase
                .handle(
                    &member(ledger.company_id, &["movement:read"]),
                    ListMovementsRequest {
                        origin_id: Some(Uuid::now_v7()),
                        ..request()
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "origin",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn rejects_a_period_that_ends_before_it_starts() {
        let ledger = ledger();
        let now = Utc::now();

        assert!(matches!(
            ledger
                .usecase
                .handle(
                    &member(ledger.company_id, &["movement:read"]),
                    ListMovementsRequest {
                        from: Some(now),
                        to: Some(now - Duration::days(1)),
                        ..request()
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "to",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_movement_read() {
        let ledger = ledger();

        assert!(matches!(
            ledger
                .usecase
                .handle(
                    &member(ledger.company_id, &["stock_balance:read"]),
                    request()
                )
                .await,
            Err(UseCaseError::Forbidden("movement:read"))
        ));
    }
}
