use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, CompanyPurgeRequested, EventEnvelope};
use shared_kernel::value_objects::Channel;
use shared_kernel::{Actor, Caller, DomainError, UseCaseError};
use uuid::Uuid;

use super::{purge_request_json, purge_request_subjects, removed_company_owned_by};
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::application::repositories::traits::user_repository::UserRepository;
use crate::enterprise::entities::company::Company;
use crate::enterprise::entities::company_purge_request::{
    CompanyPurgeRequest, PURGE_REQUESTS_A_DAY,
};

pub struct RequestCompanyPurgeRequest {
    pub channel: Channel,
}

pub struct RequestRemovedCompanyPurgeRequest {
    pub company_id: Uuid,
    pub channel: Channel,
}

pub struct RequestCompanyPurgeResponse {
    pub data: CompanyPurgeRequest,
}

pub struct RequestCompanyPurgeUseCase {
    user_repository: Arc<dyn UserRepository>,
    company_repository: Arc<dyn CompanyRepository>,
}

impl RequestCompanyPurgeUseCase {
    pub fn new(
        user_repository: Arc<dyn UserRepository>,
        company_repository: Arc<dyn CompanyRepository>,
    ) -> Self {
        Self {
            user_repository,
            company_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RequestCompanyPurgeRequest,
    ) -> Result<RequestCompanyPurgeResponse, UseCaseError> {
        actor.require_owner()?;
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;

        let company = self
            .company_repository
            .find_by_id(actor.company_id())
            .await?
            .ok_or(UseCaseError::NotFound("company"))?;

        self.request(actor, user_id, company, request.channel).await
    }

    pub async fn handle_removed(
        &self,
        caller: &Caller,
        request: RequestRemovedCompanyPurgeRequest,
    ) -> Result<RequestCompanyPurgeResponse, UseCaseError> {
        let user_id = caller.require_user()?;
        let (actor, company) =
            removed_company_owned_by(self.company_repository.as_ref(), caller, request.company_id)
                .await?;

        self.request(&actor, user_id, company, request.channel)
            .await
    }

    async fn request(
        &self,
        actor: &Actor,
        user_id: Uuid,
        mut company: Company,
        channel: Channel,
    ) -> Result<RequestCompanyPurgeResponse, UseCaseError> {
        let user = self
            .user_repository
            .find_by_id(user_id)
            .await?
            .ok_or(UseCaseError::NotFound("user"))?;
        let destination = match channel {
            Channel::Email => {
                let email = user.email().ok_or_else(|| DomainError::Invalid {
                    field: "channel",
                    message: "Você não tem e-mail cadastrado. Receba o código pelo WhatsApp."
                        .to_string(),
                })?;
                if user.email_proven_at().is_none() {
                    return Err(DomainError::Invalid {
                        field: "channel",
                        message:
                            "Seu e-mail ainda não foi confirmado. Receba o código pelo WhatsApp."
                                .to_string(),
                    }
                    .into());
                }
                email.as_str()
            }
            Channel::WhatsApp => {
                if user.phone_proven_at().is_none() {
                    return Err(DomainError::Invalid {
                        field: "channel",
                        message:
                            "Seu celular ainda não foi confirmado. Receba o código por e-mail."
                                .to_string(),
                    }
                    .into());
                }
                user.phone().as_str()
            }
        };

        let purge_request = company.request_purge(user_id, channel)?.clone();
        let action = ActionPerformed::new(
            actor,
            "party.company_purge_request.register",
            "company_purge_request",
            purge_request.id(),
        )
        .after(purge_request_json(&purge_request))
        .subject_ids(purge_request_subjects(&purge_request));
        let event = EventEnvelope::new(
            actor,
            &CompanyPurgeRequested {
                purge_request_id: purge_request.id(),
                company_id: company.id(),
                user_id,
                channel,
                destination: destination.to_string(),
            },
        );
        if !self
            .company_repository
            .save_purge_request(&company, &action, &[event])
            .await?
        {
            return Err(UseCaseError::RateLimited {
                code: "company_purge_day_limit",
                message: format!(
                    "Cada pessoa pede para apagar companhias no máximo {PURGE_REQUESTS_A_DAY} vezes em 24 horas. Tente de novo mais tarde."
                ),
            });
        }

        Ok(RequestCompanyPurgeResponse {
            data: purge_request,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use chrono::Utc;
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::repositories::fakes::user_repository::FakeUserRepository;
    use crate::application::usecases::company::cancel_purge::{
        CancelCompanyPurgeRequest, CancelCompanyPurgeUseCase,
    };
    use crate::application::usecases::fixtures::{
        ana, anonymous, bruno, company_owned_by, decode, jose, owner_of, restricted_in, user_caller,
    };
    use crate::enterprise::entities::user::User;
    use crate::enterprise::value_objects::company_purge_request::status::CompanyPurgeStatus;
    use crate::enterprise::value_objects::member::role::Role;

    struct Setup {
        companies: Arc<FakeCompanyRepository>,
        usecase: RequestCompanyPurgeUseCase,
    }

    fn setup(users: Vec<User>, companies: Vec<Company>) -> Setup {
        let users = Arc::new(FakeUserRepository::with(users));
        let companies = Arc::new(FakeCompanyRepository::with(companies));
        Setup {
            usecase: RequestCompanyPurgeUseCase::new(users, companies.clone()),
            companies,
        }
    }

    fn email() -> RequestCompanyPurgeRequest {
        RequestCompanyPurgeRequest {
            channel: Channel::Email,
        }
    }

    fn removed_company_of(owner: &User) -> Company {
        let mut company = company_owned_by(owner.id());
        company.remove();
        company
    }

    #[tokio::test]
    async fn ac1_the_owner_asks_and_the_request_awaits_the_code_sent_to_their_email() {
        let owner = ana();
        let company = company_owned_by(owner.id());
        let setup = setup(vec![owner.clone()], vec![company.clone()]);

        let request = setup
            .usecase
            .handle(&owner_of(&company, owner.id()), email())
            .await
            .unwrap()
            .data;

        assert_eq!(request.status(), CompanyPurgeStatus::AwaitingCode);
        assert_eq!(request.requested_by(), owner.id());
        assert_eq!(request.company_id(), company.id());
        let stored = setup.companies.stored(company.id()).unwrap();
        assert!(stored.deleted_at().is_none());
        assert_eq!(stored.members(), company.members());
        assert_eq!(stored.purge_request(), Some(&request));
        assert_eq!(
            decode::<CompanyPurgeRequested>(&setup.companies.events()[0]),
            CompanyPurgeRequested {
                purge_request_id: request.id(),
                company_id: company.id(),
                user_id: owner.id(),
                channel: Channel::Email,
                destination: "ana@example.com".to_string(),
            }
        );
    }

    #[tokio::test]
    async fn ac7_an_owner_without_email_asking_by_email_is_invalid_on_channel_and_writes_nothing() {
        let owner = jose();
        let company = company_owned_by(owner.id());
        let setup = setup(vec![owner.clone()], vec![company.clone()]);

        let result = setup
            .usecase
            .handle(&owner_of(&company, owner.id()), email())
            .await;

        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "channel");
                assert_eq!(
                    message,
                    "Você não tem e-mail cadastrado. Receba o código pelo WhatsApp."
                );
            }
            other => panic!("expected invalid channel, got {:?}", other.err()),
        }
        assert_eq!(setup.companies.stored(company.id()), Some(company));
        assert!(setup.companies.events().is_empty());
        assert!(setup.companies.actions().is_empty());
    }

    fn confirmed_by(channel: Channel) -> User {
        let mut owner = crate::application::usecases::fixtures::unconfirmed_user(
            "Maria",
            "maria@example.com",
            "+5514988887777",
            "52998224725",
        );
        owner.confirm(Utc::now(), Some(channel));
        owner
    }

    async fn refused_on_channel(owner: User, channel: Channel) -> String {
        let company = company_owned_by(owner.id());
        let setup = setup(vec![owner.clone()], vec![company.clone()]);

        let result = setup
            .usecase
            .handle(
                &owner_of(&company, owner.id()),
                RequestCompanyPurgeRequest { channel },
            )
            .await;

        assert_eq!(setup.companies.stored(company.id()), Some(company));
        assert!(setup.companies.events().is_empty());
        assert!(setup.companies.actions().is_empty());
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "channel");
                message
            }
            other => panic!("expected invalid channel, got {:?}", other.err()),
        }
    }

    #[tokio::test]
    async fn ac25_an_owner_with_an_unproven_email_asking_by_email_is_invalid_on_channel() {
        let message = refused_on_channel(confirmed_by(Channel::WhatsApp), Channel::Email).await;

        assert_eq!(
            message,
            "Seu e-mail ainda não foi confirmado. Receba o código pelo WhatsApp."
        );
    }

    #[tokio::test]
    async fn ac25_an_owner_with_an_unproven_email_gets_the_code_by_whatsapp() {
        let owner = confirmed_by(Channel::WhatsApp);
        let company = company_owned_by(owner.id());
        let setup = setup(vec![owner.clone()], vec![company.clone()]);

        setup
            .usecase
            .handle(
                &owner_of(&company, owner.id()),
                RequestCompanyPurgeRequest {
                    channel: Channel::WhatsApp,
                },
            )
            .await
            .unwrap();

        let event = decode::<CompanyPurgeRequested>(&setup.companies.events()[0]);
        assert_eq!(event.destination, "+5514988887777");
    }

    #[tokio::test]
    async fn ac31_an_owner_with_an_unproven_phone_asking_by_whatsapp_is_invalid_on_channel() {
        let message = refused_on_channel(confirmed_by(Channel::Email), Channel::WhatsApp).await;

        assert_eq!(
            message,
            "Seu celular ainda não foi confirmado. Receba o código por e-mail."
        );
    }

    #[tokio::test]
    async fn ac31_an_owner_with_an_unproven_phone_gets_the_code_by_email() {
        let owner = confirmed_by(Channel::Email);
        let company = company_owned_by(owner.id());
        let setup = setup(vec![owner.clone()], vec![company.clone()]);

        setup
            .usecase
            .handle(&owner_of(&company, owner.id()), email())
            .await
            .unwrap();

        let event = decode::<CompanyPurgeRequested>(&setup.companies.events()[0]);
        assert_eq!(event.destination, "maria@example.com");
    }

    #[tokio::test]
    async fn ac7_an_owner_without_email_gets_the_code_by_whatsapp() {
        let owner = jose();
        let company = company_owned_by(owner.id());
        let setup = setup(vec![owner.clone()], vec![company.clone()]);

        let request = setup
            .usecase
            .handle(
                &owner_of(&company, owner.id()),
                RequestCompanyPurgeRequest {
                    channel: Channel::WhatsApp,
                },
            )
            .await
            .unwrap()
            .data;

        let event = decode::<CompanyPurgeRequested>(&setup.companies.events()[0]);
        assert_eq!(event.purge_request_id, request.id());
        assert_eq!(event.channel, Channel::WhatsApp);
        assert_eq!(event.destination, "+5514966666666");
    }

    #[tokio::test]
    async fn the_code_by_whatsapp_goes_to_the_owners_phone() {
        let owner = ana();
        let company = company_owned_by(owner.id());
        let setup = setup(vec![owner.clone()], vec![company.clone()]);

        setup
            .usecase
            .handle(
                &owner_of(&company, owner.id()),
                RequestCompanyPurgeRequest {
                    channel: Channel::WhatsApp,
                },
            )
            .await
            .unwrap();

        let event = decode::<CompanyPurgeRequested>(&setup.companies.events()[0]);
        assert_eq!(event.channel, Channel::WhatsApp);
        assert_eq!(event.destination, "+5514999999999");
    }

    #[tokio::test]
    async fn audits_the_registered_request_without_personal_data() {
        let owner = ana();
        let company = company_owned_by(owner.id());
        let setup = setup(vec![owner.clone()], vec![company.clone()]);

        let request = setup
            .usecase
            .handle(&owner_of(&company, owner.id()), email())
            .await
            .unwrap()
            .data;

        let action = &setup.companies.actions()[0];
        assert_eq!(action.action, "party.company_purge_request.register");
        assert_eq!(action.entity, "company_purge_request");
        assert_eq!(action.entity_id, request.id());
        assert_eq!(action.company_id, Some(company.id()));
        assert_eq!(action.actor, CallerKind::User(owner.id()));
        assert!(action.before.is_none());
        assert_eq!(action.after.as_ref().unwrap()["status"], "awaiting_code");
        assert!(action.personal_fields.is_empty());
    }

    #[tokio::test]
    async fn the_registered_request_has_whoever_asked_as_subject() {
        let owner = ana();
        let company = company_owned_by(owner.id());
        let setup = setup(vec![owner.clone()], vec![company.clone()]);

        setup
            .usecase
            .handle(&owner_of(&company, owner.id()), email())
            .await
            .unwrap();

        assert_eq!(setup.companies.actions()[0].subject_ids, [owner.id()]);
    }

    #[tokio::test]
    async fn ac2_a_restricted_member_cannot_ask() {
        let owner = ana();
        let company = company_owned_by(owner.id());
        let setup = setup(vec![owner.clone()], vec![company.clone()]);
        let actor = restricted_in(&company, Uuid::now_v7(), &["company:update"]);

        assert!(matches!(
            setup.usecase.handle(&actor, email()).await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(setup.companies.events().is_empty());
        assert!(
            setup
                .companies
                .stored(company.id())
                .unwrap()
                .purge_request()
                .is_none()
        );
    }

    #[tokio::test]
    async fn an_integration_key_cannot_ask() {
        let owner = ana();
        let company = company_owned_by(owner.id());
        let setup = setup(vec![owner], vec![company.clone()]);
        let key = Actor::integration(None, Uuid::now_v7(), company.id(), BTreeSet::new());

        assert!(matches!(
            setup.usecase.handle(&key, email()).await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(setup.companies.events().is_empty());
    }

    #[tokio::test]
    async fn ac7_another_owner_asking_again_gets_purge_already_scheduled() {
        let (owner, other) = (ana(), bruno());
        let mut company = company_owned_by(owner.id());
        company
            .add_member(other.id(), Role::Owner, BTreeSet::new())
            .unwrap();
        let request_id = company
            .request_purge(owner.id(), Channel::Email)
            .unwrap()
            .id();
        company
            .confirm_purge(request_id, owner.id(), Utc::now())
            .unwrap();
        let setup = setup(vec![owner, other.clone()], vec![company.clone()]);

        match setup
            .usecase
            .handle(&owner_of(&company, other.id()), email())
            .await
        {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "purge_already_scheduled");
                assert_eq!(message, "Já existe um pedido para apagar esta companhia.");
            }
            other => panic!("expected purge_already_scheduled, got {:?}", other.err()),
        }
        assert!(setup.companies.events().is_empty());
        assert_eq!(
            setup
                .companies
                .stored(company.id())
                .unwrap()
                .purge_request()
                .unwrap()
                .id(),
            request_id
        );
    }

    #[tokio::test]
    async fn the_fourth_purge_a_person_asks_for_in_24_hours_is_refused_and_writes_nothing() {
        let owner = ana();
        let (company, another) = (company_owned_by(owner.id()), company_owned_by(owner.id()));
        let setup = setup(vec![owner.clone()], vec![company.clone(), another.clone()]);
        let actor = owner_of(&company, owner.id());
        for _ in 0..3 {
            setup.usecase.handle(&actor, email()).await.unwrap();
            CancelCompanyPurgeUseCase::new(setup.companies.clone())
                .handle(&actor, CancelCompanyPurgeRequest)
                .await
                .unwrap();
        }

        let result = setup
            .usecase
            .handle(&owner_of(&another, owner.id()), email())
            .await;

        match result {
            Err(UseCaseError::RateLimited { code, message }) => {
                assert_eq!(code, "company_purge_day_limit");
                assert_eq!(
                    message,
                    "Cada pessoa pede para apagar companhias no máximo 3 vezes em 24 horas. Tente de novo mais tarde."
                );
            }
            other => panic!("expected company_purge_day_limit, got {:?}", other.err()),
        }
        assert_eq!(setup.companies.stored(another.id()), Some(another));
        assert_eq!(setup.companies.events().len(), 3);
        assert_eq!(setup.companies.actions().len(), 6);
    }

    #[tokio::test]
    async fn a_new_request_replaces_the_one_awaiting_its_code() {
        let owner = ana();
        let company = company_owned_by(owner.id());
        let setup = setup(vec![owner.clone()], vec![company.clone()]);
        let actor = owner_of(&company, owner.id());
        let first = setup.usecase.handle(&actor, email()).await.unwrap().data;

        let second = setup
            .usecase
            .handle(
                &actor,
                RequestCompanyPurgeRequest {
                    channel: Channel::WhatsApp,
                },
            )
            .await
            .unwrap()
            .data;

        assert_ne!(first.id(), second.id());
        assert_eq!(
            setup
                .companies
                .stored(company.id())
                .unwrap()
                .purge_request(),
            Some(&second)
        );
        assert_eq!(setup.companies.events().len(), 2);
    }

    #[tokio::test]
    async fn the_active_route_does_not_find_a_removed_company() {
        let owner = ana();
        let company = removed_company_of(&owner);
        let setup = setup(vec![owner.clone()], vec![company.clone()]);

        assert!(matches!(
            setup
                .usecase
                .handle(&owner_of(&company, owner.id()), email())
                .await,
            Err(UseCaseError::NotFound("company"))
        ));
    }

    #[tokio::test]
    async fn an_owner_asks_for_the_purge_of_a_removed_company() {
        let owner = ana();
        let company = removed_company_of(&owner);
        let setup = setup(vec![owner.clone()], vec![company.clone()]);
        let caller = user_caller(owner.id());

        let request = setup
            .usecase
            .handle_removed(
                &caller,
                RequestRemovedCompanyPurgeRequest {
                    company_id: company.id(),
                    channel: Channel::Email,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(request.company_id(), company.id());
        assert_eq!(request.status(), CompanyPurgeStatus::AwaitingCode);
        let event = decode::<CompanyPurgeRequested>(&setup.companies.events()[0]);
        assert_eq!(event.purge_request_id, request.id());
        assert_eq!(event.destination, "ana@example.com");
        let action = &setup.companies.actions()[0];
        assert_eq!(action.company_id, Some(company.id()));
        assert_eq!(action.request_id, caller.request_id());
    }

    #[tokio::test]
    async fn the_removed_route_does_not_find_an_active_company() {
        let owner = ana();
        let company = company_owned_by(owner.id());
        let setup = setup(vec![owner.clone()], vec![company.clone()]);

        assert!(matches!(
            setup
                .usecase
                .handle_removed(
                    &user_caller(owner.id()),
                    RequestRemovedCompanyPurgeRequest {
                        company_id: company.id(),
                        channel: Channel::Email,
                    },
                )
                .await,
            Err(UseCaseError::NotFound("company"))
        ));
        assert!(setup.companies.events().is_empty());
    }

    #[tokio::test]
    async fn a_removed_company_of_someone_else_is_not_found() {
        let (owner, stranger) = (ana(), bruno());
        let company = removed_company_of(&owner);
        let setup = setup(vec![owner, stranger.clone()], vec![company.clone()]);

        assert!(matches!(
            setup
                .usecase
                .handle_removed(
                    &user_caller(stranger.id()),
                    RequestRemovedCompanyPurgeRequest {
                        company_id: company.id(),
                        channel: Channel::Email,
                    },
                )
                .await,
            Err(UseCaseError::NotFound("company"))
        ));
    }

    #[tokio::test]
    async fn a_restricted_member_of_a_removed_company_cannot_ask() {
        let (owner, member) = (ana(), bruno());
        let mut company = company_owned_by(owner.id());
        company
            .add_member(member.id(), Role::Restricted, BTreeSet::new())
            .unwrap();
        company.remove();
        let setup = setup(vec![owner, member.clone()], vec![company.clone()]);

        assert!(matches!(
            setup
                .usecase
                .handle_removed(
                    &user_caller(member.id()),
                    RequestRemovedCompanyPurgeRequest {
                        company_id: company.id(),
                        channel: Channel::Email,
                    },
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
    }

    #[tokio::test]
    async fn the_removed_route_needs_a_logged_in_user() {
        let owner = ana();
        let company = removed_company_of(&owner);
        let setup = setup(vec![owner], vec![company.clone()]);

        assert!(matches!(
            setup
                .usecase
                .handle_removed(
                    &anonymous(),
                    RequestRemovedCompanyPurgeRequest {
                        company_id: company.id(),
                        channel: Channel::Email,
                    },
                )
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
    }

    #[tokio::test]
    async fn the_system_cannot_ask() {
        let owner = ana();
        let company = company_owned_by(owner.id());
        let setup = setup(vec![owner], vec![company.clone()]);
        let system = Actor::system(None, company.id());

        assert!(matches!(
            setup.usecase.handle(&system, email()).await,
            Err(UseCaseError::Forbidden("user"))
        ));
        assert!(setup.companies.events().is_empty());
        assert!(setup.companies.actions().is_empty());
    }

    #[tokio::test]
    async fn an_owner_whose_user_is_gone_gets_not_found_and_nothing_is_written() {
        let owner = ana();
        let company = company_owned_by(owner.id());
        let setup = setup(Vec::new(), vec![company.clone()]);

        assert!(matches!(
            setup
                .usecase
                .handle(&owner_of(&company, owner.id()), email())
                .await,
            Err(UseCaseError::NotFound("user"))
        ));
        assert!(setup.companies.events().is_empty());
        assert!(setup.companies.actions().is_empty());
    }

    #[tokio::test]
    async fn asking_changes_only_the_company_of_the_actor() {
        let (owner, other_owner) = (ana(), bruno());
        let company = company_owned_by(owner.id());
        let other = Company::new(
            "Fazenda",
            shared_kernel::value_objects::Document::new("11444777000161").unwrap(),
            shared_kernel::value_objects::CompanyKind::Farm,
            other_owner.id(),
        )
        .unwrap();
        let setup = setup(
            vec![owner.clone(), other_owner],
            vec![company.clone(), other.clone()],
        );

        setup
            .usecase
            .handle(&owner_of(&company, owner.id()), email())
            .await
            .unwrap();

        assert!(
            setup
                .companies
                .stored(company.id())
                .unwrap()
                .purge_request()
                .is_some()
        );
        assert_eq!(setup.companies.stored(other.id()).unwrap(), other);
        assert_eq!(setup.companies.actions()[0].company_id, Some(company.id()));
    }

    #[tokio::test]
    async fn an_exporting_removed_company_rejects_another_request() {
        let (owner, other) = (ana(), bruno());
        let mut company = company_owned_by(owner.id());
        company
            .add_member(other.id(), Role::Owner, BTreeSet::new())
            .unwrap();
        let request_id = company
            .request_purge(owner.id(), Channel::Email)
            .unwrap()
            .id();
        let confirmed_at = Utc::now() - chrono::TimeDelta::hours(25);
        company
            .confirm_purge(request_id, owner.id(), confirmed_at)
            .unwrap();
        company.start_purge(Utc::now()).unwrap();
        let setup = setup(vec![owner, other.clone()], vec![company.clone()]);

        match setup
            .usecase
            .handle_removed(
                &user_caller(other.id()),
                RequestRemovedCompanyPurgeRequest {
                    company_id: company.id(),
                    channel: Channel::WhatsApp,
                },
            )
            .await
        {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => {
                assert_eq!(code, "purge_already_scheduled");
            }
            other => panic!("expected purge_already_scheduled, got {:?}", other.err()),
        }
        assert!(setup.companies.events().is_empty());
        assert!(setup.companies.stored(company.id()).unwrap().is_exporting());
    }

    #[tokio::test]
    async fn a_change_at_the_same_time_is_a_conflict_that_publishes_nothing() {
        let owner = ana();
        let company = company_owned_by(owner.id());
        let setup = setup(vec![owner.clone()], vec![company.clone()]);
        setup.companies.make_stale(company.id());

        let result = setup
            .usecase
            .handle(&owner_of(&company, owner.id()), email())
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
        assert!(setup.companies.events().is_empty());
        assert!(setup.companies.actions().is_empty());
        assert!(
            setup
                .companies
                .stored(company.id())
                .unwrap()
                .purge_request()
                .is_none()
        );
    }

    #[tokio::test]
    async fn a_removed_company_awaiting_its_code_is_replaced_by_the_new_request() {
        let owner = ana();
        let company = removed_company_of(&owner);
        let setup = setup(vec![owner.clone()], vec![company.clone()]);
        let caller = user_caller(owner.id());
        let ask = |channel| RequestRemovedCompanyPurgeRequest {
            company_id: company.id(),
            channel,
        };

        let first = setup
            .usecase
            .handle_removed(&caller, ask(Channel::Email))
            .await
            .unwrap()
            .data;
        let second = setup
            .usecase
            .handle_removed(&caller, ask(Channel::WhatsApp))
            .await
            .unwrap()
            .data;

        assert_ne!(first.id(), second.id());
        assert_eq!(
            setup
                .companies
                .stored(company.id())
                .unwrap()
                .purge_request()
                .map(CompanyPurgeRequest::id),
            Some(second.id())
        );
        assert_eq!(setup.companies.events().len(), 2);
    }
}
