use std::collections::HashMap;
use std::sync::Arc;

use chrono::TimeDelta;
use shared_kernel::{Actor, CallerKind, UseCaseError};
use uuid::Uuid;

use crate::application::ports::payment_account_change_directory::{
    PaymentAccountChange, PaymentAccountChangeDirectory,
};
use crate::application::repositories::traits::member_repository::MemberRepository;
use crate::application::repositories::traits::partner_repository::{
    PartnerName, PartnerRepository,
};

pub(super) const SHOWN_DAYS: i64 = 30;
const MAX_SHOWN: usize = 20;

pub struct NamedPaymentAccountChange {
    pub change: PaymentAccountChange,
    pub partner: Option<PartnerName>,
    pub changed_by_name: Option<String>,
    pub by_you: bool,
}

pub struct ListPaymentAccountChangesResponse {
    pub data: Vec<NamedPaymentAccountChange>,
    pub total: i64,
}

/// What the bell tells an owner: the partners' payment accounts added or changed, by anyone. His
/// own changes come too, so he notices one made with his access.
pub struct ListPaymentAccountChangesUseCase {
    changes: Arc<dyn PaymentAccountChangeDirectory>,
    partner_repository: Arc<dyn PartnerRepository>,
    member_repository: Arc<dyn MemberRepository>,
}

impl ListPaymentAccountChangesUseCase {
    pub fn new(
        changes: Arc<dyn PaymentAccountChangeDirectory>,
        partner_repository: Arc<dyn PartnerRepository>,
        member_repository: Arc<dyn MemberRepository>,
    ) -> Self {
        Self {
            changes,
            partner_repository,
            member_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
    ) -> Result<ListPaymentAccountChangesResponse, UseCaseError> {
        let user_id = actor.caller().require_user()?;
        if actor.caller().assistant_connection_id().is_some() {
            return Err(UseCaseError::Forbidden("owner"));
        }
        actor.require_owner()?;
        let company_id = actor.company_id();
        let changes = self
            .changes
            .changed_since(
                company_id,
                shared_kernel::now() - TimeDelta::days(SHOWN_DAYS),
                MAX_SHOWN,
            )
            .await?;
        if changes.items.is_empty() {
            return Ok(ListPaymentAccountChangesResponse {
                data: Vec::new(),
                total: changes.total,
            });
        }

        let ids: Vec<Uuid> = changes
            .items
            .iter()
            .map(|change| change.partner_id)
            .collect();
        let partners: HashMap<Uuid, PartnerName> = self
            .partner_repository
            .names(company_id, &ids)
            .await?
            .into_iter()
            .map(|partner| (partner.id, partner))
            .collect();
        let members: HashMap<Uuid, String> = self
            .member_repository
            .names(company_id)
            .await?
            .into_iter()
            .map(|member| (member.user_id, member.name))
            .collect();

        Ok(ListPaymentAccountChangesResponse {
            data: changes
                .items
                .into_iter()
                .map(|change| NamedPaymentAccountChange {
                    partner: partners.get(&change.partner_id).cloned(),
                    changed_by_name: match change.changed_by {
                        CallerKind::User(id) => members.get(&id).cloned(),
                        _ => None,
                    },
                    by_you: change.changed_by == CallerKind::User(user_id),
                    change,
                })
                .collect(),
            total: changes.total,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Phone;

    use super::*;
    use crate::application::ports::fakes::payment_account_change_directory::FakePaymentAccountChangeDirectory;
    use crate::application::repositories::fakes::member_repository::FakeMemberRepository;
    use crate::application::repositories::fakes::partner_repository::FakePartnerRepository;
    use crate::application::repositories::traits::member_repository::MemberDetails;
    use crate::application::usecases::fixtures::{
        CATALOG, company_owned_by, owner_of, partner, restricted_in,
    };
    use crate::enterprise::value_objects::payment_account::method::PaymentMethod;

    fn change(partner_id: Uuid, changed_by: CallerKind, days_ago: i64) -> PaymentAccountChange {
        PaymentAccountChange {
            account_id: Uuid::now_v7(),
            partner_id,
            method: PaymentMethod::Pix,
            added: false,
            changed_by,
            changed_at: shared_kernel::now() - TimeDelta::days(days_ago),
        }
    }

    #[tokio::test]
    async fn tells_the_owner_the_changes_of_the_last_30_days_with_the_names_and_which_are_his() {
        let owner = Uuid::now_v7();
        let company = company_owned_by(owner);
        let joao = partner(company.id(), "João", "52998224725");
        let mut maria = partner(company.id(), "Maria", "11144477735");
        maria.remove();
        let changes = FakePaymentAccountChangeDirectory::default()
            .with(
                company.id(),
                change(Uuid::now_v7(), CallerKind::User(Uuid::now_v7()), 29),
            )
            .with(
                company.id(),
                change(maria.id(), CallerKind::Integration(Uuid::now_v7()), 2),
            )
            .with(company.id(), change(joao.id(), CallerKind::User(owner), 1))
            .with(company.id(), change(joao.id(), CallerKind::User(owner), 31))
            .with(
                Uuid::now_v7(),
                change(joao.id(), CallerKind::User(owner), 1),
            );
        let usecase = ListPaymentAccountChangesUseCase::new(
            Arc::new(changes),
            Arc::new(FakePartnerRepository::with(vec![joao, maria])),
            Arc::new(FakeMemberRepository::with(vec![MemberDetails {
                member: company.members()[0].clone(),
                name: "Bruno".to_string(),
                email: None,
                phone: Phone::new("+5514988888888").unwrap(),
            }])),
        );

        let response = usecase.handle(&owner_of(&company, owner)).await.unwrap();

        assert_eq!(response.total, 3);
        let rows: Vec<_> = response
            .data
            .iter()
            .map(|named| {
                (
                    named
                        .partner
                        .as_ref()
                        .map(|partner| (partner.name.as_str(), partner.removed)),
                    named.changed_by_name.as_deref(),
                    named.by_you,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                (Some(("João", false)), Some("Bruno"), true),
                (Some(("Maria", true)), None, false),
                (None, None, false),
            ]
        );
    }

    #[tokio::test]
    async fn shows_the_newest_twenty_and_tells_how_many_there_are() {
        let owner = Uuid::now_v7();
        let company = company_owned_by(owner);
        let changes = (0..23).fold(
            FakePaymentAccountChangeDirectory::default(),
            |changes, _| {
                changes.with(
                    company.id(),
                    change(Uuid::now_v7(), CallerKind::User(owner), 1),
                )
            },
        );
        let usecase = ListPaymentAccountChangesUseCase::new(
            Arc::new(changes),
            Arc::new(FakePartnerRepository::default()),
            Arc::new(FakeMemberRepository::default()),
        );

        let response = usecase.handle(&owner_of(&company, owner)).await.unwrap();

        assert_eq!((response.data.len(), response.total), (20, 23));
    }

    #[tokio::test]
    async fn only_an_owner_in_person_is_told() {
        let owner = Uuid::now_v7();
        let company = company_owned_by(owner);
        let usecase = ListPaymentAccountChangesUseCase::new(
            Arc::new(FakePaymentAccountChangeDirectory::default()),
            Arc::new(FakePartnerRepository::default()),
            Arc::new(FakeMemberRepository::default()),
        );

        for refused in [
            restricted_in(&company, Uuid::now_v7(), CATALOG),
            owner_of(&company, owner).with_assistant_connection(Uuid::now_v7()),
        ] {
            assert!(matches!(
                usecase.handle(&refused).await,
                Err(UseCaseError::Forbidden("owner"))
            ));
        }
    }
}
