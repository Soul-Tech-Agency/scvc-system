use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::cancel::{Authorized, authorization};
use super::issuing::{IssuingDeps, PREVIEW_CHANGED, certificate, detached, ready_profile};
use crate::application::gateways::nfe_gateway::{
    CorrectionReply, CorrectionRequest, RegisteredCorrection, gateway_error,
};
use crate::application::usecases::rule;
use crate::enterprise::entities::correction::{
    CorrectionProtocol, InvoiceCorrection, PERSONAL_FIELDS, check_correctable, check_text,
    next_sequence, not_correctable,
};
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::value_objects::correction_status::CorrectionStatus;
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::sealed_secret::CertificateSecret;

const SEND_ACTION: &str = "fiscal.invoice.correction_send";
const ACTION: &str = "fiscal.invoice.correct";
const PENDING: &str = "A carta de correção anterior ainda não teve resposta da SEFAZ. Tente de novo em alguns minutos.";

pub struct CorrectInvoiceRequest {
    pub id: Uuid,
    pub text: String,
    pub expected_sequence: i16,
}

pub struct CorrectInvoiceResponse {
    pub data: InvoiceCorrection,
}

pub struct CorrectInvoiceUseCase {
    deps: Arc<IssuingDeps>,
}

pub struct ReadyCorrection {
    pub invoice: Invoice,
    pub note: Authorized,
    pub letters: Vec<InvoiceCorrection>,
    pub correction: InvoiceCorrection,
    pub secret: CertificateSecret,
}

pub async fn prepare_correction(
    deps: &IssuingDeps,
    actor: &Actor,
    id: Uuid,
    text: &str,
    expected_sequence: Option<i16>,
) -> Result<ReadyCorrection, UseCaseError> {
    let company_id = actor.company_id();
    let now = Utc::now();
    let invoice = deps
        .invoices
        .find_by_id(company_id, id)
        .await?
        .ok_or(UseCaseError::NotFound("invoice"))?;
    let letters = deps.invoices.corrections(company_id, invoice.id()).await?;
    let correctable = check_correctable(&invoice);
    if expected_sequence
        .is_some_and(|expected| correctable.is_err() || expected != next_sequence(&letters))
    {
        return Err(UseCaseError::Conflict {
            code: "correction_preview_changed",
            message: PREVIEW_CHANGED.to_string(),
        });
    }
    correctable?;
    let text = check_text(text)?;
    let correction = InvoiceCorrection::send(&invoice, &letters, text, actor.user_id(), now)?;
    if letters
        .iter()
        .any(|letter| letter.status == CorrectionStatus::Sending)
    {
        return Err(UseCaseError::Conflict {
            code: "correction_pending",
            message: PENDING.to_string(),
        });
    }
    let note = authorization(&invoice).ok_or_else(not_correctable)?;
    let profile = ready_profile(deps, company_id, now).await?;
    let secret = certificate(deps, &profile).await?;
    Ok(ReadyCorrection {
        invoice,
        note,
        letters,
        correction,
        secret,
    })
}

pub fn sent_action(
    actor: &Actor,
    environment: NfeEnvironment,
    correction: &InvoiceCorrection,
) -> ActionPerformed {
    let protocol = correction.protocol.as_ref();
    let name = match correction.status {
        CorrectionStatus::Sending => SEND_ACTION,
        CorrectionStatus::Registered | CorrectionStatus::Rejected => ACTION,
    };
    ActionPerformed::new(actor, name, "invoice", correction.invoice_id)
        .after(json!({
            "id": correction.invoice_id,
            "correction": {
                "sequence": correction.sequence,
                "text": correction.text,
                "environment": environment.as_str(),
                "status": correction.status.as_str(),
                "code": correction.code,
                "message": correction.message,
                "protocol": protocol.map(|protocol| protocol.number.as_str()),
                "registered_at": protocol.map(|protocol| protocol.registered_at),
            },
        }))
        .personal_fields(PERSONAL_FIELDS)
}

pub async fn send_correction(
    deps: &IssuingDeps,
    secret: &CertificateSecret,
    invoice: &Invoice,
    note: &Authorized,
    correction: &InvoiceCorrection,
) -> Result<CorrectionReply, UseCaseError> {
    deps.gateway
        .correct(
            secret,
            note.environment,
            correction_request(invoice, note, correction),
        )
        .await
}

pub fn correction_request<'a>(
    invoice: &'a Invoice,
    note: &'a Authorized,
    correction: &'a InvoiceCorrection,
) -> CorrectionRequest<'a> {
    CorrectionRequest {
        issuer_document: invoice.issuer_document(),
        access_key: &note.access_key,
        protocol: &note.protocol,
        sequence: correction.sequence,
        text: &correction.text,
    }
}

pub fn register(correction: &mut InvoiceCorrection, registered: &RegisteredCorrection) {
    correction.register(
        &registered.code,
        &registered.message,
        CorrectionProtocol {
            number: registered.protocol.clone(),
            registered_at: registered.registered_at,
        },
    );
}

async fn stored(
    deps: &IssuingDeps,
    correction: &InvoiceCorrection,
) -> Result<Option<InvoiceCorrection>, UseCaseError> {
    Ok(deps
        .invoices
        .corrections(correction.company_id, correction.invoice_id)
        .await?
        .into_iter()
        .find(|letter| letter.id == correction.id))
}

pub async fn save_answer(
    deps: &IssuingDeps,
    actor: &Actor,
    environment: NfeEnvironment,
    correction: InvoiceCorrection,
    event_xml: Option<&str>,
) -> Result<InvoiceCorrection, UseCaseError> {
    let action = (correction.status != CorrectionStatus::Sending)
        .then(|| sent_action(actor, environment, &correction));
    match deps
        .invoices
        .save_correction(&correction, event_xml, action.as_ref())
        .await
    {
        Ok(()) => Ok(correction),
        Err(RepositoryError::Conflict(name)) => match stored(deps, &correction).await? {
            Some(stored) if stored.status != CorrectionStatus::Sending => Ok(stored),
            _ => Err(RepositoryError::Conflict(name).into()),
        },
        Err(error) => Err(error.into()),
    }
}

impl CorrectInvoiceUseCase {
    pub fn new(deps: Arc<IssuingDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CorrectInvoiceRequest,
    ) -> Result<CorrectInvoiceResponse, UseCaseError> {
        actor.require("invoice:update")?;
        let ready = prepare_correction(
            &self.deps,
            actor,
            request.id,
            &request.text,
            Some(request.expected_sequence),
        )
        .await?;
        let (deps, actor) = (Arc::clone(&self.deps), actor.clone());
        let data = detached(async move { register_and_send(&deps, &actor, &request, ready).await })
            .await?;
        Ok(CorrectInvoiceResponse { data })
    }
}

async fn register_and_send(
    deps: &IssuingDeps,
    actor: &Actor,
    request: &CorrectInvoiceRequest,
    ready: ReadyCorrection,
) -> Result<InvoiceCorrection, UseCaseError> {
    let ReadyCorrection {
        invoice,
        note,
        mut correction,
        secret,
        ..
    } = ready;
    let action = sent_action(actor, note.environment, &correction);
    if let Err(error) = deps
        .invoices
        .register_correction(&correction, &action)
        .await
    {
        if matches!(error, RepositoryError::Conflict(_)) {
            prepare_correction(
                deps,
                actor,
                request.id,
                &request.text,
                Some(request.expected_sequence),
            )
            .await?;
        }
        return Err(error.into());
    }
    let mut event_xml = None;
    let unanswered = match send_correction(deps, &secret, &invoice, &note, &correction).await {
        Ok(CorrectionReply::Registered(registered)) => {
            register(&mut correction, &registered);
            event_xml = Some(registered.event_xml);
            None
        }
        Ok(CorrectionReply::Refused { code, message }) => {
            correction.reject(&code, &message);
            None
        }
        Ok(CorrectionReply::Duplicate { code, message }) => {
            Some(gateway_error(format!("{code}: {message}")))
        }
        Err(error) => Some(error),
    };
    if let Some(error) = &unanswered {
        tracing::warn!(
            invoice_id = %correction.invoice_id,
            sequence = correction.sequence,
            error = %error,
            "SEFAZ did not settle the correction letter; the 5-minute check asks again"
        );
    }
    let saved = save_answer(
        deps,
        actor,
        note.environment,
        correction,
        event_xml.as_deref(),
    )
    .await?;
    match (saved.status, unanswered) {
        (CorrectionStatus::Registered, _) => Ok(saved),
        (CorrectionStatus::Sending, Some(error)) => Err(error),
        _ => Err(rule(
            "correction_rejected",
            saved.message.as_deref().unwrap_or_default(),
        )),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use chrono::TimeDelta;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::gateways::fakes::nfe_gateway::{
        Call, FakeNfeGateway, registered_correction,
    };
    use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
    use crate::application::usecases::fixtures::member;
    use crate::application::usecases::invoice::cancel::{
        CancelInvoiceRequest, CancelInvoiceUseCase,
    };
    use crate::application::usecases::invoice::correction_preview::{
        PreviewCorrectionRequest, PreviewCorrectionResponse, PreviewCorrectionUseCase,
    };
    use crate::application::usecases::invoice::issue::tests::{Options, World, ids, world};
    use crate::application::usecases::invoice::issue::{IssueInvoiceRequest, IssueInvoiceUseCase};
    use crate::enterprise::value_objects::invoice::IssueStatus;

    pub const TEXT: &str = "A transportadora correta é a Boa Viagem";

    pub async fn issued(world: &World) -> Invoice {
        IssueInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:create"]),
                IssueInvoiceRequest {
                    sale_id: world.sale_id,
                    recipient_document_id: None,
                    additional_info: None,
                    document_sha256: None,
                    vehicles: Vec::new(),
                    confirm_second_note: false,
                },
            )
            .await
            .unwrap()
            .data
    }

    pub fn with_gateway(gateway: FakeNfeGateway) -> World {
        world(ids(), |_| Options {
            gateway,
            ..Options::default()
        })
    }

    /// Without an expected sequence, sends the note's next one, as the preview answers it.
    pub async fn correct(
        world: &World,
        id: Uuid,
        text: &str,
        expected_sequence: Option<i16>,
    ) -> Result<InvoiceCorrection, UseCaseError> {
        let expected_sequence = match expected_sequence {
            Some(expected) => expected,
            None => next_sequence(&letters(world, id).await),
        };
        CorrectInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:update"]),
                CorrectInvoiceRequest {
                    id,
                    text: text.to_string(),
                    expected_sequence,
                },
            )
            .await
            .map(|response| response.data)
    }

    async fn preview(world: &World, id: Uuid) -> Result<PreviewCorrectionResponse, UseCaseError> {
        PreviewCorrectionUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:update"]),
                PreviewCorrectionRequest {
                    id,
                    text: TEXT.to_string(),
                },
            )
            .await
    }

    pub async fn letters(world: &World, id: Uuid) -> Vec<InvoiceCorrection> {
        world
            .invoices
            .corrections(world.company_id, id)
            .await
            .unwrap()
    }

    fn sent(world: &World) -> Vec<(i16, String)> {
        world
            .gateway
            .calls()
            .into_iter()
            .filter_map(|call| match call {
                Call::Correct { sequence, text, .. } => Some((sequence, text)),
                _ => None,
            })
            .collect()
    }

    pub fn code_of<T>(result: Result<T, UseCaseError>) -> String {
        match result {
            Ok(_) => "ok".to_string(),
            Err(UseCaseError::Domain(DomainError::Rule { code, .. }))
            | Err(UseCaseError::Conflict { code, .. }) => code.to_string(),
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                format!("invalid {field}")
            }
            Err(UseCaseError::Gateway { .. }) => "gateway".to_string(),
            Err(other) => format!("{other:?}"),
        }
    }

    fn letter(note: &Invoice, sequence: i16, status: CorrectionStatus) -> InvoiceCorrection {
        let mut letter =
            InvoiceCorrection::send(note, &[], TEXT.to_string(), None, Utc::now()).unwrap();
        letter.sequence = sequence;
        match status {
            CorrectionStatus::Sending => {}
            CorrectionStatus::Registered => register(&mut letter, &registered_correction()),
            CorrectionStatus::Rejected => letter.reject("501", "Rejeição"),
        }
        letter
    }

    #[tokio::test]
    async fn a_letter_is_audited_when_sent_and_when_answered_and_leaves_the_note_authorized() {
        let world = with_gateway(FakeNfeGateway::authorizing());
        let note = issued(&world).await;
        let actions = world.invoices.actions().len();

        let first = correct(&world, note.id(), &format!("  {TEXT}  "), None)
            .await
            .unwrap();
        let second = correct(&world, note.id(), "Outra carta com tudo", Some(2))
            .await
            .unwrap();

        assert_eq!((first.sequence, second.sequence), (1, 2));
        assert_eq!(first.status, CorrectionStatus::Registered);
        assert_eq!(first.protocol.unwrap().number, "141260000000088");
        assert_eq!(
            sent(&world),
            [
                (1, TEXT.to_string()),
                (2, "Outra carta com tudo".to_string())
            ]
        );
        assert_eq!(
            world.invoices.stored(note.id()).unwrap().status(),
            Some(IssueStatus::Authorized)
        );
        assert_eq!(
            world
                .invoices
                .correction_xml(world.company_id, note.id(), 1)
                .await
                .unwrap()
                .unwrap(),
            b"<procEventoNFe>carta</procEventoNFe>"
        );
        let written = world.invoices.actions().split_off(actions);
        assert_eq!(
            written
                .iter()
                .map(|action| action.action.as_str())
                .collect::<Vec<_>>(),
            [
                "fiscal.invoice.correction_send",
                "fiscal.invoice.correct",
                "fiscal.invoice.correction_send",
                "fiscal.invoice.correct",
            ]
        );
        let sending = written[0].after.as_ref().unwrap();
        assert_eq!(sending["correction"]["status"], "sending");
        assert_eq!(
            sending.pointer(PERSONAL_FIELDS[0]).unwrap().as_str(),
            Some(TEXT)
        );
        let written = &written[1..];
        assert_eq!(written[0].entity_id, note.id());
        let after = written[0].after.clone().unwrap();
        assert_eq!(
            after.pointer(PERSONAL_FIELDS[0]).unwrap().as_str(),
            Some(TEXT)
        );
        assert_eq!(after["correction"]["status"], "registered");
        assert_eq!(after["correction"]["environment"], "homologation");
    }

    #[tokio::test]
    async fn a_refusal_before_sending_sends_and_audits_nothing() {
        let world = with_gateway(FakeNfeGateway::authorizing());
        let note = issued(&world).await;
        let actions = world.invoices.actions().len();

        assert_eq!(
            code_of(correct(&world, note.id(), "curto", None).await),
            "invalid text"
        );
        assert!(matches!(
            correct(&world, Uuid::now_v7(), TEXT, None).await,
            Err(UseCaseError::NotFound("invoice"))
        ));
        assert_eq!(
            code_of(correct(&world, note.id(), TEXT, Some(3)).await),
            "correction_preview_changed"
        );
        assert!(matches!(
            CorrectInvoiceUseCase::new(world.deps.clone())
                .handle(
                    &member(world.company_id, &["invoice:read", "invoice:create"]),
                    CorrectInvoiceRequest {
                        id: note.id(),
                        text: TEXT.to_string(),
                        expected_sequence: 1,
                    },
                )
                .await,
            Err(UseCaseError::Forbidden("invoice:update"))
        ));
        assert!(sent(&world).is_empty());
        assert!(letters(&world, note.id()).await.is_empty());
        assert_eq!(world.invoices.actions().len(), actions);
    }

    #[tokio::test]
    async fn only_an_authorized_note_without_an_unanswered_cancellation_is_corrected() {
        let world = with_gateway(FakeNfeGateway::authorizing().failing_cancellation());
        let note = issued(&world).await;
        let cancel = async || {
            CancelInvoiceUseCase::new(world.deps.clone())
                .handle(
                    &member(world.company_id, &["invoice:update"]),
                    CancelInvoiceRequest {
                        id: note.id(),
                        reason: "Venda desfeita a pedido do comprador".to_string(),
                    },
                )
                .await
        };

        assert!(cancel().await.is_err());
        assert_eq!(
            code_of(correct(&world, note.id(), TEXT, None).await),
            "correction_preview_changed"
        );
        assert_eq!(
            code_of(preview(&world, note.id()).await),
            "invoice_not_correctable"
        );
        crate::application::usecases::invoice::cancel::tests::age_mark(&world, note.id()).await;
        cancel().await.unwrap();
        assert_eq!(
            code_of(correct(&world, note.id(), "curto", None).await),
            "correction_preview_changed"
        );
        assert_eq!(
            code_of(preview(&world, note.id()).await),
            "invoice_not_correctable"
        );
        assert!(sent(&world).is_empty());
    }

    #[tokio::test]
    async fn the_twentieth_number_is_the_last_one_and_a_refusal_does_not_take_it() {
        let world = with_gateway(FakeNfeGateway::authorizing());
        let note = issued(&world).await;
        for (sequence, status) in [
            (19, CorrectionStatus::Registered),
            (20, CorrectionStatus::Rejected),
        ] {
            world
                .invoices
                .put_correction(letter(&note, sequence, status));
        }

        assert_eq!(
            correct(&world, note.id(), TEXT, None)
                .await
                .unwrap()
                .sequence,
            20
        );
        assert_eq!(
            code_of(correct(&world, note.id(), TEXT, None).await),
            "correction_limit_reached"
        );
        assert_eq!(sent(&world).len(), 1);
    }

    #[tokio::test]
    async fn a_refusal_of_sefaz_keeps_the_letter_in_force_and_frees_the_number() {
        let world = with_gateway(
            FakeNfeGateway::authorizing()
                .correcting(CorrectionReply::Registered(registered_correction()))
                .correcting(CorrectionReply::Refused {
                    code: "501".to_string(),
                    message: "Rejeição: Prazo superior ao permitido".to_string(),
                }),
        );
        let note = issued(&world).await;
        correct(&world, note.id(), TEXT, None).await.unwrap();

        let refused = correct(&world, note.id(), TEXT, None).await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Rule { code: "correction_rejected", message }))
                if message == "Rejeição: Prazo superior ao permitido"
        ));
        let kept = letters(&world, note.id()).await;
        assert_eq!(kept[0].status, CorrectionStatus::Rejected);
        assert_eq!(kept[0].code.as_deref(), Some("501"));
        assert_eq!(
            crate::enterprise::entities::correction::in_force(&kept)
                .unwrap()
                .sequence,
            1
        );
        assert_eq!(
            correct(&world, note.id(), TEXT, None)
                .await
                .unwrap()
                .sequence,
            2
        );
        assert_eq!(letters(&world, note.id()).await.len(), 3);
    }

    #[tokio::test]
    async fn a_letter_without_an_answer_stays_sending_audited_and_blocks_the_next_one() {
        for gateway in [
            FakeNfeGateway::authorizing().failing_correction(),
            FakeNfeGateway::authorizing().correcting(CorrectionReply::Duplicate {
                code: "573".to_string(),
                message: "Rejeição: Duplicidade de Evento".to_string(),
            }),
        ] {
            let world = with_gateway(gateway);
            let note = issued(&world).await;
            let actions = world.invoices.actions().len();

            assert_eq!(
                code_of(correct(&world, note.id(), TEXT, None).await),
                "gateway"
            );
            assert_eq!(
                letters(&world, note.id()).await[0].status,
                CorrectionStatus::Sending
            );
            let written = world.invoices.actions().split_off(actions);
            assert_eq!(written.len(), 1);
            assert_eq!(written[0].action, "fiscal.invoice.correction_send");
            assert_eq!(
                std::mem::discriminant(&written[0].actor),
                std::mem::discriminant(
                    member(world.company_id, &["invoice:update"])
                        .caller()
                        .kind()
                )
            );
            assert_eq!(
                written[0].after.as_ref().unwrap()["correction"]["status"],
                "sending"
            );
            assert_eq!(
                code_of(correct(&world, note.id(), TEXT, Some(2)).await),
                "correction_pending"
            );
            assert_eq!(sent(&world).len(), 1);
        }
    }

    #[tokio::test]
    async fn two_letters_at_once_send_only_one() {
        let world = Arc::new(with_gateway(FakeNfeGateway::authorizing()));
        let note = issued(&world).await;
        let hold = world.gateway.hold_next_correction();
        let first = tokio::spawn({
            let (world, id) = (world.clone(), note.id());
            async move { correct(&world, id, TEXT, None).await }
        });
        hold.asked().await;

        let second = correct(&world, note.id(), TEXT, None).await;
        hold.answer();

        assert_eq!(code_of(second), "correction_pending");
        assert!(first.await.unwrap().is_ok());
        assert_eq!(sent(&world).len(), 1);
    }

    #[tokio::test]
    async fn the_answer_is_saved_even_when_the_request_is_gone() {
        let world = Arc::new(with_gateway(FakeNfeGateway::authorizing()));
        let note = issued(&world).await;
        let hold = world.gateway.hold_next_correction();
        let request = tokio::spawn({
            let (world, id) = (world.clone(), note.id());
            async move { correct(&world, id, TEXT, None).await }
        });
        hold.asked().await;
        request.abort();
        hold.answer();

        for _ in 0..100 {
            if letters(&world, note.id()).await[0].status == CorrectionStatus::Registered {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        panic!("the answer was lost");
    }

    #[tokio::test]
    async fn an_answer_the_check_already_saved_is_the_one_returned() {
        let world = Arc::new(with_gateway(
            FakeNfeGateway::authorizing().failing_correction(),
        ));
        let note = issued(&world).await;
        let hold = world.gateway.hold_next_correction();
        let request = tokio::spawn({
            let (world, id) = (world.clone(), note.id());
            async move { correct(&world, id, TEXT, None).await }
        });
        hold.asked().await;
        let mut settled = letters(&world, note.id()).await.remove(0);
        settled.sent_at -= TimeDelta::minutes(5);
        register(&mut settled, &registered_correction());
        world
            .invoices
            .save_correction(&settled, Some("<procEventoNFe/>"), None)
            .await
            .unwrap();
        hold.answer();

        assert_eq!(
            request.await.unwrap().unwrap().status,
            CorrectionStatus::Registered
        );
    }
}
