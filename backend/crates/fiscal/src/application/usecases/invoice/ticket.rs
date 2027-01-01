use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::payroll::ensure_visible;
use super::update::FinanceTitleGuard;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::ticket_directory::{TicketDirectory, WeighedTicket};
use crate::application::repositories::traits::import_repository::TitleGuard;
use crate::application::repositories::traits::invoice_repository::{InvoiceRepository, NoteTicket};
use crate::application::usecases::invalid;
use crate::application::usecases::profile::company_document;
use crate::enterprise::entities::certificate::brasilia_date;
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::value_objects::invoice::InvoiceKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketView {
    pub id: Uuid,
    pub code: String,
    pub day: Option<NaiveDate>,
    pub weight_grams: Option<i64>,
    /// `false`: corrected to an exit after the tie. `None`: removed at the scale.
    pub inbound: Option<bool>,
    pub removed: bool,
}

impl From<WeighedTicket> for TicketView {
    fn from(ticket: WeighedTicket) -> Self {
        Self {
            id: ticket.id,
            code: ticket.code,
            day: Some(brasilia_date(ticket.weighed_at)),
            weight_grams: ticket.final_weight_grams,
            inbound: Some(ticket.inbound),
            removed: false,
        }
    }
}

/// The note's ticket as the scale has it now; of one removed there, only the code is left (AC-27).
pub async fn ticket_of(
    invoices: &dyn InvoiceRepository,
    tickets: &dyn TicketDirectory,
    company_id: Uuid,
    invoice_id: Uuid,
) -> Result<Option<TicketView>, UseCaseError> {
    let Some(tied) = invoices.ticket(company_id, invoice_id).await? else {
        return Ok(None);
    };
    Ok(Some(match tickets.weighed(company_id, tied.id).await? {
        Some(ticket) => ticket.into(),
        None => TicketView {
            id: tied.id,
            code: tied.code,
            day: None,
            weight_grams: None,
            inbound: None,
            removed: true,
        },
    }))
}

fn ticket_json(ticket: &NoteTicket) -> Value {
    json!({ "ticket_id": ticket.id, "scale_code": ticket.code })
}

/// The note, for who may tie and untie its ticket (AC-38).
async fn note_to_change(
    invoices: &dyn InvoiceRepository,
    finance: &dyn FinanceDirectory,
    actor: &Actor,
    id: Uuid,
) -> Result<Invoice, UseCaseError> {
    actor.require("invoice:update")?;
    actor.require("ticket:read")?;
    let invoice = invoices
        .find_by_id(actor.company_id(), id)
        .await?
        .ok_or(UseCaseError::NotFound("invoice"))?;
    ensure_visible(finance, actor, &invoice).await?;
    Ok(invoice)
}

pub struct TieTicketRequest {
    pub id: Uuid,
    pub ticket_id: Uuid,
}

pub struct TieTicketResponse {
    pub data: TicketView,
}

pub struct TieTicketUseCase {
    invoice_repository: Arc<dyn InvoiceRepository>,
    finance: Arc<dyn FinanceDirectory>,
    companies: Arc<dyn CompanyDirectory>,
    tickets: Arc<dyn TicketDirectory>,
}

impl TieTicketUseCase {
    pub fn new(
        invoice_repository: Arc<dyn InvoiceRepository>,
        finance: Arc<dyn FinanceDirectory>,
        companies: Arc<dyn CompanyDirectory>,
        tickets: Arc<dyn TicketDirectory>,
    ) -> Self {
        Self {
            invoice_repository,
            finance,
            companies,
            tickets,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: TieTicketRequest,
    ) -> Result<TieTicketResponse, UseCaseError> {
        let (invoices, finance) = (self.invoice_repository.as_ref(), self.finance.as_ref());
        let invoice = note_to_change(invoices, finance, actor, request.id).await?;
        let company_id = actor.company_id();

        if !invoice.is_received()
            || invoice.kind() == InvoiceKind::Cte
            || *invoice.issuer_document()
                == company_document(self.companies.as_ref(), company_id).await?
        {
            return Err(invalid(
                "id",
                "Esta nota não pode ser ligada a um ticket: é um CT-e ou foi emitida pela própria empresa.",
            ));
        }
        let ticket = self
            .tickets
            .weighed(company_id, request.ticket_id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        if !ticket.inbound {
            return Err(invalid("ticket_id", "Escolha um ticket de entrada."));
        }
        let before = self
            .invoice_repository
            .ticket(company_id, invoice.id())
            .await?;
        if before.as_ref().is_none_or(|before| before.id != ticket.id) {
            let after = NoteTicket {
                id: ticket.id,
                code: ticket.code.clone(),
            };
            let mut action =
                ActionPerformed::new(actor, "fiscal.invoice.tie_ticket", "invoice", invoice.id())
                    .after(ticket_json(&after));
            action.before = before.as_ref().map(ticket_json);
            let guard = self
                .tickets
                .puts_in_stock(company_id, ticket.id)
                .await?
                .then(|| FinanceTitleGuard {
                    finance: self.finance.clone(),
                    actor,
                    idle_ticket: None,
                    removed_ticket: None,
                });
            self.invoice_repository
                .save_ticket(
                    &invoice,
                    before.map(|before| before.id),
                    Some(&after),
                    guard.as_ref().map(|guard| guard as &dyn TitleGuard),
                    &action,
                )
                .await?;
        }

        Ok(TieTicketResponse {
            data: ticket.into(),
        })
    }
}

pub struct UntieTicketRequest {
    pub id: Uuid,
}

pub struct UntieTicketUseCase {
    invoice_repository: Arc<dyn InvoiceRepository>,
    finance: Arc<dyn FinanceDirectory>,
}

impl UntieTicketUseCase {
    pub fn new(
        invoice_repository: Arc<dyn InvoiceRepository>,
        finance: Arc<dyn FinanceDirectory>,
    ) -> Self {
        Self {
            invoice_repository,
            finance,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UntieTicketRequest,
    ) -> Result<(), UseCaseError> {
        let (invoices, finance) = (self.invoice_repository.as_ref(), self.finance.as_ref());
        let invoice = note_to_change(invoices, finance, actor, request.id).await?;
        let Some(before) = self
            .invoice_repository
            .ticket(actor.company_id(), invoice.id())
            .await?
        else {
            return Ok(());
        };
        let action = ActionPerformed::new(
            actor,
            "fiscal.invoice.untie_ticket",
            "invoice",
            invoice.id(),
        )
        .before(ticket_json(&before));
        self.invoice_repository
            .save_ticket(&invoice, Some(before.id), None, None, &action)
            .await
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use shared_kernel::value_objects::PAYROLL_READ;

    use super::*;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::ports::fakes::ticket_directory::FakeTicketDirectory;
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::usecases::fixtures::{
        COMPANY_CNPJ, date, document, member, purchase, received, received_data,
    };
    use crate::application::usecases::invoice::issue::tests::{Options, ids, world};
    use crate::enterprise::value_objects::invoice::InvoiceOperation;

    const BOTH: [&str; 2] = ["invoice:update", "ticket:read"];
    const WITH_PAYROLL: [&str; 3] = ["invoice:update", "ticket:read", PAYROLL_READ];

    fn weighed(code: &str, inbound: bool) -> WeighedTicket {
        WeighedTicket {
            id: Uuid::now_v7(),
            code: code.to_string(),
            inbound,
            weighed_at: "2026-10-29T01:30:00Z".parse().unwrap(),
            final_weight_grams: Some(29_700_000),
        }
    }

    fn tied(ticket: &WeighedTicket) -> NoteTicket {
        NoteTicket {
            id: ticket.id,
            code: ticket.code.clone(),
        }
    }

    fn note(company_id: Uuid, number: &str, seed: u64) -> Invoice {
        let mut data = received_data(seed);
        data.number = number.to_string();
        Invoice::received(company_id, data, None).unwrap()
    }

    /// A note tied to a payroll bill, and what `finance` says of the bill.
    fn payroll_note() -> (Invoice, Arc<FakeFinanceDirectory>) {
        let (company_id, bill) = (Uuid::now_v7(), Uuid::now_v7());
        let finance = FakeFinanceDirectory::default().with_payroll_title(company_id, bill);
        let note = received(company_id, Some(InvoiceOperation::Title(bill)));
        (note, Arc::new(finance))
    }

    fn tie(
        company_id: Uuid,
        invoices: &Arc<FakeInvoiceRepository>,
        tickets: &[&WeighedTicket],
    ) -> TieTicketUseCase {
        tie_asking(
            FakeFinanceDirectory::default(),
            company_id,
            invoices,
            tickets,
        )
    }

    fn tie_asking(
        finance: FakeFinanceDirectory,
        company_id: Uuid,
        invoices: &Arc<FakeInvoiceRepository>,
        tickets: &[&WeighedTicket],
    ) -> TieTicketUseCase {
        let directory = tickets
            .iter()
            .fold(FakeTicketDirectory::default(), |directory, ticket| {
                directory.with_weighed(company_id, (*ticket).clone())
            });
        TieTicketUseCase::new(
            invoices.clone(),
            Arc::new(finance),
            Arc::new(FakeCompanyDirectory::default().with(company_id, COMPANY_CNPJ)),
            Arc::new(directory),
        )
    }

    fn is_invalid(result: Result<TieTicketResponse, UseCaseError>, at: &str) -> bool {
        matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) if field == at
        )
    }

    #[tokio::test]
    async fn a_note_gets_no_ticket_while_its_purchase_of_supplies_is_in_the_stock() {
        let (company_id, id) = (Uuid::now_v7(), Uuid::now_v7());
        let ticket = weighed("48213", true);
        let linked = Some(InvoiceOperation::InputPurchase(id));
        for (operation, opened_from_note, status, idle, refused) in [
            (None, true, "registered", false, true),
            (linked, false, "registered", false, true),
            (linked, false, "registered", true, false),
            (linked, true, "reverted", false, false),
            (linked, false, "canceled", false, false),
            (None, false, "registered", false, false),
        ] {
            for (granted, named) in [(None, None), (Some("input_purchase:read"), Some(id))] {
                let note = received(company_id, operation);
                let invoices = Arc::new(FakeInvoiceRepository::with(vec![note.clone()]));
                let mut directory =
                    FakeTicketDirectory::default().with_weighed(company_id, ticket.clone());
                if idle {
                    directory = directory.out_of_stock(ticket.id);
                }
                let finance = FakeFinanceDirectory::default().with_input_purchase(
                    company_id,
                    opened_from_note.then_some(note.id()),
                    purchase(id, status, opened_from_note),
                );
                let granted: Vec<&str> = BOTH.into_iter().chain(granted).collect();

                let tied = TieTicketUseCase::new(
                    invoices.clone(),
                    Arc::new(finance),
                    Arc::new(FakeCompanyDirectory::default().with(company_id, COMPANY_CNPJ)),
                    Arc::new(directory),
                )
                .handle(
                    &member(company_id, &granted),
                    TieTicketRequest {
                        id: note.id(),
                        ticket_id: ticket.id,
                    },
                )
                .await;

                match tied {
                    Err(UseCaseError::Detailed(refusal)) => {
                        assert!(refused, "{status}");
                        assert_eq!(refusal.code, "invoice_has_purchase");
                        assert_eq!(refusal.input_purchase_id, named);
                        assert_eq!(
                            refusal.message,
                            "Esta nota já tem uma compra de insumos, que dá entrada no estoque."
                        );
                    }
                    tied => {
                        assert!(tied.is_ok() && !refused, "{status}");
                    }
                }
            }
        }
    }

    #[tokio::test]
    async fn a_note_is_tied_to_an_inbound_ticket_and_nothing_else_changes() {
        let company_id = Uuid::now_v7();
        let note = received(company_id, None);
        let ticket = weighed("48213", true);
        let invoices = Arc::new(FakeInvoiceRepository::with(vec![note.clone()]));

        let answer = tie(company_id, &invoices, &[&ticket])
            .handle(
                &member(company_id, &BOTH),
                TieTicketRequest {
                    id: note.id(),
                    ticket_id: ticket.id,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(
            answer,
            TicketView {
                id: ticket.id,
                code: "48213".to_string(),
                day: Some(date("2026-10-28")),
                weight_grams: Some(29_700_000),
                inbound: Some(true),
                removed: false,
            }
        );
        assert_eq!(
            invoices.ticket(company_id, note.id()).await.unwrap(),
            Some(tied(&ticket))
        );
        assert_eq!(invoices.stored(note.id()), Some(note.clone()));
        let actions = invoices.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "fiscal.invoice.tie_ticket");
        assert_eq!(actions[0].entity_id, note.id());
        assert_eq!(actions[0].before, None);
        assert_eq!(
            actions[0].after,
            Some(json!({ "ticket_id": ticket.id, "scale_code": "48213" }))
        );
    }

    #[tokio::test]
    async fn another_ticket_takes_the_place_of_the_first_and_the_same_one_writes_nothing() {
        let company_id = Uuid::now_v7();
        let note = received(company_id, None);
        let (first, second) = (weighed("48213", true), weighed("48214", true));
        let invoices = Arc::new(
            FakeInvoiceRepository::with(vec![note.clone()]).with_ticket(note.id(), tied(&first)),
        );
        let usecase = tie(company_id, &invoices, &[&first, &second]);
        let actor = member(company_id, &BOTH);

        for ticket_id in [first.id, second.id, second.id] {
            usecase
                .handle(
                    &actor,
                    TieTicketRequest {
                        id: note.id(),
                        ticket_id,
                    },
                )
                .await
                .unwrap();
        }

        assert_eq!(
            invoices.ticket(company_id, note.id()).await.unwrap(),
            Some(tied(&second))
        );
        let actions = invoices.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].before, Some(ticket_json(&tied(&first))));
        assert_eq!(actions[0].after, Some(ticket_json(&tied(&second))));
    }

    #[tokio::test]
    async fn an_exit_a_removed_or_another_companys_ticket_is_refused() {
        let company_id = Uuid::now_v7();
        let note = received(company_id, None);
        let exit = weighed("48215", false);
        let invoices = Arc::new(FakeInvoiceRepository::with(vec![note.clone()]));
        let usecase = tie(company_id, &invoices, &[&exit]);
        let actor = member(company_id, &BOTH);
        let request = |ticket_id| TieTicketRequest {
            id: note.id(),
            ticket_id,
        };

        let outbound = usecase.handle(&actor, request(exit.id)).await;
        let not_there = usecase.handle(&actor, request(Uuid::now_v7())).await;

        assert!(is_invalid(outbound, "ticket_id"));
        assert!(matches!(not_there, Err(UseCaseError::NotFound("ticket"))));
        assert!(invoices.actions().is_empty());
    }

    #[tokio::test]
    async fn a_cte_and_a_note_of_the_company_itself_have_no_ticket() {
        let company_id = Uuid::now_v7();
        let ticket = weighed("48213", true);
        let mut cte = received_data(1);
        cte.kind = InvoiceKind::Cte;
        let mut own = received_data(2);
        own.issuer_document = document(COMPANY_CNPJ);
        let notes = [cte, own].map(|data| Invoice::received(company_id, data, None).unwrap());
        let invoices = Arc::new(FakeInvoiceRepository::with(notes.to_vec()));
        let usecase = tie(company_id, &invoices, &[&ticket]);

        for note in &notes {
            let refused = usecase
                .handle(
                    &member(company_id, &BOTH),
                    TieTicketRequest {
                        id: note.id(),
                        ticket_id: ticket.id,
                    },
                )
                .await;

            assert!(is_invalid(refused, "id"), "{:?}", note.kind());
        }
        assert!(invoices.actions().is_empty());
    }

    #[tokio::test]
    async fn a_note_issued_here_has_no_ticket() {
        let world = world(ids(), |_| Options::default());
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
        let ticket = weighed("48213", true);

        let refused = tie(world.company_id, &world.invoices, &[&ticket])
            .handle(
                &member(world.company_id, &BOTH),
                TieTicketRequest {
                    id: issued.id(),
                    ticket_id: ticket.id,
                },
            )
            .await;

        assert!(is_invalid(refused, "id"));
    }

    #[tokio::test]
    async fn a_ticket_of_another_note_is_refused_with_its_number() {
        let company_id = Uuid::now_v7();
        let (first, second) = (note(company_id, "4820", 1), note(company_id, "4821", 2));
        let ticket = weighed("48213", true);
        let invoices = Arc::new(
            FakeInvoiceRepository::with(vec![first.clone(), second.clone()])
                .with_ticket(first.id(), tied(&ticket)),
        );

        let refused = tie(company_id, &invoices, &[&ticket])
            .handle(
                &member(company_id, &BOTH),
                TieTicketRequest {
                    id: second.id(),
                    ticket_id: ticket.id,
                },
            )
            .await
            .map(|response| response.data);

        assert!(
            matches!(
                &refused,
                Err(UseCaseError::Domain(DomainError::Rule { code: "ticket_has_invoice", message }))
                    if message == "Este ticket já está ligado à nota 4820."
            ),
            "{refused:?}"
        );
        assert!(
            invoices
                .ticket(company_id, second.id())
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn untying_is_told_in_the_history_and_untying_again_writes_nothing() {
        let company_id = Uuid::now_v7();
        let note = received(company_id, None);
        let ticket = weighed("48213", true);
        let invoices = Arc::new(
            FakeInvoiceRepository::with(vec![note.clone()]).with_ticket(note.id(), tied(&ticket)),
        );
        let usecase =
            UntieTicketUseCase::new(invoices.clone(), Arc::new(FakeFinanceDirectory::default()));

        for _ in 0..2 {
            usecase
                .handle(
                    &member(company_id, &BOTH),
                    UntieTicketRequest { id: note.id() },
                )
                .await
                .unwrap();
        }

        assert!(
            invoices
                .ticket(company_id, note.id())
                .await
                .unwrap()
                .is_none()
        );
        let actions = invoices.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "fiscal.invoice.untie_ticket");
        assert_eq!(actions[0].before, Some(ticket_json(&tied(&ticket))));
        assert_eq!(actions[0].after, None);
    }

    #[tokio::test]
    async fn tying_a_note_of_a_payroll_bill_answers_not_found_to_who_cannot_read_payroll() {
        let ticket = weighed("48213", true);
        let (note, finance) = payroll_note();
        let company_id = note.company_id();
        let invoices = Arc::new(FakeInvoiceRepository::with(vec![note.clone()]));
        let mut usecase = tie(company_id, &invoices, &[&ticket]);
        usecase.finance = finance;
        let request = || TieTicketRequest {
            id: note.id(),
            ticket_id: ticket.id,
        };

        let refused = usecase.handle(&member(company_id, &BOTH), request()).await;

        assert!(matches!(refused, Err(UseCaseError::NotFound("invoice"))));
        assert!(invoices.actions().is_empty());

        let tied = usecase
            .handle(&member(company_id, &WITH_PAYROLL), request())
            .await;

        assert_eq!(tied.unwrap().data.id, ticket.id);
        assert_eq!(invoices.actions().len(), 1);
    }

    #[tokio::test]
    async fn untying_a_note_of_a_payroll_bill_answers_not_found_to_who_cannot_read_payroll() {
        let ticket = weighed("48213", true);
        let (note, finance) = payroll_note();
        let company_id = note.company_id();
        let invoices = Arc::new(
            FakeInvoiceRepository::with(vec![note.clone()]).with_ticket(note.id(), tied(&ticket)),
        );
        let usecase = UntieTicketUseCase::new(invoices.clone(), finance);
        let request = || UntieTicketRequest { id: note.id() };

        let refused = usecase.handle(&member(company_id, &BOTH), request()).await;

        assert!(matches!(refused, Err(UseCaseError::NotFound("invoice"))));
        assert!(invoices.actions().is_empty());

        usecase
            .handle(&member(company_id, &WITH_PAYROLL), request())
            .await
            .unwrap();

        assert_eq!(invoices.actions().len(), 1);
    }

    #[tokio::test]
    async fn tying_and_untying_need_both_permissions_and_a_note_of_the_company() {
        let company_id = Uuid::now_v7();
        let note = received(company_id, None);
        let ticket = weighed("48213", true);
        let invoices = Arc::new(FakeInvoiceRepository::with(vec![note.clone()]));
        let stranger = Uuid::now_v7();

        for (actor, missing) in [
            (member(company_id, &["ticket:read"]), Some("invoice:update")),
            (member(company_id, &["invoice:update"]), Some("ticket:read")),
            (
                member(company_id, &["invoice_import:create"]),
                Some("invoice:update"),
            ),
            (member(stranger, &BOTH), None),
        ] {
            let tied = tie(actor.company_id(), &invoices, &[&ticket])
                .handle(
                    &actor,
                    TieTicketRequest {
                        id: note.id(),
                        ticket_id: ticket.id,
                    },
                )
                .await
                .map(|_| ());
            let untied = UntieTicketUseCase::new(
                invoices.clone(),
                Arc::new(FakeFinanceDirectory::default()),
            )
            .handle(&actor, UntieTicketRequest { id: note.id() })
            .await;

            for refused in [tied, untied] {
                match missing {
                    Some(permission) => assert!(
                        matches!(&refused, Err(UseCaseError::Forbidden(code)) if *code == permission),
                        "{refused:?}"
                    ),
                    None => assert!(
                        matches!(refused, Err(UseCaseError::NotFound("invoice"))),
                        "{refused:?}"
                    ),
                }
            }
        }
        assert!(invoices.actions().is_empty());
    }
}
