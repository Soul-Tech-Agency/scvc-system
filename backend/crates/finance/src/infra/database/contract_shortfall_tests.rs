use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, RepositoryError};
use sqlx::PgPool;

use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::contract::close::{
    CloseContractRequest, CloseContractUseCase, ShortfallChargeInput,
};
use crate::application::usecases::fixtures::{Kit, sacks};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_shortfall::{ContractShortfall, ShortfallDebtor};
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

struct Pg {
    kit: Kit,
    repositories: Repositories,
    contract: Contract,
}

fn audited(contract: &Contract) -> Changes {
    Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "contract",
        contract.id(),
    ))
}

impl Pg {
    /// A purchase contract of 1.000 sc at R$ 110,00, with the lousa at R$ 125,00.
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let kit = Kit::new();
        let repositories = pg_repositories(pool);
        let contract = kit.contract(
            ContractKind::Purchase,
            1_000,
            Pricing::Fixed(11_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let mut changes = audited(&contract);
        changes.contracts.push(Stored::New(contract.clone()));
        changes
            .board_prices
            .push(kit.board_price(kit.soybean.id, "2026-03-01T11:00:00Z", 12_500));
        assert!(repositories.unit_of_work.commit(changes).await.unwrap());
        Self {
            kit,
            repositories,
            contract,
        }
    }

    async fn close(&self) -> bool {
        CloseContractUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.kit.owner(),
                CloseContractRequest {
                    id: self.contract.id(),
                    charge: Some(ShortfallChargeInput {
                        amount: 1_400_000,
                        due_on: today(),
                    }),
                },
            )
            .await
            .is_ok()
    }

    async fn stored(&self) -> Contract {
        self.repositories
            .contracts
            .find(self.kit.company_id, self.contract.id())
            .await
            .unwrap()
            .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn two_closes_at_once_keep_one_charge_with_what_was_charged(pool: PgPool) {
    let pg = Pg::new(&pool).await;

    let (first, second) = tokio::join!(pg.close(), pg.close());

    assert!(first || second);
    assert_eq!(
        pg.stored().await.shortfall(),
        Some(ContractShortfall {
            owed_by: ShortfallDebtor::Partner,
            quantity: sacks(1_000),
            contract_price: Some(11_000),
            board_price: Some(12_500),
            suggested_amount: Some(1_500_000),
            amount: 1_400_000,
        })
    );
    let titles = pg
        .repositories
        .titles
        .by_origins(
            pg.kit.company_id,
            &[TitleOrigin::ContractShortfall(pg.contract.id())],
        )
        .await
        .unwrap();
    assert_eq!(titles.len(), 1);
    assert_eq!(titles[0].amount(), 1_400_000);
    assert_eq!(titles[0].partner_id(), Some(pg.kit.producer));
}

#[sqlx::test(migrations = false)]
async fn a_charged_contract_saved_as_open_is_a_conflict_and_keeps_its_charge(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    assert!(pg.close().await);
    let open = pg.contract.clone().next_version();
    assert_eq!(open.version(), pg.stored().await.version());
    let mut changes = audited(&open);
    changes.contracts.push(Stored::Changed(open));

    let saved = pg.repositories.unit_of_work.commit(changes).await;

    assert!(matches!(saved, Err(RepositoryError::Conflict(_))));
    let stored = pg.stored().await;
    assert!(stored.closed_at().is_some());
    assert_eq!(stored.shortfall().unwrap().amount, 1_400_000);
}
