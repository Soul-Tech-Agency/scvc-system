use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, UseCaseError};
use uuid::Uuid;

use crate::application::ports::assistant_companies::{AssistantCompany, AssistantCompanyDirectory};
use crate::application::repositories::traits::assistant_confirmation_repository::AssistantConfirmationRepository;
use crate::application::usecases::conflict;
use crate::enterprise::entities::assistant_confirmation::{
    ApprovalState, AssistantConfirmation, DecisionRefusal,
};

pub fn approval_url(app_url: &str, confirmation_id: Uuid) -> String {
    format!(
        "{}/assistente/aprovar?c={confirmation_id}",
        app_url.trim_end_matches('/')
    )
}

const NOT_AWAITING: &str = "Esta confirmação não espera mais aprovação.";

fn session_user(caller: &Caller) -> Result<Uuid, UseCaseError> {
    if caller.assistant_connection_id().is_some() {
        return Err(UseCaseError::Forbidden("session"));
    }
    caller.require_user()
}

struct Owned {
    user_id: Uuid,
    membership: AssistantCompany,
    confirmation: AssistantConfirmation,
}

async fn owned(
    repository: &dyn AssistantConfirmationRepository,
    companies: &dyn AssistantCompanyDirectory,
    caller: &Caller,
    id: Uuid,
) -> Result<Owned, UseCaseError> {
    let user_id = session_user(caller)?;
    let not_found = || UseCaseError::NotFound("assistant_confirmation");
    let confirmation = repository
        .find_by_id(id)
        .await?
        .filter(|confirmation| confirmation.viewable_by(user_id, confirmation.owner.company_id))
        .ok_or_else(not_found)?;
    let membership = companies
        .companies_of(user_id)
        .await?
        .into_iter()
        .find(|company| company.company_id == confirmation.owner.company_id)
        .ok_or_else(not_found)?;
    Ok(Owned {
        user_id,
        membership,
        confirmation,
    })
}

pub struct GetConfirmationRequest {
    pub id: Uuid,
}

pub struct ConfirmationView {
    pub id: Uuid,
    pub company_name: Option<String>,
    pub client_name: Option<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub state: ApprovalState,
    pub summary: Vec<Vec<String>>,
}

pub struct GetConfirmationResponse {
    pub data: ConfirmationView,
}

pub struct GetConfirmationUseCase {
    confirmation_repository: Arc<dyn AssistantConfirmationRepository>,
    companies: Arc<dyn AssistantCompanyDirectory>,
}

impl GetConfirmationUseCase {
    pub fn new(
        confirmation_repository: Arc<dyn AssistantConfirmationRepository>,
        companies: Arc<dyn AssistantCompanyDirectory>,
    ) -> Self {
        Self {
            confirmation_repository,
            companies,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: GetConfirmationRequest,
    ) -> Result<GetConfirmationResponse, UseCaseError> {
        let Owned {
            membership,
            confirmation,
            ..
        } = owned(
            self.confirmation_repository.as_ref(),
            self.companies.as_ref(),
            caller,
            request.id,
        )
        .await?;
        let state = confirmation
            .approval_state(Utc::now())
            .ok_or(UseCaseError::NotFound("assistant_confirmation"))?;
        let client_name = self
            .confirmation_repository
            .client_name(confirmation.owner.connection_id)
            .await?;
        Ok(GetConfirmationResponse {
            data: ConfirmationView {
                id: confirmation.id,
                company_name: Some(membership.name),
                client_name,
                created_at: confirmation.created_at,
                expires_at: confirmation.expires_at,
                state,
                summary: confirmation.summary.unwrap_or_default(),
            },
        })
    }
}

pub struct DecideConfirmationRequest {
    pub id: Uuid,
    pub approve: bool,
}

pub struct DecideConfirmationResponse {
    pub data: ApprovalState,
}

pub struct DecideConfirmationUseCase {
    confirmation_repository: Arc<dyn AssistantConfirmationRepository>,
    companies: Arc<dyn AssistantCompanyDirectory>,
}

impl DecideConfirmationUseCase {
    pub fn new(
        confirmation_repository: Arc<dyn AssistantConfirmationRepository>,
        companies: Arc<dyn AssistantCompanyDirectory>,
    ) -> Self {
        Self {
            confirmation_repository,
            companies,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: DecideConfirmationRequest,
    ) -> Result<DecideConfirmationResponse, UseCaseError> {
        let Owned {
            user_id,
            membership,
            mut confirmation,
        } = owned(
            self.confirmation_repository.as_ref(),
            self.companies.as_ref(),
            caller,
            request.id,
        )
        .await?;
        let now = Utc::now();
        let company_id = confirmation.owner.company_id;
        confirmation
            .decide(user_id, company_id, request.approve, now)
            .map_err(|refusal| match refusal {
                DecisionRefusal::NotFound => UseCaseError::NotFound("assistant_confirmation"),
                DecisionRefusal::NotAwaiting => conflict("confirmation_not_awaiting", NOT_AWAITING),
            })?;
        let name = if request.approve {
            "assistant.confirmation.approve"
        } else {
            "assistant.confirmation.refuse"
        };
        let origin = Actor::user(
            caller.request_id(),
            user_id,
            company_id,
            membership.owner,
            Default::default(),
        );
        let action = ActionPerformed::new(&origin, name, "assistant_confirmation", confirmation.id)
            .after(json!({
                "connection_id": confirmation.owner.connection_id,
                "tool": confirmation.tool,
                "items": confirmation.items.len(),
            }))
            .subject_ids([user_id]);
        if !self
            .confirmation_repository
            .decide(&confirmation, &action)
            .await?
        {
            return Err(conflict("confirmation_not_awaiting", NOT_AWAITING));
        }
        Ok(DecideConfirmationResponse {
            data: confirmation
                .approval_state(now)
                .unwrap_or(ApprovalState::Awaiting),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::ports::fakes::assistant_companies::FakeAssistantCompanyDirectory;
    use crate::application::repositories::fakes::assistant_confirmation_repository::FakeAssistantConfirmationRepository;
    use crate::application::usecases::fixtures::secret;
    use crate::enterprise::entities::assistant_confirmation::{
        Approval, ConfirmationOwner, ItemInput,
    };

    struct World {
        repository: Arc<FakeAssistantConfirmationRepository>,
        companies: Arc<FakeAssistantCompanyDirectory>,
        owner: ConfirmationOwner,
        id: Uuid,
    }

    fn membership(company_id: Uuid) -> AssistantCompany {
        AssistantCompany {
            company_id,
            name: format!("Empresa {company_id}"),
            owner: false,
            assistant_enabled: true,
        }
    }

    async fn world(approval: bool) -> World {
        let repository = Arc::new(FakeAssistantConfirmationRepository::default());
        let owner = ConfirmationOwner {
            user_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            connection_id: Uuid::now_v7(),
        };
        let (_, confirmation) = AssistantConfirmation::issue(
            owner,
            "preview_write",
            &[ItemInput {
                method: "POST".to_string(),
                path: "/invoices/issue".to_string(),
                body: json!({ "sale_id": Uuid::now_v7() }),
                summary: Some(vec![
                    "Emitir nota fiscal".to_string(),
                    "CPF 529.982.247-25".to_string(),
                ]),
            }],
            approval,
            &secret(1),
            Utc::now(),
        )
        .unwrap();
        let id = confirmation.id;
        repository.register(&confirmation).await.unwrap();
        World {
            repository,
            companies: Arc::new(FakeAssistantCompanyDirectory::with(
                owner.user_id,
                vec![membership(Uuid::now_v7()), membership(owner.company_id)],
            )),
            owner,
            id,
        }
    }

    fn session(user_id: Uuid) -> Caller {
        Caller::new(None, CallerKind::User(user_id))
    }

    impl World {
        fn member(&self) -> Caller {
            session(self.owner.user_id)
        }

        async fn get(&self, caller: &Caller) -> Result<ConfirmationView, UseCaseError> {
            GetConfirmationUseCase::new(self.repository.clone(), self.companies.clone())
                .handle(caller, GetConfirmationRequest { id: self.id })
                .await
                .map(|response| response.data)
        }

        async fn decide(
            &self,
            caller: &Caller,
            approve: bool,
        ) -> Result<ApprovalState, UseCaseError> {
            DecideConfirmationUseCase::new(self.repository.clone(), self.companies.clone())
                .handle(
                    caller,
                    DecideConfirmationRequest {
                        id: self.id,
                        approve,
                    },
                )
                .await
                .map(|response| response.data)
        }

        fn approval(&self) -> Option<Approval> {
            self.repository.confirmations.lock().unwrap()[0].approval
        }

        fn actions(&self) -> Vec<ActionPerformed> {
            self.repository.actions.lock().unwrap().clone()
        }
    }

    #[test]
    fn the_link_points_at_the_approval_page() {
        let id = Uuid::now_v7();
        assert_eq!(
            approval_url("https://app.example.com/", id),
            format!("https://app.example.com/assistente/aprovar?c={id}")
        );
    }

    #[tokio::test]
    async fn the_member_sees_the_summary_and_approves_once_whatever_company_is_active() {
        let world = world(true).await;

        let view = world.get(&world.member()).await.unwrap();
        assert_eq!(view.state, ApprovalState::Awaiting);
        assert_eq!(view.client_name.as_deref(), Some("Claude"));
        assert_eq!(
            view.company_name,
            Some(format!("Empresa {}", world.owner.company_id))
        );
        assert_eq!(view.summary[0][0], "Emitir nota fiscal");

        assert_eq!(
            world.decide(&world.member(), true).await.unwrap(),
            ApprovalState::Approved
        );
        assert_eq!(world.approval(), Some(Approval::Approved));
        assert!(matches!(
            world.decide(&world.member(), true).await,
            Err(UseCaseError::Conflict {
                code: "confirmation_not_awaiting",
                ..
            })
        ));
        assert_eq!(
            world.get(&world.member()).await.unwrap().state,
            ApprovalState::Approved
        );
        let actions = world.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "assistant.confirmation.approve");
        assert_eq!(actions[0].company_id, Some(world.owner.company_id));
        let recorded = serde_json::to_string(&actions[0].after).unwrap();
        assert!(!recorded.contains("529.982.247-25"), "{recorded}");
        assert!(!recorded.contains("Emitir"), "{recorded}");
    }

    #[tokio::test]
    async fn the_member_refuses_and_it_is_recorded() {
        let world = world(true).await;

        assert_eq!(
            world.decide(&world.member(), false).await.unwrap(),
            ApprovalState::Refused
        );

        assert_eq!(world.approval(), Some(Approval::Refused));
        assert_eq!(world.actions()[0].action, "assistant.confirmation.refuse");
    }

    #[tokio::test]
    async fn nobody_else_sees_or_decides_it_and_the_assistant_or_a_key_never_does() {
        let world = world(true).await;
        let stranger = session(Uuid::now_v7());
        assert!(matches!(
            world.get(&stranger).await,
            Err(UseCaseError::NotFound(_))
        ));
        assert!(matches!(
            world.decide(&stranger, true).await,
            Err(UseCaseError::NotFound(_))
        ));
        let assistant = world
            .member()
            .with_assistant_connection(world.owner.connection_id);
        assert!(matches!(
            world.get(&assistant).await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(matches!(
            world.decide(&assistant, true).await,
            Err(UseCaseError::Forbidden(_))
        ));
        let key = Caller::new(None, CallerKind::Integration(Uuid::now_v7()));
        assert!(world.get(&key).await.is_err());
        assert!(world.decide(&key, true).await.is_err());
        assert_eq!(world.approval(), Some(Approval::Required));
        assert!(world.actions().is_empty());
    }

    #[tokio::test]
    async fn a_member_who_left_the_company_no_longer_sees_or_decides_it() {
        let world = world(true).await;
        let companies = Arc::new(FakeAssistantCompanyDirectory::with(
            world.owner.user_id,
            vec![membership(Uuid::now_v7())],
        ));
        let world = World { companies, ..world };

        assert!(matches!(
            world.get(&world.member()).await,
            Err(UseCaseError::NotFound(_))
        ));
        assert!(matches!(
            world.decide(&world.member(), true).await,
            Err(UseCaseError::NotFound(_))
        ));
        assert_eq!(world.approval(), Some(Approval::Required));
    }

    #[tokio::test]
    async fn a_confirmation_without_an_approval_has_no_page() {
        let world = world(false).await;

        assert!(matches!(
            world.get(&world.member()).await,
            Err(UseCaseError::NotFound(_))
        ));
        assert!(matches!(
            world.decide(&world.member(), true).await,
            Err(UseCaseError::NotFound(_))
        ));
    }

    #[tokio::test]
    async fn an_expired_confirmation_is_no_longer_decided() {
        let world = world(true).await;
        world.repository.confirmations.lock().unwrap()[0].expires_at = Utc::now();

        assert_eq!(
            world.get(&world.member()).await.unwrap().state,
            ApprovalState::Expired
        );
        assert!(matches!(
            world.decide(&world.member(), true).await,
            Err(UseCaseError::Conflict {
                code: "confirmation_not_awaiting",
                ..
            })
        ));
    }
}
