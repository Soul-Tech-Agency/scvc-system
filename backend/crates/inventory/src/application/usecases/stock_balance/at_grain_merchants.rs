use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::company_link_directory::{CompanyLinkDirectory, CompanyLinkSummary};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::stock_balance_repository::StockBalanceRepository;
use crate::enterprise::entities::harvest::Harvest;

const PERMISSION: &str = "stock_balance:read";

pub struct BalancesAtGrainMerchantsRequest {
    pub harvest_id: Uuid,
}

pub struct BalancesAtGrainMerchantsResponse {
    pub data: Vec<GrainMerchantLine>,
}

impl BalancesAtGrainMerchantsResponse {
    pub fn quantity(&self) -> i64 {
        self.data
            .iter()
            .filter_map(|line| line.balance.quantity())
            .sum()
    }
}

pub struct GrainMerchantLine {
    pub link_id: Uuid,
    pub grain_merchant_company_id: Uuid,
    pub grain_merchant_name: String,
    pub balance: GrainMerchantBalance,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrainMerchantBalance {
    Forbidden,
    PartnerRemoved,
    DocumentMismatch,
    NoMatchingHarvest,
    Found(Vec<HarvestBalance>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarvestBalance {
    pub harvest: Harvest,
    pub quantity: i64,
}

impl GrainMerchantBalance {
    pub fn quantity(&self) -> Option<i64> {
        match self {
            Self::Forbidden | Self::PartnerRemoved | Self::DocumentMismatch => None,
            Self::NoMatchingHarvest => Some(0),
            Self::Found(harvests) => Some(harvests.iter().map(|found| found.quantity).sum()),
        }
    }

    pub fn harvests(&self) -> &[HarvestBalance] {
        match self {
            Self::Found(harvests) => harvests,
            _ => &[],
        }
    }
}

pub struct BalancesAtGrainMerchantsUseCase {
    harvest_repository: Arc<dyn HarvestRepository>,
    stock_balance_repository: Arc<dyn StockBalanceRepository>,
    membership_directory: Arc<dyn MembershipDirectory>,
    company_link_directory: Arc<dyn CompanyLinkDirectory>,
}

impl BalancesAtGrainMerchantsUseCase {
    pub fn new(
        harvest_repository: Arc<dyn HarvestRepository>,
        stock_balance_repository: Arc<dyn StockBalanceRepository>,
        membership_directory: Arc<dyn MembershipDirectory>,
        company_link_directory: Arc<dyn CompanyLinkDirectory>,
    ) -> Self {
        Self {
            harvest_repository,
            stock_balance_repository,
            membership_directory,
            company_link_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: BalancesAtGrainMerchantsRequest,
    ) -> Result<BalancesAtGrainMerchantsResponse, UseCaseError> {
        actor.require(PERMISSION)?;
        let user_id = actor.caller().require_user()?;
        let harvest = self
            .harvest_repository
            .find_by_id(actor.company_id(), request.harvest_id)
            .await?
            .ok_or(UseCaseError::NotFound("harvest"))?;

        let mut data = Vec::new();
        for link in self
            .company_link_directory
            .links_of_farm(actor.company_id())
            .await?
        {
            let balance = self.balance(user_id, &harvest, &link).await?;
            data.push(GrainMerchantLine {
                link_id: link.link_id,
                grain_merchant_company_id: link.grain_merchant_company_id,
                grain_merchant_name: link.grain_merchant_name,
                balance,
            });
        }
        Ok(BalancesAtGrainMerchantsResponse { data })
    }

    /// Each check comes before the reads it protects: the first that fails is all the farm learns.
    async fn balance(
        &self,
        user_id: Uuid,
        harvest: &Harvest,
        link: &CompanyLinkSummary,
    ) -> Result<GrainMerchantBalance, UseCaseError> {
        let grain_merchant = link.grain_merchant_company_id;
        if !self
            .membership_directory
            .allows(grain_merchant, user_id, PERMISSION)
            .await?
        {
            return Ok(GrainMerchantBalance::Forbidden);
        }
        if link.partner_removed {
            return Ok(GrainMerchantBalance::PartnerRemoved);
        }
        if !self
            .company_link_directory
            .partner_is_the_farm(harvest.company_id(), link)
            .await?
        {
            return Ok(GrainMerchantBalance::DocumentMismatch);
        }

        let matching: Vec<Harvest> = self
            .harvest_repository
            .of_crop(grain_merchant, harvest.crop())
            .await?
            .into_iter()
            .filter(|other| harvest.matches_in_another_company(other))
            .collect();
        if matching.is_empty() {
            return Ok(GrainMerchantBalance::NoMatchingHarvest);
        }
        let ids: Vec<Uuid> = matching.iter().map(Harvest::id).collect();
        let quantities = self
            .stock_balance_repository
            .partner_grain_by_harvest(grain_merchant, link.partner_id, harvest.crop(), &ids)
            .await?;
        Ok(GrainMerchantBalance::Found(
            matching
                .into_iter()
                .map(|harvest| HarvestBalance {
                    quantity: quantities.get(&harvest.id()).copied().unwrap_or(0),
                    harvest,
                })
                .collect(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use shared_kernel::events::ActionPerformed;
    use shared_kernel::{Page, PageRequest, RepositoryError};

    use super::*;
    use crate::application::ports::fakes::company_link_directory::FakeCompanyLinkDirectory;
    use crate::application::ports::fakes::membership_directory::FakeMembershipDirectory;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::repositories::traits::stock_balance_repository::{
        SeenBalance, StockBalanceFilter,
    };
    use crate::application::usecases::fixtures::{
        harvest, integration, member, owner, soybean, soybean_harvest,
    };
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::entities::stock_balance::StockBalance;
    use crate::enterprise::value_objects::crop::Crop;

    struct AskedBalances {
        stored: FakeMovementRepository,
        asked: Mutex<Vec<(Uuid, Uuid)>>,
    }

    #[async_trait::async_trait]
    impl StockBalanceRepository for AskedBalances {
        async fn list(
            &self,
            company_id: Uuid,
            filter: &StockBalanceFilter,
            page: &PageRequest,
        ) -> Result<Page<StockBalance>, RepositoryError> {
            StockBalanceRepository::list(&self.stored, company_id, filter, page).await
        }

        async fn quantities_by_harvest(
            &self,
            company_id: Uuid,
            product_id: Uuid,
            owner_id: Option<Uuid>,
        ) -> Result<HashMap<Option<Uuid>, i64>, RepositoryError> {
            self.stored
                .quantities_by_harvest(company_id, product_id, owner_id)
                .await
        }

        async fn dismiss_negative(
            &self,
            company_id: Uuid,
            user_id: Uuid,
            without_harvests: &[Uuid],
            seen: &[SeenBalance],
            action: ActionPerformed,
        ) -> Result<i64, RepositoryError> {
            self.stored
                .dismiss_negative(company_id, user_id, without_harvests, seen, action)
                .await
        }

        async fn partner_grain_by_harvest(
            &self,
            company_id: Uuid,
            owner_id: Uuid,
            crop: Crop,
            harvest_ids: &[Uuid],
        ) -> Result<HashMap<Uuid, i64>, RepositoryError> {
            self.asked.lock().unwrap().push((company_id, owner_id));
            self.stored
                .partner_grain_by_harvest(company_id, owner_id, crop, harvest_ids)
                .await
        }
    }

    struct Merchant {
        soybean: Product,
        harvests: Vec<Harvest>,
        link: CompanyLinkSummary,
    }

    impl Merchant {
        fn new(name: &str) -> Self {
            let company_id = Uuid::now_v7();
            Self {
                soybean: soybean(company_id),
                harvests: vec![soybean_harvest(company_id)],
                link: CompanyLinkSummary {
                    link_id: Uuid::now_v7(),
                    grain_merchant_company_id: company_id,
                    grain_merchant_name: name.to_string(),
                    partner_id: Uuid::now_v7(),
                    partner_removed: false,
                },
            }
        }

        fn company_id(&self) -> Uuid {
            self.link.grain_merchant_company_id
        }
    }

    struct Farm {
        actor: Actor,
        harvest: Harvest,
        balances: Arc<AskedBalances>,
        links: Arc<FakeCompanyLinkDirectory>,
        usecase: BalancesAtGrainMerchantsUseCase,
    }

    /// A farm linked to the merchants, read by `actor`, a user allowed in `allowed`. Every
    /// merchant holds 1.000 g of the farm, in each harvest, and 9.000 g of someone else.
    fn farm_read_by(
        actor: Actor,
        merchants: &[Merchant],
        allowed: &[&Merchant],
        mut links: FakeCompanyLinkDirectory,
    ) -> Farm {
        let harvest = soybean_harvest(actor.company_id());
        let mut harvests = vec![harvest.clone()];
        let mut stored = FakeMovementRepository::default();
        let mut memberships = FakeMembershipDirectory::default();
        for merchant in merchants {
            let company_id = merchant.company_id();
            stored = stored.with_products(std::slice::from_ref(&merchant.soybean));
            for harvest in &merchant.harvests {
                for (owner_id, quantity) in [
                    (Some(merchant.link.partner_id), 1_000),
                    (Some(Uuid::now_v7()), 9_000),
                    (None, 9_000),
                ] {
                    stored = stored.with_balance(
                        (
                            company_id,
                            merchant.soybean.id(),
                            owner_id,
                            Some(harvest.id()),
                        ),
                        quantity,
                        0,
                    );
                }
            }
            harvests.extend(merchant.harvests.iter().cloned());
            links = links.with(actor.company_id(), merchant.link.clone());
        }
        for merchant in allowed {
            memberships = memberships.allowing(
                merchant.company_id(),
                actor.user_id().unwrap(),
                "stock_balance:read",
            );
        }
        let balances = Arc::new(AskedBalances {
            stored,
            asked: Mutex::default(),
        });
        let links = Arc::new(links);
        Farm {
            usecase: BalancesAtGrainMerchantsUseCase::new(
                Arc::new(FakeHarvestRepository::with(harvests)),
                balances.clone(),
                Arc::new(memberships),
                links.clone(),
            ),
            actor,
            harvest,
            balances,
            links,
        }
    }

    impl Farm {
        async fn read(&self) -> BalancesAtGrainMerchantsResponse {
            self.usecase
                .handle(
                    &self.actor,
                    BalancesAtGrainMerchantsRequest {
                        harvest_id: self.harvest.id(),
                    },
                )
                .await
                .unwrap()
        }

        fn asked(&self) -> Vec<(Uuid, Uuid)> {
            self.balances.asked.lock().unwrap().clone()
        }
    }

    fn quantities(response: &BalancesAtGrainMerchantsResponse) -> Vec<Option<i64>> {
        response
            .data
            .iter()
            .map(|line| line.balance.quantity())
            .collect()
    }

    #[tokio::test]
    async fn ac9_ac14_only_the_linked_partners_grain_is_read() {
        let merchant = [Merchant::new("Cerealista Central")];
        let reader = member(Uuid::now_v7(), &["stock_balance:read"]);
        let farm = farm_read_by(
            reader,
            &merchant,
            &[&merchant[0]],
            FakeCompanyLinkDirectory::default(),
        );

        let response = farm.read().await;

        assert_eq!(response.quantity(), 1_000);
        assert_eq!(response.data[0].grain_merchant_name, "Cerealista Central");
        assert_eq!(
            response.data[0].balance,
            GrainMerchantBalance::Found(vec![HarvestBalance {
                harvest: merchant[0].harvests[0].clone(),
                quantity: 1_000,
            }])
        );
        assert_eq!(
            farm.asked(),
            [(merchant[0].company_id(), merchant[0].link.partner_id)]
        );
    }

    #[tokio::test]
    async fn ac10_without_the_permission_there_nothing_of_the_merchant_is_read() {
        let merchants = [Merchant::new("Central"), Merchant::new("Armazém D")];
        let farm = farm_read_by(
            owner(Uuid::now_v7()),
            &merchants,
            &[&merchants[1]],
            FakeCompanyLinkDirectory::default(),
        );

        let response = farm.read().await;

        assert_eq!(response.data[0].balance, GrainMerchantBalance::Forbidden);
        assert_eq!(quantities(&response), [None, Some(1_000)]);
        assert_eq!(response.quantity(), 1_000);
        assert_eq!(farm.links.compared(), [merchants[1].link.partner_id]);
        assert_eq!(
            farm.asked(),
            [(merchants[1].company_id(), merchants[1].link.partner_id)]
        );
    }

    #[tokio::test]
    async fn an_integration_key_is_refused_even_with_the_permission() {
        let merchants = [Merchant::new("Central")];
        let farm = farm_read_by(
            integration(Uuid::now_v7(), &["stock_balance:read"]),
            &merchants,
            &[],
            FakeCompanyLinkDirectory::default(),
        );

        let refused = farm
            .usecase
            .handle(
                &farm.actor,
                BalancesAtGrainMerchantsRequest {
                    harvest_id: farm.harvest.id(),
                },
            )
            .await;

        assert!(matches!(refused, Err(UseCaseError::Forbidden("user"))));
        assert!(farm.links.compared().is_empty());
        assert!(farm.asked().is_empty());
    }

    #[tokio::test]
    async fn ac7_a_removed_partner_shows_its_status_and_reads_no_balance() {
        let mut merchants = [Merchant::new("Central")];
        merchants[0].link.partner_removed = true;
        let farm = farm_read_by(
            owner(Uuid::now_v7()),
            &merchants,
            &[&merchants[0]],
            FakeCompanyLinkDirectory::default(),
        );

        let response = farm.read().await;

        assert_eq!(
            response.data[0].balance,
            GrainMerchantBalance::PartnerRemoved
        );
        assert_eq!(quantities(&response), [None]);
        assert_eq!(response.quantity(), 0);
        assert!(farm.asked().is_empty());
    }

    #[tokio::test]
    async fn a_partner_with_another_document_shows_only_the_mismatch() {
        let merchants = [Merchant::new("Central")];
        let farm = farm_read_by(
            owner(Uuid::now_v7()),
            &merchants,
            &[&merchants[0]],
            FakeCompanyLinkDirectory::default().with_another_document(merchants[0].link.partner_id),
        );

        let response = farm.read().await;

        assert_eq!(
            response.data[0].balance,
            GrainMerchantBalance::DocumentMismatch
        );
        assert_eq!(quantities(&response), [None]);
        assert!(response.data[0].balance.harvests().is_empty());
        assert!(farm.asked().is_empty());
    }

    #[tokio::test]
    async fn the_document_is_compared_on_every_read() {
        let merchants = [Merchant::new("Central")];
        let farm = farm_read_by(
            owner(Uuid::now_v7()),
            &merchants,
            &[&merchants[0]],
            FakeCompanyLinkDirectory::default(),
        );

        farm.read().await;
        farm.read().await;

        assert_eq!(farm.links.compared().len(), 2);
    }

    #[tokio::test]
    async fn ac13_no_matching_harvest_counts_zero() {
        let mut merchants = [Merchant::new("Central")];
        let company_id = merchants[0].company_id();
        let mut removed = soybean_harvest(company_id);
        removed.remove();
        merchants[0].harvests = vec![
            harvest(
                company_id,
                "Soja 2024/25",
                Crop::Soybean,
                "2024-09-01",
                "2025-04-30",
            ),
            harvest(
                company_id,
                "Milho 2026",
                Crop::Corn,
                "2025-09-01",
                "2026-04-30",
            ),
            removed,
        ];
        let farm = farm_read_by(
            owner(Uuid::now_v7()),
            &merchants,
            &[&merchants[0]],
            FakeCompanyLinkDirectory::default(),
        );

        let response = farm.read().await;

        assert_eq!(
            response.data[0].balance,
            GrainMerchantBalance::NoMatchingHarvest
        );
        assert_eq!(quantities(&response), [Some(0)]);
        assert!(farm.asked().is_empty());
    }

    #[tokio::test]
    async fn an_overlapping_harvest_counts_whole_and_a_matching_one_without_grain_counts_zero() {
        let mut merchants = [Merchant::new("Central")];
        let company_id = merchants[0].company_id();
        merchants[0].harvests = vec![harvest(
            company_id,
            "Soja longa",
            Crop::Soybean,
            "2026-04-30",
            "2027-04-30",
        )];
        let mut farm = farm_read_by(
            owner(Uuid::now_v7()),
            &merchants,
            &[&merchants[0]],
            FakeCompanyLinkDirectory::default(),
        );
        assert_eq!(farm.read().await.quantity(), 1_000);

        farm.usecase.stock_balance_repository = Arc::new(FakeMovementRepository::default());
        let empty = farm.read().await;

        assert_eq!(empty.data[0].balance.harvests().len(), 1);
        assert_eq!(quantities(&empty), [Some(0)]);
    }

    #[tokio::test]
    async fn ac12_a_balance_below_zero_is_summed_as_negative() {
        let merchants = [Merchant::new("Central"), Merchant::new("Armazém D")];
        let mut farm = farm_read_by(
            owner(Uuid::now_v7()),
            &merchants,
            &[&merchants[0], &merchants[1]],
            FakeCompanyLinkDirectory::default(),
        );
        let key = |merchant: &Merchant| {
            (
                merchant.company_id(),
                merchant.soybean.id(),
                Some(merchant.link.partner_id),
                Some(merchant.harvests[0].id()),
            )
        };
        farm.usecase.stock_balance_repository = Arc::new(
            FakeMovementRepository::default()
                .with_products(&[merchants[0].soybean.clone(), merchants[1].soybean.clone()])
                .with_balance(key(&merchants[0]), 1_000, 0)
                .with_balance(key(&merchants[1]), -1_500, 0),
        );

        let response = farm.read().await;

        assert_eq!(quantities(&response), [Some(1_000), Some(-1_500)]);
        assert_eq!(response.quantity(), -500);
    }

    #[tokio::test]
    async fn ac11_a_farm_without_a_link_has_no_line() {
        let farm = farm_read_by(
            owner(Uuid::now_v7()),
            &[],
            &[],
            FakeCompanyLinkDirectory::default()
                .with(Uuid::now_v7(), Merchant::new("De outra fazenda").link),
        );

        let response = farm.read().await;

        assert!(response.data.is_empty());
        assert_eq!(response.quantity(), 0);
    }

    #[tokio::test]
    async fn rejects_who_lacks_the_permission_and_a_harvest_not_of_the_farm() {
        let merchants = [Merchant::new("Central")];
        let farm = farm_read_by(
            owner(Uuid::now_v7()),
            &merchants,
            &[&merchants[0]],
            FakeCompanyLinkDirectory::default(),
        );
        let read = |actor: Actor, harvest_id| {
            let usecase = &farm.usecase;
            async move {
                usecase
                    .handle(&actor, BalancesAtGrainMerchantsRequest { harvest_id })
                    .await
                    .err()
            }
        };

        assert!(matches!(
            read(
                member(farm.actor.company_id(), &["harvest:read"]),
                farm.harvest.id()
            )
            .await,
            Some(UseCaseError::Forbidden("stock_balance:read"))
        ));
        assert!(matches!(
            read(farm.actor.clone(), merchants[0].harvests[0].id()).await,
            Some(UseCaseError::NotFound("harvest"))
        ));
        assert!(farm.asked().is_empty());
    }
}
