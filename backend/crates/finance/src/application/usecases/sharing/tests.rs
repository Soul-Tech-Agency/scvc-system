use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::list_links::ListSharingLinksUseCase;
use super::list_offered::ListOfferedAccountsUseCase;
use super::register_link::{RegisterSharingLinkRequest, RegisterSharingLinkUseCase};
use super::register_offer::{RegisterAccountOfferRequest, RegisterAccountOfferUseCase};
use super::remove_link::{RemoveSharingLinkRequest, RemoveSharingLinkUseCase};
use super::remove_offer::{RemoveAccountOfferRequest, RemoveAccountOfferUseCase};
use super::{ALREADY_OFFERED, LINK_EXISTS, OWNER_NOT_SHARED, Sharing, SharingLinkView};
use crate::application::ports::fakes::owner_directory::FakeOwnerDirectory;
use crate::application::repositories::fakes::FakeFinance;
use crate::application::usecases::fixtures::repositories;
use crate::enterprise::entities::account::Account;
use crate::enterprise::value_objects::account_kind::AccountKind;

const GRAIN: &str = "Cerealista Pioneiro";
const FARM: &str = "Fazenda São Carlos";
const THIRD: &str = "Agro Terceira";

struct Kit {
    store: Arc<FakeFinance>,
    owners: Arc<FakeOwnerDirectory>,
    sharing: Sharing,
    grain: Uuid,
    farm: Uuid,
    third: Uuid,
    owner: Uuid,
}

impl Kit {
    fn new() -> Self {
        let store = Arc::new(FakeFinance::default());
        let owners = Arc::new(FakeOwnerDirectory::default());
        let (grain, farm, third, owner) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        owners.company(grain, GRAIN);
        owners.company(farm, FARM);
        owners.company(third, THIRD);
        owners.own(grain, owner);
        owners.own(farm, owner);
        let sharing = Sharing {
            repositories: repositories(&store),
            owners: owners.clone(),
            credit_offered: false,
        };
        Self {
            store,
            owners,
            sharing,
            grain,
            farm,
            third,
            owner,
        }
    }

    fn owner_in(&self, company_id: Uuid) -> Actor {
        Actor::user(None, self.owner, company_id, true, BTreeSet::new())
    }

    fn member_in(&self, company_id: Uuid, permissions: &[&str]) -> Actor {
        Actor::user(
            None,
            Uuid::now_v7(),
            company_id,
            false,
            permissions.iter().map(|p| p.to_string()).collect(),
        )
    }

    fn account(&self, company_id: Uuid, name: &str) -> Account {
        let account = Account::new(
            company_id,
            name,
            AccountKind::Cash,
            None,
            0,
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
        )
        .unwrap();
        self.store
            .seed(|state| state.accounts.push(account.clone()));
        account
    }

    async fn link(&self) -> SharingLinkView {
        RegisterSharingLinkUseCase::new(self.sharing.clone())
            .handle(
                &self.owner_in(self.grain),
                RegisterSharingLinkRequest {
                    company_id: self.farm,
                },
            )
            .await
            .unwrap()
    }

    async fn offer(
        &self,
        actor: &Actor,
        link_id: Uuid,
        account_id: Uuid,
    ) -> Result<SharingLinkView, UseCaseError> {
        RegisterAccountOfferUseCase::new(self.sharing.clone())
            .handle(
                actor,
                RegisterAccountOfferRequest {
                    link_id,
                    account_id,
                },
            )
            .await
    }

    async fn offered_to(
        &self,
        actor: &Actor,
    ) -> Result<Vec<super::list_offered::OfferedToCompany>, UseCaseError> {
        ListOfferedAccountsUseCase::new(self.sharing.clone())
            .handle(actor)
            .await
    }
}

fn is_forbidden<T: std::fmt::Debug>(result: Result<T, UseCaseError>) -> bool {
    matches!(result, Err(UseCaseError::Forbidden(_)))
}

fn is_not_found<T: std::fmt::Debug>(result: Result<T, UseCaseError>) -> bool {
    matches!(result, Err(UseCaseError::NotFound(_)))
}

#[tokio::test]
async fn an_owner_of_both_links_them_and_each_company_audits_it_with_the_others_name() {
    let kit = Kit::new();

    let view = kit.link().await;

    assert_eq!(view.other_company_name, FARM);
    assert!(view.shared_owner);
    assert!(view.offered_by_us.is_empty() && view.offered_to_us.is_empty());
    let actions = kit.store.actions();
    assert_eq!(actions.len(), 2);
    assert_eq!(actions[0].company_id, Some(kit.grain));
    assert_eq!(actions[1].company_id, Some(kit.farm));
    assert!(
        actions
            .iter()
            .all(|a| a.action == "finance.sharing_link.create")
    );
    let after = |index: usize| actions[index].after.clone().unwrap();
    assert_eq!(after(0)["other_company_name"], FARM);
    assert_eq!(after(1)["other_company_name"], GRAIN);
    for index in 0..2 {
        let text = after(index).to_string();
        assert!(!text.contains(&kit.grain.to_string()) && !text.contains(&kit.farm.to_string()));
    }
}

#[tokio::test]
async fn a_link_needs_a_user_who_owns_both_companies_with_one_answer_for_every_other_case() {
    let kit = Kit::new();
    let usecase = RegisterSharingLinkUseCase::new(kit.sharing.clone());
    let request = |company_id| RegisterSharingLinkRequest { company_id };
    let member = kit.member_in(kit.grain, &["account:create", "shared_account:use"]);
    let key = Actor::integration(None, Uuid::now_v7(), kit.grain, BTreeSet::new());
    let owner_of_grain_only = Actor::user(None, Uuid::now_v7(), kit.grain, true, BTreeSet::new());
    kit.owners
        .own(kit.grain, owner_of_grain_only.user_id().unwrap());

    assert!(is_forbidden(
        usecase.handle(&member, request(kit.farm)).await
    ));
    assert!(is_forbidden(usecase.handle(&key, request(kit.farm)).await));
    assert!(is_forbidden(
        usecase
            .handle(&owner_of_grain_only, request(kit.farm))
            .await
    ));
    assert!(is_forbidden(
        usecase
            .handle(&kit.owner_in(kit.grain), request(kit.third))
            .await
    ));
    assert!(is_forbidden(
        usecase
            .handle(&kit.owner_in(kit.grain), request(Uuid::now_v7()))
            .await
    ));
    assert_eq!(kit.store.commits(), 0);
}

#[tokio::test]
async fn a_company_is_never_linked_to_itself_and_a_pair_only_once_from_either_side() {
    let kit = Kit::new();
    let usecase = RegisterSharingLinkUseCase::new(kit.sharing.clone());

    let own = usecase
        .handle(
            &kit.owner_in(kit.grain),
            RegisterSharingLinkRequest {
                company_id: kit.grain,
            },
        )
        .await;
    assert!(matches!(
        own,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "company_id",
            ..
        }))
    ));

    kit.link().await;
    let again = usecase
        .handle(
            &kit.owner_in(kit.farm),
            RegisterSharingLinkRequest {
                company_id: kit.grain,
            },
        )
        .await;
    assert!(matches!(
        again,
        Err(UseCaseError::Conflict { code: "company_link_exists", message }) if message == LINK_EXISTS
    ));
}

#[tokio::test]
async fn the_account_company_offers_its_own_live_account_and_the_target_comes_from_the_link() {
    let kit = Kit::new();
    let link = kit.link().await;
    let card = kit.account(kit.farm, "Cartão SCVC");

    let view = kit
        .offer(&kit.owner_in(kit.farm), link.id, card.id())
        .await
        .unwrap();

    assert_eq!(view.other_company_name, GRAIN);
    assert_eq!(view.offered_by_us.len(), 1);
    assert_eq!(view.offered_by_us[0].account_name, "Cartão SCVC");
    let offers = kit.store.state().account_offers.clone();
    assert_eq!(offers.len(), 1);
    assert_eq!(offers[0].account_company_id(), kit.farm);
    assert_eq!(offers[0].offered_to_company_id(), kit.grain);
    let grain_view = ListSharingLinksUseCase::new(kit.sharing.clone())
        .handle(&kit.owner_in(kit.grain))
        .await
        .unwrap();
    assert_eq!(grain_view[0].offered_to_us[0].account_name, "Cartão SCVC");
    assert!(grain_view[0].offered_by_us.is_empty());
}

#[tokio::test]
async fn the_offer_audit_names_the_account_id_only_in_the_account_company() {
    let kit = Kit::new();
    let link = kit.link().await;
    let card = kit.account(kit.farm, "Cartão SCVC");

    kit.offer(&kit.owner_in(kit.farm), link.id, card.id())
        .await
        .unwrap();

    let actions: Vec<_> = kit
        .store
        .actions()
        .into_iter()
        .filter(|a| a.action == "finance.account_offer.create")
        .collect();
    assert_eq!(actions.len(), 2);
    assert_eq!(actions[0].company_id, Some(kit.farm));
    assert_eq!(actions[1].company_id, Some(kit.grain));
    let farm_copy = actions[0].after.clone().unwrap();
    let grain_copy = actions[1].after.clone().unwrap();
    assert_eq!(farm_copy["account_id"], card.id().to_string());
    assert!(grain_copy.get("account_id").is_none());
    assert_eq!(grain_copy["other_company_name"], FARM);
    assert_eq!(
        actions[0].personal_fields,
        vec!["/account_name".to_string()]
    );
}

#[tokio::test]
async fn an_offer_refuses_forged_ids_in_the_bound_order() {
    let kit = Kit::new();
    let link = kit.link().await;
    let farm_card = kit.account(kit.farm, "Cartão SCVC");
    let grain_bank = kit.account(kit.grain, "Banco");
    let third_bank = kit.account(kit.third, "Banco da terceira");
    let farm_owner = kit.owner_in(kit.farm);

    assert!(is_forbidden(
        kit.offer(
            &kit.member_in(kit.farm, &["account:update", "shared_account:use"]),
            link.id,
            farm_card.id()
        )
        .await
    ));
    assert!(is_not_found(
        kit.offer(&farm_owner, Uuid::now_v7(), farm_card.id()).await
    ));
    assert!(is_not_found(
        kit.offer(&kit.owner_in(kit.third), link.id, third_bank.id())
            .await
    ));
    assert!(is_not_found(
        kit.offer(&farm_owner, link.id, grain_bank.id()).await
    ));
    assert!(is_not_found(
        kit.offer(&farm_owner, link.id, Uuid::now_v7()).await
    ));
    kit.store.seed(|state| {
        if let Some(account) = state.accounts.iter_mut().find(|a| a.id() == farm_card.id()) {
            account.remove();
        }
    });
    assert!(is_not_found(
        kit.offer(&farm_owner, link.id, farm_card.id()).await
    ));
    assert!(kit.store.state().account_offers.is_empty());
}

#[tokio::test]
async fn an_offer_is_refused_once_the_companies_no_longer_share_an_owner_and_twice_is_409() {
    let kit = Kit::new();
    let link = kit.link().await;
    let card = kit.account(kit.farm, "Cartão SCVC");
    let farm_owner = kit.owner_in(kit.farm);

    kit.offer(&farm_owner, link.id, card.id()).await.unwrap();
    let twice = kit.offer(&farm_owner, link.id, card.id()).await;
    assert!(matches!(
        twice,
        Err(UseCaseError::Conflict { code: "account_already_offered", message }) if message == ALREADY_OFFERED
    ));

    let other = kit.account(kit.farm, "Caixa");
    kit.owners.disown(kit.grain, kit.owner);
    let refused = kit.offer(&farm_owner, link.id, other.id()).await;
    assert!(matches!(
        refused,
        Err(UseCaseError::Domain(DomainError::Rule { code: "link_owner_not_shared", message })) if message == OWNER_NOT_SHARED
    ));
}

#[tokio::test]
async fn removing_the_link_withdraws_its_offers_in_the_same_commit_and_audits_both() {
    let kit = Kit::new();
    let link = kit.link().await;
    let card = kit.account(kit.farm, "Cartão SCVC");
    kit.offer(&kit.owner_in(kit.farm), link.id, card.id())
        .await
        .unwrap();
    let commits = kit.store.commits();

    RemoveSharingLinkUseCase::new(kit.sharing.clone())
        .handle(
            &kit.owner_in(kit.grain),
            RemoveSharingLinkRequest { id: link.id },
        )
        .await
        .unwrap();

    assert_eq!(kit.store.commits(), commits + 1);
    {
        let state = kit.store.state();
        assert!(state.sharing_links.iter().all(|link| link.is_removed()));
        assert!(
            state
                .account_offers
                .iter()
                .all(|offer| offer.is_withdrawn())
        );
    }
    let removed: Vec<_> = kit
        .store
        .actions()
        .into_iter()
        .filter(|a| a.action == "finance.sharing_link.remove")
        .collect();
    assert_eq!(removed.len(), 2);
    assert_eq!(removed[0].company_id, Some(kit.grain));
    assert_eq!(removed[1].company_id, Some(kit.farm));
    assert!(
        kit.offered_to(&kit.owner_in(kit.grain))
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_link_is_removed_only_by_an_owner_of_one_of_its_sides() {
    let kit = Kit::new();
    let link = kit.link().await;
    let usecase = RemoveSharingLinkUseCase::new(kit.sharing.clone());
    let request = || RemoveSharingLinkRequest { id: link.id };

    assert!(is_forbidden(
        usecase
            .handle(
                &kit.member_in(kit.grain, &["shared_account:use"]),
                request()
            )
            .await
    ));
    let third_owner = Actor::user(None, Uuid::now_v7(), kit.third, true, BTreeSet::new());
    assert!(is_not_found(usecase.handle(&third_owner, request()).await));
    usecase
        .handle(&kit.owner_in(kit.farm), request())
        .await
        .unwrap();
    assert!(is_not_found(
        usecase.handle(&kit.owner_in(kit.grain), request()).await
    ));
}

#[tokio::test]
async fn an_offer_is_withdrawn_only_by_the_account_company_and_then_disappears() {
    let kit = Kit::new();
    let link = kit.link().await;
    let card = kit.account(kit.farm, "Cartão SCVC");
    kit.offer(&kit.owner_in(kit.farm), link.id, card.id())
        .await
        .unwrap();
    let usecase = RemoveAccountOfferUseCase::new(kit.sharing.clone());
    let request = || RemoveAccountOfferRequest {
        link_id: link.id,
        account_id: card.id(),
    };

    assert!(is_not_found(
        usecase.handle(&kit.owner_in(kit.grain), request()).await
    ));
    assert!(is_forbidden(
        usecase
            .handle(&kit.member_in(kit.farm, &["account:delete"]), request())
            .await
    ));
    usecase
        .handle(&kit.owner_in(kit.farm), request())
        .await
        .unwrap();

    assert!(
        kit.offered_to(&kit.owner_in(kit.grain))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(is_not_found(
        usecase.handle(&kit.owner_in(kit.farm), request()).await
    ));
    let names = kit.store.action_names();
    assert_eq!(
        names
            .iter()
            .filter(|name| *name == "finance.account_offer.remove")
            .count(),
        2
    );
}

#[tokio::test]
async fn the_offered_accounts_go_to_owners_and_holders_of_the_permission_by_name_only() {
    let kit = Kit::new();
    let link = kit.link().await;
    let card = kit.account(kit.farm, "Cartão SCVC");
    kit.offer(&kit.owner_in(kit.farm), link.id, card.id())
        .await
        .unwrap();

    let by_owner = kit.offered_to(&kit.owner_in(kit.grain)).await.unwrap();
    let by_member = kit
        .offered_to(&kit.member_in(kit.grain, &["shared_account:use"]))
        .await
        .unwrap();

    assert_eq!(by_owner, by_member);
    assert_eq!(by_owner.len(), 1);
    assert_eq!(by_owner[0].account_name, "Cartão SCVC");
    assert_eq!(by_owner[0].company_name, FARM);
    assert!(is_forbidden(
        kit.offered_to(&kit.member_in(kit.grain, &["settlement:create", "account:read"]))
            .await
    ));
    assert!(
        kit.offered_to(&kit.owner_in(kit.farm))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        kit.offered_to(&kit.owner_in(kit.third))
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn an_offer_is_hidden_and_the_link_flagged_when_the_shared_owner_is_gone() {
    let kit = Kit::new();
    let link = kit.link().await;
    let card = kit.account(kit.farm, "Cartão SCVC");
    kit.offer(&kit.owner_in(kit.farm), link.id, card.id())
        .await
        .unwrap();

    kit.owners.disown(kit.farm, kit.owner);
    let second = Uuid::now_v7();
    kit.owners.own(kit.farm, second);

    assert!(
        kit.offered_to(&kit.owner_in(kit.grain))
            .await
            .unwrap()
            .is_empty()
    );
    let links = ListSharingLinksUseCase::new(kit.sharing.clone())
        .handle(&kit.owner_in(kit.grain))
        .await
        .unwrap();
    assert_eq!(links.len(), 1);
    assert!(!links[0].shared_owner);
    assert_eq!(links[0].other_company_name, FARM);
    assert!(links[0].offered_to_us.is_empty());
    let farm_links = ListSharingLinksUseCase::new(kit.sharing.clone())
        .handle(&kit.owner_in(kit.farm))
        .await
        .unwrap();
    assert!(!farm_links[0].shared_owner);
    assert_eq!(farm_links[0].offered_by_us.len(), 1);

    kit.owners.own(kit.grain, second);
    assert_eq!(
        kit.offered_to(&kit.owner_in(kit.grain))
            .await
            .unwrap()
            .len(),
        1
    );
    let restored = ListSharingLinksUseCase::new(kit.sharing.clone())
        .handle(&kit.owner_in(kit.grain))
        .await
        .unwrap();
    assert_eq!(restored[0].offered_to_us.len(), 1);
}

#[tokio::test]
async fn the_links_are_seen_by_owners_only() {
    let kit = Kit::new();
    kit.link().await;
    let usecase = ListSharingLinksUseCase::new(kit.sharing.clone());

    assert!(is_forbidden(
        usecase
            .handle(&kit.member_in(kit.grain, &["shared_account:use", "account:read"]))
            .await
    ));
    assert_eq!(
        usecase.handle(&kit.owner_in(kit.farm)).await.unwrap().len(),
        1
    );
    let third_owner = Actor::user(None, Uuid::now_v7(), kit.third, true, BTreeSet::new());
    assert!(usecase.handle(&third_owner).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_removed_account_leaves_both_lists_cannot_be_offered_again_and_its_owner_still_withdraws_it()
 {
    let kit = Kit::new();
    let link = kit.link().await;
    let card = kit.account(kit.farm, "Cartão SCVC");
    kit.offer(&kit.owner_in(kit.farm), link.id, card.id())
        .await
        .unwrap();
    kit.store.seed(|state| {
        if let Some(account) = state.accounts.iter_mut().find(|a| a.id() == card.id()) {
            account.remove();
        }
    });
    let lists = ListSharingLinksUseCase::new(kit.sharing.clone());

    assert!(
        kit.offered_to(&kit.owner_in(kit.grain))
            .await
            .unwrap()
            .is_empty()
    );
    let grain_view = lists.handle(&kit.owner_in(kit.grain)).await.unwrap();
    assert!(grain_view[0].offered_to_us.is_empty());
    let farm_view = lists.handle(&kit.owner_in(kit.farm)).await.unwrap();
    assert!(farm_view[0].offered_by_us.is_empty());
    assert!(is_not_found(
        kit.offer(&kit.owner_in(kit.farm), link.id, card.id()).await
    ));

    RemoveAccountOfferUseCase::new(kit.sharing.clone())
        .handle(
            &kit.owner_in(kit.farm),
            RemoveAccountOfferRequest {
                link_id: link.id,
                account_id: card.id(),
            },
        )
        .await
        .unwrap();
    assert!(
        kit.store
            .state()
            .account_offers
            .iter()
            .all(|o| o.is_withdrawn())
    );
}
