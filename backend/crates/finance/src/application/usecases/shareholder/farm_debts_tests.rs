use std::collections::BTreeSet;
use std::sync::Arc;

use serde_json::json;
use shared_kernel::Actor;
use shared_kernel::AssistantReach;
use shared_kernel::{DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::farm_debts::{FarmDebt, FarmDebts, NotLinkedReason};
use super::fixtures::Shareholders;
use super::get_position::{
    GetShareholderPositionRequest, GetShareholderPositionUseCase, ShareholderPosition,
};
use super::list_farms::{
    ListShareholderFarmsRequest, ListShareholderFarmsUseCase, ShareholderFarm,
};
use super::set_farm::{NOT_ON_THE_LIST, SetShareholderFarmRequest, SetShareholderFarmUseCase};
use crate::application::ports::fakes::owner_directory::FakeOwnerDirectory;
use crate::application::usecases::settings::Shareholder;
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

/// João has the CPF of the farm of `Case::new`, and Maria is the other sócio. Ana is the user.
struct Choices {
    case: Case,
    joao: Uuid,
    maria: Uuid,
}

impl Choices {
    fn new() -> Self {
        let case = Case::new();
        let (joao, maria) = (case.kit.magno, case.kit.clovis);
        let kit = &case.kit.kit;
        kit.partners.set(kit.company_id, joao, "João");
        kit.partners.set(kit.company_id, maria, "Maria");
        kit.members.set(kit.company_id, case.user, "Ana");
        Self { case, joao, maria }
    }

    fn owner_of(&self, company_id: Uuid) -> Actor {
        Actor::user(None, self.case.user, company_id, true, BTreeSet::new())
    }

    fn owner(&self) -> Actor {
        self.owner_of(self.case.kit.kit.company_id)
    }

    async fn set_as(
        &self,
        actor: &Actor,
        farm_company_id: Uuid,
        partner_id: Option<Uuid>,
        current_partner_id: Option<Uuid>,
    ) -> Result<ShareholderFarm, UseCaseError> {
        SetShareholderFarmUseCase::new(
            self.case.kit.kit.repositories.clone(),
            self.case.kit.kit.ports.clone(),
            self.case.owners.clone(),
        )
        .handle(
            actor,
            SetShareholderFarmRequest {
                farm_company_id,
                partner_id,
                current_partner_id,
            },
        )
        .await
        .map(|response| response.data)
    }

    async fn choose(&self, farm: Uuid, partner_id: Uuid) -> ShareholderFarm {
        self.set_as(&self.owner(), farm, Some(partner_id), None)
            .await
            .unwrap()
    }

    async fn list_as(&self, actor: &Actor) -> Result<Vec<ShareholderFarm>, UseCaseError> {
        ListShareholderFarmsUseCase::new(
            self.case.kit.kit.repositories.clone(),
            self.case.kit.kit.ports.clone(),
            self.case.owners.clone(),
        )
        .handle(actor, ListShareholderFarmsRequest)
        .await
        .map(|response| response.data)
    }

    fn shareholders_now(&self, partners: &[Uuid]) {
        let company_id = self.case.kit.kit.company_id;
        self.case.kit.kit.store.seed(|state| {
            for settings in &mut state.settings {
                if settings.company_id() == company_id {
                    settings.set_shareholders(partners.to_vec());
                }
            }
        });
    }
}

fn named(partner_id: Uuid, name: &str) -> Shareholder {
    Shareholder {
        partner_id,
        partner_name: Some(name.to_string()),
    }
}

fn refusal<T>(result: Result<T, UseCaseError>) -> &'static str {
    match result {
        Ok(_) => "ok",
        Err(UseCaseError::Forbidden(_)) => "forbidden",
        Err(UseCaseError::NotFound(_)) => "not_found",
        Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
            assert_eq!(message, NOT_ON_THE_LIST);
            code
        }
        Err(UseCaseError::Repository(RepositoryError::Conflict(_))) => "conflict",
        Err(_) => "other",
    }
}

#[tokio::test]
async fn the_choice_wins_over_another_partners_cpf_and_over_each_reason_not_to_link() {
    let choices = Choices::new();
    let case = &choices.case;
    let both = case.other_farm("Chácara Exemplo", &[choices.joao, choices.maria]);
    let two_partners = case.other_farm("Estância Exemplo", &[choices.joao]);
    case.partners_there(two_partners, &[Uuid::now_v7(), Uuid::now_v7()]);
    let of_another = case.other_farm("Granja Exemplo", &[choices.joao]);
    case.partners_there(of_another, &[Uuid::now_v7()]);
    for farm in [case.farm, both, two_partners, of_another] {
        case.kit.paid_for(farm, 1_000);
        choices.choose(farm, choices.maria).await;
    }

    let marias = case.read(choices.maria).await.farms;
    let joaos = case.read(choices.joao).await.farms;

    assert_eq!(
        marias.of_partner,
        [
            debt("Chácara Exemplo", 1_000),
            debt("Estância Exemplo", 1_000),
            debt("Fazenda Exemplo", 1_000),
            debt("Granja Exemplo", 1_000),
        ]
    );
    assert!(marias.not_linked.is_empty());
    assert_eq!(joaos, FarmDebts::default());
}

#[tokio::test]
async fn the_same_partner_by_the_cpf_and_by_the_choice_is_one_line() {
    let choices = Choices::new();
    let case = &choices.case;
    case.kit.paid_for(case.farm, 1_000);

    let farm = choices.choose(case.farm, choices.joao).await;

    assert_eq!(farm.farm.by_cpf, Ok(named(choices.joao, "João")));
    assert_eq!(
        case.read(choices.joao).await.farms.of_partner,
        [debt("Fazenda Exemplo", 1_000)]
    );
}

#[tokio::test]
async fn a_choice_counts_only_while_he_is_on_the_list_and_has_his_record() {
    let choices = Choices::new();
    let case = &choices.case;
    case.kit.paid_for(case.farm, 1_000);
    choices.choose(case.farm, choices.maria).await;
    let his = [debt("Fazenda Exemplo", 1_000)];
    let stored = async || {
        let farm = choices.list_as(&choices.owner()).await.unwrap().remove(0);
        let choice = farm.farm.choice.unwrap();
        (choice.shareholder, choice.in_force)
    };

    choices.shareholders_now(&[choices.joao]);
    assert_eq!(stored().await, (named(choices.maria, "Maria"), false));
    assert_eq!(case.read(choices.joao).await.farms.of_partner, his);

    choices.shareholders_now(&[choices.joao, choices.maria]);
    assert_eq!(stored().await, (named(choices.maria, "Maria"), true));
    assert!(case.read(choices.joao).await.farms.of_partner.is_empty());
    assert_eq!(case.read(choices.maria).await.farms.of_partner, his);

    let kit = &case.kit.kit;
    kit.partners.remove(kit.company_id, choices.maria);
    let without_record = Shareholder {
        partner_id: choices.maria,
        partner_name: None,
    };
    assert_eq!(stored().await, (without_record, false));
    assert_eq!(case.read(choices.joao).await.farms.of_partner, his);
}

#[tokio::test]
async fn without_a_partner_the_farm_goes_back_to_its_cpf() {
    let choices = Choices::new();
    let case = &choices.case;
    case.kit.paid_for(case.farm, 1_000);
    choices.choose(case.farm, choices.maria).await;

    let farm = choices
        .set_as(&choices.owner(), case.farm, None, Some(choices.maria))
        .await
        .unwrap();

    assert_eq!(farm.farm.choice, None);
    assert_eq!(farm.linked_by_name, None);
    assert!(case.kit.kit.store.state().shareholder_farms.is_empty());
    assert_eq!(
        case.read(choices.joao).await.farms.of_partner,
        [debt("Fazenda Exemplo", 1_000)]
    );
}

#[tokio::test]
async fn each_company_chooses_for_itself_and_sees_nothing_of_the_other() {
    let choices = Choices::new();
    let farm = choices.case.farm;
    let kit = &choices.case.kit.kit;
    let (other, pedro) = (Uuid::now_v7(), Uuid::now_v7());
    kit.partners.set(other, pedro, "Pedro");
    let mut settings = Settings::defaults(other);
    settings.set_shareholders(vec![pedro]);
    kit.store.seed(|state| state.settings.push(settings));
    choices.choose(farm, choices.maria).await;
    let actor = choices.owner_of(other);

    let before = choices.list_as(&actor).await.unwrap();
    let chosen = choices
        .set_as(&actor, farm, Some(pedro), None)
        .await
        .unwrap();
    let ours = choices.list_as(&choices.owner()).await.unwrap();

    assert_eq!(before[0].farm.choice, None);
    assert_eq!(chosen.farm.owner(), Ok(pedro));
    assert_eq!(ours[0].farm.owner(), Ok(choices.maria));
    assert_eq!(
        refusal(
            choices
                .set_as(&actor, farm, Some(choices.maria), Some(pedro))
                .await
        ),
        "not_a_shareholder"
    );
}

#[tokio::test]
async fn only_an_owner_on_the_screen_lists_and_chooses() {
    let choices = Choices::new();
    let case = &choices.case;
    let company_id = case.kit.kit.company_id;
    let permissions: BTreeSet<String> = ["shareholder_account:read", "title:read"]
        .map(String::from)
        .into();

    for actor in [
        case.actor(&["shareholder_account:read", "title:read", "settings:update"]),
        Actor::integration(None, case.user, company_id, permissions.clone()),
        Actor::assistant(
            None,
            case.user,
            company_id,
            true,
            permissions,
            AssistantReach::Member,
            Uuid::now_v7(),
        ),
    ] {
        assert_eq!(refusal(choices.list_as(&actor).await), "forbidden");
        assert_eq!(
            refusal(
                choices
                    .set_as(&actor, case.farm, Some(choices.maria), None)
                    .await
            ),
            "forbidden"
        );
    }
    assert!(case.kit.kit.store.state().shareholder_farms.is_empty());
}

#[tokio::test]
async fn refuses_in_order_the_farm_the_partner_and_the_choice_seen() {
    let choices = Choices::new();
    let case = &choices.case;
    let owner = choices.owner();
    let (hidden, removed, merchant) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    case.owners.farm(hidden, "Fazenda Reservada", &[]);
    case.owners.farm(removed, "Fazenda Removida", &[]);
    case.owners.grant(removed, case.user, "title:read");
    case.owners.remove_company(removed);
    case.owners.company(merchant, "Comércio Exemplo");
    case.owners.grant(merchant, case.user, "title:read");
    choices.choose(case.farm, choices.maria).await;
    let (stranger, maria) = (Some(Uuid::now_v7()), Some(choices.maria));
    let written = case.kit.kit.store.actions().len();

    for (farm, partner_id, seen, expected) in [
        (hidden, stranger, None, "forbidden"),
        (removed, stranger, None, "forbidden"),
        (Uuid::now_v7(), stranger, None, "forbidden"),
        (merchant, stranger, None, "not_found"),
        (case.farm, stranger, None, "not_a_shareholder"),
        (case.farm, Some(choices.joao), None, "conflict"),
        (case.farm, Some(choices.joao), stranger, "conflict"),
        (case.farm, None, None, "conflict"),
    ] {
        assert_eq!(
            refusal(choices.set_as(&owner, farm, partner_id, seen).await),
            expected
        );
    }
    let kit = &case.kit.kit;
    kit.partners.remove(kit.company_id, choices.joao);
    assert_eq!(
        refusal(
            choices
                .set_as(&owner, case.farm, Some(choices.joao), maria)
                .await
        ),
        "not_a_shareholder"
    );
    assert_eq!(kit.store.actions().len(), written);
    assert_eq!(
        kit.store.state().shareholder_farms[0].1.partner_id,
        choices.maria
    );
}

#[tokio::test]
async fn asking_again_for_the_stored_choice_writes_nothing_even_with_an_old_one_seen() {
    let choices = Choices::new();
    let farm = choices.case.farm;
    let first = choices.choose(farm, choices.maria).await;

    for seen in [None, Some(choices.joao), Some(choices.maria)] {
        let again = choices
            .set_as(&choices.owner(), farm, Some(choices.maria), seen)
            .await
            .unwrap();
        assert_eq!(again, first);
    }

    assert_eq!(choices.case.kit.kit.store.actions().len(), 1);
}

#[tokio::test]
async fn the_list_has_every_farm_whose_bills_he_reads_and_no_other_company() {
    let choices = Choices::new();
    let case = &choices.case;
    let merchant = Uuid::now_v7();
    case.owners.company(merchant, "Comércio Exemplo");
    case.owners.grant(merchant, case.user, "title:read");
    case.owners
        .farm(Uuid::now_v7(), "Fazenda Reservada", &[choices.joao]);
    let removed = case.other_farm("Fazenda Removida", &[choices.joao]);
    case.owners.remove_company(removed);
    let nobodys = case.other_farm("Sítio Exemplo", &[]);
    choices.choose(nobodys, choices.maria).await;

    let farms = choices.list_as(&choices.owner()).await.unwrap();

    let names: Vec<&str> = farms
        .iter()
        .map(|farm| farm.farm.farm_name.as_str())
        .collect();
    assert_eq!(names, ["Fazenda Exemplo", "Sítio Exemplo"]);
    assert_eq!(farms[0].farm.by_cpf, Ok(named(choices.joao, "João")));
    assert_eq!(farms[0].farm.choice, None);
    assert_eq!(farms[1].farm.by_cpf, Err(NotLinkedReason::OtherCpf));
    assert_eq!(farms[1].farm.owner(), Ok(choices.maria));
    assert_eq!(farms[1].linked_by_name.as_deref(), Some("Ana"));
}

#[tokio::test]
async fn the_history_names_the_farm_and_both_partners_and_never_the_farms_id() {
    let choices = Choices::new();
    let farm = choices.case.farm;
    choices.choose(farm, choices.maria).await;
    choices
        .set_as(
            &choices.owner(),
            farm,
            Some(choices.joao),
            Some(choices.maria),
        )
        .await
        .unwrap();

    let kit = &choices.case.kit.kit;
    let actions = kit.store.actions();

    assert_eq!(actions.len(), 2);
    assert_eq!(
        actions[0].before,
        Some(json!({ "farm_name": "Fazenda Exemplo", "partner_id": null }))
    );
    assert_eq!(actions[0].subject_ids, [choices.maria]);
    let change = &actions[1];
    assert_eq!(change.action, "finance.settings.set_farm");
    assert_eq!(change.entity, "settings");
    assert_eq!(change.entity_id, kit.company_id);
    assert_eq!(
        change.before,
        Some(json!({ "farm_name": "Fazenda Exemplo", "partner_id": choices.maria }))
    );
    assert_eq!(
        change.after,
        Some(json!({ "farm_name": "Fazenda Exemplo", "partner_id": choices.joao }))
    );
    assert_eq!(change.subject_ids, [choices.maria, choices.joao]);
    assert_eq!(change.personal_fields, ["/farm_name", "/partner_id"]);
    assert_eq!(
        change.read_permission.as_deref(),
        Some("shareholder_account:read")
    );
    assert!(
        !serde_json::to_string(change)
            .unwrap()
            .contains(&farm.to_string())
    );
}
