use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::shareholder_directory::ShareholderDirectory;
use crate::application::repositories::traits::grain_debt_repository::{
    GrainDebtRepository, OpenDebt, OpenDebtFilter,
};
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::{LabelIds, Labels, load_labels};

pub struct ListGrainDebtsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub product_id: Option<Uuid>,
    pub owner_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GrainDebtActions {
    pub charge: bool,
    pub offset: bool,
    pub waive: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrainDebt {
    pub debt: OpenDebt,
    pub owner_is_shareholder: bool,
    pub is_residue: bool,
    pub actions: GrainDebtActions,
}

pub struct ListGrainDebtsResponse {
    pub data: Vec<GrainDebt>,
    pub labels: Labels,
    pub meta: PageMeta,
}

pub struct ListGrainDebtsUseCase {
    grain_debt_repository: Arc<dyn GrainDebtRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    shareholder_directory: Arc<dyn ShareholderDirectory>,
}

fn acts_in_person(actor: &Actor) -> bool {
    actor.user_id().is_some() && actor.caller().assistant_connection_id().is_none()
}

impl ListGrainDebtsUseCase {
    pub fn new(
        grain_debt_repository: Arc<dyn GrainDebtRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        shareholder_directory: Arc<dyn ShareholderDirectory>,
    ) -> Self {
        Self {
            grain_debt_repository,
            product_repository,
            harvest_repository,
            partner_directory,
            shareholder_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListGrainDebtsRequest,
    ) -> Result<ListGrainDebtsResponse, UseCaseError> {
        actor.require("stock_balance:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let company_id = actor.company_id();

        let mut debts = self
            .grain_debt_repository
            .open_debts(
                company_id,
                &OpenDebtFilter {
                    product_id: request.product_id,
                    owner_id: request.owner_id,
                    harvest_id: request.harvest_id,
                },
            )
            .await?;
        let mut owners: Vec<Uuid> = debts.iter().map(|debt| debt.owner_id).collect();
        owners.sort();
        owners.dedup();
        let names = if owners.is_empty() {
            HashMap::new()
        } else {
            self.partner_directory.names(company_id, &owners).await?
        };
        debts.sort_by_cached_key(|debt| {
            let name = names.get(&debt.owner_id).map(|name| name.to_lowercase());
            (
                Reverse(debt.open_quantity),
                name.is_none(),
                name,
                debt.owner_id,
                debt.product_id,
                debt.harvest_id,
            )
        });
        let total = debts.len() as i64;
        let offset = usize::try_from(page.offset()).unwrap_or(usize::MAX);
        let limit = usize::try_from(page.limit()).unwrap_or(usize::MAX);
        let debts: Vec<OpenDebt> = debts.into_iter().skip(offset).take(limit).collect();

        let mut labels = load_labels(
            self.product_repository.as_ref(),
            self.harvest_repository.as_ref(),
            None,
            company_id,
            LabelIds {
                products: debts.iter().map(|debt| debt.product_id).collect(),
                harvests: debts.iter().filter_map(|debt| debt.harvest_id).collect(),
                partners: Vec::new(),
            },
        )
        .await?;
        labels.partners = names;
        if debts.is_empty() {
            return Ok(ListGrainDebtsResponse {
                data: Vec::new(),
                labels,
                meta: PageMeta::new(&page, total),
            });
        }

        let shareholders = self
            .shareholder_directory
            .shareholder_ids(company_id)
            .await?;
        let mut products: Vec<Uuid> = debts.iter().map(|debt| debt.product_id).collect();
        products.sort();
        products.dedup();
        let residues = self
            .grain_debt_repository
            .residue_product_ids(company_id, &products)
            .await?;
        let in_person = acts_in_person(actor);
        let may_move = in_person && actor.has("movement:create");
        let data = debts
            .into_iter()
            .map(|debt| {
                let owner_is_shareholder = shareholders.contains(&debt.owner_id);
                let is_residue = residues.contains(&debt.product_id);
                let is_grain = labels
                    .product(debt.product_id)
                    .is_some_and(|product| product.is_grain());
                GrainDebt {
                    debt,
                    owner_is_shareholder,
                    is_residue,
                    actions: GrainDebtActions {
                        charge: may_move && is_grain && !is_residue && !owner_is_shareholder,
                        offset: may_move && is_grain && !is_residue,
                        waive: in_person && actor.is_owner(),
                    },
                }
            })
            .collect();

        Ok(ListGrainDebtsResponse {
            data,
            labels,
            meta: PageMeta::new(&page, total),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::fakes::shareholder_directory::FakeShareholderDirectory;
    use crate::application::repositories::fakes::grain_debt_repository::FakeGrainDebtRepository;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{
        integration, member, owner, soybean, soybean_harvest,
    };
    use crate::enterprise::entities::harvest::Harvest;
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::value_objects::product::category::ProductCategory;
    use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;

    struct Debts {
        company_id: Uuid,
        soybean: Product,
        quirera: Product,
        harvest: Harvest,
        ana: Uuid,
        bruno: Uuid,
        socio: Uuid,
        usecase: ListGrainDebtsUseCase,
    }

    fn quirera(company_id: Uuid) -> Product {
        Product::new(
            company_id,
            "Quirera de milho",
            ProductCategory::new("animal_feed", Some("cracked_corn")).unwrap(),
            MeasurementUnit::Kilogram,
        )
        .unwrap()
    }

    fn debts() -> Debts {
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let quirera = quirera(company_id);
        let harvest = soybean_harvest(company_id);
        let (ana, bruno, socio) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let repository = FakeGrainDebtRepository::default()
            .with_balance(
                (company_id, soybean.id(), Some(bruno), Some(harvest.id())),
                -600_000,
            )
            .with_balance(
                (company_id, soybean.id(), Some(ana), Some(harvest.id())),
                -600_000,
            )
            .with_balance(
                (company_id, soybean.id(), Some(socio), Some(harvest.id())),
                -9_000_000,
            )
            .with_balance((company_id, quirera.id(), Some(ana), None), -120_000)
            .with_balance((company_id, soybean.id(), None, Some(harvest.id())), -1_000)
            .with_balance((company_id, soybean.id(), Some(ana), None), 3_000_000)
            .with_balance(
                (Uuid::now_v7(), soybean.id(), Some(ana), Some(harvest.id())),
                -7,
            )
            .with_residue(company_id, quirera.id());
        let usecase = ListGrainDebtsUseCase::new(
            Arc::new(repository),
            Arc::new(FakeProductRepository::with(vec![
                soybean.clone(),
                quirera.clone(),
            ])),
            Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])),
            Arc::new(
                FakePartnerDirectory::default()
                    .with(company_id, ana, "Ana")
                    .with(company_id, bruno, "Bruno")
                    .with(company_id, socio, "Sócio"),
            ),
            Arc::new(FakeShareholderDirectory::default().with(company_id, socio)),
        );
        Debts {
            company_id,
            soybean,
            quirera,
            harvest,
            ana,
            bruno,
            socio,
            usecase,
        }
    }

    fn request() -> ListGrainDebtsRequest {
        ListGrainDebtsRequest {
            page: None,
            per_page: None,
            product_id: None,
            owner_id: None,
            harvest_id: None,
        }
    }

    #[tokio::test]
    async fn lists_the_negative_partner_balances_by_open_quantity_then_owner_name() {
        let debts = debts();

        let response = debts
            .usecase
            .handle(
                &member(debts.company_id, &["stock_balance:read"]),
                request(),
            )
            .await
            .unwrap();

        let rows: Vec<(Uuid, Uuid, i64)> = response
            .data
            .iter()
            .map(|row| {
                (
                    row.debt.owner_id,
                    row.debt.product_id,
                    row.debt.open_quantity,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                (debts.socio, debts.soybean.id(), 9_000_000),
                (debts.ana, debts.soybean.id(), 600_000),
                (debts.bruno, debts.soybean.id(), 600_000),
                (debts.ana, debts.quirera.id(), 120_000),
            ]
        );
        assert_eq!(response.meta.total, 4);
        assert_eq!(response.labels.partner(debts.ana), Some("Ana"));
        assert_eq!(
            response.labels.harvest(debts.harvest.id()).unwrap().name(),
            debts.harvest.name()
        );
    }

    #[tokio::test]
    async fn marks_the_shareholders_and_the_residue_products() {
        let debts = debts();

        let response = debts
            .usecase
            .handle(&owner(debts.company_id), request())
            .await
            .unwrap();

        let socio = &response.data[0];
        assert!(socio.owner_is_shareholder && !socio.is_residue);
        let quirera = &response.data[3];
        assert!(quirera.is_residue && !quirera.owner_is_shareholder);
        assert_eq!(quirera.debt.harvest_id, None);
    }

    #[tokio::test]
    async fn the_owner_may_charge_offset_and_waive_a_grain_debt_of_a_partner() {
        let debts = debts();

        let response = debts
            .usecase
            .handle(&owner(debts.company_id), request())
            .await
            .unwrap();

        assert_eq!(
            response.data[1].actions,
            GrainDebtActions {
                charge: true,
                offset: true,
                waive: true
            }
        );
    }

    #[tokio::test]
    async fn a_shareholder_debt_is_not_charged_and_a_residue_debt_is_only_waived() {
        let debts = debts();

        let response = debts
            .usecase
            .handle(&owner(debts.company_id), request())
            .await
            .unwrap();

        assert_eq!(
            response.data[0].actions,
            GrainDebtActions {
                charge: false,
                offset: true,
                waive: true
            }
        );
        assert_eq!(
            response.data[3].actions,
            GrainDebtActions {
                charge: false,
                offset: false,
                waive: true
            }
        );
    }

    #[tokio::test]
    async fn a_member_who_moves_stock_may_charge_and_offset_but_never_waive() {
        let debts = debts();

        let mover = debts
            .usecase
            .handle(
                &member(debts.company_id, &["stock_balance:read", "movement:create"]),
                request(),
            )
            .await
            .unwrap();
        let reader = debts
            .usecase
            .handle(
                &member(debts.company_id, &["stock_balance:read"]),
                request(),
            )
            .await
            .unwrap();

        assert_eq!(
            mover.data[1].actions,
            GrainDebtActions {
                charge: true,
                offset: true,
                waive: false
            }
        );
        assert_eq!(reader.data[1].actions, GrainDebtActions::default());
    }

    #[tokio::test]
    async fn an_integration_key_or_an_assistant_reads_with_no_action() {
        let debts = debts();

        let key = debts
            .usecase
            .handle(
                &integration(debts.company_id, &["stock_balance:read", "movement:create"]),
                request(),
            )
            .await
            .unwrap();
        let assistant = debts
            .usecase
            .handle(
                &owner(debts.company_id).with_assistant_connection(Uuid::now_v7()),
                request(),
            )
            .await
            .unwrap();

        assert_eq!(key.data[1].actions, GrainDebtActions::default());
        assert_eq!(assistant.data[1].actions, GrainDebtActions::default());
    }

    #[tokio::test]
    async fn filters_by_product_owner_and_harvest() {
        let debts = debts();
        let reader = member(debts.company_id, &["stock_balance:read"]);

        let by_product = debts
            .usecase
            .handle(
                &reader,
                ListGrainDebtsRequest {
                    product_id: Some(debts.quirera.id()),
                    ..request()
                },
            )
            .await
            .unwrap();
        let by_owner = debts
            .usecase
            .handle(
                &reader,
                ListGrainDebtsRequest {
                    owner_id: Some(debts.ana),
                    ..request()
                },
            )
            .await
            .unwrap();
        let by_harvest = debts
            .usecase
            .handle(
                &reader,
                ListGrainDebtsRequest {
                    harvest_id: Some(debts.harvest.id()),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(by_product.meta.total, 1);
        assert_eq!(by_owner.meta.total, 2);
        assert_eq!(by_harvest.meta.total, 3);
    }

    #[tokio::test]
    async fn paginates_after_ordering() {
        let debts = debts();

        let response = debts
            .usecase
            .handle(
                &member(debts.company_id, &["stock_balance:read"]),
                ListGrainDebtsRequest {
                    page: Some(2),
                    per_page: Some(2),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(response.meta.total, 4);
        assert_eq!(response.data[0].debt.owner_id, debts.bruno);
        assert_eq!(response.data.len(), 2);
    }

    #[tokio::test]
    async fn another_company_sees_none_of_these_debts() {
        let debts = debts();

        let response = debts
            .usecase
            .handle(&owner(Uuid::now_v7()), request())
            .await
            .unwrap();

        assert!(response.data.is_empty());
        assert_eq!(response.meta.total, 0);
    }

    #[tokio::test]
    async fn requires_stock_balance_read() {
        let debts = debts();

        let result = debts
            .usecase
            .handle(&member(debts.company_id, &["movement:create"]), request())
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("stock_balance:read"))
        ));
    }

    #[tokio::test]
    async fn rejects_a_page_size_above_100() {
        let debts = debts();

        let result = debts
            .usecase
            .handle(
                &owner(debts.company_id),
                ListGrainDebtsRequest {
                    per_page: Some(101),
                    ..request()
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "per_page",
                ..
            }))
        ));
    }

    fn usecase_over(
        repository: FakeGrainDebtRepository,
        products: Vec<Product>,
        harvests: Vec<Harvest>,
        partners: FakePartnerDirectory,
    ) -> ListGrainDebtsUseCase {
        ListGrainDebtsUseCase::new(
            Arc::new(repository),
            Arc::new(FakeProductRepository::with(products)),
            Arc::new(FakeHarvestRepository::with(harvests)),
            Arc::new(partners),
            Arc::new(FakeShareholderDirectory::default()),
        )
    }

    #[tokio::test]
    async fn a_debt_of_a_product_that_is_not_grain_is_only_waived() {
        let company_id = Uuid::now_v7();
        let urea = crate::application::usecases::fixtures::urea(company_id);
        let ana = Uuid::now_v7();
        let usecase = usecase_over(
            FakeGrainDebtRepository::default()
                .with_balance((company_id, urea.id(), Some(ana), None), -5_000),
            vec![urea.clone()],
            Vec::new(),
            FakePartnerDirectory::default().with(company_id, ana, "Ana"),
        );

        let response = usecase.handle(&owner(company_id), request()).await.unwrap();

        assert_eq!(response.data.len(), 1);
        assert!(!response.data[0].is_residue);
        assert_eq!(
            response.data[0].actions,
            GrainDebtActions {
                charge: false,
                offset: false,
                waive: true
            }
        );
    }

    #[tokio::test]
    async fn owners_with_the_same_open_quantity_are_ordered_by_name_ignoring_case_and_unknown_names_last()
     {
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let harvest = soybean_harvest(company_id);
        let (bia, caio, ada, ghost) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let mut repository = FakeGrainDebtRepository::default();
        for owner_id in [ghost, caio, bia, ada] {
            repository = repository.with_balance(
                (company_id, soybean.id(), Some(owner_id), Some(harvest.id())),
                -1_000,
            );
        }
        let usecase = usecase_over(
            repository,
            vec![soybean],
            vec![harvest],
            FakePartnerDirectory::default()
                .with(company_id, bia, "bia")
                .with(company_id, caio, "Caio")
                .with(company_id, ada, "ADA"),
        );

        let response = usecase.handle(&owner(company_id), request()).await.unwrap();

        let order: Vec<Uuid> = response.data.iter().map(|row| row.debt.owner_id).collect();
        assert_eq!(order, [ada, bia, caio, ghost]);
        assert_eq!(response.labels.partner(ghost), None);
    }

    #[tokio::test]
    async fn a_larger_debt_comes_first_whatever_the_owner_name() {
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let harvest = soybean_harvest(company_id);
        let (zeca, ada) = (Uuid::now_v7(), Uuid::now_v7());
        let usecase = usecase_over(
            FakeGrainDebtRepository::default()
                .with_balance(
                    (company_id, soybean.id(), Some(ada), Some(harvest.id())),
                    -10,
                )
                .with_balance(
                    (company_id, soybean.id(), Some(zeca), Some(harvest.id())),
                    -11,
                ),
            vec![soybean],
            vec![harvest],
            FakePartnerDirectory::default()
                .with(company_id, zeca, "Zeca")
                .with(company_id, ada, "Ada"),
        );

        let response = usecase.handle(&owner(company_id), request()).await.unwrap();

        let order: Vec<Uuid> = response.data.iter().map(|row| row.debt.owner_id).collect();
        assert_eq!(order, [zeca, ada]);
    }

    #[tokio::test]
    async fn a_positive_partner_balance_and_the_company_own_balance_are_not_debts() {
        let debts = debts();
        let response = debts
            .usecase
            .handle(
                &owner(debts.company_id),
                ListGrainDebtsRequest {
                    owner_id: Some(debts.ana),
                    harvest_id: None,
                    ..request()
                },
            )
            .await
            .unwrap();

        assert!(
            response
                .data
                .iter()
                .all(|row| row.debt.owner_id == debts.ana && row.debt.open_quantity > 0)
        );
        assert_eq!(response.meta.total, 2);
    }

    #[tokio::test]
    async fn accepts_a_page_size_of_100_and_rejects_page_zero() {
        let debts = debts();

        let at_limit = debts
            .usecase
            .handle(
                &owner(debts.company_id),
                ListGrainDebtsRequest {
                    per_page: Some(100),
                    ..request()
                },
            )
            .await;
        let page_zero = debts
            .usecase
            .handle(
                &owner(debts.company_id),
                ListGrainDebtsRequest {
                    page: Some(0),
                    ..request()
                },
            )
            .await;

        assert!(at_limit.is_ok());
        assert!(matches!(
            page_zero,
            Err(UseCaseError::Domain(DomainError::Invalid { .. }))
        ));
    }

    #[tokio::test]
    async fn a_page_past_the_end_is_empty_and_keeps_the_total() {
        let debts = debts();

        let response = debts
            .usecase
            .handle(
                &owner(debts.company_id),
                ListGrainDebtsRequest {
                    page: Some(9),
                    per_page: Some(2),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert!(response.data.is_empty());
        assert_eq!(response.meta.total, 4);
    }
}
