use std::sync::Arc;

use chrono::TimeDelta;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::changes::SHOWN_DAYS;
use crate::application::ports::payment_account_change_directory::PaymentAccountChangeDirectory;
use crate::application::repositories::traits::company_repository::CompanyRepository;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyPaymentAccountChanges {
    pub company_id: Uuid,
    pub total: i64,
}

pub struct CountPaymentAccountChangesResponse {
    pub data: Vec<CompanyPaymentAccountChanges>,
}

/// What the company switcher tells an owner of several companies: in which of them the bell has
/// payment account changes, and how many. Nothing else leaves a company.
pub struct CountPaymentAccountChangesUseCase {
    changes: Arc<dyn PaymentAccountChangeDirectory>,
    company_repository: Arc<dyn CompanyRepository>,
}

impl CountPaymentAccountChangesUseCase {
    pub fn new(
        changes: Arc<dyn PaymentAccountChangeDirectory>,
        company_repository: Arc<dyn CompanyRepository>,
    ) -> Self {
        Self {
            changes,
            company_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
    ) -> Result<CountPaymentAccountChangesResponse, UseCaseError> {
        let user_id = caller.require_user()?;
        if caller.assistant_connection_id().is_some() {
            return Err(UseCaseError::Forbidden("user"));
        }
        let since = shared_kernel::now() - TimeDelta::days(SHOWN_DAYS);
        let mut data = Vec::new();
        for company in self.company_repository.list_with_user(user_id).await? {
            if company.deleted_at().is_some() || !company.owner_ids().contains(&user_id) {
                continue;
            }
            let total = self
                .changes
                .changed_since(company.id(), since, 1)
                .await?
                .total;
            if total > 0 {
                data.push(CompanyPaymentAccountChanges {
                    company_id: company.id(),
                    total,
                });
            }
        }
        Ok(CountPaymentAccountChangesResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::ports::fakes::payment_account_change_directory::FakePaymentAccountChangeDirectory;
    use crate::application::ports::payment_account_change_directory::PaymentAccountChange;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::usecases::fixtures::{anonymous, company_owned_by, user_caller};
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::value_objects::member::role::Role;
    use crate::enterprise::value_objects::payment_account::method::PaymentMethod;

    fn usecase(companies: &[&Company], days_ago: &[i64]) -> CountPaymentAccountChangesUseCase {
        let mut changes = FakePaymentAccountChangeDirectory::default();
        for company in companies {
            for days in days_ago {
                changes = changes.with(
                    company.id(),
                    PaymentAccountChange {
                        account_id: Uuid::now_v7(),
                        partner_id: Uuid::now_v7(),
                        method: PaymentMethod::Pix,
                        added: false,
                        changed_by: CallerKind::User(Uuid::now_v7()),
                        changed_at: shared_kernel::now() - TimeDelta::days(*days),
                    },
                );
            }
        }
        let companies = companies.iter().map(|company| (*company).clone()).collect();
        CountPaymentAccountChangesUseCase::new(
            Arc::new(changes),
            Arc::new(FakeCompanyRepository::with(companies)),
        )
    }

    #[tokio::test]
    async fn counts_only_in_the_companies_the_user_owns_now() {
        let (user_id, other) = (Uuid::now_v7(), Uuid::now_v7());
        let owned = company_owned_by(user_id);
        let mut restricted = company_owned_by(other);
        restricted
            .add_member(user_id, Role::Restricted, BTreeSet::new())
            .unwrap();
        let mut left = company_owned_by(other);
        let membership = left
            .add_member(user_id, Role::Owner, BTreeSet::new())
            .unwrap()
            .id();
        left.remove_member(membership).unwrap();
        let mut removed = company_owned_by(user_id);
        removed.remove();
        let someone_elses = company_owned_by(other);

        let response = usecase(
            &[&owned, &restricted, &left, &removed, &someone_elses],
            &[1, 29, 31],
        )
        .handle(&user_caller(user_id))
        .await
        .unwrap();

        assert_eq!(
            response.data,
            [CompanyPaymentAccountChanges {
                company_id: owned.id(),
                total: 2
            }]
        );
    }

    #[tokio::test]
    async fn leaves_out_a_company_without_changes() {
        let user_id = Uuid::now_v7();
        let owned = company_owned_by(user_id);

        let response = usecase(&[&owned], &[])
            .handle(&user_caller(user_id))
            .await
            .unwrap();

        assert!(response.data.is_empty());
    }

    #[tokio::test]
    async fn only_a_person_signed_in_is_told() {
        let user_id = Uuid::now_v7();
        let owned = company_owned_by(user_id);
        let usecase = usecase(&[&owned], &[1]);

        for refused in [
            user_caller(user_id).with_assistant_connection(Uuid::now_v7()),
            Caller::new(None, CallerKind::Integration(Uuid::now_v7())),
        ] {
            assert!(matches!(
                usecase.handle(&refused).await,
                Err(UseCaseError::Forbidden("user"))
            ));
        }
        assert!(matches!(
            usecase.handle(&anonymous()).await,
            Err(UseCaseError::Unauthenticated)
        ));
    }
}
