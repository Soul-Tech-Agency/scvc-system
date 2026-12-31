use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::sale_directory::SaleDirectory;
use crate::application::ports::user_directory::UserDirectory;
use crate::application::repositories::traits::grain_debt_repository::{
    GrainDebtHistoryFilter, GrainDebtRepository,
};
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::{LabelIds, Labels, load_labels};
use crate::enterprise::entities::grain_debt_action::GrainDebtAction;
use crate::enterprise::value_objects::grain_debt_action_kind::GrainDebtActionKind;
use crate::enterprise::value_objects::period::Period;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrainDebtHistoryAction {
    Charged,
    Waived,
    PaidWithGrain,
    Covered,
}

impl From<GrainDebtActionKind> for GrainDebtHistoryAction {
    fn from(kind: GrainDebtActionKind) -> Self {
        match kind {
            GrainDebtActionKind::Charge => GrainDebtHistoryAction::Charged,
            GrainDebtActionKind::Waive => GrainDebtHistoryAction::Waived,
            GrainDebtActionKind::Offset => GrainDebtHistoryAction::PaidWithGrain,
        }
    }
}

pub struct GrainDebtHistoryRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub product_id: Option<Uuid>,
    pub owner_id: Option<Uuid>,
    pub action: Option<GrainDebtHistoryAction>,
}

pub struct GrainDebtHistoryResponse {
    pub data: Vec<GrainDebtAction>,
    pub labels: Labels,
    pub residues: HashSet<Uuid>,
    pub users: HashMap<Uuid, String>,
    pub titles: HashMap<Uuid, Uuid>,
    pub shows_money: bool,
    pub shows_board_price: bool,
    pub shows_people: bool,
    pub meta: PageMeta,
}

pub struct GrainDebtHistoryUseCase {
    grain_debt_repository: Arc<dyn GrainDebtRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    user_directory: Arc<dyn UserDirectory>,
    sale_directory: Arc<dyn SaleDirectory>,
}

impl GrainDebtHistoryUseCase {
    pub fn new(
        grain_debt_repository: Arc<dyn GrainDebtRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        user_directory: Arc<dyn UserDirectory>,
        sale_directory: Arc<dyn SaleDirectory>,
    ) -> Self {
        Self {
            grain_debt_repository,
            product_repository,
            harvest_repository,
            partner_directory,
            user_directory,
            sale_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GrainDebtHistoryRequest,
    ) -> Result<GrainDebtHistoryResponse, UseCaseError> {
        actor.require("stock_balance:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let period = Period::new(request.from, request.to)?;
        let company_id = actor.company_id();
        let shows_money = actor.has("title:read");
        let shows_board_price = shows_money || actor.has("board_price:read");
        let shows_people = actor.user_id().is_some();
        let kind = match request.action {
            None => None,
            Some(GrainDebtHistoryAction::Charged) => Some(GrainDebtActionKind::Charge),
            Some(GrainDebtHistoryAction::Waived) => Some(GrainDebtActionKind::Waive),
            Some(GrainDebtHistoryAction::PaidWithGrain) => Some(GrainDebtActionKind::Offset),
            Some(GrainDebtHistoryAction::Covered) => {
                return Ok(GrainDebtHistoryResponse {
                    data: Vec::new(),
                    labels: Labels::default(),
                    residues: HashSet::new(),
                    users: HashMap::new(),
                    titles: HashMap::new(),
                    shows_money,
                    shows_board_price,
                    shows_people,
                    meta: PageMeta::new(&page, 0),
                });
            }
        };

        let actions = self
            .grain_debt_repository
            .history(
                company_id,
                &GrainDebtHistoryFilter {
                    period,
                    product_id: request.product_id,
                    owner_id: request.owner_id,
                    kind,
                },
                &page,
            )
            .await?;
        let products: Vec<Uuid> = actions
            .items
            .iter()
            .map(GrainDebtAction::product_id)
            .collect();
        let residues = self
            .grain_debt_repository
            .residue_product_ids(company_id, &products)
            .await?;
        let labels = load_labels(
            self.product_repository.as_ref(),
            self.harvest_repository.as_ref(),
            Some(self.partner_directory.as_ref()),
            company_id,
            LabelIds {
                products,
                harvests: actions
                    .items
                    .iter()
                    .flat_map(|action| [action.harvest_id(), action.source_harvest_id()])
                    .flatten()
                    .collect(),
                partners: actions
                    .items
                    .iter()
                    .map(GrainDebtAction::owner_id)
                    .collect(),
            },
        )
        .await?;
        let mut user_ids: Vec<Uuid> = actions
            .items
            .iter()
            .flat_map(|action| {
                [
                    Some(action.created_by()),
                    action.reversal().map(|reversal| reversal.reversed_by),
                ]
            })
            .flatten()
            .collect();
        user_ids.sort();
        user_ids.dedup();
        let users = if !shows_people || user_ids.is_empty() {
            HashMap::new()
        } else {
            self.user_directory.names(company_id, &user_ids).await?
        };
        let charges: Vec<Uuid> = actions
            .items
            .iter()
            .filter(|action| action.kind() == GrainDebtActionKind::Charge)
            .map(GrainDebtAction::movement_id)
            .collect();
        let titles = if shows_money && !charges.is_empty() {
            self.sale_directory
                .titles_by_movement(company_id, &charges)
                .await?
        } else {
            HashMap::new()
        };

        Ok(GrainDebtHistoryResponse {
            data: actions.items,
            labels,
            residues,
            users,
            titles,
            shows_money,
            shows_board_price,
            shows_people,
            meta: PageMeta::new(&page, actions.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::fakes::sale_directory::FakeSaleDirectory;
    use crate::application::ports::fakes::user_directory::FakeUserDirectory;
    use crate::application::repositories::fakes::grain_debt_repository::FakeGrainDebtRepository;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{
        integration, member, owner, soybean, soybean_harvest,
    };
    use crate::enterprise::entities::grain_debt_action::{
        GrainDebtActionRecord, GrainDebtActionReversal,
    };

    struct History {
        company_id: Uuid,
        charge: GrainDebtAction,
        waive: GrainDebtAction,
        offset: GrainDebtAction,
        clerk: Uuid,
        boss: Uuid,
        title_id: Uuid,
        ana: Uuid,
        usecase: GrainDebtHistoryUseCase,
    }

    fn action(
        kind: GrainDebtActionKind,
        owner_id: Uuid,
        product_id: Uuid,
        harvest_id: Uuid,
        created_by: Uuid,
        hours_ago: i64,
    ) -> GrainDebtActionRecord {
        GrainDebtActionRecord {
            id: Uuid::now_v7(),
            kind,
            owner_id,
            product_id,
            harvest_id: Some(harvest_id),
            from_harvest_id: None,
            quantity: 6_000_000,
            price_per_sack: None,
            due_on: None,
            reference_board_price_id: None,
            reference_price_per_sack: None,
            reason: None,
            movement_id: Uuid::now_v7(),
            created_by,
            created_at: Utc::now() - Duration::hours(hours_ago),
            reversal: None,
        }
    }

    fn history() -> History {
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let harvest = soybean_harvest(company_id);
        let (ana, bruno, clerk, boss) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let charge = GrainDebtAction::restore(GrainDebtActionRecord {
            price_per_sack: Some(6_000),
            ..action(
                GrainDebtActionKind::Charge,
                ana,
                soybean.id(),
                harvest.id(),
                clerk,
                3,
            )
        })
        .unwrap();
        let waive = GrainDebtAction::restore(GrainDebtActionRecord {
            reason: Some("Acordo com o produtor".to_string()),
            reference_price_per_sack: Some(12_000),
            reversal: Some(GrainDebtActionReversal {
                movement_id: Uuid::now_v7(),
                reversed_by: boss,
                reversed_at: Utc::now(),
                reason: Some("Lançado por engano".to_string()),
            }),
            ..action(
                GrainDebtActionKind::Waive,
                bruno,
                soybean.id(),
                harvest.id(),
                boss,
                2,
            )
        })
        .unwrap();
        let offset = GrainDebtAction::restore(action(
            GrainDebtActionKind::Offset,
            ana,
            soybean.id(),
            harvest.id(),
            clerk,
            1,
        ))
        .unwrap();
        let other_company = GrainDebtAction::restore(GrainDebtActionRecord {
            price_per_sack: Some(6_000),
            ..action(
                GrainDebtActionKind::Charge,
                ana,
                soybean.id(),
                harvest.id(),
                clerk,
                0,
            )
        })
        .unwrap();
        let title_id = Uuid::now_v7();
        let usecase = GrainDebtHistoryUseCase::new(
            Arc::new(
                FakeGrainDebtRepository::default()
                    .with_action(company_id, charge.clone())
                    .with_action(company_id, waive.clone())
                    .with_action(company_id, offset.clone())
                    .with_action(Uuid::now_v7(), other_company),
            ),
            Arc::new(FakeProductRepository::with(vec![soybean])),
            Arc::new(FakeHarvestRepository::with(vec![harvest])),
            Arc::new(
                FakePartnerDirectory::default()
                    .with(company_id, ana, "Ana")
                    .with(company_id, bruno, "Bruno"),
            ),
            Arc::new(
                FakeUserDirectory::default()
                    .with(company_id, clerk, "Carla")
                    .with(company_id, boss, "Dono"),
            ),
            Arc::new(FakeSaleDirectory::default().with(company_id, charge.movement_id(), title_id)),
        );
        History {
            company_id,
            charge,
            waive,
            offset,
            clerk,
            boss,
            title_id,
            ana,
            usecase,
        }
    }

    fn request() -> GrainDebtHistoryRequest {
        GrainDebtHistoryRequest {
            page: None,
            per_page: None,
            from: None,
            to: None,
            product_id: None,
            owner_id: None,
            action: None,
        }
    }

    fn ids(response: &GrainDebtHistoryResponse) -> Vec<Uuid> {
        response.data.iter().map(GrainDebtAction::id).collect()
    }

    #[tokio::test]
    async fn lists_the_company_actions_newest_first_with_names_and_titles() {
        let history = history();

        let response = history
            .usecase
            .handle(&owner(history.company_id), request())
            .await
            .unwrap();

        assert_eq!(
            ids(&response),
            [history.offset.id(), history.waive.id(), history.charge.id()]
        );
        assert_eq!(response.meta.total, 3);
        assert_eq!(response.users[&history.clerk], "Carla");
        assert_eq!(response.users[&history.boss], "Dono");
        assert_eq!(response.labels.partner(history.ana), Some("Ana"));
        assert_eq!(
            response.titles.get(&history.charge.movement_id()),
            Some(&history.title_id)
        );
        assert!(response.shows_money);
    }

    #[tokio::test]
    async fn a_reader_without_title_read_gets_no_money_and_no_title() {
        let history = history();

        let response = history
            .usecase
            .handle(
                &member(history.company_id, &["stock_balance:read"]),
                request(),
            )
            .await
            .unwrap();

        assert!(!response.shows_money);
        assert!(!response.shows_board_price);
        assert!(response.titles.is_empty());
        assert_eq!(response.data.len(), 3);
    }

    #[tokio::test]
    async fn a_member_with_title_read_sees_the_money() {
        let history = history();

        let response = history
            .usecase
            .handle(
                &member(history.company_id, &["stock_balance:read", "title:read"]),
                request(),
            )
            .await
            .unwrap();

        assert!(response.shows_money);
        assert_eq!(response.titles.len(), 1);
    }

    #[tokio::test]
    async fn an_integration_key_gets_no_user_names_and_no_reasons() {
        let history = history();

        let response = history
            .usecase
            .handle(
                &integration(history.company_id, &["stock_balance:read"]),
                request(),
            )
            .await
            .unwrap();

        assert!(!response.shows_people);
        assert!(response.users.is_empty());
        assert_eq!(response.data.len(), 3);
    }

    #[tokio::test]
    async fn a_member_with_stock_balance_read_sees_the_user_names_and_the_reasons() {
        let history = history();

        let response = history
            .usecase
            .handle(
                &member(history.company_id, &["stock_balance:read"]),
                request(),
            )
            .await
            .unwrap();

        assert!(response.shows_people);
        assert_eq!(response.users[&history.clerk], "Carla");
        assert_eq!(response.users[&history.boss], "Dono");
    }

    #[tokio::test]
    async fn the_owner_or_a_member_with_board_price_read_or_title_read_sees_the_board_price() {
        let history = history();
        let mut seen = Vec::new();

        for actor in [
            owner(history.company_id),
            member(
                history.company_id,
                &["stock_balance:read", "board_price:read"],
            ),
            member(history.company_id, &["stock_balance:read", "title:read"]),
            member(history.company_id, &["stock_balance:read"]),
            integration(history.company_id, &["stock_balance:read"]),
        ] {
            let response = history.usecase.handle(&actor, request()).await.unwrap();
            seen.push((response.shows_board_price, response.shows_money));
        }

        assert_eq!(
            seen,
            [
                (true, true),
                (true, false),
                (true, true),
                (false, false),
                (false, false)
            ]
        );
    }

    #[tokio::test]
    async fn filters_by_action_owner_and_period() {
        let history = history();
        let actor = owner(history.company_id);

        let mut found = Vec::new();
        for action in [
            GrainDebtHistoryAction::Charged,
            GrainDebtHistoryAction::Waived,
            GrainDebtHistoryAction::PaidWithGrain,
            GrainDebtHistoryAction::Covered,
        ] {
            let response = history
                .usecase
                .handle(
                    &actor,
                    GrainDebtHistoryRequest {
                        action: Some(action),
                        ..request()
                    },
                )
                .await
                .unwrap();
            found.push(ids(&response));
        }
        assert_eq!(
            found,
            [
                vec![history.charge.id()],
                vec![history.waive.id()],
                vec![history.offset.id()],
                vec![],
            ]
        );
        let by_owner = history
            .usecase
            .handle(
                &actor,
                GrainDebtHistoryRequest {
                    owner_id: Some(history.ana),
                    ..request()
                },
            )
            .await
            .unwrap();
        assert_eq!(ids(&by_owner), [history.offset.id(), history.charge.id()]);
        let recent = history
            .usecase
            .handle(
                &actor,
                GrainDebtHistoryRequest {
                    from: Some(history.waive.created_at()),
                    to: Some(history.waive.created_at()),
                    ..request()
                },
            )
            .await
            .unwrap();
        assert_eq!(ids(&recent), [history.waive.id()]);
    }

    #[tokio::test]
    async fn rejects_a_period_that_ends_before_it_starts() {
        let history = history();
        let now = Utc::now();

        let result = history
            .usecase
            .handle(
                &owner(history.company_id),
                GrainDebtHistoryRequest {
                    from: Some(now),
                    to: Some(now - Duration::seconds(1)),
                    ..request()
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "to",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn another_company_sees_none_of_these_actions() {
        let history = history();

        let response = history
            .usecase
            .handle(&owner(Uuid::now_v7()), request())
            .await
            .unwrap();

        assert!(response.data.is_empty());
        assert!(response.titles.is_empty());
    }

    #[tokio::test]
    async fn requires_stock_balance_read() {
        let history = history();

        let result = history
            .usecase
            .handle(&member(history.company_id, &["title:read"]), request())
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("stock_balance:read"))
        ));
    }
}
