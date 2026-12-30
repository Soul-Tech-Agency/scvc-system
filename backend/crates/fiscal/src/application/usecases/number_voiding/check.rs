use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::{Actor, UseCaseError};
use tokio::time::Instant;

use super::{issuer, save_refused, save_registered, send};
use crate::application::gateways::nfe_gateway::{VoidingReply, gateway_error};
use crate::application::usecases::invoice::issuing::IssuingDeps;
use crate::application::usecases::require_system;
use crate::enterprise::entities::fiscal_profile::incomplete;
use crate::enterprise::entities::number_voiding::{NumberVoiding, VOIDING_WAIT};

pub struct CheckVoidingsRequest {
    pub now: DateTime<Utc>,
    /// No voiding is begun after this.
    pub until: Option<Instant>,
}

pub struct CheckVoidingsResponse {
    pub data: Vec<NumberVoiding>,
    pub failed: usize,
}

pub struct CheckVoidingsUseCase {
    deps: Arc<IssuingDeps>,
}

impl CheckVoidingsUseCase {
    pub fn new(deps: Arc<IssuingDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CheckVoidingsRequest,
    ) -> Result<CheckVoidingsResponse, UseCaseError> {
        require_system(actor)?;
        let sending = self
            .deps
            .invoices
            .sending_voidings(actor.company_id(), request.now - VOIDING_WAIT)
            .await?;
        let mut data = Vec::new();
        let mut failed = 0;
        for voiding in sending
            .into_iter()
            .filter(|voiding| voiding.is_due(request.now))
        {
            if request.until.is_some_and(|until| Instant::now() >= until) {
                break;
            }
            let id = voiding.id;
            match self.settle(actor, voiding, request.now).await {
                Ok(voiding) => data.push(voiding),
                Err(error) => {
                    failed += 1;
                    tracing::warn!(voiding_id = %id, error = %error, "a voiding was not settled");
                }
            }
        }
        Ok(CheckVoidingsResponse { data, failed })
    }

    /// SEFAZ has no query for a voiding: the same request is sent again, and its answer
    /// brings the protocol of the numbers it already voided.
    async fn settle(
        &self,
        actor: &Actor,
        mut voiding: NumberVoiding,
        now: DateTime<Utc>,
    ) -> Result<NumberVoiding, UseCaseError> {
        let deps = self.deps.as_ref();
        let profile = deps
            .profiles
            .find(actor.company_id())
            .await?
            .ok_or_else(incomplete)?;
        let issuer = issuer(deps, &profile).await?;
        let error = match send(deps, &issuer, &voiding).await {
            Ok(VoidingReply::Registered(registered)) => {
                return save_registered(deps, actor, voiding, registered).await;
            }
            Ok(VoidingReply::Refused { code, message }) => {
                return save_refused(deps, actor, voiding, &code, &message).await;
            }
            Ok(VoidingReply::Duplicate { code, message }) => {
                gateway_error(format!("{code}: {message}"))
            }
            Err(error) => error,
        };
        voiding.record_failed_query(now);
        deps.invoices
            .save_voiding(&voiding, None, None, &[])
            .await?;
        Err(error)
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;

    use super::*;
    use crate::application::gateways::fakes::nfe_gateway::{Call, FakeNfeGateway};
    use crate::application::usecases::fixtures::{owner, system};
    use crate::application::usecases::invoice::correct::tests::issued;
    use crate::application::usecases::invoice::issue::tests::World;
    use crate::application::usecases::number_voiding::register::tests::{
        asked, homologation, rejecting, sent, void,
    };
    use crate::enterprise::entities::number_voiding::VoidingStatus;
    use crate::enterprise::value_objects::invoice::IssueStatus;

    async fn check(world: &World, minutes: i64) -> CheckVoidingsResponse {
        CheckVoidingsUseCase::new(world.deps.clone())
            .handle(
                &system(world.company_id),
                CheckVoidingsRequest {
                    now: Utc::now() + TimeDelta::minutes(minutes),
                    until: None,
                },
            )
            .await
            .unwrap()
    }

    fn duplicate() -> VoidingReply {
        VoidingReply::Duplicate {
            code: "563".to_string(),
            message: "Rejeição: Já existe pedido de inutilização com a mesma faixa".to_string(),
        }
    }

    fn status(world: &World) -> VoidingStatus {
        world.invoices.stored_voidings()[0].status
    }

    #[tokio::test]
    async fn a_lost_request_is_sent_again_as_it_was_and_its_notes_are_voided() {
        let world = homologation(rejecting().failing_voiding());
        let note = issued(&world).await;
        assert!(void(&world, asked(4, 10)).await.is_err());

        assert!(check(&world, 2).await.data.is_empty());
        let response = check(&world, 4).await;

        assert_eq!((response.data.len(), response.failed), (1, 0));
        assert_eq!(status(&world), VoidingStatus::Registered);
        assert_eq!(
            world.invoices.stored(note.id()).unwrap().status(),
            Some(IssueStatus::Voided)
        );
        let requests: Vec<Call> = world
            .gateway
            .calls()
            .into_iter()
            .filter(|call| matches!(call, Call::VoidNumbers { .. }))
            .collect();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0], requests[1]);
        let actions = world.invoices.actions();
        for action in &actions[actions.len() - 2..] {
            assert_eq!(action.actor, *system(world.company_id).caller().kind());
        }
        assert!(check(&world, 8).await.data.is_empty());
    }

    #[tokio::test]
    async fn a_refusal_settles_the_request_as_refused() {
        let world = homologation(FakeNfeGateway::authorizing().failing_voiding().voiding(
            VoidingReply::Refused {
                code: "256".to_string(),
                message: "Rejeição: Um número da faixa já está inutilizado".to_string(),
            },
        ));
        assert!(void(&world, asked(4, 5)).await.is_err());

        assert_eq!(check(&world, 4).await.failed, 0);

        assert_eq!(status(&world), VoidingStatus::Rejected);
    }

    #[tokio::test]
    async fn without_a_protocol_it_stays_sending_and_is_asked_hourly_after_six_failures() {
        let mut gateway = FakeNfeGateway::authorizing().failing_voiding();
        for _ in 0..7 {
            gateway = gateway.voiding(duplicate());
        }
        let world = homologation(gateway);
        assert!(void(&world, asked(4, 5)).await.is_err());
        let actions = world.invoices.actions().len();

        for turn in 1..=6 {
            assert_eq!(check(&world, turn * 5).await.failed, 1);
        }
        assert_eq!(sent(&world), 7);
        assert_eq!(check(&world, 35).await.failed, 0);
        assert_eq!(sent(&world), 7);
        assert_eq!(check(&world, 91).await.failed, 1);

        assert_eq!(status(&world), VoidingStatus::Sending);
        assert_eq!(world.invoices.actions().len(), actions);
    }

    #[tokio::test]
    async fn no_voiding_is_begun_once_the_round_is_out_of_time() {
        let world = homologation(FakeNfeGateway::authorizing().failing_voiding());
        assert!(void(&world, asked(4, 5)).await.is_err());

        let response = CheckVoidingsUseCase::new(world.deps.clone())
            .handle(
                &system(world.company_id),
                CheckVoidingsRequest {
                    now: Utc::now() + TimeDelta::minutes(4),
                    until: Some(Instant::now()),
                },
            )
            .await
            .unwrap();

        assert_eq!((response.data.len(), response.failed), (0, 0));
        assert_eq!(sent(&world), 1);
        assert_eq!(status(&world), VoidingStatus::Sending);
    }

    #[tokio::test]
    async fn only_the_system_checks() {
        let world = homologation(FakeNfeGateway::authorizing());

        let result = CheckVoidingsUseCase::new(world.deps.clone())
            .handle(
                &owner(world.company_id),
                CheckVoidingsRequest {
                    now: Utc::now(),
                    until: None,
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
    }
}
