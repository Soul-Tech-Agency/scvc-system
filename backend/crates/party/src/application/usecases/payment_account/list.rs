use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::partner_repository::PartnerRepository;
use crate::application::repositories::traits::payment_account_repository::PaymentAccountRepository;
use crate::enterprise::entities::partner_payment_account::PartnerPaymentAccount;

pub struct ListPaymentAccountsRequest {
    pub partner_id: Uuid,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListPaymentAccountsResponse {
    pub data: Vec<PartnerPaymentAccount>,
    pub meta: PageMeta,
}

pub struct ListPaymentAccountsUseCase {
    payment_account_repository: Arc<dyn PaymentAccountRepository>,
    partner_repository: Arc<dyn PartnerRepository>,
}

impl ListPaymentAccountsUseCase {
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
        request: ListPaymentAccountsRequest,
    ) -> Result<ListPaymentAccountsResponse, UseCaseError> {
        actor.require("partner_payment_account:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;

        let partner = self
            .partner_repository
            .find_by_id(actor.company_id(), request.partner_id)
            .await?
            .ok_or(UseCaseError::NotFound("partner"))?;
        let accounts = self
            .payment_account_repository
            .list(actor.company_id(), partner.id(), &page)
            .await?;

        Ok(ListPaymentAccountsResponse {
            data: accounts.items,
            meta: PageMeta::new(&page, accounts.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::partner_repository::FakePartnerRepository;
    use crate::application::repositories::fakes::payment_account_repository::FakePaymentAccountRepository;
    use crate::application::usecases::fixtures::{
        bank, company_owned_by, partner, payment_account, restricted_in,
    };
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::entities::partner::Partner;
    use crate::enterprise::value_objects::payment_account::method::PaymentDetails;

    fn request(partner: &Partner) -> ListPaymentAccountsRequest {
        ListPaymentAccountsRequest {
            partner_id: partner.id(),
            page: None,
            per_page: None,
        }
    }

    fn reader(company: &Company) -> Actor {
        restricted_in(company, Uuid::now_v7(), &["partner_payment_account:read"])
    }

    #[tokio::test]
    async fn lists_the_partners_accounts_not_removed_the_primary_first() {
        let company = company_owned_by(Uuid::now_v7());
        let joao = partner(company.id(), "João", "52998224725");
        let maria = partner(company.id(), "Maria", "11144477735");
        let cash = payment_account(&joao, PaymentDetails::Cash, false);
        let check = payment_account(&joao, PaymentDetails::Check, false);
        let primary = payment_account(&joao, bank("1-0"), true);
        let mut removed = payment_account(&joao, PaymentDetails::Boleto, false);
        removed.remove();
        let other = payment_account(&maria, PaymentDetails::Cash, true);
        let usecase = ListPaymentAccountsUseCase::new(
            Arc::new(FakePaymentAccountRepository::with(vec![
                cash.clone(),
                check.clone(),
                primary.clone(),
                removed,
                other,
            ])),
            Arc::new(FakePartnerRepository::with(vec![joao.clone(), maria])),
        );

        let response = usecase
            .handle(&reader(&company), request(&joao))
            .await
            .unwrap();

        assert_eq!(response.data, [primary, cash, check]);
        assert_eq!(response.meta.total, 3);
    }

    #[tokio::test]
    async fn ac9_requires_partner_payment_account_read() {
        let company = company_owned_by(Uuid::now_v7());
        let joao = partner(company.id(), "João", "52998224725");
        let usecase = ListPaymentAccountsUseCase::new(
            Arc::new(FakePaymentAccountRepository::default()),
            Arc::new(FakePartnerRepository::with(vec![joao.clone()])),
        );
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:read"]);

        assert!(matches!(
            usecase.handle(&actor, request(&joao)).await,
            Err(UseCaseError::Forbidden("partner_payment_account:read"))
        ));
    }

    #[tokio::test]
    async fn a_removed_partner_or_one_of_another_company_is_not_found() {
        let company = company_owned_by(Uuid::now_v7());
        let mut removed = partner(company.id(), "João", "52998224725");
        removed.remove();
        let stranger = partner(Uuid::now_v7(), "Maria", "11144477735");
        let usecase = ListPaymentAccountsUseCase::new(
            Arc::new(FakePaymentAccountRepository::default()),
            Arc::new(FakePartnerRepository::with(vec![
                removed.clone(),
                stranger.clone(),
            ])),
        );

        for partner in [&removed, &stranger] {
            assert!(matches!(
                usecase.handle(&reader(&company), request(partner)).await,
                Err(UseCaseError::NotFound("partner"))
            ));
        }
    }

    #[tokio::test]
    async fn pages_the_accounts_and_reports_the_meta() {
        let company = company_owned_by(Uuid::now_v7());
        let joao = partner(company.id(), "João", "52998224725");
        let primary = payment_account(&joao, bank("1-0"), true);
        let cash = payment_account(&joao, PaymentDetails::Cash, false);
        let check = payment_account(&joao, PaymentDetails::Check, false);
        let usecase = ListPaymentAccountsUseCase::new(
            Arc::new(FakePaymentAccountRepository::with(vec![
                check.clone(),
                cash.clone(),
                primary.clone(),
            ])),
            Arc::new(FakePartnerRepository::with(vec![joao.clone()])),
        );
        let page = |number: u32| ListPaymentAccountsRequest {
            page: Some(number),
            per_page: Some(2),
            ..request(&joao)
        };

        let first = usecase.handle(&reader(&company), page(1)).await.unwrap();
        let second = usecase.handle(&reader(&company), page(2)).await.unwrap();
        let beyond = usecase.handle(&reader(&company), page(3)).await.unwrap();

        assert_eq!(first.data, [primary, cash]);
        assert_eq!(second.data, [check]);
        assert!(beyond.data.is_empty());
        assert_eq!(
            (first.meta.page, first.meta.per_page, first.meta.total),
            (1, 2, 3)
        );
        assert_eq!(second.meta.total, 3);
    }

    #[tokio::test]
    async fn rejects_a_page_size_below_one_or_above_one_hundred() {
        let company = company_owned_by(Uuid::now_v7());
        let joao = partner(company.id(), "João", "52998224725");
        let usecase = ListPaymentAccountsUseCase::new(
            Arc::new(FakePaymentAccountRepository::default()),
            Arc::new(FakePartnerRepository::with(vec![joao.clone()])),
        );

        for per_page in [0, 101] {
            let request = ListPaymentAccountsRequest {
                per_page: Some(per_page),
                ..request(&joao)
            };
            assert!(
                matches!(
                    usecase.handle(&reader(&company), request).await,
                    Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                        field: "per_page",
                        ..
                    }))
                ),
                "{per_page}"
            );
        }
        let at_the_limit = ListPaymentAccountsRequest {
            per_page: Some(100),
            ..request(&joao)
        };
        assert!(
            usecase
                .handle(&reader(&company), at_the_limit)
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn rejects_an_invalid_page() {
        let company = company_owned_by(Uuid::now_v7());
        let joao = partner(company.id(), "João", "52998224725");
        let usecase = ListPaymentAccountsUseCase::new(
            Arc::new(FakePaymentAccountRepository::default()),
            Arc::new(FakePartnerRepository::with(vec![joao.clone()])),
        );
        let mut request = request(&joao);
        request.page = Some(0);

        assert!(matches!(
            usecase.handle(&reader(&company), request).await,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "page",
                ..
            }))
        ));
    }
}
