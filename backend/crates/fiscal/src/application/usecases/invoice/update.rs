use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, Detailed, DetailedStatus, UseCaseError};
use uuid::Uuid;

use super::attach::{TypedFields, checked_operation, typed_data};
use super::detail::holding_purchase;
use super::input_purchase_draft::has_ticket;
use super::payroll::ensure_visible;
use super::{PERSONAL_FIELDS, invoice_json};
use crate::application::ports::finance_directory::{FinanceDirectory, PurchaseRef};
use crate::application::ports::ticket_directory::TicketDirectory;
use crate::application::repositories::traits::import_repository::TitleGuard;
use crate::application::repositories::traits::invoice_repository::{InvoiceRepository, NoteTicket};
use crate::application::usecases::rule;
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::value_objects::invoice::{FileKind, InvoiceOperation};

#[derive(Default)]
pub struct UpdateInvoiceRequest {
    pub id: Uuid,
    pub operation: Option<Option<String>>,
    pub operation_id: Option<Option<Uuid>>,
    pub expected_operation_id: Option<Option<Uuid>>,
    pub fields: TypedFields,
}

pub struct UpdateInvoiceResponse {
    pub data: Invoice,
}

pub const HAS_TITLE: &str =
    "Esta nota já gerou uma conta. Remova a conta para ligar a nota a outra operação.";

pub const HAS_PURCHASE: &str =
    "Esta nota já tem uma compra. Para usar a nota de novo, estorne a compra.";

const ALREADY_IN_STOCK: &str = "Esta nota já tem uma compra de insumos, que dá entrada no estoque.";

/// The refusal of a note that a purchase holds.
pub fn has_purchase(actor: &Actor, purchase: InvoiceOperation) -> UseCaseError {
    naming(actor, purchase, HAS_PURCHASE)
}

/// It names the purchase to who reads its kind.
fn naming(actor: &Actor, purchase: InvoiceOperation, message: &str) -> UseCaseError {
    let refusal = Detailed::new(
        DetailedStatus::UnprocessableEntity,
        "invoice_has_purchase",
        message,
    );
    match purchase {
        InvoiceOperation::Purchase(id) if actor.has("purchase:read") => refusal.with_purchase(id),
        InvoiceOperation::InputPurchase(id) if actor.has("input_purchase:read") => {
            refusal.with_input_purchase(id)
        }
        _ => refusal,
    }
    .into()
}

pub struct FinanceTitleGuard<'a> {
    pub finance: Arc<dyn FinanceDirectory>,
    pub actor: &'a Actor,
    /// The note's ticket when it puts nothing in the stock, asked before the lock: another one found
    /// tied under it counts.
    pub idle_ticket: Option<Uuid>,
    /// The note's ticket when it was removed, asked before the lock too.
    pub removed_ticket: Option<Uuid>,
}

#[async_trait]
impl TitleGuard for FinanceTitleGuard<'_> {
    /// The purchase opened from the note lets it be linked only to itself (#154, AC-42 and AC-47;
    /// #184, AC-16); one it was linked to by hand locks nothing. The load of the note's ticket doesn't
    /// enter the stock again by a purchase of supplies (#184, AC-12).
    async fn check_link(
        &self,
        invoice_id: Uuid,
        operation: Option<InvoiceOperation>,
        tied: Option<&NoteTicket>,
    ) -> Result<(), UseCaseError> {
        let company_id = self.actor.company_id();
        let purchase =
            holding_purchase(self.finance.as_ref(), company_id, invoice_id, None).await?;
        if let Some(purchase) = purchase
            && operation != Some(purchase)
        {
            return Err(has_purchase(self.actor, purchase));
        }
        if operation.is_some()
            && self
                .finance
                .title_by_fiscal_invoice(company_id, invoice_id)
                .await?
                .is_some()
        {
            return Err(rule("invoice_has_title", HAS_TITLE));
        }
        if let Some(InvoiceOperation::InputPurchase(id)) = operation
            && let Some(ticket) = tied.filter(|ticket| self.idle_ticket != Some(ticket.id))
            && self
                .finance
                .input_purchase_of_note(company_id, invoice_id, Some(id))
                .await?
                .is_some_and(|purchase| purchase.puts_supplies_in_stock())
        {
            return Err(has_ticket(
                self.actor,
                &ticket.code,
                self.removed_ticket == Some(ticket.id),
                "ligar a nota à compra de insumos",
            ));
        }
        Ok(())
    }

    /// The purchase of supplies opened from the note, or the one it is linked to, already puts its
    /// goods in the stock (#184, AC-12).
    async fn check_tie(
        &self,
        invoice_id: Uuid,
        input_purchase: Option<Uuid>,
    ) -> Result<(), UseCaseError> {
        let purchase = self
            .finance
            .input_purchase_of_note(self.actor.company_id(), invoice_id, input_purchase)
            .await?
            .filter(PurchaseRef::puts_supplies_in_stock);
        match purchase {
            Some(purchase) => Err(naming(
                self.actor,
                InvoiceOperation::InputPurchase(purchase.id),
                ALREADY_IN_STOCK,
            )),
            None => Ok(()),
        }
    }
}

fn request_only_link(before: &serde_json::Value, invoice: &Invoice) -> bool {
    let after = invoice_json(invoice);
    let mut left = before.clone();
    let mut right = after;
    for value in [&mut left, &mut right] {
        if let Some(object) = value.as_object_mut() {
            object.remove("operation");
            object.remove("operation_id");
        }
    }
    left == right
}

pub struct UpdateInvoiceUseCase {
    invoice_repository: Arc<dyn InvoiceRepository>,
    finance: Arc<dyn FinanceDirectory>,
    tickets: Arc<dyn TicketDirectory>,
}

impl UpdateInvoiceUseCase {
    pub fn new(
        invoice_repository: Arc<dyn InvoiceRepository>,
        finance: Arc<dyn FinanceDirectory>,
        tickets: Arc<dyn TicketDirectory>,
    ) -> Self {
        Self {
            invoice_repository,
            finance,
            tickets,
        }
    }

    /// The note's ticket as `idle_ticket` and as `removed_ticket`.
    async fn tied_ticket(
        &self,
        invoice: &Invoice,
    ) -> Result<(Option<Uuid>, Option<Uuid>), UseCaseError> {
        let company_id = invoice.company_id();
        let tied = self
            .invoice_repository
            .ticket(company_id, invoice.id())
            .await?;
        let Some(ticket) = tied else {
            return Ok((None, None));
        };
        if !self.tickets.puts_in_stock(company_id, ticket.id).await? {
            return Ok((Some(ticket.id), None));
        }
        let weighed = self.tickets.weighed(company_id, ticket.id).await?;
        Ok((None, weighed.is_none().then_some(ticket.id)))
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateInvoiceRequest,
    ) -> Result<UpdateInvoiceResponse, UseCaseError> {
        actor.require("invoice:update")?;
        request
            .fields
            .total
            .map(|total| capped_money("total", total))
            .transpose()?;

        let mut link_changed = false;
        let mut invoice = self
            .invoice_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("invoice"))?;
        ensure_visible(self.finance.as_ref(), actor, &invoice).await?;
        invoice.require_received()?;
        let before = invoice_json(&invoice);

        if request.operation.is_some() || request.operation_id.is_some() {
            let current = invoice.operation();
            let operation = request
                .operation
                .unwrap_or_else(|| current.map(|operation| operation.kind().as_str().to_string()));
            let operation_id = request
                .operation_id
                .unwrap_or_else(|| current.map(|operation| operation.id()));
            let same_link = current.is_some_and(|current| {
                operation.as_deref() == Some(current.kind().as_str())
                    && operation_id == Some(current.id())
            });
            if !same_link {
                let linked = checked_operation(
                    self.finance.as_ref(),
                    actor.company_id(),
                    operation.as_deref(),
                    operation_id,
                )
                .await?;
                link_changed = linked != current;
                invoice.link(linked)?;
            }
        }

        if !request.fields.is_empty() {
            if self
                .invoice_repository
                .file(actor.company_id(), invoice.id(), FileKind::ReceivedXml)
                .await?
                .is_some()
            {
                return Err(rule(
                    "invoice_read_from_xml",
                    "Os dados desta nota vieram do XML e não mudam. Se é a nota errada, remova-a e anexe a certa.",
                ));
            }
            let current = invoice.received_data();
            let fields = request.fields;
            let merged = TypedFields {
                kind: fields
                    .kind
                    .or_else(|| Some(current.kind.as_str().to_string())),
                access_key: fields.access_key.or_else(|| {
                    current
                        .access_key
                        .as_ref()
                        .map(|key| key.as_str().to_string())
                }),
                number: fields.number.or(Some(current.number)),
                series: fields.series.or(current.series),
                issuer_name: fields.issuer_name.or(Some(current.issuer_name)),
                issuer_document: fields
                    .issuer_document
                    .or_else(|| Some(current.issuer_document.as_str().to_string())),
                recipient_document: fields.recipient_document.or_else(|| {
                    current
                        .recipient_document
                        .as_ref()
                        .map(|document| document.as_str().to_string())
                }),
                issued_on: fields.issued_on.or(Some(current.issued_on)),
                total: fields.total.or(Some(current.total)),
            };
            invoice.retype(typed_data(merged)?)?;
        }

        let after = invoice_json(&invoice);
        if before == after {
            return Ok(UpdateInvoiceResponse { data: invoice });
        }
        let only_link = request_only_link(&before, &invoice);
        let action = ActionPerformed::new(actor, "fiscal.invoice.update", "invoice", invoice.id())
            .before(before)
            .after(after)
            .personal_fields(PERSONAL_FIELDS);
        let to_supplies = link_changed
            && matches!(
                invoice.operation(),
                Some(InvoiceOperation::InputPurchase(_))
            );
        let (idle_ticket, removed_ticket) = if to_supplies {
            self.tied_ticket(&invoice).await?
        } else {
            (None, None)
        };
        let guard = FinanceTitleGuard {
            finance: self.finance.clone(),
            actor,
            idle_ticket,
            removed_ticket,
        };
        self.invoice_repository
            .save_received(
                &invoice,
                !only_link,
                link_changed.then_some(&guard as &dyn TitleGuard),
                request.expected_operation_id,
                &action,
            )
            .await?;

        Ok(UpdateInvoiceResponse { data: invoice })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use shared_kernel::value_objects::PAYROLL_READ;

    use super::*;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::ports::fakes::ticket_directory::FakeTicketDirectory;
    use crate::application::ports::finance_directory::{TitleKind, TitleRef};
    use crate::application::ports::ticket_directory::WeighedTicket;
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::usecases::fixtures::{member, purchase, received};
    use crate::application::usecases::invoice::issue::tests::{Options, ids, world};
    use crate::enterprise::value_objects::invoice::OperationKind;

    fn actor(company_id: Uuid) -> Actor {
        member(company_id, &["invoice:update"])
    }

    #[tokio::test]
    async fn relinks_a_received_note_to_an_operation_that_exists() {
        let company_id = Uuid::now_v7();
        let freight_id = Uuid::now_v7();
        let invoice = received(company_id, None);
        let invoices = Arc::new(FakeInvoiceRepository::with(vec![invoice.clone()]));
        let usecase = UpdateInvoiceUseCase::new(
            invoices.clone(),
            Arc::new(FakeFinanceDirectory::default().with_operation(
                company_id,
                OperationKind::Freight,
                freight_id,
            )),
            Arc::new(FakeTicketDirectory::default()),
        );

        let linked = usecase
            .handle(
                &actor(company_id),
                UpdateInvoiceRequest {
                    id: invoice.id(),
                    operation: Some(Some("freight".to_string())),
                    operation_id: Some(Some(freight_id)),
                    ..UpdateInvoiceRequest::default()
                },
            )
            .await
            .unwrap()
            .data;
        let unlinked = usecase
            .handle(
                &actor(company_id),
                UpdateInvoiceRequest {
                    id: invoice.id(),
                    operation: Some(None),
                    operation_id: Some(None),
                    ..UpdateInvoiceRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(
            linked.operation(),
            Some(InvoiceOperation::Freight(freight_id))
        );
        assert_eq!(unlinked.operation(), None);
        assert_eq!(invoices.stored(invoice.id()).unwrap().operation(), None);
        assert_eq!(invoices.actions().len(), 2);
    }

    #[tokio::test]
    async fn a_note_tied_to_a_payroll_bill_is_not_found_by_who_cannot_read_payroll() {
        let (company_id, bill) = (Uuid::now_v7(), Uuid::now_v7());
        let note = received(company_id, Some(InvoiceOperation::Title(bill)));
        let invoices = Arc::new(FakeInvoiceRepository::with(vec![note.clone()]));
        let finance = FakeFinanceDirectory::default().with_payroll_title(company_id, bill);
        let usecase = UpdateInvoiceUseCase::new(
            invoices.clone(),
            Arc::new(finance),
            Arc::new(FakeTicketDirectory::default()),
        );
        let unlink = || UpdateInvoiceRequest {
            id: note.id(),
            operation: Some(None),
            operation_id: Some(None),
            ..UpdateInvoiceRequest::default()
        };

        let refused = usecase.handle(&actor(company_id), unlink()).await;

        assert!(matches!(refused, Err(UseCaseError::NotFound("invoice"))));
        assert_eq!(invoices.stored(note.id()), Some(note.clone()));
        assert!(invoices.actions().is_empty());

        let reads_payroll = member(company_id, &["invoice:update", PAYROLL_READ]);
        let unlinked = usecase.handle(&reads_payroll, unlink()).await.unwrap();

        assert_eq!(unlinked.data.operation(), None);
        assert_eq!(invoices.actions().len(), 1);
    }

    fn link_to(note: &Invoice, purchase: Uuid) -> UpdateInvoiceRequest {
        UpdateInvoiceRequest {
            id: note.id(),
            operation: Some(Some("purchase".to_string())),
            operation_id: Some(Some(purchase)),
            ..UpdateInvoiceRequest::default()
        }
    }

    #[tokio::test]
    async fn a_typed_note_with_its_bill_is_not_linked_in_the_same_request() {
        let company_id = Uuid::now_v7();
        let purchase = Uuid::now_v7();
        let note = received(company_id, None);
        let invoices = Arc::new(FakeInvoiceRepository::with(vec![note.clone()]));
        let bill = TitleRef {
            id: Uuid::now_v7(),
            kind: TitleKind::Payable,
            description: "NF-e 123 João".to_string(),
            payroll: false,
        };
        let finance = FakeFinanceDirectory::default()
            .with_operation(company_id, OperationKind::Purchase, purchase)
            .with_title_from_note(company_id, note.id(), bill);

        let refused = UpdateInvoiceUseCase::new(
            invoices.clone(),
            Arc::new(finance),
            Arc::new(FakeTicketDirectory::default()),
        )
        .handle(
            &actor(company_id),
            UpdateInvoiceRequest {
                fields: TypedFields {
                    number: Some("90".to_string()),
                    ..TypedFields::default()
                },
                ..link_to(&note, purchase)
            },
        )
        .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "invoice_has_title",
                ..
            }))
        ));
        assert!(invoices.actions().is_empty());
    }

    #[tokio::test]
    async fn the_purchase_opened_from_a_note_lets_it_be_linked_only_to_itself() {
        let company_id = Uuid::now_v7();
        let (own, other) = (Uuid::now_v7(), Uuid::now_v7());
        for (opened_from_note, status, linked, wanted, refused) in [
            (true, "pending", None, Some(own), false),
            (true, "pending", None, Some(other), true),
            (true, "pending", Some(own), None, true),
            (true, "reverted", Some(own), Some(other), true),
            (true, "canceled", Some(own), Some(other), false),
            (false, "pending", Some(own), Some(other), false),
            (false, "pending", Some(own), None, false),
        ] {
            let note = received(company_id, linked.map(InvoiceOperation::Purchase));
            let invoices = Arc::new(FakeInvoiceRepository::with(vec![note.clone()]));
            let finance = FakeFinanceDirectory::default()
                .with_operation(company_id, OperationKind::Purchase, own)
                .with_operation(company_id, OperationKind::Purchase, other)
                .with_purchase(
                    company_id,
                    opened_from_note.then_some(note.id()),
                    purchase(own, status, opened_from_note),
                );

            let usecase = UpdateInvoiceUseCase::new(
                invoices.clone(),
                Arc::new(finance),
                Arc::new(FakeTicketDirectory::default()),
            );

            for (granted, named) in [
                (vec!["invoice:update"], None),
                (vec!["invoice:update", "purchase:read"], Some(own)),
            ] {
                let saved = usecase
                    .handle(
                        &member(company_id, &granted),
                        UpdateInvoiceRequest {
                            id: note.id(),
                            operation: Some(wanted.map(|_| "purchase".to_string())),
                            operation_id: Some(wanted),
                            ..UpdateInvoiceRequest::default()
                        },
                    )
                    .await;

                let refusal = match saved {
                    Err(UseCaseError::Detailed(refusal)) => {
                        Some((refusal.code, refusal.purchase_id))
                    }
                    saved => {
                        saved.unwrap();
                        None
                    }
                };
                assert_eq!(
                    refusal,
                    refused.then_some(("invoice_has_purchase", named)),
                    "opened {opened_from_note} {status}, from {linked:?} to {wanted:?}, {granted:?}"
                );
            }
            assert_eq!(invoices.actions().is_empty(), refused);
        }
    }

    #[tokio::test]
    async fn the_purchase_of_supplies_opened_from_a_note_lets_it_be_linked_only_to_itself() {
        let company_id = Uuid::now_v7();
        let (own, other) = (Uuid::now_v7(), Uuid::now_v7());
        for (opened_from_note, status, wanted, refused) in [
            (true, "registered", Some(own), false),
            (true, "registered", Some(other), true),
            (true, "registered", None, true),
            (true, "reverted", Some(other), true),
            (true, "canceled", Some(other), false),
            (false, "registered", Some(other), false),
            (false, "registered", None, false),
        ] {
            let note = received(company_id, Some(InvoiceOperation::InputPurchase(own)));
            let invoices = Arc::new(FakeInvoiceRepository::with(vec![note.clone()]));
            let finance = FakeFinanceDirectory::default()
                .with_operation(company_id, OperationKind::InputPurchase, other)
                .with_input_purchase(
                    company_id,
                    opened_from_note.then_some(note.id()),
                    purchase(own, status, opened_from_note),
                );
            let usecase = UpdateInvoiceUseCase::new(
                invoices.clone(),
                Arc::new(finance),
                Arc::new(FakeTicketDirectory::default()),
            );

            for (granted, named) in [
                (vec!["invoice:update", "purchase:read"], None),
                (vec!["invoice:update", "input_purchase:read"], Some(own)),
            ] {
                let saved = usecase
                    .handle(
                        &member(company_id, &granted),
                        UpdateInvoiceRequest {
                            id: note.id(),
                            operation: Some(wanted.map(|_| "input_purchase".to_string())),
                            operation_id: Some(wanted),
                            ..UpdateInvoiceRequest::default()
                        },
                    )
                    .await;

                if refused {
                    assert!(matches!(
                        saved,
                        Err(UseCaseError::Detailed(refusal))
                            if (refusal.code, refusal.input_purchase_id, refusal.purchase_id)
                                == ("invoice_has_purchase", named, None)
                    ));
                } else {
                    assert!(
                        saved.is_ok(),
                        "opened {opened_from_note} {status} {wanted:?}"
                    );
                }
            }
        }
    }

    #[tokio::test]
    async fn a_note_goes_to_no_purchase_of_supplies_while_its_ticket_puts_the_load_in_the_stock() {
        let (company_id, supplies) = (Uuid::now_v7(), Uuid::now_v7());
        let linked = Some(InvoiceOperation::InputPurchase(supplies));
        for (before, wanted, status, idle, refused) in [
            (None, Some(supplies), "registered", false, true),
            (None, Some(supplies), "registered", true, false),
            (None, Some(supplies), "reverted", false, false),
            (linked, Some(supplies), "registered", false, false),
            (linked, None, "registered", false, false),
        ] {
            for (granted, named) in [
                (None, "a um ticket da balança"),
                (Some("ticket:read"), "ao ticket 48213"),
            ] {
                let note = received(company_id, before);
                let ticket = NoteTicket {
                    id: Uuid::now_v7(),
                    code: "48213".to_string(),
                };
                let invoices = FakeInvoiceRepository::with(vec![note.clone()])
                    .with_ticket(note.id(), ticket.clone());
                let finance = FakeFinanceDirectory::default()
                    .with_operation(company_id, OperationKind::InputPurchase, supplies)
                    .with_input_purchase(company_id, None, purchase(supplies, status, false));
                let mut tickets = FakeTicketDirectory::default().with_weighed(
                    company_id,
                    WeighedTicket {
                        id: ticket.id,
                        code: ticket.code.clone(),
                        inbound: true,
                        weighed_at: "2026-10-29T01:30:00Z".parse().unwrap(),
                        final_weight_grams: Some(29_700_000),
                    },
                );
                if idle {
                    tickets = tickets.out_of_stock(ticket.id);
                }
                let granted: Vec<&str> = ["invoice:update"].into_iter().chain(granted).collect();

                let saved = UpdateInvoiceUseCase::new(
                    Arc::new(invoices),
                    Arc::new(finance),
                    Arc::new(tickets),
                )
                .handle(
                    &member(company_id, &granted),
                    UpdateInvoiceRequest {
                        id: note.id(),
                        operation: Some(wanted.map(|_| "input_purchase".to_string())),
                        operation_id: Some(wanted),
                        ..UpdateInvoiceRequest::default()
                    },
                )
                .await;

                match saved {
                    Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                        assert!(refused, "{status} {message}");
                        assert_eq!(code, "invoice_has_ticket");
                        assert!(message.contains(named), "{message}");
                        assert!(message.contains("Para ligar a nota à compra de insumos,"));
                    }
                    saved => {
                        assert!(!refused, "{status}");
                        let link = saved.unwrap().data.operation();
                        assert_eq!(link, wanted.map(InvoiceOperation::InputPurchase));
                    }
                }
            }
        }
    }

    #[tokio::test]
    async fn a_removed_ticket_asks_only_to_untie_the_note() {
        let (company_id, supplies) = (Uuid::now_v7(), Uuid::now_v7());
        let note = received(company_id, None);
        let ticket = NoteTicket {
            id: Uuid::now_v7(),
            code: "48213".to_string(),
        };
        let invoices =
            FakeInvoiceRepository::with(vec![note.clone()]).with_ticket(note.id(), ticket);
        let finance = FakeFinanceDirectory::default()
            .with_operation(company_id, OperationKind::InputPurchase, supplies)
            .with_input_purchase(company_id, None, purchase(supplies, "registered", false));

        let refused = UpdateInvoiceUseCase::new(
            Arc::new(invoices),
            Arc::new(finance),
            Arc::new(FakeTicketDirectory::default()),
        )
        .handle(
            &member(company_id, &["invoice:update", "ticket:read"]),
            UpdateInvoiceRequest {
                id: note.id(),
                operation: Some(Some("input_purchase".to_string())),
                operation_id: Some(Some(supplies)),
                ..UpdateInvoiceRequest::default()
            },
        )
        .await;

        let Err(UseCaseError::Domain(DomainError::Rule { code, message })) = refused else {
            panic!("expected invoice_has_ticket");
        };
        assert_eq!(code, "invoice_has_ticket");
        assert_eq!(
            message,
            "Esta nota está ligada ao ticket 48213, que foi excluído. Para ligar a nota à compra de insumos, desligue a nota dele (na página da nota, “Mais ações” e “Desligar do ticket”)."
        );
    }

    #[tokio::test]
    async fn whoever_saw_another_link_gets_a_409() {
        const LINKED: Option<&str> = Some("Esta nota já foi ligada. Atualize para ver.");
        const UNLINKED: Option<&str> =
            Some("A ligação desta nota foi desfeita. Atualize para ver.");
        let company_id = Uuid::now_v7();
        let [seen, stored, wanted] = [(); 3].map(|()| Uuid::now_v7());
        for (linked, expected, refused) in [
            (Some(stored), None, None),
            (Some(stored), Some(Some(stored)), None),
            (None, Some(None), None),
            (Some(wanted), Some(None), None),
            (Some(stored), Some(None), LINKED),
            (Some(stored), Some(Some(seen)), LINKED),
            (None, Some(Some(seen)), UNLINKED),
        ] {
            let note = received(company_id, linked.map(InvoiceOperation::Purchase));
            let finance = FakeFinanceDirectory::default().with_operation(
                company_id,
                OperationKind::Purchase,
                wanted,
            );

            let result = UpdateInvoiceUseCase::new(
                Arc::new(FakeInvoiceRepository::with(vec![note.clone()])),
                Arc::new(finance),
                Arc::new(FakeTicketDirectory::default()),
            )
            .handle(
                &actor(company_id),
                UpdateInvoiceRequest {
                    expected_operation_id: expected,
                    ..link_to(&note, wanted)
                },
            )
            .await;

            let message = match result {
                Ok(_) => None,
                Err(UseCaseError::Conflict {
                    code: "conflict",
                    message,
                }) => Some(message),
                Err(error) => panic!("{linked:?} {expected:?}: {error}"),
            };
            assert_eq!(message.as_deref(), refused, "{linked:?} {expected:?}");
        }
    }

    #[tokio::test]
    async fn the_link_the_note_already_has_is_kept_and_another_one_is_checked() {
        let company_id = Uuid::now_v7();
        let undone = InvoiceOperation::InputPurchase(Uuid::now_v7());
        let note = received(company_id, Some(undone));
        let invoices = Arc::new(FakeInvoiceRepository::with(vec![note.clone()]));
        let usecase = UpdateInvoiceUseCase::new(
            invoices.clone(),
            Arc::new(FakeFinanceDirectory::default()),
            Arc::new(FakeTicketDirectory::default()),
        );
        let edit = |purchase, number: &str| UpdateInvoiceRequest {
            id: note.id(),
            operation: Some(Some("input_purchase".to_string())),
            operation_id: Some(Some(purchase)),
            fields: TypedFields {
                number: Some(number.to_string()),
                ..TypedFields::default()
            },
            ..UpdateInvoiceRequest::default()
        };

        let edited = usecase
            .handle(&actor(company_id), edit(undone.id(), "90"))
            .await
            .unwrap()
            .data;
        let refused = usecase
            .handle(&actor(company_id), edit(Uuid::now_v7(), "91"))
            .await;

        assert_eq!(edited.operation(), Some(undone));
        assert!(matches!(
            refused,
            Err(UseCaseError::NotFound("input_purchase"))
        ));
        assert_eq!(invoices.stored(note.id()), Some(edited));
        assert_eq!(invoices.actions().len(), 1);
    }

    #[tokio::test]
    async fn the_typed_fields_change_only_without_an_xml() {
        let company_id = Uuid::now_v7();
        let typed = received(company_id, None);
        let from_xml = crate::enterprise::entities::invoice::Invoice::received(
            company_id,
            crate::application::usecases::fixtures::received_data(2),
            None,
        )
        .unwrap();
        let invoices = Arc::new(
            FakeInvoiceRepository::with(vec![typed.clone(), from_xml.clone()]).with_file(
                from_xml.id(),
                FileKind::ReceivedXml,
                b"<nfeProc/>",
            ),
        );
        let usecase = UpdateInvoiceUseCase::new(
            invoices.clone(),
            Arc::new(FakeFinanceDirectory::default()),
            Arc::new(FakeTicketDirectory::default()),
        );
        let change = |id| UpdateInvoiceRequest {
            id,
            fields: TypedFields {
                total: Some(99),
                ..TypedFields::default()
            },
            ..UpdateInvoiceRequest::default()
        };

        let changed = usecase
            .handle(&actor(company_id), change(typed.id()))
            .await
            .unwrap()
            .data;

        assert_eq!(changed.total(), 99);
        assert_eq!(invoices.stored(typed.id()).unwrap().total(), 99);
        assert_eq!(changed.number(), typed.number());
        assert!(matches!(
            usecase
                .handle(&actor(company_id), change(from_xml.id()))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "invoice_read_from_xml",
                message,
            })) if message == "Os dados desta nota vieram do XML e não mudam. Se é a nota errada, remova-a e anexe a certa."
        ));
    }

    #[tokio::test]
    async fn an_issued_note_is_not_updated() {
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

        assert!(matches!(
            UpdateInvoiceUseCase::new(
                world.deps.invoices.clone(),
                world.deps.finance.clone(),
                Arc::new(FakeTicketDirectory::default())
            )
            .handle(
                &actor(world.company_id),
                UpdateInvoiceRequest {
                    id: issued.id(),
                    operation: Some(None),
                    ..UpdateInvoiceRequest::default()
                }
            )
            .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "invoice_issued",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_invoice_update() {
        let company_id = Uuid::now_v7();
        let invoice = received(company_id, None);
        let usecase = UpdateInvoiceUseCase::new(
            Arc::new(FakeInvoiceRepository::with(vec![invoice.clone()])),
            Arc::new(FakeFinanceDirectory::default()),
            Arc::new(FakeTicketDirectory::default()),
        );

        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &["invoice:read"]),
                    UpdateInvoiceRequest {
                        id: invoice.id(),
                        ..UpdateInvoiceRequest::default()
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("invoice:update"))
        ));
    }
}
