use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::invoice_json;
use super::issuing::{IssuingDeps, certificate, changed_action, ready_profile};
use crate::application::gateways::nfe_gateway::CancelRequest;
use crate::application::repositories::traits::invoice_repository::NewFile;
use crate::application::usecases::rule;
use crate::enterprise::entities::invoice::{Cancellation, Invoice, SefazAnswer};
use crate::enterprise::value_objects::invoice::{FileKind, IssueStatus, SefazStep};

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

        let mut invoice = deps
            .invoices
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("invoice"))?;
        let Some(issue) = invoice.issue() else {
            return Err(not_authorized());
        };
        if issue.status != IssueStatus::Authorized {
            return Err(not_authorized());
        }
        let environment = issue.environment;
        let protocol = issue
            .answers
            .iter()
            .rev()
            .find(|answer| answer.result == IssueStatus::Authorized)
            .and_then(|answer| answer.reference.clone())
            .ok_or_else(not_authorized)?;
        let access_key = invoice.access_key().cloned().ok_or_else(not_authorized)?;
        let profile = ready_profile(deps, actor.company_id(), Utc::now()).await?;
        let secret = certificate(deps, &profile).await?;

        let reply = deps
            .gateway
            .cancel(
                &secret,
                environment,
                CancelRequest {
                    issuer_document: invoice.issuer_document(),
                    access_key: &access_key,
                    protocol: &protocol,
                    reason: &reason,
                },
            )
            .await?;

        let previous = invoice.status();
        let before = invoice_json(&invoice);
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
                &reason,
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
        let action = changed_action(actor, "fiscal.invoice.cancel", before, &invoice);
        deps.invoices
            .save(&invoice, previous, &files, &action)
            .await?;

        if !reply.accepted {
            return Err(rule("cancel_rejected", &reply.message));
        }
        Ok(CancelInvoiceResponse { data: invoice })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::DomainError;
    use shared_kernel::events::ActionPerformed;

    use super::*;
    use crate::application::gateways::fakes::nfe_gateway::{Call, FakeNfeGateway};
    use crate::application::gateways::nfe_gateway::CancelReply;
    use crate::application::repositories::traits::fiscal_profile_repository::FiscalProfileRepository;
    use crate::application::usecases::fixtures::{certificate, member, owner};
    use crate::application::usecases::invoice::issue::tests::{Options, World, ids, world};
    use crate::application::usecases::invoice::issue::{IssueInvoiceRequest, IssueInvoiceUseCase};

    const REASON: &str = "Venda desfeita a pedido do comprador";

    async fn issue(world: &World) -> Invoice {
        IssueInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:create"]),
                IssueInvoiceRequest {
                    sale_id: world.sale_id,
                    additional_info: None,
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
}
