use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::{Actor, UseCaseError};
use tokio::time::Instant;

use super::cancel::authorization;
use super::check_processing::asked;
use super::correct::{correction_request, register, save_answer, send_correction};
use super::issuing::{IssuingDeps, certificate};
use crate::application::gateways::nfe_gateway::{
    CorrectionReply, RegisteredCorrection, SequenceStatus, gateway_error,
};
use crate::application::usecases::require_system;
use crate::enterprise::entities::correction::{
    CORRECTION_WAIT, InvoiceCorrection, not_correctable,
};
use crate::enterprise::entities::fiscal_profile::incomplete;

pub struct CheckCorrectionsRequest {
    pub now: DateTime<Utc>,
    /// No letter is begun after this.
    pub until: Option<Instant>,
}

pub struct CheckCorrectionsResponse {
    pub data: Vec<InvoiceCorrection>,
    pub failed: usize,
}

pub struct CheckCorrectionsUseCase {
    deps: Arc<IssuingDeps>,
}

enum Answer {
    Registered(RegisteredCorrection),
    Refused { code: String, message: String },
}

impl CheckCorrectionsUseCase {
    pub fn new(deps: Arc<IssuingDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CheckCorrectionsRequest,
    ) -> Result<CheckCorrectionsResponse, UseCaseError> {
        require_system(actor)?;
        let sending = self
            .deps
            .invoices
            .sending_corrections(actor.company_id(), request.now - CORRECTION_WAIT)
            .await?;
        let mut data = Vec::new();
        let mut failed = 0;
        for letter in sending
            .into_iter()
            .filter(|letter| letter.is_due(request.now))
        {
            if request.until.is_some_and(|until| Instant::now() >= until) {
                break;
            }
            let (id, sequence) = (letter.invoice_id, letter.sequence);
            match self.settle(actor, letter, request.now).await {
                Ok(letter) => data.push(letter),
                Err(error) => {
                    failed += 1;
                    tracing::warn!(invoice_id = %id, sequence, error = %error, "a correction letter was not settled");
                }
            }
        }
        Ok(CheckCorrectionsResponse { data, failed })
    }

    async fn settle(
        &self,
        actor: &Actor,
        mut letter: InvoiceCorrection,
        now: DateTime<Utc>,
    ) -> Result<InvoiceCorrection, UseCaseError> {
        let deps = self.deps.as_ref();
        let invoice = deps
            .invoices
            .find_any(actor.company_id(), letter.invoice_id)
            .await?
            .ok_or(UseCaseError::NotFound("invoice"))?;
        let note = authorization(&invoice).ok_or_else(not_correctable)?;
        let profile = deps
            .profiles
            .find(actor.company_id())
            .await?
            .ok_or_else(incomplete)?;
        let secret = certificate(deps, &profile).await?;
        let status = asked(deps.gateway.correction_status(
            &secret,
            note.environment,
            correction_request(&invoice, &note, &letter),
        ))
        .await;
        let answer = match status {
            Ok(SequenceStatus::Registered(registered)) => Ok(Answer::Registered(registered)),
            Ok(found) => match send_correction(deps, &secret, &invoice, &note, &letter).await {
                Ok(CorrectionReply::Registered(registered)) => Ok(Answer::Registered(registered)),
                Ok(CorrectionReply::Refused { code, message }) => {
                    Ok(Answer::Refused { code, message })
                }
                Ok(CorrectionReply::Duplicate { code, message })
                    if found == SequenceStatus::TakenByAnotherText =>
                {
                    Ok(Answer::Refused { code, message })
                }
                Ok(CorrectionReply::Duplicate { code, message }) => {
                    Err(gateway_error(format!("{code}: {message}")))
                }
                Err(error) => Err(error),
            },
            Err(error) => Err(error),
        };
        match answer {
            Ok(Answer::Registered(registered)) => {
                register(&mut letter, &registered);
                save_answer(
                    deps,
                    actor,
                    note.environment,
                    letter,
                    Some(&registered.event_xml),
                )
                .await
            }
            Ok(Answer::Refused { code, message }) => {
                letter.reject(&code, &message);
                save_answer(deps, actor, note.environment, letter, None).await
            }
            Err(error) => {
                letter.record_failed_query(now);
                deps.invoices.save_correction(&letter, None, None).await?;
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;

    use super::*;
    use crate::application::gateways::fakes::nfe_gateway::{
        Call, FakeNfeGateway, registered_correction,
    };
    use crate::application::usecases::fixtures::{member, owner, system};
    use crate::application::usecases::invoice::cancel::{
        CancelInvoiceRequest, CancelInvoiceUseCase,
    };
    use crate::application::usecases::invoice::check_processing::ASK_AT_MOST;
    use crate::application::usecases::invoice::correct::tests::{
        TEXT, correct, issued, letters, with_gateway,
    };
    use crate::application::usecases::invoice::issue::tests::World;
    use crate::enterprise::entities::invoice::Invoice;
    use crate::enterprise::value_objects::correction_status::CorrectionStatus;

    fn duplicate() -> CorrectionReply {
        CorrectionReply::Duplicate {
            code: "573".to_string(),
            message: "Rejeição: Duplicidade de Evento".to_string(),
        }
    }

    async fn lost(gateway: FakeNfeGateway) -> (World, Invoice) {
        let world = with_gateway(gateway);
        let note = issued(&world).await;
        assert!(correct(&world, note.id(), TEXT, None).await.is_err());
        (world, note)
    }

    async fn check(world: &World, minutes: i64) -> CheckCorrectionsResponse {
        CheckCorrectionsUseCase::new(world.deps.clone())
            .handle(
                &system(world.company_id),
                CheckCorrectionsRequest {
                    now: Utc::now() + TimeDelta::minutes(minutes),
                    until: None,
                },
            )
            .await
            .unwrap()
    }

    fn asks(world: &World) -> (usize, Vec<(i16, String)>) {
        let calls = world.gateway.calls();
        let queries = calls
            .iter()
            .filter(|call| matches!(call, Call::CorrectionStatus { .. }))
            .count();
        let sends = calls
            .into_iter()
            .filter_map(|call| match call {
                Call::Correct { sequence, text, .. } => Some((sequence, text)),
                _ => None,
            })
            .collect();
        (queries, sends)
    }

    #[tokio::test]
    async fn a_letter_sefaz_registered_is_saved_without_sending_it_again() {
        let (world, note) = lost(
            FakeNfeGateway::authorizing()
                .failing_correction()
                .answering_correction_status(SequenceStatus::Registered(registered_correction())),
        )
        .await;

        assert!(check(&world, 2).await.data.is_empty());
        let response = check(&world, 4).await;

        assert_eq!((response.data.len(), response.failed), (1, 0));
        let kept = letters(&world, note.id()).await;
        assert_eq!(kept[0].status, CorrectionStatus::Registered);
        assert_eq!(asks(&world), (1, vec![(1, TEXT.to_string())]));
        let action = world.invoices.actions().pop().unwrap();
        assert_eq!(action.action, "fiscal.invoice.correct");
        assert_eq!(action.actor, *system(world.company_id).caller().kind());
    }

    #[tokio::test]
    async fn a_letter_sefaz_does_not_have_is_sent_again_with_its_sequence_and_text() {
        let (world, note) = lost(
            FakeNfeGateway::authorizing()
                .failing_correction()
                .answering_correction_status(SequenceStatus::Free),
        )
        .await;

        check(&world, 4).await;

        assert_eq!(
            asks(&world).1,
            [(1, TEXT.to_string()), (1, TEXT.to_string())]
        );
        assert_eq!(
            letters(&world, note.id()).await[0].status,
            CorrectionStatus::Registered
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_question_sefaz_never_answers_is_cut_and_the_letter_is_not_sent_again() {
        let (world, note) = lost(
            FakeNfeGateway::authorizing()
                .failing_correction()
                .silent_queries(),
        )
        .await;

        let response = tokio::time::timeout(ASK_AT_MOST * 2, check(&world, 4))
            .await
            .unwrap();

        assert_eq!((response.data.len(), response.failed), (0, 1));
        assert_eq!(asks(&world), (1, vec![(1, TEXT.to_string())]));
        assert_eq!(
            letters(&world, note.id()).await[0].status,
            CorrectionStatus::Sending
        );
    }

    #[tokio::test]
    async fn no_letter_is_begun_once_the_round_is_out_of_time() {
        let (world, note) = lost(FakeNfeGateway::authorizing().failing_correction()).await;

        let response = CheckCorrectionsUseCase::new(world.deps.clone())
            .handle(
                &system(world.company_id),
                CheckCorrectionsRequest {
                    now: Utc::now() + TimeDelta::minutes(4),
                    until: Some(Instant::now()),
                },
            )
            .await
            .unwrap();

        assert_eq!((response.data.len(), response.failed), (0, 0));
        assert_eq!(asks(&world).0, 0);
        assert_eq!(
            letters(&world, note.id()).await[0].status,
            CorrectionStatus::Sending
        );
    }

    #[tokio::test]
    async fn a_refusal_or_a_sequence_with_another_text_settles_the_letter_as_refused() {
        for (gateway, next) in [
            (
                FakeNfeGateway::authorizing()
                    .failing_correction()
                    .answering_correction_status(SequenceStatus::Free)
                    .correcting(CorrectionReply::Refused {
                        code: "501".to_string(),
                        message: "Rejeição: Prazo superior ao permitido".to_string(),
                    }),
                1,
            ),
            (
                FakeNfeGateway::authorizing()
                    .failing_correction()
                    .answering_correction_status(SequenceStatus::TakenByAnotherText)
                    .correcting(duplicate()),
                2,
            ),
        ] {
            let (world, note) = lost(gateway).await;

            let response = check(&world, 4).await;

            assert_eq!(response.failed, 0);
            let kept = letters(&world, note.id()).await;
            assert_eq!(kept[0].status, CorrectionStatus::Rejected);
            assert!(kept[0].message.as_ref().unwrap().starts_with("Rejeição"));
            assert_eq!(
                correct(&world, note.id(), TEXT, None)
                    .await
                    .unwrap()
                    .sequence,
                next
            );
        }
    }

    #[tokio::test]
    async fn without_an_answer_the_letter_stays_sending_and_is_asked_hourly_after_six_failures() {
        let mut gateway = FakeNfeGateway::authorizing()
            .failing_correction()
            .answering_correction_status(SequenceStatus::Free)
            .correcting(duplicate());
        for _ in 0..6 {
            gateway = gateway.failing_correction_status();
        }
        let (world, note) = lost(gateway).await;
        let actions = world.invoices.actions().len();

        for _ in 0..6 {
            assert_eq!(check(&world, 4).await.failed, 1);
        }

        assert_eq!(check(&world, 30).await.failed, 0);
        assert_eq!(asks(&world).0, 6);
        assert_eq!(check(&world, 65).await.failed, 1);
        assert_eq!(asks(&world).0, 7);
        assert_eq!(
            letters(&world, note.id()).await[0].status,
            CorrectionStatus::Sending
        );
        assert_eq!(world.invoices.actions().len(), actions);
    }

    #[tokio::test]
    async fn a_letter_of_a_note_canceled_meanwhile_is_still_settled() {
        let (world, note) = lost(
            FakeNfeGateway::authorizing()
                .failing_correction()
                .answering_correction_status(SequenceStatus::Registered(registered_correction())),
        )
        .await;
        CancelInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:update"]),
                CancelInvoiceRequest {
                    id: note.id(),
                    reason: "Venda desfeita a pedido do comprador".to_string(),
                },
            )
            .await
            .unwrap();

        assert_eq!(check(&world, 4).await.data.len(), 1);
        assert_eq!(
            letters(&world, note.id()).await[0].status,
            CorrectionStatus::Registered
        );
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let world = with_gateway(FakeNfeGateway::default());

        assert!(matches!(
            CheckCorrectionsUseCase::new(world.deps.clone())
                .handle(
                    &owner(world.company_id),
                    CheckCorrectionsRequest {
                        now: Utc::now(),
                        until: None,
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
