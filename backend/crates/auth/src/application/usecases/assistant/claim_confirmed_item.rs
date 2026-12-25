use std::sync::Arc;

use chrono::Utc;
use serde_json::Value;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::approval::approval_url;
use super::issue_confirmation::owner_of;
use crate::application::repositories::traits::assistant_confirmation_repository::AssistantConfirmationRepository;
use crate::application::usecases::conflict;
use crate::enterprise::entities::assistant_confirmation::{
    Claim, ItemClaim, Refusal, TOKEN_PREFIX, item_sha256,
};
use crate::enterprise::value_objects::secret::SecretHash;

pub struct ClaimConfirmedItemRequest {
    pub app_url: String,
    pub header: Option<String>,
    pub method: String,
    pub path: String,
    pub body: Option<Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemRun {
    pub confirmation_id: Uuid,
    pub index: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ConfirmedItem {
    Run(ItemRun),
    Replay { status: u16, response: Value },
    AwaitingApproval { message: String, url: String },
    Unknown,
}

pub const AWAITING_APPROVAL: &str = "confirmation_awaiting_approval";

pub fn awaiting_approval_message(url: &str) -> String {
    format!("Aprove esta confirmação na tela do sistema antes de continuar: {url}")
}

pub struct ClaimConfirmedItemResponse {
    pub data: ConfirmedItem,
}

struct Header<'a> {
    token: &'a str,
    index: i32,
    batch_sha256: &'a str,
}

fn parse(header: &str) -> Option<Header<'_>> {
    let mut parts = header.split(';').map(str::trim);
    let token = parts
        .next()
        .filter(|token| token.starts_with(TOKEN_PREFIX))?;
    let (mut index, mut batch_sha256) = (None, None);
    for part in parts {
        match part.split_once('=')? {
            ("item", value) => index = Some(value.parse().ok()?),
            ("batch", value) => batch_sha256 = Some(value),
            _ => return None,
        }
    }
    Some(Header {
        token,
        index: index?,
        batch_sha256: batch_sha256?,
    })
}

fn refused(refusal: Refusal) -> UseCaseError {
    refused_at(refusal, "")
}

fn refused_at(refusal: Refusal, url: &str) -> UseCaseError {
    match refusal {
        Refusal::AwaitingApproval => UseCaseError::Conflict {
            code: AWAITING_APPROVAL,
            message: awaiting_approval_message(url),
        },
        Refusal::Refused => conflict(
            "confirmation_refused",
            "Você recusou esta confirmação na tela do sistema. Nada foi enviado.",
        ),
        Refusal::NotFound => UseCaseError::NotFound("assistant_confirmation"),
        Refusal::Changed => conflict(
            "confirmation_changed",
            "O lote mudou depois da prévia. Gere uma nova prévia.",
        ),
        Refusal::ChangedPartlySaved => conflict(
            "confirmation_changed",
            "O lote mudou depois da prévia e parte dele já foi gravada. Confira o que foi gravado e gere uma nova prévia só do que falta.",
        ),
        Refusal::Expired => conflict(
            "confirmation_expired",
            "A confirmação expirou. Gere uma nova prévia.",
        ),
        Refusal::Used => conflict("confirmation_used", "Esta confirmação já foi usada."),
        Refusal::Running => conflict(
            "confirmation_running",
            "Este item ainda está sendo gravado. Aguarde e confira na tela.",
        ),
        Refusal::Unconfirmed => conflict(
            "confirmation_unconfirmed",
            "Não confirmado; confira na tela.",
        ),
    }
}

pub struct ClaimConfirmedItemUseCase {
    confirmation_repository: Arc<dyn AssistantConfirmationRepository>,
}

impl ClaimConfirmedItemUseCase {
    pub fn new(confirmation_repository: Arc<dyn AssistantConfirmationRepository>) -> Self {
        Self {
            confirmation_repository,
        }
    }

    pub async fn holds(&self, actor: &Actor, header: &str) -> Result<bool, UseCaseError> {
        let owner = owner_of(actor)?;
        let Some(header) = parse(header) else {
            return Ok(false);
        };
        Ok(self
            .confirmation_repository
            .is_held_by(&SecretHash::of(header.token), owner)
            .await?)
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ClaimConfirmedItemRequest,
    ) -> Result<ClaimConfirmedItemResponse, UseCaseError> {
        let owner = owner_of(actor)?;
        let header = request
            .header
            .as_deref()
            .and_then(parse)
            .ok_or(UseCaseError::Forbidden("assistant"))?;
        let Some(confirmation) = self
            .confirmation_repository
            .find_by_token(&SecretHash::of(header.token))
            .await?
        else {
            return Ok(ClaimConfirmedItemResponse {
                data: ConfirmedItem::Unknown,
            });
        };
        let hash = request
            .body
            .map(|body| item_sha256(&request.method.to_ascii_uppercase(), &request.path, &body))
            .unwrap_or_default();
        let now = Utc::now();
        let claim = ItemClaim {
            batch_sha256: header.batch_sha256,
            index: header.index,
            item_sha256: &hash,
        };
        let url = approval_url(&request.app_url, confirmation.id);
        let data = match confirmation.claim(owner, &claim, now) {
            Err(Refusal::NotFound) => {
                return Ok(ClaimConfirmedItemResponse {
                    data: ConfirmedItem::Unknown,
                });
            }
            Err(Refusal::AwaitingApproval) => {
                return Ok(ClaimConfirmedItemResponse {
                    data: ConfirmedItem::AwaitingApproval {
                        message: awaiting_approval_message(&url),
                        url,
                    },
                });
            }
            other => other.map_err(|refusal| refused_at(refusal, &url))?,
        };
        let data = match data {
            Claim::Replay { status, response } => ConfirmedItem::Replay { status, response },
            Claim::Run => {
                if !self
                    .confirmation_repository
                    .start_item(confirmation.id, header.index, now)
                    .await?
                {
                    return Err(refused(Refusal::Running));
                }
                ConfirmedItem::Run(ItemRun {
                    confirmation_id: confirmation.id,
                    index: header.index,
                })
            }
        };
        Ok(ClaimConfirmedItemResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::repositories::fakes::assistant_confirmation_repository::FakeAssistantConfirmationRepository;
    use crate::application::usecases::assistant::issue_confirmation::{
        IssueConfirmationRequest, IssueConfirmationUseCase, IssuedConfirmation,
    };
    use crate::application::usecases::fixtures::restricted;
    use crate::enterprise::entities::assistant_confirmation::{ItemInput, ItemState, LIFETIME};

    struct Setup {
        repository: Arc<FakeAssistantConfirmationRepository>,
        actor: Actor,
        issued: IssuedConfirmation,
    }

    fn body(name: &str) -> Value {
        json!({ "name": name, "types": ["producer"] })
    }

    async fn setup() -> Setup {
        let repository = Arc::new(FakeAssistantConfirmationRepository::default());
        let actor = restricted(Uuid::now_v7(), &["partner:create"])
            .with_assistant_connection(Uuid::now_v7());
        let issued = IssueConfirmationUseCase::new(repository.clone())
            .handle(
                &actor,
                IssueConfirmationRequest {
                    tool: "party_preview_partners".to_string(),
                    items: ["Ana", "Bia"]
                        .into_iter()
                        .map(|name| ItemInput {
                            method: "POST".to_string(),
                            path: "/partners".to_string(),
                            body: body(name),
                            summary: None,
                        })
                        .collect(),
                    approval_required: false,
                },
            )
            .await
            .unwrap()
            .data;
        Setup {
            repository,
            actor,
            issued,
        }
    }

    impl Setup {
        fn header(&self, index: usize) -> Option<String> {
            Some(format!(
                "{}; item={index}; batch={}",
                self.issued.token, self.issued.batch_sha256
            ))
        }

        async fn claim(
            &self,
            actor: &Actor,
            header: Option<String>,
            name: &str,
        ) -> Result<ConfirmedItem, UseCaseError> {
            ClaimConfirmedItemUseCase::new(self.repository.clone())
                .handle(
                    actor,
                    ClaimConfirmedItemRequest {
                        app_url: "https://app.example.com".to_string(),
                        header,
                        method: "POST".to_string(),
                        path: "/partners".to_string(),
                        body: Some(body(name)),
                    },
                )
                .await
                .map(|response| response.data)
        }

        fn confirmation_id(&self) -> Uuid {
            self.repository.confirmations.lock().unwrap()[0].id
        }
    }

    fn code(error: UseCaseError) -> &'static str {
        match error {
            UseCaseError::Conflict { code, .. } => code,
            UseCaseError::Forbidden(_) => "forbidden",
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn the_previewed_item_runs_once_and_its_repeat_conflicts_while_running() {
        let setup = setup().await;

        let first = setup
            .claim(&setup.actor, setup.header(1), "Bia")
            .await
            .unwrap();

        assert_eq!(
            first,
            ConfirmedItem::Run(ItemRun {
                confirmation_id: setup.confirmation_id(),
                index: 1
            })
        );
        assert!(matches!(
            setup.repository.state(setup.confirmation_id(), 1),
            ItemState::Running { .. }
        ));
        let repeat = setup.claim(&setup.actor, setup.header(1), "Bia").await;
        assert_eq!(code(repeat.err().unwrap()), "confirmation_running");
    }

    #[tokio::test]
    async fn an_interrupted_item_stays_unconfirmed_after_the_token_expires() {
        let setup = setup().await;
        setup
            .claim(&setup.actor, setup.header(0), "Ana")
            .await
            .unwrap();
        {
            let mut confirmations = setup.repository.confirmations.lock().unwrap();
            let past = Utc::now() - LIFETIME;
            confirmations[0].expires_at = past;
            confirmations[0].items[0].state = ItemState::Running { started_at: past };
        }

        let interrupted = setup.claim(&setup.actor, setup.header(0), "Ana").await;
        let pending = setup.claim(&setup.actor, setup.header(1), "Bia").await;
        let changed = setup.claim(&setup.actor, setup.header(0), "Carla").await;

        assert_eq!(code(interrupted.err().unwrap()), "confirmation_unconfirmed");
        assert_eq!(code(pending.err().unwrap()), "confirmation_expired");
        assert_eq!(code(changed.err().unwrap()), "confirmation_changed");
    }

    #[tokio::test]
    async fn a_write_without_a_token_or_with_a_malformed_one_is_forbidden() {
        let setup = setup().await;
        for header in [
            None,
            Some("scc_x".to_string()),
            Some("sca_x; item=0; batch=a".to_string()),
        ] {
            let error = setup
                .claim(&setup.actor, header, "Ana")
                .await
                .err()
                .unwrap();
            assert_eq!(code(error), "forbidden");
        }
    }

    #[tokio::test]
    async fn a_changed_body_writes_nothing() {
        let setup = setup().await;

        let error = setup
            .claim(&setup.actor, setup.header(0), "Carla")
            .await
            .err()
            .unwrap();

        assert_eq!(code(error), "confirmation_changed");
        assert_eq!(
            setup.repository.state(setup.confirmation_id(), 0),
            ItemState::Pending
        );
    }

    #[tokio::test]
    async fn only_the_caller_s_own_confirmation_is_held_expired_or_not() {
        let setup = setup().await;
        let usecase = ClaimConfirmedItemUseCase::new(setup.repository.clone());
        let header = setup.header(0).unwrap();
        let connection_id = setup.actor.caller().assistant_connection_id().unwrap();
        let company_id = setup.actor.company_id();

        assert!(usecase.holds(&setup.actor, &header).await.unwrap());
        setup.repository.confirmations.lock().unwrap()[0].expires_at = Utc::now() - LIFETIME;
        assert!(usecase.holds(&setup.actor, &header).await.unwrap());

        let another_member = restricted(company_id, &[]).with_assistant_connection(connection_id);
        let another_connection = setup
            .actor
            .clone()
            .with_assistant_connection(Uuid::now_v7());
        for actor in [another_member, another_connection] {
            assert!(!usecase.holds(&actor, &header).await.unwrap());
        }
        let invented = format!("scc_invented; item=0; batch={}", setup.issued.batch_sha256);
        for header in [invented.as_str(), "", "scc_invented"] {
            assert!(!usecase.holds(&setup.actor, header).await.unwrap());
        }
    }

    #[tokio::test]
    async fn another_member_company_or_connection_or_an_unknown_token_is_unknown() {
        let setup = setup().await;
        let stranger = restricted(setup.actor.company_id(), &[])
            .with_assistant_connection(setup.actor.caller().assistant_connection_id().unwrap());
        let other_connection =
            restricted(setup.actor.company_id(), &[]).with_assistant_connection(Uuid::now_v7());
        let other_company = restricted(Uuid::now_v7(), &[])
            .with_assistant_connection(setup.actor.caller().assistant_connection_id().unwrap());
        let finished = ItemState::Done {
            status: 201,
            response: json!({ "data": { "id": 1 } }),
        };

        for state in [ItemState::Pending, finished] {
            {
                let mut confirmations = setup.repository.confirmations.lock().unwrap();
                if state != ItemState::Pending {
                    confirmations[0].expires_at = Utc::now() - LIFETIME;
                }
                confirmations[0].items[0].state = state;
            }
            for actor in [&stranger, &other_connection, &other_company] {
                let claimed = setup.claim(actor, setup.header(0), "Ana").await.unwrap();
                assert_eq!(claimed, ConfirmedItem::Unknown);
            }
        }
        let unknown = Some(format!(
            "scc_x; item=0; batch={}",
            setup.issued.batch_sha256
        ));
        let claimed = setup.claim(&setup.actor, unknown, "Ana").await.unwrap();
        assert_eq!(claimed, ConfirmedItem::Unknown);
    }

    #[tokio::test]
    async fn a_finished_item_replays_its_answer_before_and_after_every_item_finished() {
        let setup = setup().await;
        let id = setup.confirmation_id();
        {
            let mut confirmations = setup.repository.confirmations.lock().unwrap();
            confirmations[0].items[0].state = ItemState::Done {
                status: 201,
                response: json!({ "data": { "name": "Ana" } }),
            };
        }

        let replay = setup
            .claim(&setup.actor, setup.header(0), "Ana")
            .await
            .unwrap();

        assert_eq!(
            replay,
            ConfirmedItem::Replay {
                status: 201,
                response: json!({ "data": { "name": "Ana" } })
            }
        );
        setup.repository.confirmations.lock().unwrap()[0].items[1].state = ItemState::Failed {
            status: 422,
            response: Value::Null,
        };
        let again = setup
            .claim(&setup.actor, setup.header(0), "Ana")
            .await
            .unwrap();
        assert_eq!(again, replay);
        let changed = setup.claim(&setup.actor, setup.header(0), "Carla").await;
        assert_eq!(code(changed.err().unwrap()), "confirmation_used");
        assert_eq!(setup.repository.state(id, 1).as_str(), "failed");
    }
}
