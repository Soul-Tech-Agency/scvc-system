use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::charge::RESIDUE_DEBT_CHARGE_ACTIVE;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::shareholder_directory::ShareholderDirectory;
use crate::application::repositories::traits::grain_debt_repository::{
    GrainDebtRepository, OpenDebt, OpenDebtFilter, PartnerBalance,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrainDebt {
    pub debt: OpenDebt,
    /// The partner's balances of the same grain above zero in other harvests, largest first.
    pub offset_sources: Vec<PartnerBalance>,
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
    residue_charge: bool,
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
            residue_charge: RESIDUE_DEBT_CHARGE_ACTIVE,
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

        let balances = if debts.is_empty() {
            Vec::new()
        } else {
            let owners: Vec<Uuid> = debts.iter().map(|debt| debt.owner_id).collect();
            self.grain_debt_repository
                .positive_balances(company_id, &owners)
                .await?
        };
        let sources_of = |debt: &OpenDebt| {
            let mut sources: Vec<PartnerBalance> = balances
                .iter()
                .copied()
                .filter(|balance| {
                    balance.owner_id == debt.owner_id
                        && balance.product_id == debt.product_id
                        && balance.harvest_id != debt.harvest_id
                })
                .collect();
            sources.sort_by_key(|balance| (Reverse(balance.quantity), balance.harvest_id));
            sources
        };
        let mut labels = load_labels(
            self.product_repository.as_ref(),
            self.harvest_repository.as_ref(),
            None,
            company_id,
            LabelIds {
                products: debts.iter().map(|debt| debt.product_id).collect(),
                harvests: debts
                    .iter()
                    .filter_map(|debt| debt.harvest_id)
                    .chain(balances.iter().filter_map(|balance| balance.harvest_id))
                    .collect(),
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
        let data = debts
            .into_iter()
            .map(|debt| {
                let owner_is_shareholder = shareholders.contains(&debt.owner_id);
                let is_residue = residues.contains(&debt.product_id);
                let is_grain = labels
                    .product(debt.product_id)
                    .is_some_and(|product| product.is_grain());
                let charged_in_money = if is_residue {
                    self.residue_charge
                } else {
                    is_grain
                };
                let offset_sources = if is_grain {
                    sources_of(&debt)
                } else {
                    Vec::new()
                };
                GrainDebt {
                    debt,
                    offset_sources,
                    owner_is_shareholder,
                    is_residue,
                    actions: GrainDebtActions {
                        charge: in_person && actor.is_owner() && charged_in_money,
                        offset: in_person && actor.is_owner() && is_grain,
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
    use crate::enterprise::value_objects::crop::Crop;
    use crate::enterprise::value_objects::product::category::ProductCategory;
    use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;
    use crate::enterprise::value_objects::product::sub_items::FeedType;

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
            ProductCategory::Grain(Crop::Corn),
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
    async fn a_shareholder_debt_is_charged_and_a_residue_debt_is_not() {
        let debts = debts();

        let response = debts
            .usecase
            .handle(&owner(debts.company_id), request())
            .await
            .unwrap();

        assert_eq!(
            response.data[0].actions,
            GrainDebtActions {
                charge: true,
                offset: true,
                waive: true
            }
        );
        assert_eq!(
            response.data[3].actions,
            GrainDebtActions {
                charge: false,
                offset: true,
                waive: true
            }
        );
    }

    #[tokio::test]
    async fn the_owner_may_charge_a_residue_debt_once_its_switch_is_on_but_no_other_feed() {
        let debts = debts();
        let company_id = debts.company_id;
        let feed = |name| {
            let category = ProductCategory::AnimalFeed(FeedType::CrackedCorn);
            Product::new(company_id, name, category, MeasurementUnit::Kilogram).unwrap()
        };
        let (quirera, bran) = (feed("Quirera"), feed("Farelo"));
        let owed = |product: &Product| (company_id, product.id(), Some(debts.ana), None);
        let usecase = ListGrainDebtsUseCase {
            grain_debt_repository: Arc::new(
                FakeGrainDebtRepository::default()
                    .with_balance(owed(&quirera), -1_200_000)
                    .with_balance(owed(&bran), -600_000)
                    .with_residue(company_id, quirera.id()),
            ),
            product_repository: Arc::new(FakeProductRepository::with(vec![quirera, bran])),
            residue_charge: true,
            ..debts.usecase
        };
        let member = member(company_id, &["stock_balance:read", "movement:create"]);
        let assistant = owner(company_id).with_assistant_connection(Uuid::now_v7());

        for (actor, charges) in [
            (owner(company_id), true),
            (member, false),
            (integration(company_id, &["stock_balance:read"]), false),
            (assistant, false),
        ] {
            let rows = usecase.handle(&actor, request()).await.unwrap().data;

            assert_eq!(rows[0].debt.open_quantity, 1_200_000);
            assert_eq!(rows[0].actions.charge, charges);
            assert!(!rows[1].actions.charge);
        }
    }

    #[tokio::test]
    async fn a_member_who_moves_stock_may_not_charge_offset_or_waive() {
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

        assert_eq!(mover.data[1].actions, GrainDebtActions::default());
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
}
