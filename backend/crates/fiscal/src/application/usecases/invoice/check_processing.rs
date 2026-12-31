use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use shared_kernel::{Actor, DomainError, UseCaseError};
use tokio::time::Instant;
use uuid::Uuid;

use super::cancel::{authorized_note, cancellation_status, clear_mark, save_registered};
use super::invoice_json;
use super::issuing::{
    IssuingDeps, PrepareInput, PrepareMode, ReadSale, RecipientSource, VehicleSource, certificate,
    changed_action, prepare, priced_sale, record_reply, sign_and_send, transmit,
};
use crate::application::gateways::nfe_gateway::{CancellationStatus, QueryReply};
use crate::application::repositories::traits::invoice_repository::FileContent;
use crate::application::usecases::require_system;
use crate::enterprise::entities::fiscal_profile::incomplete;
use crate::enterprise::entities::invoice::{Invoice, MARK_WAIT};
use crate::enterprise::value_objects::invoice::{
    FileKind, InvoiceOperation, IssueStatus, SefazStep,
};

const ACTION: &str = "fiscal.invoice.check_processing";
const WAIT: TimeDelta = TimeDelta::minutes(3);
/// How long a question to SEFAZ may take here. Only questions are cut: a note being sent waits for
/// its answer, however long SEFAZ takes, because it may have been authorized.
pub(super) const ASK_AT_MOST: Duration = Duration::from_secs(30);

pub struct CheckProcessingInvoicesRequest {
    pub now: DateTime<Utc>,
    /// No note is begun after this.
    pub until: Option<Instant>,
    /// The last note of an earlier round: this one begins with the next.
    pub after: Option<Uuid>,
}

pub struct CheckProcessingInvoicesResponse {
    pub data: Vec<Invoice>,
    pub failed: usize,
    /// The time ran out after this note (none, when before the first), and others are left.
    pub stopped_after: Option<Option<Uuid>>,
}

pub struct CheckProcessingInvoicesUseCase {
    deps: Arc<IssuingDeps>,
}

enum Check {
    Processing(Invoice),
    Cancellation(Invoice),
}

impl Check {
    fn id(&self) -> Uuid {
        match self {
            Self::Processing(invoice) | Self::Cancellation(invoice) => invoice.id(),
        }
    }
}

pub(super) async fn asked<T>(
    question: impl Future<Output = Result<T, UseCaseError>>,
) -> Result<T, UseCaseError> {
    tokio::time::timeout(ASK_AT_MOST, question)
        .await
        .map_err(|_| UseCaseError::Gateway {
            service: "sefaz",
            source: "SEFAZ took too long to answer".into(),
        })?
}

fn unusable() -> UseCaseError {
    UseCaseError::Gateway {
        service: "sefaz",
        source: "the processing note cannot be rebuilt".into(),
    }
}

impl CheckProcessingInvoicesUseCase {
    pub fn new(deps: Arc<IssuingDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CheckProcessingInvoicesRequest,
    ) -> Result<CheckProcessingInvoicesResponse, UseCaseError> {
        require_system(actor)?;

        let waiting = self
            .deps
            .invoices
            .processing(actor.company_id(), request.now - WAIT)
            .await?;
        let marked = self
            .deps
            .invoices
            .unanswered_cancellations(actor.company_id(), request.now - MARK_WAIT)
            .await?;
        let due = marked.into_iter().filter(|invoice| {
            invoice
                .unanswered_cancellation()
                .is_some_and(|mark| mark.is_due(request.now))
        });
        let mut checks: Vec<Check> = waiting
            .into_iter()
            .map(Check::Processing)
            .chain(due.map(Check::Cancellation))
            .collect();
        if let Some(last) = checks
            .iter()
            .position(|check| Some(check.id()) == request.after)
        {
            checks.drain(..=last);
        }

        let mut data = Vec::new();
        let mut failed = 0;
        let mut last = request.after;
        let mut stopped_after = None;
        for check in checks {
            if request.until.is_some_and(|until| Instant::now() >= until) {
                stopped_after = Some(last);
                break;
            }
            let id = check.id();
            last = Some(id);
            let (result, message) = match check {
                Check::Processing(invoice) => (
                    self.resolve(actor, invoice, request.now).await,
                    "a processing note was not resolved",
                ),
                Check::Cancellation(invoice) => (
                    self.settle_cancellation(actor, invoice, request.now).await,
                    "an unanswered cancellation was not settled",
                ),
            };
            match result {
                Ok(invoice) => data.push(invoice),
                Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => {
                    failed += 1;
                    tracing::warn!(invoice_id = %id, code, "{message}");
                }
                Err(error) => {
                    failed += 1;
                    tracing::warn!(invoice_id = %id, error = %error, "{message}");
                }
            }
        }
        Ok(CheckProcessingInvoicesResponse {
            data,
            failed,
            stopped_after,
        })
    }

    async fn settle_cancellation(
        &self,
        actor: &Actor,
        mut invoice: Invoice,
        now: DateTime<Utc>,
    ) -> Result<Invoice, UseCaseError> {
        let deps = self.deps.as_ref();
        let note = authorized_note(&invoice)?;
        let profile = deps
            .profiles
            .find(actor.company_id())
            .await?
            .ok_or_else(incomplete)?;
        let secret = certificate(deps, &profile).await?;
        match asked(cancellation_status(deps, &secret, &note)).await {
            Ok(CancellationStatus::Registered(registered)) => {
                save_registered(deps, actor, ACTION, invoice, registered).await
            }
            Ok(CancellationStatus::NotCanceled) => clear_mark(deps, actor, ACTION, invoice).await,
            Err(error) => {
                let marked_at = invoice.unanswered_cancellation().map(|mark| mark.sent_at);
                let before = invoice_json(&invoice);
                invoice.record_failed_status_query(now)?;
                let action = changed_action(actor, ACTION, before, &invoice);
                deps.invoices
                    .save_with_mark(
                        &invoice,
                        Some(IssueStatus::Authorized),
                        marked_at,
                        &[],
                        &action,
                    )
                    .await?;
                Err(error)
            }
        }
    }

    async fn resolve(
        &self,
        actor: &Actor,
        invoice: Invoice,
        now: DateTime<Utc>,
    ) -> Result<Invoice, UseCaseError> {
        let deps = self.deps.as_ref();
        let issue = invoice.issue().cloned().ok_or_else(unusable)?;
        let profile = deps
            .profiles
            .find(actor.company_id())
            .await?
            .ok_or_else(incomplete)?;
        let signed = deps
            .invoices
            .file(actor.company_id(), invoice.id(), FileKind::SignedXml)
            .await?;

        match (invoice.access_key().cloned(), signed) {
            (Some(access_key), Some(signed)) => {
                let secret = certificate(deps, &profile).await?;
                let FileContent::Inline(bytes) = signed.content else {
                    return Err(unusable());
                };
                let xml = String::from_utf8(bytes).map_err(|_| unusable())?;
                match asked(
                    deps.gateway
                        .query(&secret, issue.environment, &access_key, &xml),
                )
                .await?
                {
                    QueryReply::Answered(reply) if reply.result == IssueStatus::Processing => {
                        Ok(invoice)
                    }
                    QueryReply::Answered(reply) => {
                        record_reply(deps, actor, ACTION, invoice, reply, SefazStep::Query).await
                    }
                    QueryReply::Unknown { .. } => {
                        transmit(deps, actor, ACTION, invoice, &secret, &xml).await
                    }
                }
            }
            _ => {
                let Some(InvoiceOperation::Sale(sale_id)) = invoice.operation() else {
                    return Err(unusable());
                };
                let number: i64 = invoice.number().parse().map_err(|_| unusable())?;
                let series: i32 = invoice
                    .series()
                    .and_then(|series| series.parse().ok())
                    .ok_or_else(unusable)?;
                let sale = priced_sale(deps, actor.company_id(), sale_id).await?;
                let (sale_read, total) = (ReadSale::from(&sale), sale.value);
                let prepared = prepare(
                    deps,
                    actor,
                    PrepareInput {
                        mode: PrepareMode::Issue,
                        profile,
                        sale,
                        recipient: RecipientSource::Stored(invoice.recipient_document().cloned()),
                        series,
                        number,
                        environment: issue.environment,
                        additional_info: issue.additional_info.clone(),
                        stored_version: Some(issue.tax_rule_version_id),
                        vehicles: VehicleSource::Stored(issue.vehicles.clone()),
                        now,
                    },
                )
                .await?;
                sign_and_send(
                    deps,
                    actor,
                    ACTION,
                    invoice
                        .with_total(total)
                        .with_recipient(prepared.recipient.document),
                    sale_read,
                    &prepared.profile,
                    &prepared.document,
                )
                .await
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::RepositoryError;
    use shared_kernel::events::ActionPerformed;
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::fakes::nfe_gateway::{
        Call, FakeNfeGateway, authorized, registered_cancellation, reply,
    };
    use crate::application::gateways::nfe_gateway::NfeDocument;
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::repositories::traits::fiscal_profile_repository::FiscalProfileRepository;
    use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
    use crate::application::usecases::fixtures::without_document;
    use crate::application::usecases::fixtures::{
        COMPANY_CNPJ, FARMER_CPF, date, document, member, owner, ready_profile, system,
    };
    use crate::application::usecases::invoice::cancel::{
        CancelInvoiceRequest, CancelInvoiceUseCase,
    };
    use crate::application::usecases::invoice::issue::tests::{Options, World, buyer, ids, world};
    use crate::application::usecases::invoice::issue::{IssueInvoiceRequest, IssueInvoiceUseCase};
    use crate::enterprise::entities::invoice::IssuedDraft;
    use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;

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

    async fn check(world: &World, minutes: i64) -> CheckProcessingInvoicesResponse {
        CheckProcessingInvoicesUseCase::new(world.deps.clone())
            .handle(
                &system(world.company_id),
                CheckProcessingInvoicesRequest {
                    now: Utc::now() + TimeDelta::minutes(minutes),
                    until: None,
                    after: None,
                },
            )
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn a_note_sefaz_did_not_answer_is_queried_after_three_minutes() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default()
                .failing_transmission()
                .answering_query(QueryReply::Answered(authorized())),
            ..Options::default()
        });
        let note = issue(&world).await;

        assert!(check(&world, 2).await.data.is_empty());
        let resolved = check(&world, 4).await.data;

        assert_eq!(resolved[0].id(), note.id());
        assert_eq!(resolved[0].status(), Some(IssueStatus::Authorized));
        assert_eq!(
            resolved[0].issue().unwrap().answers[0].step,
            SefazStep::Query
        );
        assert!(
            world
                .invoices
                .file_kinds(note.id())
                .contains(&FileKind::Danfe)
        );
        assert!(
            world
                .invoices
                .actions()
                .iter()
                .any(|action| action.action == ACTION)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_question_sefaz_never_answers_ends_and_leaves_the_note_as_it_was() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default()
                .failing_transmission()
                .silent_queries(),
            ..Options::default()
        });
        let note = issue(&world).await;
        let started = Instant::now();

        let response = check(&world, 4).await;

        assert_eq!(started.elapsed().as_secs(), ASK_AT_MOST.as_secs());
        assert_eq!((response.data.len(), response.failed), (0, 1));
        let stored = world.invoices.stored(note.id()).unwrap();
        assert_eq!(stored.status(), Some(IssueStatus::Processing));
        assert!(stored.issue().unwrap().answers.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_note_being_sent_is_never_cut_however_long_sefaz_takes() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default()
                .failing_transmission()
                .answering_query(QueryReply::Unknown {
                    code: "217".to_string(),
                    message: "NF-e não consta na base de dados da SEFAZ".to_string(),
                })
                .transmitting(authorized()),
            ..Options::default()
        });
        issue(&world).await;
        let sending = world.gateway.hold_next_transmission();
        let answer = async {
            sending.asked().await;
            tokio::time::sleep(ASK_AT_MOST * 20).await;
            sending.answer();
        };
        let request = CheckProcessingInvoicesRequest {
            now: Utc::now() + TimeDelta::minutes(4),
            until: Some(Instant::now() + Duration::from_secs(1)),
            after: None,
        };
        let (usecase, actor) = (
            CheckProcessingInvoicesUseCase::new(world.deps.clone()),
            system(world.company_id),
        );

        let (response, ()) = tokio::join!(usecase.handle(&actor, request), answer);

        let response = response.unwrap();
        assert_eq!(response.data[0].status(), Some(IssueStatus::Authorized));
        assert_eq!(response.stopped_after, None);
    }

    #[tokio::test]
    async fn a_round_out_of_time_stops_between_notes_and_the_next_goes_on_from_there() {
        let ids = ids();
        let waiting = |number| {
            Invoice::issued(IssuedDraft {
                company_id: ids.0,
                number,
                series: 1,
                issuer_document: document(COMPANY_CNPJ),
                issuer_name: "Cerealista Boa Safra Ltda".to_string(),
                recipient_document: document(FARMER_CPF),
                issued_on: date("2026-10-15"),
                total: 100,
                sale_id: Uuid::now_v7(),
                environment: NfeEnvironment::Homologation,
                tax_rule_id: Uuid::now_v7(),
                additional_info: None,
            })
            .unwrap()
        };
        let notes = [waiting(1), waiting(2), waiting(3)];
        let world = world(ids, |_| Options {
            invoices: FakeInvoiceRepository::with(notes.to_vec()),
            ..Options::default()
        });
        let round = async |until, after| {
            let response = CheckProcessingInvoicesUseCase::new(world.deps.clone())
                .handle(
                    &system(world.company_id),
                    CheckProcessingInvoicesRequest {
                        now: Utc::now() + TimeDelta::minutes(4),
                        until,
                        after,
                    },
                )
                .await
                .unwrap();
            (response.failed, response.stopped_after)
        };
        let over = Some(Instant::now());
        let second = Some(notes[1].id());

        assert_eq!(round(None, None).await, (3, None));
        assert_eq!(round(over, None).await, (0, Some(None)));
        assert_eq!(round(over, second).await, (0, Some(second)));
        assert_eq!(round(None, second).await, (1, None));
        assert_eq!(round(None, Some(Uuid::now_v7())).await, (3, None));
    }

    #[tokio::test]
    async fn a_note_sefaz_does_not_know_is_transmitted_again() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default()
                .failing_transmission()
                .answering_query(QueryReply::Unknown {
                    code: "217".to_string(),
                    message: "NF-e não consta na base de dados da SEFAZ".to_string(),
                })
                .transmitting(reply(IssueStatus::Rejected, "539", None)),
            ..Options::default()
        });
        issue(&world).await;

        let resolved = check(&world, 4).await.data;

        assert_eq!(resolved[0].status(), Some(IssueStatus::Rejected));
        let transmissions = world
            .gateway
            .calls()
            .iter()
            .filter(|call| **call == Call::Transmit)
            .count();
        assert_eq!(transmissions, 2);
    }

    /// A note left `processing` without its signature, the document it was built with, and from now
    /// on `gateway`.
    async fn left_unsigned(gateway: FakeNfeGateway) -> (World, Invoice, NfeDocument) {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing().failing_signature(),
            ..Options::default()
        });
        let unsigned = IssueInvoiceUseCase::new(world.deps.clone())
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
        assert!(unsigned.is_err());
        assert_eq!(world.finance.sale_version(world.sale_id), 0);
        let note = world.invoices.all().remove(0);
        let document = world.gateway.signed_documents().remove(0);
        let gateway = Arc::new(gateway);
        let deps = Arc::new(IssuingDeps {
            profiles: world.deps.profiles.clone(),
            invoices: world.deps.invoices.clone(),
            product_taxes: world.deps.product_taxes.clone(),
            tax_profiles: world.deps.tax_profiles.clone(),
            partner_tax_profiles: world.deps.partner_tax_profiles.clone(),
            tax_rules: world.deps.tax_rules.clone(),
            finance: world.deps.finance.clone(),
            partners: world.deps.partners.clone(),
            catalog: world.deps.catalog.clone(),
            tickets: world.deps.tickets.clone(),
            companies: world.deps.companies.clone(),
            gateway: gateway.clone(),
            cipher: world.deps.cipher.clone(),
        });
        let world = World {
            deps,
            gateway,
            ..world
        };
        (world, note, document)
    }

    async fn sale_now(world: &World) -> ReadSale {
        ReadSale::from(
            &priced_sale(&world.deps, world.company_id, world.sale_id)
                .await
                .unwrap(),
        )
    }

    /// The end of a sender that stalled holding `note` as it was read.
    async fn send_late(
        world: &World,
        note: Invoice,
        sale: ReadSale,
        document: &NfeDocument,
    ) -> Result<Invoice, UseCaseError> {
        let profile = world
            .deps
            .profiles
            .find(world.company_id)
            .await
            .unwrap()
            .unwrap();
        sign_and_send(
            &world.deps,
            &system(world.company_id),
            ACTION,
            note,
            sale,
            &profile,
            document,
        )
        .await
    }

    fn transmissions(world: &World) -> usize {
        world
            .gateway
            .calls()
            .iter()
            .filter(|call| **call == Call::Transmit)
            .count()
    }

    #[tokio::test]
    async fn a_never_signed_note_whose_sale_changed_is_left_rejected_and_unsent() {
        let (world, _, _) = left_unsigned(FakeNfeGateway::authorizing()).await;
        world.finance.change_sales_after(1, 6_500_000);

        let response = check(&world, 4).await;

        assert_eq!(response.data[0].status(), Some(IssueStatus::Rejected));
        assert_eq!(
            response.data[0].issue().unwrap().answers[0].code,
            "sale_changed"
        );
        assert_eq!(transmissions(&world), 0);
    }

    #[tokio::test]
    async fn a_sender_stalled_until_the_check_rejected_the_note_sends_nothing() {
        let (world, note, document) = left_unsigned(FakeNfeGateway::authorizing()).await;
        world.finance.change_sales_after(1, 6_500_000);
        let rejected = check(&world, 4).await.data.remove(0);
        assert_eq!(rejected.status(), Some(IssueStatus::Rejected));

        let sale = sale_now(&world).await;
        let late = send_late(&world, note, sale, &document).await;

        assert!(
            matches!(
                late,
                Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
            ),
            "{late:?}"
        );
        assert_eq!(transmissions(&world), 0);
        assert!(world.invoices.file_kinds(rejected.id()).is_empty());
        assert_eq!(world.invoices.stored(rejected.id()), Some(rejected));
    }

    #[tokio::test]
    async fn a_note_signed_meanwhile_is_neither_rejected_nor_sent_twice() {
        let (world, note, document) =
            left_unsigned(FakeNfeGateway::default().failing_transmission()).await;
        let stale = sale_now(&world).await;
        let sent = check(&world, 4).await.data.remove(0);
        assert_eq!(sent.status(), Some(IssueStatus::Processing));
        assert!(sent.access_key().is_some());

        let current = sale_now(&world).await;
        for sale in [stale, current] {
            let late = send_late(&world, note.clone(), sale, &document).await;

            assert!(
                matches!(
                    late,
                    Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
                ),
                "{late:?}"
            );
        }

        assert_eq!(transmissions(&world), 1);
        assert_eq!(world.invoices.stored(sent.id()), Some(sent));
    }

    #[tokio::test]
    async fn a_note_signed_before_the_suppliers_group_is_sent_again_as_it_was_signed() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default()
                .failing_transmission()
                .answering_query(QueryReply::Unknown {
                    code: "217".to_string(),
                    message: "NF-e não consta na base de dados da SEFAZ".to_string(),
                })
                .transmitting(authorized()),
            ..Options::default()
        });
        issue(&world).await;

        check(&world, 4).await;

        let transmitted = world.gateway.transmitted();
        assert_eq!(transmitted.len(), 2);
        assert_eq!(transmitted[0], transmitted[1]);
        assert!(!transmitted[1].contains("infRespTec"));
        assert_eq!(world.gateway.signed_documents().len(), 1);
    }

    #[tokio::test]
    async fn a_note_left_without_its_signature_is_signed_and_sent_again() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing().failing_signature(),
            ..Options::default()
        });
        assert!(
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
                .is_err()
        );
        let stored = world.invoices.all();
        assert_eq!(stored[0].status(), Some(IssueStatus::Processing));
        assert!(stored[0].access_key().is_none());

        let response = check(&world, 4).await;

        assert_eq!(response.failed, 1);
        let signs = world
            .gateway
            .calls()
            .iter()
            .filter(|call| matches!(call, Call::Sign { .. }))
            .count();
        assert_eq!(signs, 2);
    }

    #[tokio::test]
    async fn a_never_signed_note_whose_recipient_lost_his_document_is_left_for_the_next_run() {
        let ids = ids();
        let world = world(ids, |_| Options {
            gateway: FakeNfeGateway::authorizing().failing_signature(),
            ..Options::default()
        });
        assert!(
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
                .is_err()
        );
        let before = world.invoices.all();
        assert_eq!(before[0].status(), Some(IssueStatus::Processing));
        assert!(before[0].access_key().is_none());
        let calls = world.gateway.calls().len();
        let actions = world.invoices.actions().len();
        world
            .partners
            .replace(world.company_id, without_document(buyer(ids.2)));

        let response = check(&world, 4).await;

        assert!(response.data.is_empty());
        assert_eq!(response.failed, 1);
        assert_eq!(world.gateway.calls().len(), calls);
        assert_eq!(world.invoices.actions().len(), actions);
        let after = world.invoices.all();
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].status(), Some(IssueStatus::Processing));
        assert_eq!(after[0].number(), before[0].number());
        assert!(after[0].access_key().is_none());
    }

    #[tokio::test]
    async fn a_still_processing_answer_changes_nothing() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::default()
                .failing_transmission()
                .answering_query(QueryReply::Answered(reply(
                    IssueStatus::Processing,
                    "105",
                    None,
                ))),
            ..Options::default()
        });
        issue(&world).await;
        let actions = world.invoices.actions().len();

        let response = check(&world, 4).await;

        assert_eq!(response.data[0].status(), Some(IssueStatus::Processing));
        assert_eq!(world.invoices.actions().len(), actions);
    }

    #[tokio::test]
    async fn the_notes_of_another_company_are_left_alone() {
        let ids = ids();
        let foreign = Invoice::issued(IssuedDraft {
            company_id: Uuid::now_v7(),
            number: 7,
            series: 1,
            issuer_document: document(COMPANY_CNPJ),
            issuer_name: "Outra Cerealista".to_string(),
            recipient_document: document(FARMER_CPF),
            issued_on: date("2026-10-15"),
            total: 100,
            sale_id: Uuid::now_v7(),
            environment: NfeEnvironment::Homologation,
            tax_rule_id: Uuid::now_v7(),
            additional_info: None,
        })
        .unwrap();
        let world = world(ids, |_| Options {
            invoices: FakeInvoiceRepository::with(vec![foreign.clone()]),
            ..Options::default()
        });

        let response = check(&world, 10).await;

        assert!(response.data.is_empty());
        assert_eq!(response.failed, 0);
        assert!(world.gateway.calls().is_empty());
        assert_eq!(
            world.invoices.stored(foreign.id()).unwrap().status(),
            Some(IssueStatus::Processing)
        );
        assert!(world.invoices.actions().is_empty());
    }

    #[tokio::test]
    async fn a_note_signed_again_keeps_the_recipient_name_of_its_own_environment() {
        let ids = ids();
        let company_id = ids.0;
        let mut production = ready_profile(company_id);
        production
            .set_environment(NfeEnvironment::Production, Utc::now())
            .unwrap();
        let world = world(ids, |_| Options {
            profile: Some(production),
            gateway: FakeNfeGateway::authorizing().failing_signature(),
            ..Options::default()
        });
        assert!(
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
                .is_err()
        );
        let mut profile = world.profiles.stored(world.company_id).unwrap();
        profile
            .set_environment(NfeEnvironment::Homologation, Utc::now())
            .unwrap();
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

        check(&world, 4).await;

        let recipients: Vec<String> = world
            .gateway
            .calls()
            .into_iter()
            .filter_map(|call| match call {
                Call::Sign { recipient, .. } => Some(recipient),
                _ => None,
            })
            .collect();
        assert_eq!(recipients, ["João da Silva", "João da Silva"]);
    }

    #[tokio::test]
    async fn a_note_signed_again_keeps_the_users_text() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing().failing_signature(),
            ..Options::default()
        });
        assert!(
            IssueInvoiceUseCase::new(world.deps.clone())
                .handle(
                    &member(world.company_id, &["invoice:create"]),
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
                .is_err()
        );

        check(&world, 4).await;

        let texts: Vec<Option<String>> = world
            .gateway
            .signed_documents()
            .into_iter()
            .map(|document| document.additional_info)
            .collect();
        assert_eq!(
            texts,
            [
                Some("Texto legal 5101 Pedido 123".to_string()),
                Some("Texto legal 5101 Pedido 123".to_string())
            ]
        );
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let world = world(ids(), |_| Options {
            invoices: FakeInvoiceRepository::default(),
            ..Options::default()
        });

        assert!(matches!(
            CheckProcessingInvoicesUseCase::new(world.deps.clone())
                .handle(
                    &owner(world.company_id),
                    CheckProcessingInvoicesRequest {
                        now: Utc::now(),
                        until: None,
                        after: None,
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }

    async fn lose_the_cancellation_answer(world: &World) -> Invoice {
        let note = issue(world).await;
        let lost = CancelInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:update"]),
                CancelInvoiceRequest {
                    id: note.id(),
                    reason: "Venda desfeita a pedido do comprador".to_string(),
                },
            )
            .await;
        assert!(matches!(lost, Err(UseCaseError::Gateway { .. })));
        let stored =
            crate::application::usecases::invoice::cancel::tests::age_mark(world, note.id()).await;
        assert!(stored.unanswered_cancellation().is_some());
        stored
    }

    fn cancel_calls(world: &World) -> usize {
        world
            .gateway
            .calls()
            .iter()
            .filter(|call| matches!(call, Call::Cancel { .. }))
            .count()
    }

    #[tokio::test]
    async fn a_marked_note_sefaz_canceled_is_saved_canceled_by_the_check() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing()
                .failing_cancellation()
                .answering_cancellation_status(registered_cancellation()),
            ..Options::default()
        });
        let note = lose_the_cancellation_answer(&world).await;

        let response = check(&world, 0).await;

        assert_eq!(response.failed, 0);
        assert_eq!(response.data.len(), 1);
        let stored = world.invoices.stored(note.id()).unwrap();
        assert_eq!(stored.status(), Some(IssueStatus::Canceled));
        assert!(stored.unanswered_cancellation().is_none());
        assert_eq!(
            stored
                .issue()
                .unwrap()
                .cancellation
                .as_ref()
                .unwrap()
                .protocol(),
            "135260000000077"
        );
        assert!(
            world
                .invoices
                .file_kinds(note.id())
                .contains(&FileKind::CancellationXml)
        );
        assert_eq!(cancel_calls(&world), 1);
        assert_eq!(world.invoices.actions().last().unwrap().action, ACTION);
    }

    #[tokio::test]
    async fn a_marked_note_sefaz_did_not_cancel_loses_the_mark_by_the_check() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing()
                .failing_cancellation()
                .answering_cancellation_status(
                    crate::application::gateways::nfe_gateway::CancellationStatus::NotCanceled,
                ),
            ..Options::default()
        });
        let note = lose_the_cancellation_answer(&world).await;

        let response = check(&world, 0).await;

        assert_eq!(response.failed, 0);
        let stored = world.invoices.stored(note.id()).unwrap();
        assert_eq!(stored.status(), Some(IssueStatus::Authorized));
        assert!(stored.unanswered_cancellation().is_none());
        assert!(stored.issue().unwrap().cancellation.is_none());
        assert_eq!(cancel_calls(&world), 1);
        assert_eq!(world.invoices.actions().last().unwrap().action, ACTION);
    }

    #[tokio::test]
    async fn a_marked_note_sefaz_cannot_answer_about_is_left_marked_for_the_next_run() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing()
                .failing_cancellation()
                .failing_cancellation_status(),
            ..Options::default()
        });
        let note = lose_the_cancellation_answer(&world).await;
        let actions = world.invoices.actions().len();

        let response = check(&world, 0).await;

        assert_eq!(response.failed, 1);
        assert!(response.data.is_empty());
        let stored = world.invoices.stored(note.id()).unwrap();
        assert_eq!(stored.status(), Some(IssueStatus::Authorized));
        let mark = stored.unanswered_cancellation().unwrap();
        assert_eq!(
            mark.sent_at,
            note.unanswered_cancellation().unwrap().sent_at
        );
        assert_eq!(mark.failed_queries, 1);
        assert!(mark.queried_at.is_some());
        assert_eq!(world.invoices.actions().len(), actions + 1);
        assert_eq!(cancel_calls(&world), 1);
    }

    fn status_queries(world: &World) -> usize {
        world
            .gateway
            .calls()
            .iter()
            .filter(|call| matches!(call, Call::CancellationStatus { .. }))
            .count()
    }

    #[tokio::test]
    async fn a_mark_younger_than_the_wait_is_left_to_the_cancellation_still_running() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing().failing_cancellation(),
            ..Options::default()
        });
        let note = issue(&world).await;
        assert!(
            CancelInvoiceUseCase::new(world.deps.clone())
                .handle(
                    &member(world.company_id, &["invoice:update"]),
                    CancelInvoiceRequest {
                        id: note.id(),
                        reason: "Venda desfeita a pedido do comprador".to_string(),
                    },
                )
                .await
                .is_err()
        );

        let response = check(&world, 2).await;

        assert_eq!(response.failed, 0);
        assert_eq!(status_queries(&world), 0);
        assert!(
            world
                .invoices
                .stored(note.id())
                .unwrap()
                .unanswered_cancellation()
                .is_some()
        );
    }

    #[tokio::test]
    async fn after_six_failed_queries_a_mark_is_asked_once_an_hour() {
        let mut gateway = FakeNfeGateway::authorizing().failing_cancellation();
        for _ in 0..8 {
            gateway = gateway.failing_cancellation_status();
        }
        let world = world(ids(), |_| Options {
            gateway,
            ..Options::default()
        });
        lose_the_cancellation_answer(&world).await;

        for _ in 0..6 {
            assert_eq!(check(&world, 0).await.failed, 1);
        }
        assert_eq!(check(&world, 30).await.failed, 0);
        assert_eq!(status_queries(&world), 6);
        assert_eq!(check(&world, 61).await.failed, 1);
        assert_eq!(status_queries(&world), 7);
    }

    #[tokio::test]
    async fn a_mark_set_again_while_the_check_asked_sefaz_is_not_cleared() {
        let world = world(ids(), |_| Options {
            gateway: FakeNfeGateway::authorizing().failing_cancellation(),
            ..Options::default()
        });
        let note = lose_the_cancellation_answer(&world).await;
        let mut newer = world.invoices.stored(note.id()).unwrap();
        newer
            .mark_cancellation_unanswered(
                "Outro motivo informado depois",
                Utc::now() + TimeDelta::seconds(1),
            )
            .unwrap();
        world
            .invoices
            .save_with_mark(
                &newer,
                Some(IssueStatus::Authorized),
                note.unanswered_cancellation().map(|mark| mark.sent_at),
                &[],
                &ActionPerformed::new(
                    &system(world.company_id),
                    "fiscal.invoice.cancel",
                    "invoice",
                    note.id(),
                ),
            )
            .await
            .unwrap();

        let stale = clear_mark(&world.deps, &system(world.company_id), ACTION, note).await;

        assert!(matches!(
            stale,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
        assert_eq!(world.invoices.stored(newer.id()).unwrap(), newer);
    }
}
