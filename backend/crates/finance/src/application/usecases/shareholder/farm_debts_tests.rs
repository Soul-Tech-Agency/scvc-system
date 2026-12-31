use std::collections::BTreeSet;
use std::sync::Arc;

use shared_kernel::Actor;
use shared_kernel::AssistantReach;
use uuid::Uuid;

use super::farm_debts::{FarmDebt, FarmDebts, NotLinkedReason};
use super::fixtures::Shareholders;
use super::get_position::{
    GetShareholderPositionRequest, GetShareholderPositionUseCase, ShareholderPosition,
};
use crate::application::ports::fakes::owner_directory::FakeOwnerDirectory;
use crate::enterprise::entities::settings::Settings;

const READER: [&str; 2] = ["shareholder_account:read", "title:read"];

struct Case {
    kit: Shareholders,
    owners: Arc<FakeOwnerDirectory>,
    user: Uuid,
    farm: Uuid,
}

impl Case {
    /// Magno's farm, which the user reads too.
    fn new() -> Self {
        let kit = Shareholders::new();
        let owners = Arc::new(FakeOwnerDirectory::default());
        let (user, farm) = (Uuid::now_v7(), Uuid::now_v7());
        owners.farm(farm, "Fazenda Exemplo", &[kit.magno]);
        owners.grant(farm, user, "title:read");
        Self {
            kit,
            owners,
            user,
            farm,
        }
    }

    /// The sócios the farm has in its own Settings: none until this is called.
    fn partners_there(&self, farm: Uuid, partners: &[Uuid]) {
        let mut settings = Settings::defaults(farm);
        settings.set_shareholders(partners.to_vec());
        self.kit
            .kit
            .store
            .seed(|state| state.settings.push(settings));
    }

    /// Another farm the user reads, nobody's by CPF.
    fn other_farm(&self, name: &str, same_cpf: &[Uuid]) -> Uuid {
        let farm = Uuid::now_v7();
        self.owners.farm(farm, name, same_cpf);
        self.owners.grant(farm, self.user, "title:read");
        farm
    }

    fn actor(&self, granted: &[&str]) -> Actor {
        Actor::user(
            None,
            self.user,
            self.kit.kit.company_id,
            false,
            granted.iter().map(|value| value.to_string()).collect(),
        )
    }

    async fn read_as(&self, actor: &Actor, partner_id: Uuid) -> ShareholderPosition {
        GetShareholderPositionUseCase::new(
            self.kit.kit.repositories.clone(),
            self.kit.kit.ports.clone(),
            self.owners.clone(),
        )
        .handle(actor, GetShareholderPositionRequest { partner_id })
        .await
        .unwrap()
        .data
    }

    async fn read(&self, partner_id: Uuid) -> ShareholderPosition {
        self.read_as(&self.actor(&READER), partner_id).await
    }
}

fn names(farms: &FarmDebts) -> Vec<(&str, NotLinkedReason)> {
    let not_linked = farms.not_linked.iter();
    not_linked
        .map(|farm| (farm.farm_name.as_str(), farm.reason))
        .collect()
}

fn debt(farm_name: &str, open_amount: i64) -> FarmDebt {
    FarmDebt {
        farm_name: farm_name.to_string(),
        open_amount,
    }
}

#[tokio::test]
async fn the_farm_with_his_cpf_shows_what_is_open_and_no_total_changes() {
    let case = Case::new();
    case.kit.open_receivable(case.kit.magno, 2_500);
    let before = case.read(case.kit.magno).await;
    let (paid_for, _) = case.kit.paid_for(case.farm, 10_000);
    case.kit.settle(&paid_for, 4_000, 0, 0, "2026-10-01");
    case.kit.refund_kept_by(case.farm, 700);

    let his = case.read(case.kit.magno).await;
    let of_another = case.read(case.kit.clovis).await;

    assert_eq!(his.farms.of_partner, [debt("Fazenda Exemplo", 6_700)]);
    assert!(his.farms.not_linked.is_empty());
    assert_eq!(his.detail, before.detail);
    assert_eq!(of_another.farms, Default::default());
}

#[tokio::test]
async fn a_farm_that_is_nobodys_or_not_surely_of_one_partner_is_not_linked_and_says_why() {
    let case = Case::new();
    let nobodys = case.other_farm("Sítio Exemplo", &[]);
    let both = case.other_farm("Chácara Exemplo", &[case.kit.magno, case.kit.clovis]);
    let two_partners = case.other_farm("Estância Exemplo", &[case.kit.magno]);
    case.partners_there(two_partners, &[Uuid::now_v7(), Uuid::now_v7()]);
    let of_another = case.other_farm("Granja Exemplo", &[case.kit.magno]);
    case.partners_there(of_another, &[Uuid::now_v7()]);
    for farm in [nobodys, both, two_partners, of_another] {
        case.kit.paid_for(farm, 1_000);
    }

    for partner in [case.kit.magno, case.kit.clovis] {
        let farms = case.read(partner).await.farms;
        assert!(farms.of_partner.is_empty());
        assert_eq!(
            names(&farms),
            [
                ("Chácara Exemplo", NotLinkedReason::OtherCpf),
                ("Estância Exemplo", NotLinkedReason::SeveralPartners),
                ("Granja Exemplo", NotLinkedReason::OtherPartner),
                ("Sítio Exemplo", NotLinkedReason::OtherCpf),
            ]
        );
    }
}

#[tokio::test]
async fn the_farm_whose_only_partner_there_has_its_cpf_is_his() {
    let case = Case::new();
    let there = Uuid::now_v7();
    let farm = case.other_farm("Granja Exemplo", &[case.kit.magno, there]);
    case.partners_there(farm, &[there]);
    case.kit.paid_for(farm, 1_000);

    let farms = case.read(case.kit.magno).await.farms;

    assert_eq!(farms.of_partner, [debt("Granja Exemplo", 1_000)]);
    assert!(farms.not_linked.is_empty());
}

#[tokio::test]
async fn a_company_that_is_not_a_farm_or_was_removed_never_shows() {
    let case = Case::new();
    let merchant = Uuid::now_v7();
    case.owners.company(merchant, "Comércio Exemplo");
    case.owners.grant(merchant, case.user, "title:read");
    case.kit.paid_for(merchant, 1_000);
    case.kit.paid_for(case.farm, 1_000);
    case.owners.remove_company(case.farm);

    assert_eq!(case.read(case.kit.magno).await.farms, Default::default());
}

#[tokio::test]
async fn only_who_reads_the_titles_of_both_companies_sees_the_farm() {
    let case = Case::new();
    let hidden = Uuid::now_v7();
    case.owners
        .farm(hidden, "Fazenda Reservada", &[case.kit.magno]);
    let unknown = case.other_farm("Sítio Exemplo", &[]);
    for farm in [case.farm, hidden, unknown] {
        case.kit.paid_for(farm, 1_000);
    }
    let company_id = case.kit.kit.company_id;
    let permissions: BTreeSet<String> = READER.iter().map(|value| value.to_string()).collect();

    let reader = case.read(case.kit.magno).await.farms;
    let without_titles = case
        .read_as(&case.actor(&["shareholder_account:read"]), case.kit.magno)
        .await
        .farms;

    assert_eq!(reader.of_partner, [debt("Fazenda Exemplo", 1_000)]);
    assert_eq!(
        names(&reader),
        [("Sítio Exemplo", NotLinkedReason::OtherCpf)]
    );
    assert_eq!(without_titles, Default::default());
    for actor in [
        case.kit.kit.owner(),
        Actor::integration(None, case.user, company_id, permissions.clone()),
        Actor::assistant(
            None,
            case.user,
            company_id,
            false,
            permissions,
            AssistantReach::Member,
            Uuid::now_v7(),
        ),
    ] {
        assert_eq!(
            case.read_as(&actor, case.kit.magno).await.farms,
            Default::default()
        );
    }
}

#[tokio::test]
async fn a_debt_paid_undone_or_whose_other_side_is_gone_never_shows() {
    let case = Case::new();
    let (paid, _) = case.kit.paid_for(case.farm, 1_000);
    case.kit.settle(&paid, 1_000, 0, 0, "2026-10-01");
    let (_, reversed) = case.kit.paid_for(case.farm, 2_000);
    let (_, purged) = case.kit.paid_for(case.farm, 3_000);
    let (_, refund) = case.kit.refund_kept_by(case.farm, 4_000);
    let clerk = case.kit.clerk;
    case.kit.kit.store.seed(|state| {
        for payment in &mut state.intercompany_payments {
            if payment.id() == reversed.id() {
                payment.reverse(clerk, chrono::Utc::now());
            }
        }
        state
            .intercompany_payments
            .retain(|payment| payment.id() != purged.id());
        for stored in &mut state.intercompany_refunds {
            if stored.id == refund.id {
                stored.reverse(clerk);
            }
        }
    });

    assert_eq!(case.read(case.kit.magno).await.farms, Default::default());
}
