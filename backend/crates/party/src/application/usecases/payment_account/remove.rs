use std::sync::Arc;

use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{account_json, audit};
use crate::application::repositories::traits::partner_repository::PartnerRepository;
use crate::application::repositories::traits::payment_account_repository::PaymentAccountRepository;
use crate::enterprise::entities::partner_payment_account::PartnerPaymentAccount;

pub struct RemovePaymentAccountRequest {
    pub partner_id: Uuid,
    pub id: Uuid,
}

pub struct RemovePaymentAccountResponse {
    pub data: PartnerPaymentAccount,
}

pub struct RemovePaymentAccountUseCase {
    payment_account_repository: Arc<dyn PaymentAccountRepository>,
    partner_repository: Arc<dyn PartnerRepository>,
}

impl RemovePaymentAccountUseCase {
    pub fn new(
        payment_account_repository: Arc<dyn PaymentAccountRepository>,
        partner_repository: Arc<dyn PartnerRepository>,
    ) -> Self {
        Self {
            payment_account_repository,
            partner_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemovePaymentAccountRequest,
    ) -> Result<RemovePaymentAccountResponse, UseCaseError> {
        actor.require("partner_payment_account:delete")?;

        let partner = self
            .partner_repository
            .find_by_id(actor.company_id(), request.partner_id)
            .await?
            .ok_or(UseCaseError::NotFound("partner"))?;
        let mut account = self
            .payment_account_repository
            .find_by_id(actor.company_id(), partner.id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("payment_account"))?;

        if account.is_primary()
            && self
                .payment_account_repository
                .list_all(actor.company_id(), partner.id())
                .await?
                .iter()
                .any(|other| other.id() != account.id())
        {
            return Err(DomainError::Rule {
                code: "primary_payment_account",
                message:
                    "Esta é a conta principal. Escolha outra conta principal antes de removê-la."
                        .to_string(),
            }
            .into());
        }

        let before = account_json(&account);
        account.remove();
        let action = audit(
            actor,
            "party.partner_payment_account.remove",
            &account,
            Some(before),
            Some(account_json(&account)),
        );
        self.payment_account_repository
            .save(&account, None, &[action], &[])
            .await?;

        Ok(RemovePaymentAccountResponse { data: account })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::partner_repository::FakePartnerRepository;
    use crate::application::repositories::fakes::payment_account_repository::FakePaymentAccountRepository;
    use crate::application::usecases::fixtures::{
        bank, company_owned_by, owner_of, partner, payment_account, restricted_in,
    };
    use crate::application::usecases::payment_account::PERSONAL_FIELDS;
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::entities::partner::Partner;
    use crate::enterprise::value_objects::payment_account::method::PaymentDetails;

    struct Setup {
        company: Company,
        joao: Partner,
        accounts: Arc<FakePaymentAccountRepository>,
        usecase: RemovePaymentAccountUseCase,
    }

    fn setup(stored: impl FnOnce(&Partner) -> Vec<PartnerPaymentAccount>) -> Setup {
        let company = company_owned_by(Uuid::now_v7());
        let joao = partner(company.id(), "João", "52998224725");
        let accounts = Arc::new(FakePaymentAccountRepository::with(stored(&joao)));
        let usecase = RemovePaymentAccountUseCase::new(
            accounts.clone(),
            Arc::new(FakePartnerRepository::with(vec![joao.clone()])),
        );
        Setup {
            company,
            joao,
            accounts,
            usecase,
        }
    }

    fn clerk(company: &Company) -> Actor {
        restricted_in(company, Uuid::now_v7(), &["partner_payment_account:delete"])
    }

    fn request(account: &PartnerPaymentAccount) -> RemovePaymentAccountRequest {
        RemovePaymentAccountRequest {
            partner_id: account.partner_id(),
            id: account.id(),
        }
    }

    #[tokio::test]
    async fn ac7_the_primary_is_not_removed_while_the_partner_has_other_accounts() {
        let mut primary = None;
        let setup = setup(|joao| {
            let first = payment_account(joao, bank("1-0"), true);
            primary = Some(first.clone());
            vec![first, payment_account(joao, PaymentDetails::Cash, false)]
        });
        let primary = primary.unwrap();

        match setup
            .usecase
            .handle(&clerk(&setup.company), request(&primary))
            .await
        {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "primary_payment_account");
                assert_eq!(
                    message,
                    "Esta é a conta principal. Escolha outra conta principal antes de removê-la."
                );
            }
            other => panic!("expected the primary rule, got {:?}", other.err()),
        }
        assert!(
            setup
                .accounts
                .stored(primary.id())
                .unwrap()
                .deleted_at()
                .is_none()
        );
        assert!(setup.accounts.actions().is_empty());
    }

    #[tokio::test]
    async fn ac7_the_only_account_is_removed_and_the_partner_has_none() {
        let mut only = None;
        let setup = setup(|joao| {
            let account = payment_account(joao, PaymentDetails::Cash, true);
            only = Some(account.clone());
            vec![account]
        });
        let only = only.unwrap();

        let removed = setup
            .usecase
            .handle(&clerk(&setup.company), request(&only))
            .await
            .unwrap()
            .data;

        assert!(removed.deleted_at().is_some());
        assert!(
            setup
                .accounts
                .stored(only.id())
                .unwrap()
                .deleted_at()
                .is_some()
        );
    }

    #[tokio::test]
    async fn another_account_is_removed_keeping_the_primary() {
        let mut other = None;
        let setup = setup(|joao| {
            let cash = payment_account(joao, PaymentDetails::Cash, false);
            other = Some(cash.clone());
            vec![payment_account(joao, bank("1-0"), true), cash]
        });
        let other = other.unwrap();

        setup
            .usecase
            .handle(&clerk(&setup.company), request(&other))
            .await
            .unwrap();

        let action = &setup.accounts.actions()[0];
        assert_eq!(action.action, "party.partner_payment_account.remove");
        assert_eq!(action.entity_id, other.id());
        assert_eq!(action.personal_fields, PERSONAL_FIELDS);
        assert_eq!(action.subject_ids, [setup.joao.id()]);
        assert!(action.before.as_ref().unwrap()["deleted_at"].is_null());
        assert!(!action.after.as_ref().unwrap()["deleted_at"].is_null());
        assert!(setup.accounts.events().is_empty());
    }

    #[tokio::test]
    async fn a_removed_only_account_keeps_the_primary_mark_it_had() {
        let mut only = None;
        let setup = setup(|joao| {
            let account = payment_account(joao, PaymentDetails::Cash, true);
            only = Some(account.clone());
            vec![account]
        });
        let only = only.unwrap();

        let removed = setup
            .usecase
            .handle(&clerk(&setup.company), request(&only))
            .await
            .unwrap()
            .data;

        assert!(removed.is_primary());
        assert!(setup.accounts.stored(only.id()).unwrap().is_primary());
        let action = &setup.accounts.actions()[0];
        assert_eq!(action.before.as_ref().unwrap()["primary"], true);
        assert_eq!(action.after.as_ref().unwrap()["primary"], true);
    }

    #[tokio::test]
    async fn ac7_a_primary_whose_siblings_were_all_removed_is_removed() {
        let mut primary = None;
        let setup = setup(|joao| {
            let account = payment_account(joao, PaymentDetails::Cash, true);
            primary = Some(account.clone());
            let mut gone = payment_account(joao, PaymentDetails::Boleto, false);
            gone.remove();
            vec![account, gone]
        });
        let primary = primary.unwrap();

        let removed = setup
            .usecase
            .handle(&clerk(&setup.company), request(&primary))
            .await
            .unwrap()
            .data;

        assert!(removed.deleted_at().is_some());
        assert_eq!(setup.accounts.actions().len(), 1);
    }

    #[tokio::test]
    async fn ac7_the_primary_of_another_partner_does_not_block_the_removal() {
        let mut only = None;
        let setup = setup(|joao| {
            let maria = partner(joao.company_id(), "Maria", "11144477735");
            let account = payment_account(joao, PaymentDetails::Cash, true);
            only = Some(account.clone());
            vec![
                account,
                payment_account(&maria, PaymentDetails::Cash, true),
                payment_account(&maria, PaymentDetails::Check, false),
            ]
        });

        assert!(
            setup
                .usecase
                .handle(&clerk(&setup.company), request(&only.unwrap()))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn ac10_a_removal_tells_nobody() {
        let mut only = None;
        let setup = setup(|joao| {
            let account = payment_account(joao, PaymentDetails::Cash, true);
            only = Some(account.clone());
            vec![account]
        });

        setup
            .usecase
            .handle(&clerk(&setup.company), request(&only.unwrap()))
            .await
            .unwrap();

        assert!(setup.accounts.events().is_empty());
    }

    #[tokio::test]
    async fn ac9_requires_partner_payment_account_delete() {
        let mut only = None;
        let setup = setup(|joao| {
            let account = payment_account(joao, PaymentDetails::Cash, true);
            only = Some(account.clone());
            vec![account]
        });
        let actor = restricted_in(
            &setup.company,
            Uuid::now_v7(),
            &["partner_payment_account:update", "partner:delete"],
        );

        assert!(matches!(
            setup.usecase.handle(&actor, request(&only.unwrap())).await,
            Err(UseCaseError::Forbidden("partner_payment_account:delete"))
        ));
    }

    #[tokio::test]
    async fn the_owner_removes_without_a_permission_list() {
        let mut only = None;
        let setup = setup(|joao| {
            let account = payment_account(joao, PaymentDetails::Cash, true);
            only = Some(account.clone());
            vec![account]
        });

        assert!(
            setup
                .usecase
                .handle(
                    &owner_of(&setup.company, Uuid::now_v7()),
                    request(&only.unwrap())
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_removed_account_or_one_of_another_company_is_not_found() {
        let mut only = None;
        let setup = setup(|joao| {
            let account = payment_account(joao, PaymentDetails::Cash, true);
            only = Some(account.clone());
            vec![account]
        });
        let only = only.unwrap();
        let actor = clerk(&setup.company);
        setup.usecase.handle(&actor, request(&only)).await.unwrap();

        assert!(matches!(
            setup.usecase.handle(&actor, request(&only)).await,
            Err(UseCaseError::NotFound("payment_account"))
        ));
        assert!(matches!(
            setup
                .usecase
                .handle(&clerk(&company_owned_by(Uuid::now_v7())), request(&only))
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }
}
