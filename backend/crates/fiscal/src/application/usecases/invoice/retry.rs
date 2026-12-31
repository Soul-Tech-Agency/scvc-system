use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::invoice_json;
use super::issuing::{
    Fingerprinted, IssuingDeps, PrepareInput, PrepareMode, PreviewOperation, ReadSale,
    RecipientSource, VehicleSource, already_invoiced, changed_action, check_plates, note_vehicles,
    prepare, preview_document, priced_sale, read_fingerprint, ready_profile, sale_conflict,
    sale_unchanged, same_as_preview, second_note_confirmed, sign_and_send_detached, today,
};
use crate::application::usecases::number_voiding::already_voided;
use crate::application::usecases::rule;
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::value_objects::invoice::{InvoiceOperation, IssueStatus};
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::text::ADDITIONAL_INFO;
use crate::enterprise::value_objects::vehicle::NoteVehicle;

pub struct RetryInvoiceRequest {
    pub id: Uuid,
    pub additional_info: Option<String>,
    pub document_sha256: Option<String>,
    /// The sale already has a note issued outside the system, and another is wanted.
    pub confirm_second_note: bool,
}

pub struct RetryInvoiceResponse {
    pub data: Invoice,
}

pub struct RetryInvoiceUseCase {
    deps: Arc<IssuingDeps>,
}

pub(super) fn not_rejected() -> UseCaseError {
    rule(
        "invoice_not_rejected",
        "Só uma nota rejeitada pela SEFAZ pode ser enviada de novo. Uma nota denegada mantém o número e não é reenviada.",
    )
}

pub(super) fn stored_vehicles(invoice: &Invoice) -> Vec<NoteVehicle> {
    invoice
        .issue()
        .map(|issue| issue.vehicles.clone())
        .unwrap_or_default()
}

pub(super) struct RejectedNote {
    pub invoice: Invoice,
    pub sale_id: Uuid,
    pub number: i64,
    pub series: i32,
    pub environment: NfeEnvironment,
    pub stored_info: Option<String>,
}

pub(super) async fn rejected_note(
    deps: &IssuingDeps,
    company_id: Uuid,
    id: Uuid,
) -> Result<RejectedNote, UseCaseError> {
    let invoice = deps
        .invoices
        .find_by_id(company_id, id)
        .await?
        .ok_or(UseCaseError::NotFound("invoice"))?;
    if invoice.status() != Some(IssueStatus::Rejected) {
        return Err(not_rejected());
    }
    let Some(InvoiceOperation::Sale(sale_id)) = invoice.operation() else {
        return Err(not_rejected());
    };
    let number: i64 = invoice.number().parse().map_err(|_| not_rejected())?;
    let series: i32 = invoice
        .series()
        .and_then(|series| series.parse().ok())
        .ok_or_else(not_rejected)?;
    if let Some(range) = invoice.number_range()
        && let Some(voiding) = deps
            .invoices
            .overlapping_voiding(company_id, &range)
            .await?
    {
        return Err(already_voided(&voiding.range, &range));
    }
    let (environment, stored_info) = invoice
        .issue()
        .map(|issue| (issue.environment, issue.additional_info.clone()))
        .ok_or_else(not_rejected)?;
    Ok(RejectedNote {
        invoice,
        sale_id,
        number,
        series,
        environment,
        stored_info,
    })
}

impl RetryInvoiceUseCase {
    pub fn new(deps: Arc<IssuingDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RetryInvoiceRequest,
    ) -> Result<RetryInvoiceResponse, UseCaseError> {
        actor.require("invoice:create")?;
        let user_info = ADDITIONAL_INFO.optional(request.additional_info.as_deref())?;
        let expected = read_fingerprint(request.document_sha256)?;
        let deps = self.deps.as_ref();
        let company_id = actor.company_id();

        let RejectedNote {
            invoice,
            sale_id,
            number,
            series,
            environment,
            stored_info,
        } = rejected_note(deps, company_id, request.id).await?;
        let additional_info = user_info.or(stored_info);

        let now = Utc::now();
        let profile = ready_profile(deps, company_id, now).await?;
        let sale = priced_sale(deps, company_id, sale_id).await?;
        let sale_read = sale.clone();
        already_invoiced(deps, company_id, sale_id, Some(invoice.id())).await?;
        second_note_confirmed(deps, company_id, sale_id, request.confirm_second_note).await?;
        let prepared = prepare(
            deps,
            actor,
            PrepareInput {
                mode: PrepareMode::Issue,
                profile,
                sale,
                recipient: RecipientSource::Retried(invoice.recipient_document().cloned()),
                series,
                number,
                environment,
                additional_info: additional_info.clone(),
                stored_version: None,
                vehicles: VehicleSource::Stored(stored_vehicles(&invoice)),
                now,
            },
        )
        .await?;
        check_plates(&prepared.document.transport.vehicles)?;
        deps.gateway.validate(&prepared.document).await?;
        note_vehicles(&prepared.document.transport.vehicles)?;
        same_as_preview(
            expected.as_deref(),
            Fingerprinted {
                company_id,
                operation: PreviewOperation::Retry,
                sale_id,
                invoice_id: Some(invoice.id()),
                tax_rule_id: prepared.rule.id(),
                document: &preview_document(&prepared.document),
            },
        )?;

        sale_unchanged(deps, company_id, &sale_read).await?;
        let previous = invoice.status();
        let before = invoice_json(&invoice);
        let mut invoice = invoice
            .with_total(sale_read.value)
            .with_recipient(prepared.recipient.document);
        let version_id = prepared
            .rule
            .version()
            .map(|version| version.id())
            .ok_or(UseCaseError::NotFound("tax_rule_version"))?;
        invoice.retry(
            prepared.rule.id(),
            version_id,
            prepared.rule.revision(),
            today(now),
            now,
            additional_info,
        )?;
        let action = changed_action(actor, "fiscal.invoice.retry", before, &invoice);
        deps.invoices
            .save(&invoice, previous, &[], &action)
            .await
            .map_err(sale_conflict)?;

        let data = sign_and_send_detached(
            &self.deps,
            actor,
            "fiscal.invoice.retry",
            invoice,
            ReadSale::from(&sale_read),
            prepared.profile,
            prepared.document,
        )
        .await?;
        Ok(RetryInvoiceResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use shared_kernel::events::ActionPerformed;

    use super::*;
    use crate::application::gateways::fakes::nfe_gateway::{
        Call, FakeNfeGateway, authorized, reply,
    };
    use crate::application::repositories::traits::fiscal_profile_repository::FiscalProfileRepository;
    use crate::application::usecases::fixtures::{
        certificate, member, owner, ready_profile, without_document,
    };
    use crate::application::usecases::invoice::issue::tests::{
        CARRIER_WITHOUT_DOCUMENT, Options, RECIPIENT_WITHOUT_DOCUMENT, World, buyer, calls_of,
        carrier, dropped_after, ids, quiesce, refusal, settled, world,
    };
    use crate::application::usecases::invoice::issue::{IssueInvoiceRequest, IssueInvoiceUseCase};
    use crate::enterprise::entities::fiscal_profile::FiscalProfile;
    use crate::enterprise::value_objects::invoice::FileKind;
    use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;

    fn profile_in(company_id: Uuid, environment: NfeEnvironment) -> FiscalProfile {
        let mut profile = ready_profile(company_id);
        profile.set_environment(environment, Utc::now()).unwrap();
        profile
    }

    async fn switch_to(world: &World, environment: NfeEnvironment) {
        let mut profile = world.profiles.stored(world.company_id).unwrap();
        profile.set_environment(environment, Utc::now()).unwrap();
        FiscalProfileRepository::save(
            world.profiles.as_ref(),
            &profile,
            &ActionPerformed::new(
                &owner(world.company_id),
                "fiscal.profile.set_environment",
                "fiscal_profile",
                world.company_id,
            ),
        )
        .await
        .unwrap();
    }

    fn signed_recipients(world: &World) -> Vec<String> {
        world
            .gateway
            .calls()
            .into_iter()
            .filter_map(|call| match call {
                Call::Sign { recipient, .. } => Some(recipient),
                _ => None,
            })
            .collect()
    }

    async fn issue(world: &World) -> Invoice {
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

    async fn retry(world: &World, id: Uuid) -> Result<Invoice, UseCaseError> {
        retry_confirming(world, id, false).await
    }

    async fn retry_confirming(
        world: &World,
        id: Uuid,
        confirm_second_note: bool,
    ) -> Result<Invoice, UseCaseError> {
        RetryInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:create"]),
                RetryInvoiceRequest {
                    id,
                    additional_info: None,
                    document_sha256: None,
                    confirm_second_note,
                },
            )
            .await
            .map(|response| response.data)
    }

    #[tokio::test]
    async fn a_retry_whose_caller_went_away_still_saves_what_sefaz_answered() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default()
                .transmitting(reply(IssueStatus::Rejected, "539", None))
                .transmitting(authorized()),
            ..Options::default()
        });
        let rejected = issue(&world).await;
        let hold = world.gateway.hold_next_transmission();

        tokio::select! {
            _ = retry(&world, rejected.id()) => panic!("the retry ended before SEFAZ answered"),
            () = hold.asked() => {}
        }
        hold.answer();

        settled(&world, rejected.id(), IssueStatus::Authorized).await;
        assert!(
            world
                .invoices
                .file_kinds(rejected.id())
                .contains(&FileKind::AuthorizedXml)
        );
        let actions = world.invoices.actions();
        let action = actions.last().unwrap();
        assert_eq!(action.action, "fiscal.invoice.retry");
        assert_eq!(
            action.after.as_ref().unwrap()["issue"]["status"],
            "authorized"
        );
    }

    #[tokio::test]
    async fn a_retry_dropped_at_any_step_leaves_the_note_rejected_or_whole_authorized() {
        let mut resent = 0;
        for steps in 1..=10 {
            let world = world(ids(), |_| Options {
                gateway: FakeNfeGateway::default()
                    .yielding()
                    .transmitting(reply(IssueStatus::Rejected, "539", None))
                    .transmitting(authorized()),
                ..Options::default()
            });
            let rejected = issue(&world).await;

            dropped_after(steps, retry(&world, rejected.id())).await;
            quiesce().await;

            let stored = world.invoices.stored(rejected.id()).unwrap();
            let transmissions = calls_of(&world, |call| matches!(call, Call::Transmit));
            match stored.status() {
                Some(IssueStatus::Rejected) => {
                    assert_eq!(transmissions, 1, "dropped after {steps} steps");
                    assert_eq!(stored.issue().unwrap().answers.len(), 1);
                    assert_eq!(world.invoices.actions().len(), 3);
                    assert_eq!(
                        world.invoices.file_kinds(rejected.id()),
                        [FileKind::SignedXml]
                    );
                }
                Some(IssueStatus::Authorized) => {
                    resent += 1;
                    assert_eq!(transmissions, 2, "dropped after {steps} steps");
                    assert_eq!(stored.issue().unwrap().answers.len(), 2);
                    assert_eq!(world.invoices.actions().len(), 6);
                    assert_eq!(
                        world.invoices.file_kinds(rejected.id()),
                        [
                            FileKind::AuthorizedXml,
                            FileKind::Danfe,
                            FileKind::SignedXml
                        ]
                    );
                    assert_eq!(stored.number(), rejected.number());
                }
                other => panic!("dropped after {steps} steps left the note {other:?}"),
            }
        }
        assert!(resent > 0);
    }

    #[tokio::test]
    async fn a_retry_whose_sale_changed_sends_nothing_and_leaves_the_note_rejected() {
        for (reads, answers) in [(1, 1), (2, 2)] {
            let world = world(ids(), |_| Options {
                gateway: FakeNfeGateway::default()
                    .transmitting(reply(IssueStatus::Rejected, "539", None))
                    .transmitting(authorized()),
                ..Options::default()
            });
            let rejected = issue(&world).await;
            world.finance.change_sales_after(reads, 6_500_000);

            let result = retry(&world, rejected.id()).await;

            assert_eq!(
                matches!(
                    result,
                    Err(UseCaseError::Conflict {
                        code: "sale_changed",
                        ..
                    })
                ),
                reads == 1
            );
            let stored = world.invoices.stored(rejected.id()).unwrap();
            assert_eq!(stored.status(), Some(IssueStatus::Rejected));
            assert_eq!(stored.number(), rejected.number());
            assert_eq!(stored.issue().unwrap().answers.len(), answers);
            assert_eq!(calls_of(&world, |call| matches!(call, Call::Transmit)), 1);

            let sent = retry(&world, rejected.id()).await.unwrap();
            assert_eq!(sent.status(), Some(IssueStatus::Authorized));
        }
    }

    #[tokio::test]
    async fn a_second_retry_that_read_the_sale_before_the_first_was_sent_finds_its_note() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default()
                .transmitting(reply(IssueStatus::Rejected, "539", None))
                .transmitting(authorized())
                .yielding(),
            ..Options::default()
        });
        let rejected = issue(&world).await;
        let mut second = Box::pin(retry(&world, rejected.id()));
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        assert!(second.as_mut().poll(&mut context).is_pending());

        let first = retry(&world, rejected.id()).await.unwrap();
        assert_eq!(first.status(), Some(IssueStatus::Authorized));

        assert!(matches!(
            second.await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "sale_already_invoiced",
                ..
            }))
        ));
        assert_eq!(world.invoices.all().len(), 1);
        assert_eq!(calls_of(&world, |call| matches!(call, Call::Transmit)), 2);
    }

    #[tokio::test]
    async fn a_second_retry_while_the_first_is_with_sefaz_is_refused_and_sends_nothing() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default()
                .transmitting(reply(IssueStatus::Rejected, "539", None))
                .transmitting(authorized()),
            ..Options::default()
        });
        let rejected = issue(&world).await;
        let hold = world.gateway.hold_next_transmission();
        tokio::select! {
            _ = retry(&world, rejected.id()) => panic!("the retry ended before SEFAZ answered"),
            () = hold.asked() => {}
        }
        let signed_before = calls_of(&world, |call| matches!(call, Call::Sign { .. }));

        let second = retry(&world, rejected.id()).await;

        assert!(matches!(
            second,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "invoice_not_rejected",
                ..
            }))
        ));
        assert_eq!(
            calls_of(&world, |call| matches!(call, Call::Sign { .. })),
            signed_before
        );
        assert_eq!(calls_of(&world, |call| matches!(call, Call::Transmit)), 2);
        hold.answer();
        settled(&world, rejected.id(), IssueStatus::Authorized).await;
        assert_eq!(calls_of(&world, |call| matches!(call, Call::Transmit)), 2);
    }

    #[tokio::test]
    async fn the_sale_cannot_be_issued_again_while_a_retry_of_its_note_is_with_sefaz() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default()
                .transmitting(reply(IssueStatus::Rejected, "539", None))
                .transmitting(authorized()),
            ..Options::default()
        });
        let rejected = issue(&world).await;
        let hold = world.gateway.hold_next_transmission();
        tokio::select! {
            _ = retry(&world, rejected.id()) => panic!("the retry ended before SEFAZ answered"),
            () = hold.asked() => {}
        }

        let again = IssueInvoiceUseCase::new(world.deps.clone())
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
            .await;

        assert!(matches!(
            again,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "sale_already_invoiced",
                ..
            }))
        ));
        hold.answer();
        settled(&world, rejected.id(), IssueStatus::Authorized).await;
        assert_eq!(world.invoices.all().len(), 1);
    }

    #[tokio::test]
    async fn a_rejected_note_is_sent_again_with_the_same_number() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default()
                .transmitting(reply(IssueStatus::Rejected, "539", None))
                .transmitting(authorized()),
            ..Options::default()
        });
        let rejected = issue(&world).await;

        let retried = retry(&world, rejected.id()).await.unwrap();

        assert_eq!(retried.id(), rejected.id());
        assert_eq!(retried.number(), rejected.number());
        assert_eq!(retried.status(), Some(IssueStatus::Authorized));
        assert_eq!(retried.issue().unwrap().answers.len(), 2);
        let signed: Vec<i64> = world
            .gateway
            .calls()
            .into_iter()
            .filter_map(|call| match call {
                Call::Sign { number, .. } => Some(number),
                _ => None,
            })
            .collect();
        assert_eq!(signed, [1, 1]);
        assert!(
            world
                .invoices
                .actions()
                .iter()
                .any(|action| action.action == "fiscal.invoice.retry")
        );
    }

    #[tokio::test]
    async fn a_rejected_note_is_not_sent_again_while_its_recipient_or_carrier_has_no_document() {
        let ids = ids();
        let carrier_id = Uuid::now_v7();
        let mut with_freight = crate::application::usecases::fixtures::sale(ids.1, ids.2, ids.3);
        with_freight.freight = Some(crate::application::ports::finance_directory::FreightInfo {
            terms: crate::application::ports::finance_directory::FreightTerms::Cif,
            carrier_id,
        });
        let world = world(ids, |_| Options {
            sale: Some(with_freight),
            partners: vec![carrier(carrier_id)],
            gateway: FakeNfeGateway::default()
                .transmitting(reply(IssueStatus::Rejected, "539", None))
                .transmitting(authorized()),
            ..Options::default()
        });
        let rejected = issue(&world).await;
        let calls = world.gateway.calls().len();
        let actions = world.invoices.actions().len();

        world
            .partners
            .replace(world.company_id, without_document(buyer(ids.2)));
        world
            .partners
            .replace(world.company_id, without_document(carrier(carrier_id)));
        assert_eq!(
            refusal(retry(&world, rejected.id()).await),
            (
                "recipient_incomplete",
                RECIPIENT_WITHOUT_DOCUMENT.to_string()
            )
        );
        world.partners.replace(world.company_id, buyer(ids.2));
        assert_eq!(
            refusal(retry(&world, rejected.id()).await),
            ("carrier_incomplete", CARRIER_WITHOUT_DOCUMENT.to_string())
        );

        assert_eq!(world.gateway.calls().len(), calls);
        assert_eq!(world.invoices.actions().len(), actions);
        let stored = world.invoices.stored(rejected.id()).unwrap();
        assert_eq!(stored.status(), Some(IssueStatus::Rejected));
        assert_eq!(stored.issue().unwrap().answers.len(), 1);

        world
            .partners
            .replace(world.company_id, carrier(carrier_id));
        let retried = retry(&world, rejected.id()).await.unwrap();

        assert_eq!(retried.status(), Some(IssueStatus::Authorized));
        assert_eq!(retried.number(), rejected.number());
    }

    #[tokio::test]
    async fn only_a_rejected_note_is_sent_again() {
        let denied = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default().transmitting(reply(
                IssueStatus::Denied,
                "302",
                None,
            )),
            ..Options::default()
        });
        let note = issue(&denied).await;
        assert!(matches!(
            retry(&denied, note.id()).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "invoice_not_rejected",
                ..
            }))
        ));

        let authorized_world = world(ids(), |_| Options::default());
        let note = issue(&authorized_world).await;
        assert!(retry(&authorized_world, note.id()).await.is_err());
    }

    #[tokio::test]
    async fn a_production_note_sent_again_keeps_the_buyers_name_even_if_the_profile_is_in_homologation_now()
     {
        let ids = ids();
        let company_id = ids.0;
        let world = world(ids, |_| Options {
            profile: Some(profile_in(company_id, NfeEnvironment::Production)),
            gateway: FakeNfeGateway::default()
                .transmitting(reply(IssueStatus::Rejected, "539", None))
                .transmitting(authorized()),
            ..Options::default()
        });
        let rejected = issue(&world).await;
        switch_to(&world, NfeEnvironment::Homologation).await;

        retry(&world, rejected.id()).await.unwrap();

        assert_eq!(
            world.gateway.documents().last().unwrap().environment,
            NfeEnvironment::Production
        );
        assert_eq!(
            signed_recipients(&world),
            ["João da Silva", "João da Silva"]
        );
    }

    #[tokio::test]
    async fn a_note_sent_again_keeps_the_users_text_unless_a_new_one_is_given() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default()
                .transmitting(reply(IssueStatus::Rejected, "539", None))
                .transmitting(reply(IssueStatus::Rejected, "539", None))
                .transmitting(authorized()),
            ..Options::default()
        });
        let actor = member(world.company_id, &["invoice:create"]);
        let rejected = IssueInvoiceUseCase::new(world.deps.clone())
            .handle(
                &actor,
                IssueInvoiceRequest {
                    sale_id: world.sale_id,
                    recipient_document_id: None,
                    additional_info: Some("Pedido 123".to_string()),
                    document_sha256: None,
                    vehicles: Vec::new(),
                    confirm_second_note: false,
                },
            )
            .await
            .unwrap()
            .data;

        retry(&world, rejected.id()).await.unwrap();
        let kept = world.gateway.signed_documents()[1].additional_info.clone();
        let renewed = RetryInvoiceUseCase::new(world.deps.clone())
            .handle(
                &actor,
                RetryInvoiceRequest {
                    id: rejected.id(),
                    additional_info: Some("Pedido 456".to_string()),
                    document_sha256: None,
                    confirm_second_note: false,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(kept.as_deref(), Some("Texto legal 5101 Pedido 123"));
        assert_eq!(
            world.gateway.signed_documents()[2]
                .additional_info
                .as_deref(),
            Some("Texto legal 5101 Pedido 456")
        );
        assert_eq!(
            renewed.issue().unwrap().additional_info.as_deref(),
            Some("Pedido 456")
        );
    }

    #[tokio::test]
    async fn a_rejected_note_is_not_sent_again_once_another_note_of_the_sale_is_authorized() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default()
                .transmitting(reply(IssueStatus::Rejected, "539", None))
                .transmitting(authorized()),
            ..Options::default()
        });
        let rejected = issue(&world).await;
        issue(&world).await;

        match retry(&world, rejected.id()).await {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => {
                assert_eq!(code, "sale_already_invoiced");
            }
            other => panic!("expected sale_already_invoiced, got {:?}", other.err()),
        }
        assert_eq!(
            world.invoices.stored(rejected.id()).unwrap().status(),
            Some(IssueStatus::Rejected)
        );
    }

    #[tokio::test]
    async fn a_rejected_note_goes_again_beside_an_outside_one_only_when_confirmed() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default()
                .transmitting(reply(IssueStatus::Rejected, "539", None))
                .transmitting(authorized()),
            ..Options::default()
        });
        let rejected = issue(&world).await;
        world.link_outside_note("1203").await;
        let calls = world.gateway.calls().len();

        assert_eq!(
            refusal(retry(&world, rejected.id()).await),
            (
                "sale_has_outside_note",
                "Esta venda já tem a nota 1203, emitida fora do sistema. Confirme para emitir outra."
                    .to_string()
            )
        );
        assert_eq!(world.gateway.calls().len(), calls);
        assert_eq!(
            world.invoices.stored(rejected.id()).unwrap().status(),
            Some(IssueStatus::Rejected)
        );

        let sent = retry_confirming(&world, rejected.id(), true).await.unwrap();
        assert_eq!(sent.status(), Some(IssueStatus::Authorized));
        assert_eq!(sent.number(), rejected.number());
    }

    #[tokio::test]
    async fn a_rejected_note_needs_a_valid_certificate_to_be_sent_again() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default().transmitting(reply(
                IssueStatus::Rejected,
                "539",
                None,
            )),
            ..Options::default()
        });
        let rejected = issue(&world).await;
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
        let signs = signed_recipients(&world).len();

        assert!(matches!(
            retry(&world, rejected.id()).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "fiscal_profile_incomplete",
                ..
            }))
        ));
        assert_eq!(signed_recipients(&world).len(), signs);
        assert_eq!(
            world.invoices.stored(rejected.id()).unwrap().status(),
            Some(IssueStatus::Rejected)
        );
    }

    #[tokio::test]
    async fn requires_invoice_create_and_the_same_company() {
        let world = world(ids(), |_| Options::default());
        let note = issue(&world).await;

        assert!(matches!(
            RetryInvoiceUseCase::new(world.deps.clone())
                .handle(
                    &member(world.company_id, &["invoice:read"]),
                    RetryInvoiceRequest {
                        id: note.id(),
                        additional_info: None,
                        document_sha256: None,
                        confirm_second_note: false,
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("invoice:create"))
        ));
        assert!(matches!(
            RetryInvoiceUseCase::new(world.deps.clone())
                .handle(
                    &member(world.company_id, &["invoice_import:create"]),
                    RetryInvoiceRequest {
                        id: note.id(),
                        additional_info: None,
                        document_sha256: None,
                        confirm_second_note: false,
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("invoice:create"))
        ));
        assert!(matches!(
            RetryInvoiceUseCase::new(world.deps.clone())
                .handle(
                    &member(Uuid::now_v7(), &["invoice:create"]),
                    RetryInvoiceRequest {
                        id: note.id(),
                        additional_info: None,
                        document_sha256: None,
                        confirm_second_note: false,
                    }
                )
                .await,
            Err(UseCaseError::NotFound("invoice"))
        ));
    }
}
