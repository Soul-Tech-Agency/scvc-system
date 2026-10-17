use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::partner_repository::PartnerRepository;
use crate::application::repositories::traits::payment_account_repository::PaymentAccountRepository;
use crate::enterprise::entities::partner_payment_account::PartnerPaymentAccount;

pub struct GetPaymentAccountRequest {
    pub partner_id: Uuid,
    pub id: Uuid,
}

pub struct GetPaymentAccountResponse {
    pub data: PartnerPaymentAccount,
}

pub struct GetPaymentAccountUseCase {
    payment_account_repository: Arc<dyn PaymentAccountRepository>,
    partner_repository: Arc<dyn PartnerRepository>,
}

impl GetPaymentAccountUseCase {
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
        request: GetPaymentAccountRequest,
    ) -> Result<GetPaymentAccountResponse, UseCaseError> {
        actor.require("partner_payment_account:read")?;

        let partner = self
            .partner_repository
            .find_by_id(actor.company_id(), request.partner_id)
            .await?
            .ok_or(UseCaseError::NotFound("partner"))?;
        let account = self
            .payment_account_repository
            .find_by_id(actor.company_id(), partner.id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("payment_account"))?;

        Ok(GetPaymentAccountResponse { data: account })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::partner_repository::FakePartnerRepository;
    use crate::application::repositories::fakes::payment_account_repository::FakePaymentAccountRepository;
    use crate::application::usecases::fixtures::{
        company_owned_by, owner_of, partner, payment_account, restricted_in,
    };
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::entities::partner::Partner;
    use crate::enterprise::value_objects::payment_account::method::PaymentDetails;

    fn setup(
        removed_partner: bool,
        removed_account: bool,
    ) -> (Company, PartnerPaymentAccount, GetPaymentAccountUseCase) {
        let company = company_owned_by(Uuid::now_v7());
        let mut joao: Partner = partner(company.id(), "João", "52998224725");
        let mut account = payment_account(&joao, PaymentDetails::Cash, true);
        if removed_account {
            account.remove();
        }
        if removed_partner {
            joao.remove();
        }
        let usecase = GetPaymentAccountUseCase::new(
            Arc::new(FakePaymentAccountRepository::with(vec![account.clone()])),
            Arc::new(FakePartnerRepository::with(vec![joao])),
        );
        (company, account, usecase)
    }

    fn request(account: &PartnerPaymentAccount) -> GetPaymentAccountRequest {
        GetPaymentAccountRequest {
            partner_id: account.partner_id(),
            id: account.id(),
        }
    }

    fn reader(company: &Company) -> Actor {
        restricted_in(company, Uuid::now_v7(), &["partner_payment_account:read"])
    }

    #[tokio::test]
    async fn returns_the_account_of_the_partner() {
        let (company, account, usecase) = setup(false, false);

        let found = usecase
            .handle(&reader(&company), request(&account))
            .await
            .unwrap()
            .data;

        assert_eq!(found, account);
    }

    #[tokio::test]
    async fn ac9_requires_partner_payment_account_read() {
        let (company, account, usecase) = setup(false, false);
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:read"]);

        assert!(matches!(
            usecase.handle(&actor, request(&account)).await,
            Err(UseCaseError::Forbidden("partner_payment_account:read"))
        ));
    }

    #[tokio::test]
    async fn the_owner_reads_without_a_permission_list() {
        let (company, account, usecase) = setup(false, false);

        assert!(
            usecase
                .handle(&owner_of(&company, Uuid::now_v7()), request(&account))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_removed_account_is_not_found() {
        let (company, account, usecase) = setup(false, true);

        assert!(matches!(
            usecase.handle(&reader(&company), request(&account)).await,
            Err(UseCaseError::NotFound("payment_account"))
        ));
    }

    #[tokio::test]
    async fn the_account_of_a_removed_partner_is_not_found() {
        let (company, account, usecase) = setup(true, false);

        assert!(matches!(
            usecase.handle(&reader(&company), request(&account)).await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn an_account_of_another_company_is_not_found() {
        let (_, account, usecase) = setup(false, false);
        let elsewhere = company_owned_by(Uuid::now_v7());

        assert!(matches!(
            usecase.handle(&reader(&elsewhere), request(&account)).await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }
}
