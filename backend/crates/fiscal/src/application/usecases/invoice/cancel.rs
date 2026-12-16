use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::invoice_json;
use super::issuing::{IssuingDeps, certificate, changed_action, detached, ready_profile};
use crate::application::gateways::nfe_gateway::{
    CancelRequest, CancellationStatus, RegisteredCancellation, SERVICE,
};
use crate::application::repositories::traits::invoice_repository::NewFile;
use crate::application::usecases::rule;
use crate::enterprise::entities::invoice::{Cancellation, Invoice, SefazAnswer};
use crate::enterprise::value_objects::access_key::AccessKey;
use crate::enterprise::value_objects::invoice::{FileKind, IssueStatus, SefazStep};
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::sealed_secret::CertificateSecret;

const ACTION: &str = "fiscal.invoice.cancel";
pub const CANCEL_STATUS_UNKNOWN: &str = "cancel_status_unknown";
pub const CANCEL_STATUS_UNKNOWN_MESSAGE: &str = "Não foi possível confirmar com a SEFAZ se o cancelamento anterior foi registrado. Tente de novo em alguns minutos.";

pub struct CancelInvoiceRequest {
    pub id: Uuid,
    pub reason: String,
}

pub struct CancelInvoiceResponse {
    pub data: Invoice,
}

pub struct CancelInvoiceUseCase {
    deps: Arc<IssuingDeps>,
}

fn not_authorized() -> UseCaseError {
    rule(
        "invoice_not_authorized",
        "Só uma nota autorizada pela SEFAZ pode ser cancelada.",
    )
}

pub fn status_unknown() -> UseCaseError {
    UseCaseError::Gateway {
        service: SERVICE,
        source: CANCEL_STATUS_UNKNOWN.into(),
    }
}

pub fn is_status_unknown(error: &UseCaseError) -> bool {
    matches!(
        error,
        UseCaseError::Gateway { service, source }
            if *service == SERVICE && source.to_string() == CANCEL_STATUS_UNKNOWN
    )
}

pub struct Authorized {
    pub environment: NfeEnvironment,
    pub access_key: AccessKey,
    pub protocol: String,
}

pub fn authorized_note(invoice: &Invoice) -> Result<Authorized, UseCaseError> {
    let Some(issue) = invoice.issue() else {
        return Err(not_authorized());
    };
    if issue.status != IssueStatus::Authorized {
        return Err(not_authorized());
    }
    let protocol = issue
        .answers
        .iter()
        .rev()
        .find(|answer| answer.result == IssueStatus::Authorized)
        .and_then(|answer| answer.reference.clone())
        .ok_or_else(not_authorized)?;
    let access_key = invoice.access_key().cloned().ok_or_else(not_authorized)?;
    Ok(Authorized {
        environment: issue.environment,
        access_key,
        protocol,
    })
}

pub async fn cancellation_status(
    deps: &IssuingDeps,
    secret: &CertificateSecret,
    note: &Authorized,
) -> Result<CancellationStatus, UseCaseError> {
    deps.gateway
        .cancellation_status(secret, note.environment, &note.access_key, &note.protocol)
        .await
        .map_err(|error| {
            tracing::warn!(
                error = %error,
                "SEFAZ did not say whether the unanswered cancellation was registered"
            );
            status_unknown()
        })
}

pub async fn save_registered(
    deps: &IssuingDeps,
    actor: &Actor,
    action_name: &str,
    mut invoice: Invoice,
    registered: RegisteredCancellation,
) -> Result<Invoice, UseCaseError> {
    let mark = invoice
        .unanswered_cancellation()
        .cloned()
        .ok_or_else(not_authorized)?;
    let before = invoice_json(&invoice);
    invoice.record_answer(SefazAnswer {
        step: SefazStep::Cancellation,
        result: IssueStatus::Canceled,
        code: registered.code,
        message: registered.message,
        reference: Some(registered.protocol.clone()),
        answered_at: Utc::now(),
    })?;
    invoice.cancel(Cancellation::new(
        &mark.reason,
        &registered.protocol,
        registered.registered_at,
    )?)?;
    let action = changed_action(actor, action_name, before, &invoice);
    deps.invoices
        .save_with_mark(
            &invoice,
            Some(IssueStatus::Authorized),
            Some(mark.sent_at),
            &[NewFile {
                kind: FileKind::CancellationXml,
                bytes: registered.event_xml.into_bytes(),
            }],
            &action,
        )
        .await?;
    Ok(invoice)
}

pub async fn clear_mark(
    deps: &IssuingDeps,
    actor: &Actor,
    action_name: &str,
    mut invoice: Invoice,
) -> Result<Invoice, UseCaseError> {
    let marked_at = invoice.unanswered_cancellation().map(|mark| mark.sent_at);
    let before = invoice_json(&invoice);
    invoice.clear_unanswered_cancellation()?;
    let action = changed_action(actor, action_name, before, &invoice);
    deps.invoices
        .save_with_mark(
            &invoice,
            Some(IssueStatus::Authorized),
            marked_at,
            &[],
            &action,
        )
        .await?;
    Ok(invoice)
}

impl CancelInvoiceUseCase {
    pub fn new(deps: Arc<IssuingDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CancelInvoiceRequest,
    ) -> Result<CancelInvoiceResponse, UseCaseError> {
        actor.require("invoice:update")?;
        let reason = Cancellation::check_reason(&request.reason)?;
        let deps = self.deps.as_ref();

        let invoice = deps
            .invoices
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("invoice"))?;
        let note = authorized_note(&invoice)?;
        let profile = ready_profile(deps, actor.company_id(), Utc::now()).await?;
        let secret = certificate(deps, &profile).await?;

        let (deps, actor) = (Arc::clone(&self.deps), actor.clone());
        let data =
            detached(async move { cancel(&deps, &actor, invoice, &note, &secret, &reason).await })
                .await?;
        Ok(CancelInvoiceResponse { data })
    }
}

async fn cancel(
    deps: &IssuingDeps,
    actor: &Actor,
    mut invoice: Invoice,
    note: &Authorized,
    secret: &CertificateSecret,
    reason: &str,
) -> Result<Invoice, UseCaseError> {
    let marked_at = invoice.unanswered_cancellation().map(|mark| mark.sent_at);
    let previous = invoice.status();
    let before = invoice_json(&invoice);
    if marked_at.is_some() {
        match cancellation_status(deps, secret, note).await? {
            CancellationStatus::Registered(registered) => {
                return save_registered(deps, actor, ACTION, invoice, registered).await;
            }
            CancellationStatus::NotCanceled => invoice.clear_unanswered_cancellation()?,
        }
    }

    let sent_at = Utc::now();
    let reply = match deps
        .gateway
        .cancel(
            secret,
            note.environment,
            CancelRequest {
                issuer_document: invoice.issuer_document(),
                access_key: &note.access_key,
                protocol: &note.protocol,
                reason,
            },
        )
        .await
    {
        Ok(reply) => reply,
        Err(error @ UseCaseError::Gateway { .. }) => {
            tracing::warn!(
                invoice_id = %invoice.id(),
                error = %error,
                "SEFAZ did not answer the cancellation; the note keeps the mark"
            );
            invoice.mark_cancellation_unanswered(reason, sent_at)?;
            let action = changed_action(actor, ACTION, before, &invoice);
            deps.invoices
                .save_with_mark(&invoice, previous, marked_at, &[], &action)
                .await?;
            return Err(error);
        }
        Err(error) => return Err(error),
    };

    invoice.record_answer(SefazAnswer {
        step: SefazStep::Cancellation,
        result: if reply.accepted {
            IssueStatus::Canceled
        } else {
            IssueStatus::Rejected
        },
        code: reply.code.clone(),
        message: reply.message.clone(),
        reference: reply.protocol.clone(),
        answered_at: reply.answered_at,
    })?;
    let mut files = Vec::new();
    if reply.accepted {
        invoice.cancel(Cancellation::new(
            reason,
            reply.protocol.as_deref().unwrap_or_default(),
            reply.answered_at,
        )?)?;
        if let Some(xml) = reply.event_xml {
            files.push(NewFile {
                kind: FileKind::CancellationXml,
                bytes: xml.into_bytes(),
            });
        }
    }
    let action = changed_action(actor, ACTION, before, &invoice);
    deps.invoices
        .save_with_mark(&invoice, previous, marked_at, &files, &action)
        .await?;

    if !reply.accepted {
        return Err(rule("cancel_rejected", &reply.message));
    }
    Ok(invoice)
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::events::ActionPerformed;
    use shared_kernel::{DomainError, RepositoryError};

    use super::*;
    use crate::application::gateways::fakes::nfe_gateway::{
        Call, FakeNfeGateway, registered_cancellation,
    };
    use crate::application::gateways::nfe_gateway::{CancelReply, CancellationStatus};
    use crate::application::repositories::traits::fiscal_profile_repository::FiscalProfileRepository;
    use crate::application::usecases::fixtures::{certificate, member, owner, system};
    use crate::application::usecases::invoice::issue::tests::{
        Options, World, calls_of, dropped_after, ids, quiesce, settled, world,
    };
    use crate::application::usecases::invoice::issue::{IssueInvoiceRequest, IssueInvoiceUseCase};

    const REASON: &str = "Venda desfeita a pedido do comprador";

    async fn issue(world: &World) -> Invoice {
        IssueInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:create"]),
                IssueInvoiceRequest {
                    sale_id: world.sale_id,
                    additional_info: None,
                    document_sha256: None,
                },
            )
            .await
            .unwrap()
            .data
    }

    fn cancel(id: Uuid, reason: &str) -> CancelInvoiceRequest {
        CancelInvoiceRequest {
            id,
            reason: reason.to_string(),
        }
    }

    #[tokio::test]
    async fn cancels_an_authorized_note_keeping_the_event_xml() {
        let world = world(ids(), |_| Options::default());
        let note = issue(&world).await;

        let canceled = CancelInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:update"]),
                cancel(note.id(), REASON),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(canceled.status(), Some(IssueStatus::Canceled));
        let issue = canceled.issue().unwrap();
        assert_eq!(issue.cancellation.as_ref().unwrap().reason(), REASON);
        assert_eq!(issue.answers.last().unwrap().step, SefazStep::Cancellation);
        assert!(
            world
                .invoices
                .file_kinds(note.id())
                .contains(&FileKind::CancellationXml)
        );
        assert!(world.gateway.calls().contains(&Call::Cancel {
            reason: REASON.to_string()
        }));
    }

    #[tokio::test]
    async fn a_cancellation_whose_caller_went_away_is_still_saved_with_its_event_xml_and_audit() {
        let world = world(ids(), |_| Options::default());
        let note = issue(&world).await;
        let hold = world.gateway.hold_next_cancellation();
        let usecase = CancelInvoiceUseCase::new(world.deps.clone());
        let actor = member(world.company_id, &["invoice:update"]);

        tokio::select! {
            _ = usecase.handle(&actor, cancel(note.id(), REASON)) => {
                panic!("the cancellation ended before SEFAZ answered")
            }
            () = hold.asked() => {}
        }
        hold.answer();

        let canceled = settled(&world, note.id(), IssueStatus::Canceled).await;
        assert_eq!(
            canceled
                .issue()
                .unwrap()
                .cancellation
                .as_ref()
                .unwrap()
                .reason(),
            REASON
        );
        assert!(
            world
                .invoices
                .file_kinds(note.id())
                .contains(&FileKind::CancellationXml)
        );
        let actions = world.invoices.actions();
        let action = actions.last().unwrap();
        assert_eq!(action.action, "fiscal.invoice.cancel");
        assert_eq!(
            action.after.as_ref().unwrap()["issue"]["status"],
            "canceled"
        );
    }

    fn refusal() -> CancelReply {
        CancelReply {
            accepted: false,
            code: "501".to_string(),
            message: "Rejeição: Prazo de cancelamento superior ao previsto na Legislação"
                .to_string(),
            protocol: None,
            answered_at: Utc::now(),
            event_xml: None,
        }
    }

    fn cancel_calls(world: &World) -> usize {
        calls_of(world, |call| matches!(call, Call::Cancel { .. }))
    }

    #[tokio::test]
    async fn a_cancellation_dropped_at_any_step_is_still_saved_whole() {
        for steps in 1..=6 {
            let world = world(ids(), |_| Options {
                gateway: FakeNfeGateway::authorizing().yielding(),
                ..Options::default()
            });
            let note = issue(&world).await;
            let usecase = CancelInvoiceUseCase::new(world.deps.clone());
            let actor = member(world.company_id, &["invoice:update"]);

            dropped_after(steps, usecase.handle(&actor, cancel(note.id(), REASON))).await;
            quiesce().await;

            let stored = world.invoices.stored(note.id()).unwrap();
            assert_eq!(
                stored.status(),
                Some(IssueStatus::Canceled),
                "dropped after {steps} steps"
            );
            assert_eq!(stored.issue().unwrap().answers.len(), 2);
            assert!(
                world
                    .invoices
                    .file_kinds(note.id())
                    .contains(&FileKind::CancellationXml)
            );
            assert_eq!(world.invoices.actions().len(), 4);
            assert_eq!(cancel_calls(&world), 1);
        }
    }

    #[tokio::test]
    async fn a_refusal_whose_caller_went_away_is_still_saved_as_an_answer() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing().canceling(refusal()),
            ..Options::default()
        });
        let note = issue(&world).await;
        let hold = world.gateway.hold_next_cancellation();
        let usecase = CancelInvoiceUseCase::new(world.deps.clone());
        let actor = member(world.company_id, &["invoice:update"]);

        tokio::select! {
            _ = usecase.handle(&actor, cancel(note.id(), REASON)) => {
                panic!("the cancellation ended before SEFAZ answered")
            }
            () = hold.asked() => {}
        }
        hold.answer();
        quiesce().await;

        let stored = world.invoices.stored(note.id()).unwrap();
        assert_eq!(stored.status(), Some(IssueStatus::Authorized));
        let answers = &stored.issue().unwrap().answers;
        assert_eq!(answers.len(), 2);
        assert_eq!(answers[1].step, SefazStep::Cancellation);
        assert_eq!(answers[1].code, "501");
        assert!(stored.issue().unwrap().cancellation.is_none());
        assert!(
            !world
                .invoices
                .file_kinds(note.id())
                .contains(&FileKind::CancellationXml)
        );
        let actions = world.invoices.actions();
        let action = actions.last().unwrap();
        assert_eq!(action.action, "fiscal.invoice.cancel");
        assert_eq!(
            action.after.as_ref().unwrap()["issue"]["status"],
            "authorized"
        );
    }

    #[tokio::test]
    async fn a_note_still_being_sent_cannot_be_canceled_and_sefaz_is_not_asked() {
        let world = world(ids(), |_| Options::default());
        let hold = world.gateway.hold_next_transmission();
        let issuing = IssueInvoiceUseCase::new(world.deps.clone());
        let creator = member(world.company_id, &["invoice:create"]);
        tokio::select! {
            _ = issuing.handle(&creator, IssueInvoiceRequest {
                sale_id: world.sale_id,
                additional_info: None,
                document_sha256: None,
            }) => panic!("the issue ended before SEFAZ answered"),
            () = hold.asked() => {}
        }
        let id = world.invoices.all()[0].id();

        let result = CancelInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:update"]),
                cancel(id, REASON),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "invoice_not_authorized",
                ..
            }))
        ));
        assert_eq!(cancel_calls(&world), 0);
        hold.answer();
        settled(&world, id, IssueStatus::Authorized).await;
        assert_eq!(cancel_calls(&world), 0);
    }

    #[tokio::test]
    async fn a_second_cancellation_while_the_first_is_with_sefaz_saves_nothing_more() {
        const SECOND: &str = "Outro motivo informado depois";
        let world = world(ids(), |_| Options::default());
        let note = issue(&world).await;
        let hold = world.gateway.hold_next_cancellation();
        let usecase = CancelInvoiceUseCase::new(world.deps.clone());
        let actor = member(world.company_id, &["invoice:update"]);

        let (first, second) =
            tokio::join!(usecase.handle(&actor, cancel(note.id(), REASON)), async {
                hold.asked().await;
                let second = usecase.handle(&actor, cancel(note.id(), SECOND)).await;
                hold.answer();
                second
            });

        assert!(matches!(
            first,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert_eq!(second.unwrap().data.status(), Some(IssueStatus::Canceled));
        let stored = world.invoices.stored(note.id()).unwrap();
        let issue = stored.issue().unwrap();
        assert_eq!(issue.cancellation.as_ref().unwrap().reason(), SECOND);
        assert_eq!(issue.answers.len(), 2);
        let cancels = world
            .invoices
            .actions()
            .iter()
            .filter(|action| action.action == "fiscal.invoice.cancel")
            .count();
        assert_eq!(cancels, 1);
    }

    #[tokio::test]
    async fn a_refused_cancellation_can_be_asked_again() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing().canceling(refusal()),
            ..Options::default()
        });
        let note = issue(&world).await;
        let usecase = CancelInvoiceUseCase::new(world.deps.clone());
        let actor = member(world.company_id, &["invoice:update"]);

        let first = usecase.handle(&actor, cancel(note.id(), REASON)).await;
        let second = usecase.handle(&actor, cancel(note.id(), REASON)).await;

        assert!(matches!(
            first,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "cancel_rejected",
                ..
            }))
        ));
        assert!(matches!(
            second,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "cancel_rejected",
                ..
            }))
        ));
        assert_eq!(cancel_calls(&world), 2);
        let stored = world.invoices.stored(note.id()).unwrap();
        assert_eq!(stored.status(), Some(IssueStatus::Authorized));
    }

    #[tokio::test]
    async fn a_refusal_keeps_the_note_authorized_with_the_answer_and_says_why() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing().canceling(CancelReply {
                accepted: false,
                code: "501".to_string(),
                message: "Rejeição: Prazo de cancelamento superior ao previsto na Legislação"
                    .to_string(),
                protocol: None,
                answered_at: Utc::now(),
                event_xml: None,
            }),
            ..Options::default()
        });
        let note = issue(&world).await;

        match CancelInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:update"]),
                cancel(note.id(), REASON),
            )
            .await
        {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "cancel_rejected");
                assert!(message.contains("Prazo de cancelamento"));
            }
            other => panic!("expected cancel_rejected, got {:?}", other.err()),
        }
        let stored = world.invoices.stored(note.id()).unwrap();
        assert_eq!(stored.status(), Some(IssueStatus::Authorized));
        assert_eq!(stored.issue().unwrap().answers.len(), 2);
    }

    #[tokio::test]
    async fn an_accepted_cancellation_audits_the_note_before_and_after() {
        let world = world(ids(), |_| Options::default());
        let note = issue(&world).await;

        CancelInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:update"]),
                cancel(note.id(), REASON),
            )
            .await
            .unwrap();

        let actions = world.invoices.actions();
        let action = actions.last().unwrap();
        assert_eq!(action.action, "fiscal.invoice.cancel");
        assert_eq!(
            action.before.as_ref().unwrap()["issue"]["status"],
            "authorized"
        );
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["issue"]["status"], "canceled");
        assert_eq!(after["issue"]["cancellation"]["reason"], REASON);
        assert!(!after.to_string().contains("sealed"));
    }

    #[tokio::test]
    async fn needs_a_valid_certificate_and_asks_sefaz_nothing_without_one() {
        let world = world(ids(), |_| Options::default());
        let note = issue(&world).await;
        let mut expired = world.profiles.stored(world.company_id).unwrap();
        expired.set_certificate(certificate(-1));
        FiscalProfileRepository::save(
            world.profiles.as_ref(),
            &expired,
            &ActionPerformed::new(
                &owner(world.company_id),
                "fiscal.profile.set_certificate",
                "fiscal_profile",
                world.company_id,
            ),
        )
        .await
        .unwrap();

        let result = CancelInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:update"]),
                cancel(note.id(), REASON),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "fiscal_profile_incomplete",
                ..
            }))
        ));
        assert!(
            world
                .gateway
                .calls()
                .iter()
                .all(|call| !matches!(call, Call::Cancel { .. }))
        );
        assert_eq!(
            world.invoices.stored(note.id()).unwrap().status(),
            Some(IssueStatus::Authorized)
        );
    }

    #[tokio::test]
    async fn a_note_of_another_company_is_not_found_and_sefaz_is_not_asked() {
        let world = world(ids(), |_| Options::default());
        let note = issue(&world).await;

        let result = CancelInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(Uuid::now_v7(), &["invoice:update"]),
                cancel(note.id(), REASON),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("invoice"))));
        assert!(
            world
                .gateway
                .calls()
                .iter()
                .all(|call| !matches!(call, Call::Cancel { .. }))
        );
    }

    #[tokio::test]
    async fn a_received_note_is_not_canceled_here() {
        let company_id = Uuid::now_v7();
        let world = world(
            (company_id, Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()),
            |_| {
                Options {
                invoices: crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository::with(vec![
                    crate::application::usecases::fixtures::received(company_id, None),
                ]),
                ..Options::default()
            }
            },
        );
        let received = world.invoices.all()[0].id();

        assert!(matches!(
            CancelInvoiceUseCase::new(world.deps.clone())
                .handle(
                    &member(company_id, &["invoice:update"]),
                    cancel(received, REASON)
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "invoice_not_authorized",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn refuses_a_short_reason_a_note_not_authorized_and_a_member_without_update() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default().failing_transmission(),
            ..Options::default()
        });
        let processing = issue(&world).await;
        let usecase = CancelInvoiceUseCase::new(world.deps.clone());
        let actor = member(world.company_id, &["invoice:update"]);

        assert!(matches!(
            usecase
                .handle(&actor, cancel(processing.id(), "curto"))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "reason",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&actor, cancel(processing.id(), REASON))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "invoice_not_authorized",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &member(world.company_id, &["invoice:create"]),
                    cancel(processing.id(), REASON)
                )
                .await,
            Err(UseCaseError::Forbidden("invoice:update"))
        ));
    }

    const SECOND: &str = "Outro motivo informado depois";

    async fn lose_the_answer(world: &World) -> Invoice {
        let note = issue(world).await;
        let lost = CancelInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:update"]),
                cancel(note.id(), REASON),
            )
            .await;
        assert!(matches!(lost, Err(UseCaseError::Gateway { .. })));
        world.invoices.stored(note.id()).unwrap()
    }

    fn status_queries(world: &World) -> usize {
        calls_of(world, |call| {
            matches!(call, Call::CancellationStatus { .. })
        })
    }

    #[tokio::test]
    async fn a_cancellation_whose_answer_was_lost_marks_the_note_and_keeps_it_authorized() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing().failing_cancellation(),
            ..Options::default()
        });

        let stored = lose_the_answer(&world).await;

        assert_eq!(stored.status(), Some(IssueStatus::Authorized));
        assert_eq!(stored.unanswered_cancellation().unwrap().reason, REASON);
        assert!(stored.issue().unwrap().cancellation.is_none());
        assert!(
            !world
                .invoices
                .file_kinds(stored.id())
                .contains(&FileKind::CancellationXml)
        );
        let actions = world.invoices.actions();
        let action = actions.last().unwrap();
        assert_eq!(action.action, "fiscal.invoice.cancel");
        let after = &action.after.as_ref().unwrap()["issue"];
        assert_eq!(after["status"], "authorized");
        assert_eq!(after["unanswered_cancellation"]["reason"], REASON);
    }

    #[tokio::test]
    async fn a_note_without_the_mark_is_canceled_without_asking_sefaz_first() {
        let world = world(ids(), |_| Options::default());
        let note = issue(&world).await;

        CancelInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:update"]),
                cancel(note.id(), REASON),
            )
            .await
            .unwrap();

        assert_eq!(status_queries(&world), 0);
        assert_eq!(cancel_calls(&world), 1);
    }

    #[tokio::test]
    async fn a_cancellation_sefaz_registered_is_saved_canceled_and_not_sent_again() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing()
                .failing_cancellation()
                .answering_cancellation_status(registered_cancellation()),
            ..Options::default()
        });
        let note = lose_the_answer(&world).await;

        let canceled = CancelInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:update"]),
                cancel(note.id(), SECOND),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(canceled.status(), Some(IssueStatus::Canceled));
        let stored = world.invoices.stored(note.id()).unwrap();
        assert_eq!(stored, canceled);
        let cancellation = stored.issue().unwrap().cancellation.clone().unwrap();
        assert_eq!(cancellation.protocol(), "135260000000077");
        assert_eq!(cancellation.reason(), REASON);
        assert!(stored.unanswered_cancellation().is_none());
        assert!(
            world
                .invoices
                .file_kinds(note.id())
                .contains(&FileKind::CancellationXml)
        );
        assert_eq!(cancel_calls(&world), 1);
        assert!(world.gateway.calls().contains(&Call::CancellationStatus {
            protocol: "141260000000001".to_string()
        }));
        let actions = world.invoices.actions();
        let action = actions.last().unwrap();
        assert_eq!(action.action, "fiscal.invoice.cancel");
        let after = &action.after.as_ref().unwrap()["issue"];
        assert_eq!(after["status"], "canceled");
        assert!(after["unanswered_cancellation"].is_null());
    }

    #[tokio::test]
    async fn a_note_sefaz_shows_authorized_without_the_cancellation_loses_the_mark_and_is_canceled()
    {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing()
                .failing_cancellation()
                .answering_cancellation_status(CancellationStatus::NotCanceled),
            ..Options::default()
        });
        let note = lose_the_answer(&world).await;

        let canceled = CancelInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:update"]),
                cancel(note.id(), SECOND),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(canceled.status(), Some(IssueStatus::Canceled));
        let stored = world.invoices.stored(note.id()).unwrap();
        assert_eq!(
            stored
                .issue()
                .unwrap()
                .cancellation
                .as_ref()
                .unwrap()
                .reason(),
            SECOND
        );
        assert!(stored.unanswered_cancellation().is_none());
        assert_eq!(status_queries(&world), 1);
        assert_eq!(cancel_calls(&world), 2);
    }

    #[tokio::test]
    async fn a_note_sefaz_shows_authorized_is_marked_again_when_the_new_answer_is_lost_too() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing()
                .failing_cancellation()
                .failing_cancellation(),
            ..Options::default()
        });
        let note = lose_the_answer(&world).await;

        let again = CancelInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:update"]),
                cancel(note.id(), SECOND),
            )
            .await;

        assert!(matches!(again, Err(UseCaseError::Gateway { .. })));
        let stored = world.invoices.stored(note.id()).unwrap();
        assert_eq!(stored.status(), Some(IssueStatus::Authorized));
        assert_eq!(stored.unanswered_cancellation().unwrap().reason, SECOND);
        assert_eq!(cancel_calls(&world), 2);
    }

    #[tokio::test]
    async fn when_sefaz_cannot_say_nothing_is_sent_and_the_note_keeps_the_mark() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing()
                .failing_cancellation()
                .failing_cancellation_status(),
            ..Options::default()
        });
        let note = lose_the_answer(&world).await;
        let actions = world.invoices.actions().len();

        let result = CancelInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:update"]),
                cancel(note.id(), SECOND),
            )
            .await;

        let error = result.err().unwrap();
        assert!(is_status_unknown(&error));
        assert_eq!(cancel_calls(&world), 1);
        assert_eq!(world.invoices.stored(note.id()).unwrap(), note);
        assert_eq!(world.invoices.actions().len(), actions);
    }

    async fn user_cancels_while_the_check_settles(
        world: &World,
        note_id: Uuid,
        hold: &Arc<crate::application::gateways::fakes::nfe_gateway::Hold>,
    ) {
        use crate::application::usecases::invoice::check_processing::{
            CheckProcessingInvoicesRequest, CheckProcessingInvoicesUseCase,
        };
        let usecase = CancelInvoiceUseCase::new(world.deps.clone());
        let actor = member(world.company_id, &["invoice:update"]);
        tokio::select! {
            _ = usecase.handle(&actor, cancel(note_id, REASON)) => {
                panic!("the cancellation ended before SEFAZ answered")
            }
            () = hold.asked() => {}
        }
        let checked = CheckProcessingInvoicesUseCase::new(world.deps.clone())
            .handle(
                &system(world.company_id),
                CheckProcessingInvoicesRequest { now: Utc::now() },
            )
            .await
            .unwrap();
        assert_eq!(checked.failed, 0);
        hold.answer();
    }

    #[tokio::test]
    async fn a_check_clearing_the_mark_while_the_user_cancels_does_not_lose_the_accepted_cancellation()
     {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing().failing_cancellation(),
            ..Options::default()
        });
        let note = issue(&world).await;
        let lost = CancelInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:update"]),
                cancel(note.id(), REASON),
            )
            .await;
        assert!(matches!(lost, Err(UseCaseError::Gateway { .. })));
        let hold = world.gateway.hold_next_cancellation();

        user_cancels_while_the_check_settles(&world, note.id(), &hold).await;

        quiesce().await;
        let stored = world.invoices.stored(note.id()).unwrap();
        assert!(
            stored.status() == Some(IssueStatus::Canceled)
                || stored.unanswered_cancellation().is_some(),
            "SEFAZ accepted the cancellation but the note is {:?} without the mark",
            stored.status()
        );
    }
}
