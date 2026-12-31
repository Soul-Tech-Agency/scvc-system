use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{NAME_IN_USE, PERSONAL_FIELDS, account_json};
use crate::application::repositories::traits::account_repository::AccountView;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::conflict;
use crate::application::usecases::sharing::{Sharing, withdraw};

pub struct RestoreAccountRequest {
    pub id: Uuid,
    pub version: i64,
}

pub struct RestoreAccountResponse {
    pub data: AccountView,
}

pub struct RestoreAccountUseCase {
    sharing: Sharing,
}

impl RestoreAccountUseCase {
    pub fn new(sharing: Sharing) -> Self {
        Self { sharing }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RestoreAccountRequest,
    ) -> Result<RestoreAccountResponse, UseCaseError> {
        actor.require("account:delete")?;

        let repositories = &self.sharing.repositories;

        let view = repositories
            .accounts
            .view_removed(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        if view.account.version() != request.version {
            return Err(RepositoryError::Conflict("finance.accounts".to_string()).into());
        }
        if repositories
            .accounts
            .name_taken(actor.company_id(), view.account.name(), None)
            .await?
        {
            return Err(conflict("account_name_in_use", NAME_IN_USE));
        }
        let mut account = view.account.clone();
        account.bring_back();

        let action =
            ActionPerformed::new(actor, "finance.account.restore", "account", account.id())
                .before(account_json(&view.account))
                .after(account_json(&account))
                .personal_fields(PERSONAL_FIELDS);
        let mut changes = Changes::audited(action);
        changes.accounts.push(Stored::Changed(account.clone()));
        let offers = repositories
            .sharing
            .live_offers_of_account(actor.company_id(), account.id())
            .await?;
        if !offers.is_empty() {
            let user_id = actor.caller().require_user()?;
            for offer in offers {
                let (offer, actions) = withdraw(
                    self.sharing.owners.as_ref(),
                    actor,
                    user_id,
                    account.name(),
                    offer,
                )
                .await?;
                changes.account_offers.push(Stored::Changed(offer));
                changes.actions.extend(actions);
            }
        }
        repositories.unit_of_work.commit(changes).await?;

        Ok(RestoreAccountResponse {
            data: AccountView { account, ..view },
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::Utc;

    use super::*;
    use crate::application::ports::fakes::owner_directory::FakeOwnerDirectory;
    use crate::application::repositories::traits::sharing_repository::OfferState;
    use crate::application::usecases::account::remove::{
        RemoveAccountRequest, RemoveAccountUseCase,
    };
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal};
    use crate::enterprise::entities::account::Account;
    use crate::enterprise::entities::account_offer::AccountOffer;
    use crate::enterprise::entities::sharing_link::SharingLink;
    use crate::enterprise::value_objects::cash_direction::CashDirection;

    async fn remove(kit: &Kit, account: &Account) {
        RemoveAccountUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                RemoveAccountRequest {
                    id: account.id(),
                    confirm_closed_months: false,
                },
            )
            .await
            .unwrap();
    }

    fn stored_version(kit: &Kit, id: Uuid) -> i64 {
        kit.store
            .state()
            .accounts
            .iter()
            .find(|account| account.id() == id)
            .unwrap()
            .version()
    }

    async fn restore(
        kit: &Kit,
        actor: &Actor,
        id: Uuid,
        version: i64,
    ) -> Result<AccountView, UseCaseError> {
        let owners = FakeOwnerDirectory::default();
        owners.company(kit.company_id, "Fazenda São Carlos");
        RestoreAccountUseCase::new(Sharing {
            repositories: kit.repositories.clone(),
            owners: Arc::new(owners),
            credit_offered: false,
        })
        .handle(actor, RestoreAccountRequest { id, version })
        .await
        .map(|response| response.data)
    }

    fn offered(kit: &Kit, account: &Account) -> AccountOffer {
        let user_id = Uuid::now_v7();
        let link = SharingLink::new(kit.company_id, Uuid::now_v7(), user_id, Utc::now()).unwrap();
        let offer =
            AccountOffer::new(&link, kit.company_id, account.id(), user_id, Utc::now()).unwrap();
        kit.store.seed(|state| {
            state.sharing_links.push(link);
            state.account_offers.push(offer);
        });
        offer
    }

    fn code(result: Result<AccountView, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Conflict { code, .. }) => code,
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn a_removed_account_comes_back_with_its_transactions() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        kit.manual_transaction(&account, CashDirection::In, 100, "2026-02-01");
        kit.manual_transaction(&account, CashDirection::Out, 100, "2026-02-02");
        remove(&kit, &account).await;

        let version = stored_version(&kit, account.id());
        let view = restore(
            &kit,
            &kit.member(&["account:delete"]),
            account.id(),
            version,
        )
        .await
        .unwrap();

        assert!(!view.account.is_removed());
        assert!(view.has_transactions);
        assert_eq!(view.balance, 0);
        assert!(!kit.store.state().accounts[0].is_removed());
    }

    #[tokio::test]
    async fn a_restored_account_comes_back_without_its_offers_in_one_audited_commit() {
        let kit = Kit::new();
        let account = kit.account("Cartão", 0);
        let other_account = kit.account("Caixa", 0);
        let offers = [offered(&kit, &account), offered(&kit, &account)];
        let kept = offered(&kit, &other_account);
        remove(&kit, &account).await;
        let (commits, actions) = (kit.store.commits(), kit.store.actions().len());
        let actor = kit.member(&["account:delete"]);

        let version = stored_version(&kit, account.id());
        restore(&kit, &actor, account.id(), version).await.unwrap();

        assert_eq!(kit.store.commits(), commits + 1);
        for offer in &offers {
            assert_eq!(
                kit.repositories
                    .sharing
                    .offer_state(offer.offered_to_company_id(), account.id())
                    .await
                    .unwrap(),
                OfferState::Gone
            );
        }
        assert!(matches!(
            kit.repositories
                .sharing
                .offer_state(kept.offered_to_company_id(), other_account.id())
                .await
                .unwrap(),
            OfferState::Live(_)
        ));
        assert!(
            kit.store
                .state()
                .account_offers
                .iter()
                .filter_map(|offer| offer.withdrawal())
                .all(|withdrawal| Some(withdrawal.withdrawn_by) == actor.user_id())
        );
        let written = kit.store.actions().split_off(actions);
        assert_eq!(written.len(), 5);
        assert_eq!(written[0].action, "finance.account.restore");
        for (copies, offer) in written[1..].chunks(2).zip(&offers) {
            assert!(
                copies
                    .iter()
                    .all(|copy| copy.action == "finance.account_offer.remove")
            );
            assert_eq!(copies[0].company_id, Some(kit.company_id));
            assert_eq!(copies[1].company_id, Some(offer.offered_to_company_id()));
            let theirs = copies[1].after.clone().unwrap();
            assert_eq!(theirs["other_company_name"], "Fazenda São Carlos");
            assert!(theirs.get("account_id").is_none());
        }
    }

    #[tokio::test]
    async fn an_integration_key_restores_only_an_account_without_live_offers() {
        let kit = Kit::new();
        let plain = kit.account("Caixa", 0);
        let shared = kit.account("Cartão", 0);
        offered(&kit, &shared);
        remove(&kit, &plain).await;
        remove(&kit, &shared).await;
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            kit.company_id,
            ["account:delete".to_string()].into(),
        );

        let version = stored_version(&kit, plain.id());
        restore(&kit, &key, plain.id(), version).await.unwrap();
        let version = stored_version(&kit, shared.id());
        let refused = restore(&kit, &key, shared.id(), version).await;

        assert!(matches!(refused, Err(UseCaseError::Forbidden("user"))));
        let state = kit.store.state();
        assert!(!state.account_offers[0].is_withdrawn());
        assert!(
            state
                .accounts
                .iter()
                .any(|account| account.id() == shared.id() && account.is_removed())
        );
    }

    #[tokio::test]
    async fn a_live_unknown_or_other_company_s_account_is_not_found() {
        let kit = Kit::new();
        let live = kit.account("Caixa", 0);
        let mut foreign = Kit::new().account("Outra", 0);
        foreign.remove();
        kit.store.seed(|state| state.accounts.push(foreign.clone()));

        for id in [live.id(), foreign.id(), Uuid::now_v7()] {
            assert!(matches!(
                restore(&kit, &kit.owner(), id, 0).await,
                Err(UseCaseError::NotFound("account"))
            ));
        }
    }

    #[tokio::test]
    async fn the_name_must_be_free_and_the_version_the_current_one() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        remove(&kit, &account).await;
        let version = stored_version(&kit, account.id());

        let stale = restore(&kit, &kit.owner(), account.id(), version + 1).await;
        kit.account("Caixa", 0);
        let taken = restore(&kit, &kit.owner(), account.id(), version).await;

        assert!(matches!(
            stale,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert_eq!(code(taken), "account_name_in_use");
        assert!(kit.store.state().accounts[0].is_removed());
    }

    #[tokio::test]
    async fn requires_account_delete() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        remove(&kit, &account).await;

        assert!(matches!(
            restore(&kit, &kit.member(&["account:update"]), account.id(), 1).await,
            Err(UseCaseError::Forbidden("account:delete"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_name_and_the_bank_details_before_and_after() {
        let kit = Kit::new();
        let account = kit.bank_account("Banco do Brasil", 0);
        remove(&kit, &account).await;

        let version = stored_version(&kit, account.id());
        restore(&kit, &kit.owner(), account.id(), version)
            .await
            .unwrap();

        let actions = kit.store.actions();
        let action = actions.last().unwrap();
        assert_eq!(action.action, "finance.account.restore");
        assert!(action.before.is_some() && action.after.is_some());
        assert_typed_text_is_personal(action, &["Banco do Brasil", "001", "1234", "98765-0"]);
    }
}
