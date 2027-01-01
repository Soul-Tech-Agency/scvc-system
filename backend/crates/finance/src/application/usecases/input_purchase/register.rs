use std::collections::HashMap;
use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::{Value, json};
use shared_kernel::events::{
    ActionPerformed, EventEnvelope, InputPurchaseItem as EventItem, InputPurchaseOpenedFromNote,
    InputPurchaseRegistered,
};
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, Detailed, DetailedStatus, ErrorRegistered, UseCaseError};
use uuid::Uuid;

use super::{INPUT_RECEIPT_ACTIVE, input_purchase_json, label_ids, with_deliveries};
use crate::application::ports::fiscal_note_reader::{
    FiscalNoteReader, NoteOperationKind, NotePurchase, NoteSale,
};
use crate::application::queries::operation::OperationKind;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::card::used::with_card;
pub use crate::application::usecases::commercial::PaidFromInput;
use crate::application::usecases::commercial::{GeneratedTitle, generated, settle_paid};
use crate::application::usecases::freight::{freight_json, freight_title};
use crate::application::usecases::period_lock;
use crate::application::usecases::purchase::from_note::{NoteSource, note_of};
use crate::application::usecases::purchase_request_expense::{
    has_expense_refusal, input_purchase_changed, refuse_payroll, require_bought,
};
use crate::application::usecases::settlement::card_race;
use crate::application::usecases::title::from_fiscal_note::{
    ALREADY_REGISTERED, INVOICE_READ, Registered, read_permission, registered_near,
};
use crate::application::usecases::title::{InstallmentInput, capped_installments, drafts};
use crate::application::usecases::{
    Labels, Ports, Repositories, attempt_of, invalid, load_labels, named_category, record_removed,
    require_partner, rule, system_category,
};
use crate::enterprise::entities::freight::{Freight, FreightPayment, FreightTermsDraft};
use crate::enterprise::entities::input_delivery::Deliveries;
use crate::enterprise::entities::input_purchase::{
    InputPurchase, InputPurchaseDraft, InputPurchaseItem,
};
use crate::enterprise::entities::purchase::PurchaseNote;
use crate::enterprise::entities::title::InstallmentDraft;
use crate::enterprise::value_objects::calendar::{format_date, start_of};
use crate::enterprise::value_objects::freight_method::FreightMethod;
use crate::enterprise::value_objects::freight_terms::FreightTerms;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const TRIP_IN_PURCHASE: &str = "Esta é a nota da venda inteira, e uma entrega dela já está em uma compra. Se você registrar a venda inteira, o valor dessa entrega entra duas vezes. Confira antes de salvar.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputItemInput {
    pub product_id: Uuid,
    pub quantity: i64,
    pub cost: i64,
}

/// The freight of a purchase: in the supplier's nota, or of a carrier with a payable of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PurchaseFreightInput {
    pub value: i64,
    pub carrier_id: Option<Uuid>,
    pub due_on: Option<NaiveDate>,
}

pub struct RegisterInputPurchaseRequest {
    pub supplier_id: Uuid,
    pub invoice_number: Option<String>,
    pub purchased_on: NaiveDate,
    pub category_id: Uuid,
    pub items: Vec<InputItemInput>,
    pub installments: Option<Vec<InstallmentInput>>,
    pub paid_from: Option<PaidFromInput>,
    pub freight: Option<PurchaseFreightInput>,
    pub retry: Option<RequestKey>,
    pub purchase_request_id: Option<Uuid>,
    pub purchase_request_version: Option<i64>,
    /// The goods didn't come yet: they enter the stock when they are received.
    pub awaits_delivery: bool,
}

pub struct RegisterInputPurchaseResponse {
    pub data: InputPurchase,
    pub labels: Labels,
    /// What came of it since, when `replayed`.
    pub deliveries: Deliveries,
    pub fiscal_note: Option<PurchaseNote>,
    /// The input purchase an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterInputPurchaseUseCase {
    repositories: Repositories,
    ports: Ports,
    receipts: bool,
    note: Option<NoteSource>,
    confirm_duplicate: bool,
}

fn describe(purchase: &InputPurchase) -> String {
    match purchase.invoice_number() {
        Some(number) => format!(
            "Compra de insumos (NF {number}) em {}",
            format_date(purchase.purchased_on())
        ),
        None => format!(
            "Compra de insumos em {}",
            format_date(purchase.purchased_on())
        ),
    }
}

fn carrier_freight(
    company_id: Uuid,
    input: PurchaseFreightInput,
) -> Result<Option<Freight>, UseCaseError> {
    match (input.carrier_id, input.due_on) {
        (None, None) => Ok(None),
        (None, Some(_)) => Err(invalid(
            "freight.due_on",
            "O vencimento só vale para o frete de uma transportadora.",
        )),
        (Some(_), None) => Err(invalid("freight.due_on", "Informe o vencimento do frete.")),
        (Some(carrier_id), Some(due_on)) => Ok(Some(Freight::new(
            company_id,
            None,
            FreightTermsDraft {
                carrier_id,
                terms: FreightTerms::Fob,
                company_pays: true,
                payment: Some(FreightPayment::new(
                    FreightMethod::Fixed,
                    input.value,
                    None,
                    due_on,
                )?),
                informed_value: None,
            },
        )?)),
    }
}

impl RegisterInputPurchaseUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            receipts: INPUT_RECEIPT_ACTIVE,
            note: None,
            confirm_duplicate: false,
        }
    }

    /// The received note the person opened the purchase from (#184).
    pub fn opened_from(self, invoice_id: Option<Uuid>, reader: Arc<dyn FiscalNoteReader>) -> Self {
        Self {
            note: invoice_id.map(|invoice_id| NoteSource { invoice_id, reader }),
            ..self
        }
    }

    /// The person saw what the supplier already has with the note's amount, or the purchase's, and
    /// the purchases of the deliveries of this sale.
    pub fn confirming_duplicate(self, confirm_duplicate: bool) -> Self {
        Self {
            confirm_duplicate,
            ..self
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterInputPurchaseRequest,
    ) -> Result<RegisterInputPurchaseResponse, UseCaseError> {
        actor.require("input_purchase:create")?;
        if request
            .freight
            .is_some_and(|freight| freight.carrier_id.is_some())
        {
            actor.require("freight:create")?;
        }
        if self.note.is_some() {
            actor.require(INVOICE_READ)?;
            if actor.caller().assistant_connection_id().is_some() {
                return Err(UseCaseError::Forbidden("input_purchase:create"));
            }
        }
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, &request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(response) => Ok(response),
            Outcome::Replayed(id) => {
                let purchase = self
                    .repositories
                    .input_purchases
                    .find(actor.company_id(), id)
                    .await?
                    .filter(|purchase| !purchase.is_undone())
                    .ok_or_else(record_removed)?;
                self.respond(actor, purchase, true).await
            }
        }
    }

    /// What the note itself refuses by now goes before any other refusal.
    async fn save(
        &self,
        actor: &Actor,
        request: &RegisterInputPurchaseRequest,
        attempt: Option<&Attempt>,
    ) -> Result<RegisterInputPurchaseResponse, UseCaseError> {
        let refused = match self.register(actor, request, attempt).await {
            Err(refused) => refused,
            saved => return saved,
        };
        let by_the_note = match &self.note {
            Some(note) => note.refusal(&self.repositories, actor).await,
            None => None,
        };
        Err(by_the_note.unwrap_or(refused))
    }

    /// `period_lock::commit` under the locks of the note and of its sale's, which the other registers
    /// of them wait for: what another one may have changed is asked here. The months are held before
    /// them, the note's as it was first read: who holds the sale's waits for a month only when the
    /// note took another one meanwhile. `near` is what the supplier already has with the note's
    /// amount or the purchase's (#184, AC-13).
    async fn commit(
        &self,
        actor: &Actor,
        source: &NoteSource,
        sale: &NoteSale,
        near: Vec<Registered>,
        mut changes: Changes,
    ) -> Result<bool, UseCaseError> {
        let company_id = actor.company_id();
        period_lock::check(&self.repositories, &changes).await?;
        let mut months = changes.periods.clone();
        months.extend(changes.transactions.iter().map(|change| {
            let transaction = change.entity();
            PeriodTouch::month(transaction.company_id(), transaction.occurred_on())
        }));
        let (mut lock, note) = source.hold(&self.repositories, actor, &months).await?;
        source.reader.refuse_tied(actor, source.invoice_id).await?;
        lock.hold_sales(&sale.keys).await?;
        if let Some(sold) = &sale.sale {
            source.reader.refuse_bought(company_id, sold).await?;
        }
        if !self.confirm_duplicate {
            let mut trips: Vec<NotePurchase> = Vec::new();
            for trip in &sale.trips {
                let linked = source
                    .reader
                    .note_for_title(company_id, *trip)
                    .await?
                    .and_then(|trip| trip.linked_purchase());
                if let Some(purchase) = lock.purchase_using(*trip, linked).await?
                    && !trips.contains(&purchase)
                {
                    trips.push(purchase);
                }
            }
            if !(near.is_empty() && trips.is_empty()) {
                drop(lock);
                return Err(self.question(actor, near, &trips).await?);
            }
        }
        changes
            .periods
            .push(PeriodTouch::month(company_id, note.month()));
        Ok(lock.commit(changes).await?)
    }

    /// The person looks at it before saving: first the purchases of `trips`, the deliveries of the
    /// sale this note is the whole of (AC-14), each with its amount only for who reads its kind, then
    /// the rest of `near`. It reads more than the lock lets.
    async fn question(
        &self,
        actor: &Actor,
        near: Vec<Registered>,
        trips: &[NotePurchase],
    ) -> Result<UseCaseError, UseCaseError> {
        let company_id = actor.company_id();
        let mut registered = Vec::new();
        for (kind, id) in trips {
            let found = match kind {
                NoteOperationKind::InputPurchase => self
                    .repositories
                    .input_purchases
                    .find(company_id, *id)
                    .await?
                    .map(|purchase| {
                        let label = "Compra de insumos";
                        let (date, amount) = (purchase.purchased_on(), Some(purchase.total()));
                        (OperationKind::InputPurchase, label, date, amount)
                    }),
                NoteOperationKind::Purchase => self
                    .repositories
                    .purchases
                    .find(company_id, *id)
                    .await?
                    .map(|purchase| {
                        let (date, amount) = (purchase.purchased_on(), purchase.value());
                        (OperationKind::Purchase, "Compra", date, amount)
                    }),
                _ => None,
            };
            registered.extend(found.map(|(kind, label, date, amount)| {
                let shown = actor.has(read_permission(kind));
                ErrorRegistered {
                    kind: kind.as_str().to_string(),
                    id: shown.then_some(*id),
                    label: shown.then(|| format!("{label} de {}", format_date(date))),
                    date,
                    amount: amount.filter(|_| shown),
                    reason: Some("sale_trip".to_string()),
                }
            }));
        }
        let others = near
            .into_iter()
            .filter(|found| trips.iter().all(|(_, trip)| *trip != found.operation_id));
        registered.extend(others.map(|found| ErrorRegistered {
            kind: found.kind.as_str().to_string(),
            id: found.id,
            label: found.label,
            date: found.date,
            amount: Some(found.amount),
            reason: Some("same_amount".to_string()),
        }));
        let message = if trips.is_empty() {
            ALREADY_REGISTERED
        } else {
            TRIP_IN_PURCHASE
        };
        Ok(Detailed::new(
            DetailedStatus::Conflict,
            "possible_duplicate_title",
            message,
        )
        .with_registered(registered)
        .into())
    }

    async fn register(
        &self,
        actor: &Actor,
        request: &RegisterInputPurchaseRequest,
        attempt: Option<&Attempt>,
    ) -> Result<RegisterInputPurchaseResponse, UseCaseError> {
        if request.awaits_delivery && !self.receipts {
            return Err(rule(
                "input_receipt_unavailable",
                "Ainda não é possível registrar uma compra que não chegou.",
            ));
        }
        for item in &request.items {
            capped_money("items", item.cost)?;
        }
        capped_installments(request.installments.as_deref().unwrap_or_default())?;
        let (note, sale) = match &self.note {
            Some(source) => {
                let note = source.read(actor.company_id()).await?;
                let sale = source
                    .reader
                    .refuse_supplies(actor, source.invoice_id)
                    .await?;
                (Some(note), sale)
            }
            None => (None, NoteSale::default()),
        };

        let items = request
            .items
            .iter()
            .map(|item| InputPurchaseItem::new(item.product_id, item.quantity, item.cost))
            .collect::<Result<Vec<_>, _>>()?;
        let mut purchase = InputPurchase::new(InputPurchaseDraft {
            company_id: actor.company_id(),
            supplier_id: request.supplier_id,
            invoice_number: request.invoice_number.as_deref(),
            purchased_on: request.purchased_on,
            category_id: request.category_id,
            items,
        })?
        .with_fiscal_note(note.as_ref().map(|note| PurchaseNote {
            invoice_id: note.invoice_id,
            number: note.number.clone(),
        }));
        purchase.name_purchase_request(request.purchase_request_id);
        if request.awaits_delivery {
            purchase.wait_for_delivery();
        }
        let mut freight = None;
        if let Some(input) = request.freight {
            purchase.add_freight(capped_money("freight.value", input.value)?)?;
            freight = carrier_freight(actor.company_id(), input)?;
        }
        if let Some(freight) = &freight {
            purchase.link_freight(freight.id());
        }
        let installments = match (&request.installments, request.paid_from) {
            (Some(_), Some(_)) => {
                return Err(invalid(
                    "paid_from",
                    "Informe as parcelas ou a conta do pagamento, não os dois.",
                ));
            }
            (None, None) => {
                return Err(invalid(
                    "installments",
                    "Informe as parcelas ou a conta de onde a compra já foi paga.",
                ));
            }
            (Some(installments), None) => {
                let total: i128 = installments
                    .iter()
                    .map(|installment| i128::from(installment.amount))
                    .sum();
                if total != i128::from(purchase.total()) {
                    let message = if request.freight.is_some() && freight.is_none() {
                        "O total das parcelas deve ser igual ao total dos itens com o frete."
                    } else {
                        "O total das parcelas deve ser igual ao total dos itens."
                    };
                    return Err(rule("installments_total_mismatch", message));
                }
                drafts(installments)
            }
            (None, Some(paid_from)) => vec![InstallmentDraft {
                due_on: paid_from.settled_on,
                amount: purchase.total(),
            }],
        };
        require_partner(&self.ports, actor.company_id(), request.supplier_id).await?;
        if let Some(freight) = &freight {
            require_partner(&self.ports, actor.company_id(), freight.carrier_id()).await?;
        }
        period_lock::check_stock_month(
            &self.repositories,
            actor.company_id(),
            purchase.purchased_on(),
        )
        .await?;
        let category = named_category(&self.repositories, actor, request.category_id).await?;
        TitleKind::Payable.check_category(category.kind())?;
        refuse_payroll(
            "purchase_request_id",
            request.purchase_request_id,
            &category,
        )?;
        let mut product_ids: Vec<Uuid> = purchase
            .items()
            .iter()
            .map(|item| item.product_id())
            .collect();
        product_ids.sort();
        product_ids.dedup();
        let products = self
            .ports
            .products
            .find(actor.company_id(), &product_ids)
            .await?;
        for id in &product_ids {
            let product = products
                .iter()
                .find(|product| product.id == *id)
                .ok_or(UseCaseError::NotFound("product"))?;
            if product.is_grain() {
                return Err(rule(
                    "product_is_grain",
                    "Uma compra de insumos não leva grão: a compra de grão do produtor é registrada em Compras.",
                ));
            }
        }
        purchase.keep_packages(|id| {
            products
                .iter()
                .find(|product| product.id == id)
                .and_then(|product| product.package_grams)
        });

        let purchase_request = require_bought(
            &self.ports,
            actor.company_id(),
            request.purchase_request_id,
            request.purchase_request_version,
        )
        .await?;

        let mut title = generated(GeneratedTitle {
            company_id: actor.company_id(),
            kind: TitleKind::Payable,
            partner_id: purchase.supplier_id(),
            description: &describe(&purchase),
            category_id: category.id(),
            origin: TitleOrigin::InputPurchase(purchase.id()),
            installments,
        })?;
        let mut changes = Changes::default();
        let mut paid_card = Value::Null;
        if let Some(paid_from) = request.paid_from {
            paid_card =
                settle_paid(&self.repositories, &mut title, paid_from, &mut changes).await?;
        }

        let mut after = json!({
            "input_purchase": input_purchase_json(&purchase),
            "title_id": title.id(),
            "paid": request.paid_from.is_some(),
        });
        with_card(&mut after, paid_card);
        changes.actions.push(
            ActionPerformed::new(
                actor,
                "finance.input_purchase.register",
                "input_purchase",
                purchase.id(),
            )
            .after(after)
            .subject_ids([purchase.supplier_id()]),
        );
        if !purchase.awaits_delivery() {
            changes.events.push(EventEnvelope::new(
                actor,
                &InputPurchaseRegistered {
                    input_purchase_id: purchase.id(),
                    input_receipt_id: None,
                    company_id: actor.company_id(),
                    occurred_at: start_of(purchase.purchased_on()),
                    items: purchase
                        .items()
                        .iter()
                        .zip(purchase.stock_costs())
                        .map(|(item, cost)| EventItem {
                            product_id: item.product_id(),
                            quantity: item.quantity(),
                            cost,
                        })
                        .collect(),
                },
            ));
        }
        if let Some(note) = &note {
            changes.events.push(EventEnvelope::new(
                actor,
                &InputPurchaseOpenedFromNote {
                    input_purchase_id: purchase.id(),
                    company_id: actor.company_id(),
                    fiscal_invoice_id: note.invoice_id,
                },
            ));
            changes
                .periods
                .push(PeriodTouch::month(actor.company_id(), note.month()));
        }
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), purchase.id()));
        changes
            .events
            .extend(input_purchase_changed(actor, &purchase, true));
        if let Some(freight) = freight {
            let category =
                system_category(&self.repositories, actor, SystemCategory::Freight).await?;
            let payable = freight_title(&freight, category.id())?;
            changes.actions.push(
                ActionPerformed::new(actor, "finance.freight.register", "freight", freight.id())
                    .after(json!({
                        "freight": freight_json(&freight),
                        "title_id": payable.as_ref().map(|title| title.id()),
                        "input_purchase_id": purchase.id(),
                    }))
                    .subject_ids([freight.carrier_id()]),
            );
            changes
                .periods
                .extend(payable.iter().flat_map(period_lock::due_months));
            changes.titles.extend(payable.map(Stored::New));
            changes.freights.push(Stored::New(freight));
        }
        changes.input_purchases.push(Stored::New(purchase.clone()));
        changes.periods.extend(PeriodTouch::stock(
            actor.company_id(),
            purchase.purchased_on(),
        ));
        changes.periods.extend(period_lock::due_months(&title));
        changes.titles.push(Stored::New(title));
        let near = match note.as_ref().filter(|_| !self.confirm_duplicate) {
            Some(note) => {
                registered_near(
                    self.repositories.fiscal_note_titles.as_ref(),
                    actor,
                    note,
                    purchase.supplier_id(),
                    [note.total, purchase.total()],
                )
                .await?
            }
            None => Vec::new(),
        };
        let saved = match &self.note {
            Some(source) => self.commit(actor, source, &sale, near, changes).await,
            None => period_lock::commit(&self.repositories, changes).await,
        };
        saved.map_err(|error| has_expense_refusal(purchase_request.as_ref(), card_race(error)))?;

        self.respond(actor, purchase, false).await
    }

    async fn respond(
        &self,
        actor: &Actor,
        mut purchase: InputPurchase,
        replayed: bool,
    ) -> Result<RegisterInputPurchaseResponse, UseCaseError> {
        let (mut deliveries, ids) = if replayed {
            with_deliveries(
                &self.repositories,
                actor,
                std::slice::from_mut(&mut purchase),
            )
            .await?
        } else {
            (HashMap::new(), label_ids(std::iter::once(&purchase)))
        };
        let labels = load_labels(&self.repositories, &self.ports, actor.company_id(), ids).await?;
        let fiscal_note = match &self.note {
            Some(note) => note_of(note.reader.as_ref(), actor, purchase.fiscal_note()).await?,
            None => None,
        };
        Ok(RegisterInputPurchaseResponse {
            fiscal_note,
            deliveries: deliveries.remove(&purchase.id()).unwrap_or_default(),
            data: purchase,
            labels,
            replayed,
        })
    }
}

#[cfg(test)]
impl RegisterInputPurchaseUseCase {
    pub(crate) fn with_receipts(self) -> Self {
        Self {
            receipts: true,
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::DomainError;

    use super::*;
    use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
    use crate::application::ports::product_catalog::ProductInfo;
    use crate::application::usecases::fixtures::{Kit, WITHOUT_PAY, date, decode};
    use crate::enterprise::entities::title::Title;
    use crate::enterprise::value_objects::cash_direction::CashDirection;
    use crate::enterprise::value_objects::installment_status::InstallmentStatus;

    fn request(kit: &Kit) -> RegisterInputPurchaseRequest {
        RegisterInputPurchaseRequest {
            retry: None,
            supplier_id: kit.supplier,
            invoice_number: Some("4521".to_string()),
            purchased_on: date("2026-03-10"),
            category_id: kit.category("Combustível").id(),
            items: vec![InputItemInput {
                product_id: kit.diesel.id,
                quantity: 2_000_000,
                cost: 1_200_000,
            }],
            installments: Some(vec![InstallmentInput {
                due_on: date("2026-04-10"),
                amount: 1_200_000,
            }]),
            paid_from: None,
            freight: None,
            purchase_request_id: None,
            purchase_request_version: None,
            awaits_delivery: false,
        }
    }

    /// Bought from a supplier, for a purchase request, with a carrier to pay.
    fn delivered_by_a_carrier(
        kit: &Kit,
        purchase_request_id: Uuid,
        awaits_delivery: bool,
    ) -> RegisterInputPurchaseRequest {
        RegisterInputPurchaseRequest {
            freight: freight(Some(kit.carrier)),
            purchase_request_id: Some(purchase_request_id),
            awaits_delivery,
            ..request(kit)
        }
    }

    #[tokio::test]
    async fn a_purchase_to_come_is_refused_and_saves_nothing_while_receiving_is_off() {
        let kit = Kit::new();

        let refused =
            RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterInputPurchaseRequest {
                        awaits_delivery: true,
                        ..request(&kit)
                    },
                )
                .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "input_receipt_unavailable",
                ..
            }))
        ));
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn a_purchase_to_come_has_its_bills_and_its_request_and_tells_the_stock_nothing() {
        for awaits_delivery in [true, false] {
            let kit = Kit::new();
            let asked = kit.purchase_request("012/2026", "bought");

            let purchase =
                RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .with_receipts()
                    .handle(
                        &kit.owner(),
                        delivered_by_a_carrier(&kit, asked, awaits_delivery),
                    )
                    .await
                    .unwrap()
                    .data;

            assert_eq!(purchase.awaits_delivery(), awaits_delivery);
            let mut bills: Vec<i64> = kit.store.titles().iter().map(Title::amount).collect();
            bills.sort_unstable();
            assert_eq!(bills, [100_000, 1_200_000]);
            assert_eq!(kit.store.state().freights.len(), 1);
            let told: Vec<String> = kit
                .store
                .events()
                .into_iter()
                .map(|event| event.event_type)
                .collect();
            let stock = "InputPurchaseRegistered".to_string();
            assert_eq!(told.contains(&stock), !awaits_delivery);
            assert_eq!(told.len(), if awaits_delivery { 1 } else { 2 });
            let after = kit.store.actions()[0].after.clone().unwrap();
            assert_eq!(after["input_purchase"]["awaits_delivery"], awaits_delivery);
        }
    }

    #[tokio::test]
    async fn a_purchase_to_come_may_be_paid_in_the_register() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);

        RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .with_receipts()
            .handle(
                &kit.owner(),
                RegisterInputPurchaseRequest {
                    installments: None,
                    paid_from: Some(PaidFromInput {
                        card_id: None,
                        installments: None,
                        account_id: account.id(),
                        settled_on: date("2026-03-10"),
                    }),
                    awaits_delivery: true,
                    ..request(&kit)
                },
            )
            .await
            .unwrap();

        assert_eq!(kit.store.titles()[0].status(), InstallmentStatus::Settled);
        assert!(kit.store.events().is_empty());
    }

    #[tokio::test]
    async fn the_same_key_answers_the_purchase_to_come_and_saves_it_once() {
        let kit = Kit::new();
        let clerk = kit.member(&["input_purchase:create"]);
        let usecase =
            RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .with_receipts();
        let retry = RequestKey {
            key: Uuid::now_v7(),
            request_hash: "same".to_string(),
        };
        let keyed = || RegisterInputPurchaseRequest {
            retry: Some(retry.clone()),
            awaits_delivery: true,
            ..request(&kit)
        };

        let saved = usecase.handle(&clerk, keyed()).await.unwrap();
        let again = usecase.handle(&clerk, keyed()).await.unwrap();

        assert!(again.replayed);
        assert_eq!(again.data.id(), saved.data.id());
        assert!(saved.data.awaits_delivery() && again.data.awaits_delivery());
        assert_eq!(kit.store.commits(), 1);
    }

    #[tokio::test]
    async fn registers_the_purchase_its_payable_and_the_event_for_the_stock() {
        let kit = Kit::new();

        let purchase =
            RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&["input_purchase:create"]), request(&kit))
                .await
                .unwrap()
                .data;

        let title = &kit.store.titles()[0];
        assert_eq!(title.origin(), TitleOrigin::InputPurchase(purchase.id()));
        assert_eq!(title.amount(), 1_200_000);
        assert_eq!(
            title.description(),
            "Compra de insumos (NF 4521) em 10/03/2026"
        );
        assert_eq!(title.partner_id(), Some(kit.supplier));
        let event: InputPurchaseRegistered = decode(&kit.store.events()[0]);
        assert_eq!(event.items[0].cost, 1_200_000);
        assert_eq!(event.input_purchase_id, purchase.id());
    }

    #[tokio::test]
    async fn a_payroll_category_is_unknown_to_who_may_not_see_the_pay() {
        let kit = Kit::new();
        let fuel = kit.category("Combustível").id();
        kit.store.seed(|state| {
            for category in &mut state.categories {
                if category.id() == fuel {
                    category.mark_payroll(true).unwrap();
                }
            }
        });
        let usecase =
            RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&["input_purchase:create", "title:read", WITHOUT_PAY]),
                    request(&kit),
                )
                .await,
            Err(UseCaseError::NotFound("category"))
        ));
        assert!(kit.store.titles().is_empty());
        usecase
            .handle(&kit.member(&["input_purchase:create"]), request(&kit))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_seed_keeps_what_its_package_weighed_that_day_and_the_quantity_typed() {
        let kit = Kit::new();
        let seed = ProductInfo {
            id: Uuid::now_v7(),
            name: "Semente Exemplo".to_string(),
            category: "seed".to_string(),
            subcategory: Some("soybean".to_string()),
            unit: "kilogram".to_string(),
            package_grams: Some(20_000),
        };
        let ports = Ports {
            products: Arc::new(
                FakeProductCatalog::default()
                    .with(kit.company_id, seed.clone())
                    .with(kit.company_id, kit.diesel.clone()),
            ),
            ..kit.ports.clone()
        };
        let item = |product_id, quantity, cost| InputItemInput {
            product_id,
            quantity,
            cost,
        };

        let purchase = RegisterInputPurchaseUseCase::new(kit.repositories.clone(), ports)
            .handle(
                &kit.owner(),
                RegisterInputPurchaseRequest {
                    items: vec![
                        item(seed.id, 310_000, 880_000),
                        item(kit.diesel.id, 1, 320_000),
                    ],
                    ..request(&kit)
                },
            )
            .await
            .unwrap()
            .data;

        let kept: Vec<_> = purchase
            .items()
            .iter()
            .map(|item| (item.quantity(), item.package_grams()))
            .collect();
        assert_eq!(kept, [(310_000, Some(20_000)), (1, None)]);
        let after = kit.store.actions()[0].after.clone().unwrap();
        let items = &after["input_purchase"]["items"];
        assert_eq!(items[0]["package_grams"], 20_000);
        assert!(items[1]["package_grams"].is_null());
    }

    #[tokio::test]
    async fn a_purchase_already_paid_is_settled_from_the_account() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);

        RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterInputPurchaseRequest {
                    retry: None,
                    invoice_number: None,
                    installments: None,
                    paid_from: Some(PaidFromInput {
                        card_id: None,
                        installments: None,
                        account_id: account.id(),
                        settled_on: date("2026-03-10"),
                    }),
                    ..request(&kit)
                },
            )
            .await
            .unwrap();

        let state = kit.store.state();
        assert_eq!(state.titles[0].status(), InstallmentStatus::Settled);
        assert_eq!(
            state.titles[0].description(),
            "Compra de insumos em 10/03/2026"
        );
        assert_eq!(state.settlements.len(), 1);
        assert_eq!(state.transactions[0].direction(), CashDirection::Out);
        assert_eq!(state.transactions[0].amount(), 1_200_000);
    }

    #[tokio::test]
    async fn the_installments_add_up_to_the_items_and_one_of_the_two_ways_to_pay_is_given() {
        let kit = Kit::new();
        let usecase =
            RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterInputPurchaseRequest {
                        retry: None,
                        installments: Some(vec![InstallmentInput {
                            due_on: date("2026-04-10"),
                            amount: 1,
                        }]),
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "installments_total_mismatch",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterInputPurchaseRequest {
                        retry: None,
                        installments: None,
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "installments",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn grain_is_not_an_input_and_the_category_is_an_expense() {
        let kit = Kit::new();
        let usecase =
            RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterInputPurchaseRequest {
                        retry: None,
                        items: vec![InputItemInput {
                            product_id: kit.soybean.id,
                            quantity: 1,
                            cost: 1_200_000,
                        }],
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "product_is_grain",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterInputPurchaseRequest {
                        retry: None,
                        category_id: kit.income().id(),
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "category_kind_mismatch",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_supplier_and_the_products_belong_to_the_company() {
        let kit = Kit::new();
        let usecase =
            RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterInputPurchaseRequest {
                        retry: None,
                        supplier_id: Uuid::now_v7(),
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterInputPurchaseRequest {
                        retry: None,
                        items: vec![InputItemInput {
                            product_id: Uuid::now_v7(),
                            quantity: 1,
                            cost: 1_200_000,
                        }],
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::NotFound("product"))
        ));
    }

    fn freight(carrier_id: Option<Uuid>) -> Option<PurchaseFreightInput> {
        Some(PurchaseFreightInput {
            value: 100_000,
            carrier_id,
            due_on: carrier_id.map(|_| date("2026-04-20")),
        })
    }

    #[tokio::test]
    async fn the_freight_of_the_nota_is_paid_to_the_supplier_and_enters_the_stock() {
        let kit = Kit::new();
        let usecase =
            RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let clerk = kit.member(&["input_purchase:create"]);

        let refused = usecase
            .handle(
                &clerk,
                RegisterInputPurchaseRequest {
                    freight: freight(None),
                    ..request(&kit)
                },
            )
            .await;
        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Rule { code: "installments_total_mismatch", message }))
                if message.ends_with("com o frete.")
        ));

        usecase
            .handle(
                &clerk,
                RegisterInputPurchaseRequest {
                    freight: freight(None),
                    installments: Some(vec![InstallmentInput {
                        due_on: date("2026-04-10"),
                        amount: 1_300_000,
                    }]),
                    ..request(&kit)
                },
            )
            .await
            .unwrap();

        assert_eq!(kit.store.titles().len(), 1);
        assert_eq!(kit.store.titles()[0].amount(), 1_300_000);
        assert!(kit.store.state().freights.is_empty());
        let event: InputPurchaseRegistered = decode(&kit.store.events()[0]);
        assert_eq!(event.items[0].cost, 1_300_000);
    }

    #[tokio::test]
    async fn the_freight_of_a_carrier_has_a_payable_of_its_own_and_enters_the_stock() {
        let kit = Kit::new();
        let with_carrier = || RegisterInputPurchaseRequest {
            freight: freight(Some(kit.carrier)),
            ..request(&kit)
        };
        let usecase =
            RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(&kit.member(&["input_purchase:create"]), with_carrier())
                .await,
            Err(UseCaseError::Forbidden("freight:create"))
        ));
        let purchase = usecase
            .handle(
                &kit.member(&["input_purchase:create", "freight:create"]),
                with_carrier(),
            )
            .await
            .unwrap()
            .data;

        let stored = kit.store.state().freights[0].clone();
        assert_eq!(purchase.freight_id(), Some(stored.id()));
        let amount = |origin: TitleOrigin| {
            kit.store
                .titles()
                .iter()
                .find(|title| title.origin() == origin)
                .map(|title| (title.partner_id(), title.amount()))
        };
        assert_eq!(
            amount(TitleOrigin::InputPurchase(purchase.id())),
            Some((Some(kit.supplier), 1_200_000))
        );
        assert_eq!(
            amount(TitleOrigin::Freight(stored.id())),
            Some((Some(kit.carrier), 100_000))
        );
        let event: InputPurchaseRegistered = decode(&kit.store.events()[0]);
        assert_eq!(event.items[0].cost, 1_300_000);
    }

    #[tokio::test]
    async fn the_due_date_goes_with_the_carrier() {
        let kit = Kit::new();
        for (carrier_id, due_on) in [(Some(kit.carrier), None), (None, Some(date("2026-04-20")))] {
            assert!(matches!(
                RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .handle(
                        &kit.owner(),
                        RegisterInputPurchaseRequest {
                            freight: Some(PurchaseFreightInput {
                                value: 100_000,
                                carrier_id,
                                due_on,
                            }),
                            ..request(&kit)
                        }
                    )
                    .await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "freight.due_on",
                    ..
                }))
            ));
        }
    }

    #[tokio::test]
    async fn requires_input_purchase_create() {
        let kit = Kit::new();

        assert!(matches!(
            RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&["input_purchase:read"]), request(&kit))
                .await,
            Err(UseCaseError::Forbidden("input_purchase:create"))
        ));
    }

    #[tokio::test]
    async fn the_audit_keeps_the_invoice_number_unmarked_and_names_the_supplier() {
        let kit = Kit::new();

        RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(&kit))
            .await
            .unwrap();

        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.input_purchase.register")
            .unwrap();
        assert!(action.personal_fields.is_empty());
        assert_eq!(
            action.after.as_ref().unwrap()["input_purchase"]["invoice_number"],
            "4521"
        );
        assert_eq!(action.subject_ids, [kit.supplier]);
    }

    #[tokio::test]
    async fn an_input_purchase_dated_in_a_closed_month_is_refused_and_writes_nothing() {
        let kit = Kit::new();
        kit.store.close_month(kit.company_id, date("2026-02-01"));
        kit.store.close_month(Uuid::now_v7(), date("2026-03-01"));
        let usecase =
            RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .with_receipts();
        let on = |day: &str| {
            let mut request = request(&kit);
            request.purchased_on = date(day);
            request
        };

        for awaits_delivery in [false, true] {
            let mut late = on("2026-02-28");
            late.awaits_delivery = awaits_delivery;
            assert!(matches!(
                usecase.handle(&kit.owner(), late).await,
                Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-02-01")
            ));
        }
        assert_eq!(kit.store.commits(), 0);
        assert!(kit.store.events().is_empty());
        usecase
            .handle(&kit.owner(), on("2026-03-01"))
            .await
            .unwrap();
        assert_eq!(kit.store.commits(), 1);
    }

    #[tokio::test]
    async fn an_input_purchase_or_its_freight_due_in_a_closed_month_is_refused() {
        let kit = Kit::new();
        kit.store.close_month(kit.company_id, date("2026-04-01"));
        let usecase =
            RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let due = |day: &str, carrier_id: Option<Uuid>| RegisterInputPurchaseRequest {
            installments: Some(vec![InstallmentInput {
                due_on: date(day),
                amount: 1_200_000,
            }]),
            freight: carrier_id.and_then(|id| freight(Some(id))),
            ..request(&kit)
        };

        for request in [
            due("2026-04-10", None),
            due("2026-05-10", Some(kit.carrier)),
        ] {
            assert!(matches!(
                usecase.handle(&kit.owner(), request).await,
                Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-04-01")
            ));
        }
        assert_eq!(kit.store.commits(), 0);
        usecase
            .handle(&kit.owner(), due("2026-05-10", None))
            .await
            .unwrap();
    }
}
