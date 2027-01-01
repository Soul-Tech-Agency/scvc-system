use std::sync::Arc;

use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::detail::{DetailSources, InvoiceDetail, load_detail};
use super::payroll::ensure_visible;
use super::{InvoiceLabels, LabelSources, load_labels};
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::member_directory::MemberDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::ticket_directory::TicketDirectory;
use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
use crate::application::repositories::traits::tax_rule_repository::TaxRuleRepository;
use crate::application::usecases::link_suggestion::or_nothing;
use crate::enterprise::entities::invoice::Invoice;

pub struct GetInvoiceRequest {
    pub id: Uuid,
}

pub struct GetInvoiceResponse {
    pub data: Invoice,
    pub labels: InvoiceLabels,
    pub detail: InvoiceDetail,
}

pub struct GetInvoiceUseCase {
    invoice_repository: Arc<dyn InvoiceRepository>,
    tax_rule_repository: Arc<dyn TaxRuleRepository>,
    finance: Arc<dyn FinanceDirectory>,
    partners: Arc<dyn PartnerDirectory>,
    members: Arc<dyn MemberDirectory>,
    tickets: Arc<dyn TicketDirectory>,
    storage: Arc<dyn FileStorage>,
    retention_purge: bool,
}

impl GetInvoiceUseCase {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        invoice_repository: Arc<dyn InvoiceRepository>,
        tax_rule_repository: Arc<dyn TaxRuleRepository>,
        finance: Arc<dyn FinanceDirectory>,
        partners: Arc<dyn PartnerDirectory>,
        members: Arc<dyn MemberDirectory>,
        tickets: Arc<dyn TicketDirectory>,
        storage: Arc<dyn FileStorage>,
        retention_purge: bool,
    ) -> Self {
        Self {
            invoice_repository,
            tax_rule_repository,
            finance,
            partners,
            members,
            tickets,
            storage,
            retention_purge,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetInvoiceRequest,
    ) -> Result<GetInvoiceResponse, UseCaseError> {
        actor.require("invoice:read")?;

        let invoice = self
            .invoice_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("invoice"))?;
        ensure_visible(self.finance.as_ref(), actor, &invoice).await?;
        let labels = self.load(actor, &invoice).await?;
        let detail = load_detail(
            &DetailSources {
                invoices: self.invoice_repository.as_ref(),
                finance: self.finance.as_ref(),
                partners: self.partners.as_ref(),
                members: self.members.as_ref(),
                tickets: self.tickets.as_ref(),
                storage: self.storage.as_ref(),
                retention_purge: self.retention_purge,
            },
            actor,
            &invoice,
            labels.details(&invoice),
        )
        .await?;

        Ok(GetInvoiceResponse {
            data: invoice,
            labels,
            detail,
        })
    }

    /// The same labels, for the answer of a write: empty for who doesn't read notes, and when they
    /// can't be read, because the note is already saved.
    pub async fn labels_of_saved(&self, actor: &Actor, invoice: &Invoice) -> InvoiceLabels {
        if !actor.has("invoice:read") {
            return InvoiceLabels::default();
        }
        or_nothing(actor.company_id(), self.load(actor, invoice)).await
    }

    async fn load(&self, actor: &Actor, invoice: &Invoice) -> Result<InvoiceLabels, UseCaseError> {
        load_labels(
            LabelSources {
                invoices: self.invoice_repository.as_ref(),
                tax_rules: self.tax_rule_repository.as_ref(),
                finance: self.finance.as_ref(),
                partners: self.partners.as_ref(),
            },
            actor,
            std::slice::from_ref(invoice),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::storage::InMemoryFileStorage;

    use super::*;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::ports::fakes::member_directory::FakeMemberDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::fakes::ticket_directory::FakeTicketDirectory;
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::repositories::fakes::tax_rule_repository::FakeTaxRuleRepository;
    use crate::application::usecases::fixtures::{member, received};
    use crate::application::usecases::invoice::issue::tests::{Options, ids, world};
    use crate::enterprise::value_objects::invoice::{FileKind, IssueStatus};

    fn usecase(invoices: Arc<FakeInvoiceRepository>) -> GetInvoiceUseCase {
        GetInvoiceUseCase::new(
            invoices,
            Arc::new(FakeTaxRuleRepository::default()),
            Arc::new(FakeFinanceDirectory::default()),
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(FakeMemberDirectory::default()),
            Arc::new(FakeTicketDirectory::default()),
            Arc::new(InMemoryFileStorage::default()),
            false,
        )
    }

    #[tokio::test]
    async fn an_issued_note_comes_with_its_answers_rule_and_buyer_names() {
        let ids = ids();
        let world = world(ids, |_| Options::default());
        let issued = crate::application::usecases::invoice::issue::IssueInvoiceUseCase::new(
            world.deps.clone(),
        )
        .handle(
            &member(world.company_id, &["invoice:create"]),
            crate::application::usecases::invoice::issue::IssueInvoiceRequest {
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
        .data;

        let response = GetInvoiceUseCase::new(
            world.deps.invoices.clone(),
            world.deps.tax_rules.clone(),
            world.deps.finance.clone(),
            world.deps.partners.clone(),
            Arc::new(FakeMemberDirectory::default()),
            world.deps.tickets.clone(),
            Arc::new(InMemoryFileStorage::default()),
            false,
        )
        .handle(
            &member(world.company_id, &["invoice:read"]),
            GetInvoiceRequest { id: issued.id() },
        )
        .await
        .unwrap();

        assert_eq!(response.data.issue().unwrap().answers.len(), 1);
        assert_eq!(
            response.labels.recipient(&response.data),
            Some("João da Silva")
        );
        assert_eq!(response.labels.recipient_id(&response.data), Some(ids.2));
        assert!(response.labels.tax_rule(&response.data).is_some());
        assert!(
            response
                .labels
                .files(&response.data)
                .iter()
                .any(|file| file.kind == FileKind::Danfe)
        );
    }

    #[tokio::test]
    async fn an_authorized_note_reads_and_downloads_the_same_after_its_buyer_loses_his_document() {
        use crate::application::usecases::fixtures::{FARMER_CPF, without_document};
        use crate::application::usecases::invoice::download::{
            DownloadFormat, DownloadInvoiceRequest, DownloadInvoiceUseCase,
        };
        use crate::application::usecases::invoice::issue::tests::buyer;

        let ids = ids();
        let world = world(ids, |_| Options::default());
        let issued = crate::application::usecases::invoice::issue::IssueInvoiceUseCase::new(
            world.deps.clone(),
        )
        .handle(
            &member(world.company_id, &["invoice:create"]),
            crate::application::usecases::invoice::issue::IssueInvoiceRequest {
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
        .data;
        let reader = member(world.company_id, &["invoice:read"]);
        let get = GetInvoiceUseCase::new(
            world.deps.invoices.clone(),
            world.deps.tax_rules.clone(),
            world.deps.finance.clone(),
            world.deps.partners.clone(),
            Arc::new(FakeMemberDirectory::default()),
            world.deps.tickets.clone(),
            Arc::new(InMemoryFileStorage::default()),
            false,
        );
        let download = DownloadInvoiceUseCase::new(
            world.deps.invoices.clone(),
            world.deps.gateway.clone(),
            Arc::new(InMemoryFileStorage::default()),
            world.deps.finance.clone(),
        );
        let files = || async {
            let mut files = Vec::new();
            for format in [DownloadFormat::Xml, DownloadFormat::Pdf] {
                let file = download
                    .handle(
                        &reader,
                        DownloadInvoiceRequest {
                            id: issued.id(),
                            format,
                        },
                    )
                    .await
                    .unwrap();
                files.push((file.file_name, file.data.bytes));
            }
            files
        };
        let before = files().await;
        let stored = world.invoices.stored(issued.id()).unwrap();
        let calls = world.gateway.calls().len();

        world
            .partners
            .replace(world.company_id, without_document(buyer(ids.2)));
        let response = get
            .handle(&reader, GetInvoiceRequest { id: issued.id() })
            .await
            .unwrap();

        assert_eq!(response.data, stored);
        assert_eq!(
            response
                .data
                .recipient_document()
                .map(|document| document.as_str()),
            Some(FARMER_CPF)
        );
        assert_eq!(response.data.status(), Some(IssueStatus::Authorized));
        assert_eq!(
            response.labels.recipient(&response.data),
            Some("João da Silva")
        );
        assert_eq!(files().await, before);
        assert_eq!(world.gateway.calls().len(), calls);
    }

    #[tokio::test]
    async fn a_removed_note_or_one_of_another_company_is_not_found() {
        let company_id = Uuid::now_v7();
        let mut removed = received(company_id, None);
        removed.remove().unwrap();
        let other = received(Uuid::now_v7(), None);
        let usecase = usecase(Arc::new(FakeInvoiceRepository::with(vec![
            removed.clone(),
            other.clone(),
        ])));
        let actor = member(company_id, &["invoice:read"]);

        for id in [removed.id(), other.id()] {
            assert!(matches!(
                usecase.handle(&actor, GetInvoiceRequest { id }).await,
                Err(UseCaseError::NotFound("invoice"))
            ));
        }
        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &[]),
                    GetInvoiceRequest { id: other.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("invoice:read"))
        ));
    }

    use chrono::{TimeZone, Utc};
    use shared_kernel::value_objects::PAYROLL_READ;

    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory as Partners;
    use crate::application::ports::finance_directory::{OperationRef, TitleKind, TitleRef};
    use crate::application::ports::partner_directory::PartnerRef;
    use crate::application::ports::ticket_directory::WeighedTicket;
    use crate::application::repositories::traits::invoice_repository::{
        NoteTicket, ReceivedDetails,
    };
    use crate::application::usecases::fixtures::{
        FARMER_CPF, date, document, owner, purchase, received_data,
    };
    use crate::application::usecases::invoice::detail::{
        Duplicatas, Protocol, PurchaseView, TitleView,
    };
    use crate::application::usecases::invoice::ticket::TicketView;
    use crate::enterprise::value_objects::invoice::{InvoiceOperation, OperationKind};

    fn details(kept_by: Option<Uuid>) -> ReceivedDetails {
        ReceivedDetails {
            company_role: "recipient".to_string(),
            source: "xml".to_string(),
            signature: if kept_by.is_some() {
                "invalid"
            } else {
                "valid"
            }
            .to_string(),
            signature_problem: kept_by.map(|_| "digest_mismatch".to_string()),
            signature_kept_by: kept_by,
            signature_kept_at: kept_by
                .map(|_| Utc.with_ymd_and_hms(2026, 10, 2, 12, 0, 0).unwrap()),
            protocol_status: Some(100),
            protocol_number: Some("135261000000001".to_string()),
            duplicatas: "read".to_string(),
            duplicatas_count: 2,
            duplicatas_total: 2_196_000,
        }
    }

    fn title(payroll: bool) -> TitleRef {
        TitleRef {
            id: Uuid::now_v7(),
            kind: TitleKind::Payable,
            description: "Compra de adubo".to_string(),
            payroll,
        }
    }

    fn operation(kind: OperationKind) -> OperationRef {
        OperationRef {
            kind,
            id: Uuid::now_v7(),
            date: date("2026-10-01"),
            label: "Compra 12".to_string(),
        }
    }

    struct Setup {
        invoices: FakeInvoiceRepository,
        finance: FakeFinanceDirectory,
        partners: Partners,
        members: FakeMemberDirectory,
        tickets: FakeTicketDirectory,
        retention_purge: bool,
    }

    impl Setup {
        fn new(invoices: FakeInvoiceRepository) -> Self {
            Self {
                invoices,
                finance: FakeFinanceDirectory::default(),
                partners: Partners::default(),
                members: FakeMemberDirectory::default(),
                tickets: FakeTicketDirectory::default(),
                retention_purge: false,
            }
        }

        fn usecase(self) -> GetInvoiceUseCase {
            GetInvoiceUseCase::new(
                Arc::new(self.invoices),
                Arc::new(FakeTaxRuleRepository::default()),
                Arc::new(self.finance),
                Arc::new(self.partners),
                Arc::new(self.members),
                Arc::new(self.tickets),
                Arc::new(InMemoryFileStorage::default()),
                self.retention_purge,
            )
        }
    }

    /// A note tied to the ticket "48213", read with these permissions.
    async fn ticket_shown(
        granted: &[&str],
        weighed: impl FnOnce(NoteTicket) -> Option<WeighedTicket>,
    ) -> Option<TicketView> {
        let company_id = Uuid::now_v7();
        let note = received(company_id, None);
        let tied = NoteTicket {
            id: Uuid::nil(),
            code: "48213".to_string(),
        };
        let mut setup = Setup::new(
            FakeInvoiceRepository::with(vec![note.clone()]).with_ticket(note.id(), tied.clone()),
        );
        if let Some(ticket) = weighed(tied) {
            setup.tickets = FakeTicketDirectory::default().with_weighed(company_id, ticket);
        }
        setup
            .usecase()
            .handle(
                &member(company_id, granted),
                GetInvoiceRequest { id: note.id() },
            )
            .await
            .unwrap()
            .detail
            .ticket
    }

    #[tokio::test]
    async fn a_corrected_ticket_is_shown_as_it_is_now_and_only_to_who_reads_tickets() {
        let corrected = |tied: NoteTicket| {
            Some(WeighedTicket {
                id: tied.id,
                code: "48231".to_string(),
                inbound: false,
                weighed_at: Utc.with_ymd_and_hms(2026, 10, 28, 12, 0, 0).unwrap(),
                final_weight_grams: Some(29_650_000),
            })
        };

        let shown = ticket_shown(&["invoice:read", "ticket:read"], corrected).await;
        let hidden = ticket_shown(&["invoice:read"], corrected).await;

        assert_eq!(
            shown,
            Some(TicketView {
                id: Uuid::nil(),
                code: "48231".to_string(),
                day: Some(date("2026-10-28")),
                weight_grams: Some(29_650_000),
                inbound: Some(false),
                removed: false,
            })
        );
        assert_eq!(hidden, None);
    }

    #[tokio::test]
    async fn a_removed_ticket_stays_marked() {
        let shown = ticket_shown(&["invoice:read", "ticket:read"], |_| None).await;

        assert_eq!(
            shown,
            Some(TicketView {
                id: Uuid::nil(),
                code: "48213".to_string(),
                day: None,
                weight_grams: None,
                inbound: None,
                removed: true,
            })
        );
    }

    #[tokio::test]
    async fn an_imported_note_comes_with_its_signature_protocol_duplicatas_and_title() {
        let company_id = Uuid::now_v7();
        let ana = Uuid::now_v7();
        let note = received(company_id, None);
        let made = title(false);
        let mut setup = Setup::new(
            FakeInvoiceRepository::with(vec![note.clone()])
                .with_details(note.id(), details(Some(ana))),
        );
        setup.finance = FakeFinanceDirectory::default().with_title_from_note(
            company_id,
            note.id(),
            made.clone(),
        );
        setup.members = FakeMemberDirectory::default().with(company_id, ana, "Ana Souza");

        let detail = setup
            .usecase()
            .handle(
                &member(company_id, &["invoice:read", "title:read"]),
                GetInvoiceRequest { id: note.id() },
            )
            .await
            .unwrap()
            .detail;

        assert_eq!(detail.signature_problem.as_deref(), Some("digest_mismatch"));
        assert_eq!(detail.signature_kept_by, Some(ana));
        assert_eq!(detail.signature_kept_by_name.as_deref(), Some("Ana Souza"));
        assert!(detail.signature_kept_at.is_some());
        assert_eq!(
            detail.protocol,
            Some(Protocol {
                status: 100,
                number: "135261000000001".to_string()
            })
        );
        assert_eq!(
            detail.duplicatas,
            Some(Duplicatas {
                state: "read".to_string(),
                count: Some(2),
                total: Some(2_196_000)
            })
        );
        assert_eq!(detail.title, Some(TitleView::Visible(made)));
        assert!(!detail.purge_on_removal);
    }

    #[tokio::test]
    async fn the_title_is_hidden_without_title_read_and_a_payroll_title_without_payroll_read() {
        let company_id = Uuid::now_v7();
        let note = received(company_id, None);
        for (payroll, granted, hidden) in [
            (false, vec!["invoice:read"], true),
            (false, vec!["invoice:read", "title:read"], false),
            (true, vec!["invoice:read", "title:read"], true),
            (
                true,
                vec!["invoice:read", "title:read", PAYROLL_READ],
                false,
            ),
        ] {
            let mut setup = Setup::new(
                FakeInvoiceRepository::with(vec![note.clone()])
                    .with_details(note.id(), details(None)),
            );
            setup.finance = FakeFinanceDirectory::default().with_title_from_note(
                company_id,
                note.id(),
                title(payroll),
            );

            let detail = setup
                .usecase()
                .handle(
                    &member(company_id, &granted),
                    GetInvoiceRequest { id: note.id() },
                )
                .await
                .unwrap()
                .detail;

            assert_eq!(
                detail.title == Some(TitleView::Hidden),
                hidden,
                "{granted:?} payroll {payroll}"
            );
            assert!(detail.title.is_some());
        }
    }

    #[tokio::test]
    async fn the_purchase_shows_to_who_reads_it_and_the_others_only_know_it_holds_the_note() {
        let company_id = Uuid::now_v7();
        let id = Uuid::now_v7();
        let linked = Some(InvoiceOperation::Purchase(id));
        let of_supplies = Some(InvoiceOperation::InputPurchase(id));
        for (supplies, operation, opened_from_note, status, holds) in [
            (false, None, true, "pending", true),
            (false, linked, true, "reverted", true),
            (false, linked, false, "pending", true),
            (false, linked, true, "canceled", false),
            (true, None, true, "registered", true),
            (true, of_supplies, true, "reverted", true),
            (true, of_supplies, false, "registered", true),
            (true, of_supplies, true, "canceled", false),
        ] {
            let (permission, other) = if supplies {
                ("input_purchase:read", "purchase:read")
            } else {
                ("purchase:read", "input_purchase:read")
            };
            let note = received(company_id, operation);
            let found = purchase(id, status, opened_from_note);
            for (granted, expected) in [
                (
                    vec!["invoice:read", permission],
                    Some(PurchaseView::Visible(found.clone())),
                ),
                (
                    vec!["invoice:read", other],
                    holds.then_some(PurchaseView::Hidden),
                ),
            ] {
                let mut setup = Setup::new(FakeInvoiceRepository::with(vec![note.clone()]));
                let finance = FakeFinanceDirectory::default();
                let opened_from = opened_from_note.then_some(note.id());
                setup.finance = if supplies {
                    finance.with_input_purchase(company_id, opened_from, found.clone())
                } else {
                    finance.with_purchase(company_id, opened_from, found.clone())
                };

                let detail = setup
                    .usecase()
                    .handle(
                        &member(company_id, &granted),
                        GetInvoiceRequest { id: note.id() },
                    )
                    .await
                    .unwrap()
                    .detail;

                let (shown, none) = if supplies {
                    (detail.input_purchase, detail.purchase)
                } else {
                    (detail.purchase, detail.input_purchase)
                };
                assert_eq!(shown, expected, "{status} {granted:?}");
                assert_eq!(none, None);
            }
        }
    }

    #[tokio::test]
    async fn a_note_from_before_the_import_is_not_checked_and_an_unknown_keeper_has_no_name() {
        let company_id = Uuid::now_v7();
        let old = received(company_id, None);
        let kept = received(company_id, None);
        let bill = title(false);
        let mut setup = Setup::new(
            FakeInvoiceRepository::with(vec![old.clone(), kept.clone()])
                .with_details(kept.id(), details(Some(Uuid::now_v7()))),
        );
        setup.finance = FakeFinanceDirectory::default().with_title_from_note(
            company_id,
            old.id(),
            bill.clone(),
        );
        let usecase = setup.usecase();
        let actor = owner(company_id);

        let old_detail = usecase
            .handle(&actor, GetInvoiceRequest { id: old.id() })
            .await
            .unwrap()
            .detail;
        let kept_detail = usecase
            .handle(&actor, GetInvoiceRequest { id: kept.id() })
            .await
            .unwrap()
            .detail;

        assert_eq!(
            old_detail.duplicatas,
            Some(Duplicatas {
                state: "not_checked".to_string(),
                count: None,
                total: None
            })
        );
        assert_eq!(old_detail.title, Some(TitleView::Visible(bill)));
        assert_eq!(old_detail.protocol, None);
        assert_eq!(old_detail.signature_kept_by, None);
        assert!(kept_detail.signature_kept_by.is_some());
        assert_eq!(kept_detail.signature_kept_by_name, None);
    }

    #[tokio::test]
    async fn an_unlinked_note_suggests_its_only_open_operation_to_who_may_link_it() {
        let company_id = Uuid::now_v7();
        let partner_id = Uuid::now_v7();
        let note = received(company_id, None);
        let purchase = operation(OperationKind::Purchase);
        let partner = PartnerRef {
            id: partner_id,
            name: "João da Silva".to_string(),
            document: document(FARMER_CPF),
            removed: false,
        };
        let build = |extra: Option<(OperationRef, Option<Invoice>)>| {
            let mut notes = vec![note.clone()];
            let mut finance = FakeFinanceDirectory::default().with_candidate(
                company_id,
                partner_id,
                2_196_000,
                purchase.clone(),
                false,
            );
            if let Some((other, linked)) = extra {
                finance = finance.with_candidate(company_id, partner_id, 2_196_000, other, false);
                notes.extend(linked);
            }
            let mut setup = Setup::new(FakeInvoiceRepository::with(notes));
            setup.finance = finance;
            setup.partners = Partners::default().with_ref(company_id, partner.clone());
            setup.usecase()
        };
        let updater = member(
            company_id,
            &["invoice:read", "invoice:update", "purchase:read"],
        );
        let reader = member(company_id, &["invoice:read", "purchase:read"]);
        let request = || GetInvoiceRequest { id: note.id() };

        let suggested = build(None)
            .handle(&updater, request())
            .await
            .unwrap()
            .detail;
        let to_reader = build(None).handle(&reader, request()).await.unwrap().detail;
        let second = operation(OperationKind::Purchase);
        let two_open = build(Some((second.clone(), None)))
            .handle(&updater, request())
            .await
            .unwrap()
            .detail;
        let already = received(company_id, Some(InvoiceOperation::Purchase(second.id)));
        let one_open = build(Some((second, Some(already))))
            .handle(&updater, request())
            .await
            .unwrap()
            .detail;

        assert_eq!(suggested.link_suggestion, Some(purchase.clone()));
        assert_eq!(to_reader.link_suggestion, None);
        assert_eq!(two_open.link_suggestion, None);
        assert_eq!(one_open.link_suggestion, Some(purchase));
    }

    #[tokio::test]
    async fn a_note_that_made_a_bill_or_is_held_by_its_purchase_suggests_nothing() {
        let company_id = Uuid::now_v7();
        let partner_id = Uuid::now_v7();
        let note = received(company_id, None);
        for (made_a_bill, opened, suggests) in [
            (false, None, true),
            (true, None, false),
            (false, Some("pending"), false),
            (false, Some("reverted"), false),
            (false, Some("canceled"), true),
        ] {
            for actor in [
                owner(company_id),
                member(
                    company_id,
                    &["invoice:read", "invoice:update", "freight:read"],
                ),
            ] {
                let mut finance = FakeFinanceDirectory::default().with_candidate(
                    company_id,
                    partner_id,
                    2_196_000,
                    operation(OperationKind::Freight),
                    false,
                );
                if made_a_bill {
                    finance = finance.with_title_from_note(company_id, note.id(), title(false));
                }
                if let Some(status) = opened {
                    finance = finance.with_purchase(
                        company_id,
                        Some(note.id()),
                        purchase(Uuid::now_v7(), status, true),
                    );
                }
                let mut setup = Setup::new(
                    FakeInvoiceRepository::with(vec![note.clone()])
                        .with_details(note.id(), details(None)),
                );
                setup.finance = finance;
                setup.partners = Partners::default().with_ref(
                    company_id,
                    PartnerRef {
                        id: partner_id,
                        name: "João da Silva".to_string(),
                        document: document(FARMER_CPF),
                        removed: false,
                    },
                );

                let suggestion = setup
                    .usecase()
                    .handle(&actor, GetInvoiceRequest { id: note.id() })
                    .await
                    .unwrap()
                    .detail
                    .link_suggestion;

                assert_eq!(
                    suggestion.is_some(),
                    suggests,
                    "bill {made_a_bill}, purchase {opened:?}"
                );
            }
        }
    }

    #[tokio::test]
    async fn a_failed_search_shows_the_note_without_a_suggestion() {
        let company_id = Uuid::now_v7();
        let note = received(company_id, None);
        let mut setup = Setup::new(FakeInvoiceRepository::with(vec![note.clone()]));
        setup.finance = FakeFinanceDirectory::failing_to_match();
        setup.partners = Partners::default().with_ref(
            company_id,
            PartnerRef {
                id: Uuid::now_v7(),
                name: "João da Silva".to_string(),
                document: document(FARMER_CPF),
                removed: false,
            },
        );

        let shown = setup
            .usecase()
            .handle(&owner(company_id), GetInvoiceRequest { id: note.id() })
            .await
            .unwrap();

        assert_eq!(shown.data.id(), note.id());
        assert_eq!(shown.detail.link_suggestion, None);
    }

    #[tokio::test]
    async fn a_note_linked_to_a_payroll_title_is_not_found_without_payroll_read() {
        let company_id = Uuid::now_v7();
        let payroll = operation(OperationKind::Title);
        let note = received(company_id, Some(InvoiceOperation::Title(payroll.id)));
        let build = || {
            let mut setup = Setup::new(FakeInvoiceRepository::with(vec![note.clone()]));
            setup.finance = FakeFinanceDirectory::default().with_candidate(
                company_id,
                Uuid::now_v7(),
                1,
                payroll.clone(),
                true,
            );
            setup.usecase()
        };

        let hidden = build()
            .handle(
                &member(company_id, &["invoice:read"]),
                GetInvoiceRequest { id: note.id() },
            )
            .await;
        let shown = build()
            .handle(
                &member(company_id, &["invoice:read", PAYROLL_READ]),
                GetInvoiceRequest { id: note.id() },
            )
            .await;

        assert!(matches!(hidden, Err(UseCaseError::NotFound("invoice"))));
        assert!(shown.is_ok());
    }

    #[tokio::test]
    async fn a_note_says_whether_its_xml_is_of_an_entry_and_nothing_without_one() {
        use crate::application::usecases::fixtures::COMPANY_CNPJ;
        use crate::application::usecases::import::tests::{SUPPLIER_CNPJ, nfe_key, xml};

        let company_id = Uuid::now_v7();
        let key = nfe_key(SUPPLIER_CNPJ, 5120);
        let exit = xml(&key, SUPPLIER_CNPJ, COMPANY_CNPJ, "31500.00", 1, "");
        let entry = String::from_utf8(exit.clone())
            .unwrap()
            .replace("<tpNF>1</tpNF>", "<tpNF>0</tpNF>")
            .into_bytes();
        for (kept, expected) in [
            (Some(entry), Some(true)),
            (Some(exit), Some(false)),
            (Some(b"<NFe/>".to_vec()), None),
            (None, None),
        ] {
            let note = received(company_id, None);
            let mut invoices = FakeInvoiceRepository::with(vec![note.clone()]);
            if let Some(bytes) = &kept {
                invoices = invoices.with_file(note.id(), FileKind::ReceivedXml, bytes);
            }

            let detail = Setup::new(invoices)
                .usecase()
                .handle(
                    &member(company_id, &["invoice:read"]),
                    GetInvoiceRequest { id: note.id() },
                )
                .await
                .unwrap()
                .detail;

            assert_eq!(detail.is_entry, expected);
        }
    }

    #[tokio::test]
    async fn purge_on_removal_needs_the_period_over_and_the_purge_enabled() {
        let company_id = Uuid::now_v7();
        let old = Invoice::received(
            company_id,
            crate::enterprise::entities::invoice::ReceivedData {
                issued_on: date("2019-05-01"),
                ..received_data(1)
            },
            None,
        )
        .unwrap();
        let recent = received(company_id, None);
        let answer = |enabled: bool, note: &Invoice| {
            let mut setup = Setup::new(FakeInvoiceRepository::with(vec![
                old.clone(),
                recent.clone(),
            ]));
            setup.retention_purge = enabled;
            let id = note.id();
            async move {
                setup
                    .usecase()
                    .handle(&owner(company_id), GetInvoiceRequest { id })
                    .await
                    .unwrap()
                    .detail
                    .purge_on_removal
            }
        };

        assert!(answer(true, &old).await);
        assert!(!answer(false, &old).await);
        assert!(!answer(true, &recent).await);
    }
}
