use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::json;
use shared_kernel::events::{ActionPerformed, EventEnvelope, PurchaseRegistered};
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, key_reused, once};
use shared_kernel::text::harvest_text;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, Detailed, DetailedStatus, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::from_note::{NoteSource, note_of};
use super::{ContractInput, SpotPriceInput, check_due_on, label_ids, purchase_json, single_due_on};
use crate::application::ports::fiscal_note_reader::FiscalNoteReader;
use crate::application::ports::harvest_catalog::HarvestInfo;
use crate::application::repositories::traits::unit_of_work::{
    Changes, HARVEST_CLOSED, PRODUCER_GRAIN_CHANGED, Stored,
};
use crate::application::usecases::board_price::register::PRODUCT_NOT_GRAIN;
use crate::application::usecases::brokerage::{
    books_json, brokers, earn, purchase_delivery, settle_books, write_books,
};
use crate::application::usecases::commercial::{
    check_negotiation, price_over_contract, price_purchase, purchase_due, purchase_title,
};
use crate::application::usecases::contract::register::check_harvest;
use crate::application::usecases::employee_payment::salary_month::{ROUNDS, contention};
use crate::application::usecases::period_lock::{self, due_months};
use crate::application::usecases::sale::reallocation::{grams_text, sacks_text};
use crate::application::usecases::title::{InstallmentInput, capped_installments, drafts};
use crate::application::usecases::withholding::{
    added, choose_taxes, explain_left_out, left_out_path, month_changes, months_json, name_paths,
    named, payees,
};
use crate::application::usecases::{
    Labels, Ports, Repositories, attempt_of, find_product, invalid, load_labels, record_removed,
    require_partner, rule, system_category,
};
use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft, PurchaseNote};
use crate::enterprise::value_objects::calendar::start_of;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::producer_grain::ProducerGrain;
use crate::enterprise::value_objects::producer_note::ProducerNote;
use crate::enterprise::value_objects::system_category::SystemCategory;

pub struct RegisterPurchaseRequest {
    pub producer_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
    pub purchased_on: NaiveDate,
    pub purchased_at: Option<DateTime<Utc>>,
    pub spot_price: Option<SpotPriceInput>,
    pub contract: Option<ContractInput>,
    pub producer_note: Option<ProducerNote>,
    pub withholding_tax_ids: Option<Vec<Uuid>>,
    pub withholding_reason: Option<String>,
    pub installments: Option<Vec<InstallmentInput>>,
    pub retry: Option<RequestKey>,
    /// Whether the company is a farm, which withholds nothing.
    pub farm: bool,
}

/// Every purchase is typed by a person: a scale ticket only moves the stock.
fn closed_harvest(harvest: &HarvestInfo) -> UseCaseError {
    UseCaseError::Refused {
        code: "harvest_closing_in_force",
        message: format!(
            "A {} está fechada. Reabra o fechamento da safra antes de registrar esta compra.",
            harvest_text(&harvest.name)
        ),
        reason: None,
        harvest_id: Some(harvest.id),
    }
}

/// The producer sells only what he has, and no confirmation gets past it (CVR-13). Only who reads
/// the stock's balances is told how much it is.
fn above_balance(actor: &Actor, grain: &ProducerGrain, left: i64) -> UseCaseError {
    let harvest = if grain.harvest_id.is_some() {
        "nesta safra"
    } else {
        "sem safra"
    };
    let message = if actor.has("stock_balance:read") {
        let left = left.max(0);
        format!(
            "O produtor tem {} sc ({} kg) {harvest}. A compra não pode passar disso.",
            sacks_text(left),
            grams_text(left)
        )
    } else {
        format!(
            "O produtor não tem essa quantidade {harvest}. Confira o saldo dele com quem cuida do estoque."
        )
    };
    Detailed::new(
        DetailedStatus::UnprocessableEntity,
        "purchase_above_balance",
        message,
    )
    .with_field("quantity")
    .into()
}

impl RegisterPurchaseRequest {
    /// The taxes it names: none in a farm, whatever it names; without the producer's note, none,
    /// even when it names no list.
    fn taxes(&self) -> Option<&[Uuid]> {
        if self.farm {
            return Some(&[]);
        }
        match (&self.withholding_tax_ids, self.producer_note) {
            (None, Some(ProducerNote::WithoutNote)) => Some(&[]),
            (ids, _) => ids.as_deref(),
        }
    }
}

pub struct RegisterPurchaseResponse {
    pub data: Purchase,
    pub labels: Labels,
    pub fiscal_note: Option<PurchaseNote>,
    /// The purchase an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterPurchaseUseCase {
    repositories: Repositories,
    ports: Ports,
    confirm_over_contract: bool,
    over_contract_quantity: Option<i64>,
    typed_price: Option<i64>,
    due_on: Option<NaiveDate>,
    note: Option<NoteSource>,
}

impl RegisterPurchaseUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            confirm_over_contract: false,
            over_contract_quantity: None,
            typed_price: None,
            due_on: None,
            note: None,
        }
    }

    /// The price a person typed in place of the lousa plus the premium or, with a fixed-price
    /// contract, for the sacks above it.
    pub fn typing_price(mut self, price_per_sack: Option<i64>) -> Self {
        self.typed_price = price_per_sack;
        self
    }

    /// The due date a person chose for the bill in place of the company's term.
    pub fn choosing_due_on(mut self, due_on: Option<NaiveDate>) -> Self {
        self.due_on = due_on;
        self
    }

    /// The received note the person opened the purchase from.
    pub fn opened_from(
        mut self,
        invoice_id: Option<Uuid>,
        reader: Arc<dyn FiscalNoteReader>,
    ) -> Self {
        self.note = invoice_id.map(|invoice_id| NoteSource { invoice_id, reader });
        self
    }

    /// The person confirmed the quantity above the purchase contract.
    pub fn confirming_over_contract(mut self, confirmed: bool) -> Self {
        self.confirm_over_contract = confirmed;
        self
    }

    /// The grams above the contract the person saw, required for them to take another price.
    pub fn seeing_over_contract(mut self, quantity: Option<i64>) -> Self {
        self.over_contract_quantity = quantity;
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        mut request: RegisterPurchaseRequest,
    ) -> Result<RegisterPurchaseResponse, UseCaseError> {
        actor.require("purchase:create")?;
        if let Some(note) = &self.note {
            note.authorize(actor, &mut request)?;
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
                    .purchases
                    .find(actor.company_id(), id)
                    .await?
                    .filter(|purchase| !purchase.is_undone())
                    .ok_or_else(record_removed)?;
                let purchase = if actor.has("purchase:read") {
                    purchase
                } else {
                    self.as_registered(&request, purchase).await?
                };
                self.respond(actor, purchase, true).await
            }
        }
    }

    /// The purchase for a caller who can't read it: refused once its price, its taxes or
    /// the answer about the producer's note are not the ones the request registers.
    async fn as_registered(
        &self,
        request: &RegisterPurchaseRequest,
        purchase: Purchase,
    ) -> Result<Purchase, UseCaseError> {
        let priced = request.spot_price.is_some() || request.contract.is_some();
        let requested: BTreeSet<Uuid> = match request.taxes() {
            Some(ids) => ids.iter().copied().collect(),
            None => choose_taxes(
                &self.repositories,
                purchase.company_id(),
                purchase.producer_id(),
                None,
            )
            .await?
            .iter()
            .map(|tax| tax.id())
            .collect(),
        };
        let withheld: BTreeSet<Uuid> = purchase
            .withholdings()
            .iter()
            .map(|withholding| withholding.tax_id())
            .collect();
        if purchase.value().is_some() != priced
            || withheld != requested
            || purchase.producer_note() != request.producer_note
        {
            return Err(key_reused());
        }
        Ok(purchase.without_later_events())
    }

    /// Decided again, at most `ROUNDS` times, when another purchase of the same grain was saved
    /// meanwhile.
    async fn save(
        &self,
        actor: &Actor,
        request: &RegisterPurchaseRequest,
        attempt: Option<&Attempt>,
    ) -> Result<RegisterPurchaseResponse, UseCaseError> {
        for _ in 0..ROUNDS {
            match self.register(actor, request, attempt).await {
                Err(UseCaseError::Repository(RepositoryError::Conflict(code)))
                    if code == PRODUCER_GRAIN_CHANGED => {}
                Err(refused) => return Err(self.note_refusal(actor).await.unwrap_or(refused)),
                saved => return saved,
            }
        }
        Err(contention())
    }

    /// What the note itself refuses by now. It goes before any other refusal, which may be only what
    /// another purchase of the same note left behind, as the producer's balance.
    async fn note_refusal(&self, actor: &Actor) -> Option<UseCaseError> {
        let note = self.note.as_ref()?;
        let refused = note.hold(&self.repositories, actor, &[]).await.err()?;
        (!matches!(refused, UseCaseError::Repository(_))).then_some(refused)
    }

    async fn register(
        &self,
        actor: &Actor,
        request: &RegisterPurchaseRequest,
        attempt: Option<&Attempt>,
    ) -> Result<RegisterPurchaseResponse, UseCaseError> {
        request
            .spot_price
            .and_then(|spot| spot.premium)
            .map(|premium| capped_money("premium", premium))
            .transpose()?;
        self.typed_price
            .map(|price| capped_money("price_per_sack", price))
            .transpose()?;
        capped_installments(request.installments.as_deref().unwrap_or_default())?;
        let note = match &self.note {
            Some(source) => Some(source.read(actor.company_id()).await?),
            None => None,
        };

        let mut purchase = Purchase::new(PurchaseDraft {
            company_id: actor.company_id(),
            producer_id: request.producer_id,
            product_id: request.product_id,
            quantity: request.quantity,
            purchased_on: request.purchased_on,
            purchased_at: request.purchased_at,
            harvest_id: request.harvest_id,
        })?
        .with_fiscal_note(note.as_ref().map(|note| PurchaseNote {
            invoice_id: note.invoice_id,
            number: note.number.clone(),
        }));
        if request.installments.is_some()
            && request.spot_price.is_none()
            && request.contract.is_none()
        {
            return Err(invalid(
                "installments",
                "As parcelas só podem ser informadas junto com o preço da compra.",
            ));
        }
        check_due_on(
            self.due_on,
            request.purchased_on,
            request.spot_price.is_some(),
            request.installments.is_some(),
        )?;
        require_partner(&self.ports, actor.company_id(), request.producer_id).await?;
        period_lock::check_stock_month(
            &self.repositories,
            actor.company_id(),
            request.purchased_on,
        )
        .await?;
        let product = find_product(&self.ports, actor.company_id(), request.product_id).await?;
        if !product.is_grain() {
            return Err(rule("product_not_grain", PRODUCT_NOT_GRAIN));
        }
        let harvest = match request.harvest_id {
            Some(harvest_id) => Some(
                check_harvest(
                    &self.ports,
                    actor.company_id(),
                    harvest_id,
                    product.subcategory.as_deref(),
                )
                .await?,
            ),
            None => None,
        };
        if let Some(harvest) = &harvest
            && self
                .repositories
                .harvest_closings
                .in_force(actor.company_id(), harvest.id)
                .await?
                .is_some()
        {
            return Err(closed_harvest(harvest));
        }
        match request.producer_note {
            Some(note) => purchase.answer_note(note)?,
            None if !request.farm
                && self
                    .withholds(actor.company_id(), request.producer_id)
                    .await? =>
            {
                return Err(invalid(
                    "producer_note",
                    "Diga se a compra tem nota do produtor.",
                ));
            }
            None => {}
        }
        let taxes = choose_taxes(
            &self.repositories,
            actor.company_id(),
            request.producer_id,
            request.taxes(),
        )
        .await?;
        purchase.withhold(&taxes)?;
        let usual = if request.withholding_tax_ids.is_some() && !request.farm {
            choose_taxes(
                &self.repositories,
                actor.company_id(),
                request.producer_id,
                None,
            )
            .await?
        } else {
            Vec::new()
        };
        let notice = explain_left_out(
            actor,
            &mut purchase,
            &named(&usual),
            request.withholding_reason.as_deref(),
        )?;
        let contract = price_purchase(
            &self.repositories,
            &mut purchase,
            Some(&product.name),
            request.spot_price.map(|spot| spot.request()),
            request.contract.map(|contract| contract.request()),
            self.typed_price,
        )
        .await?;
        check_negotiation(actor, &purchase, contract.as_ref(), self.typed_price)?;
        let excess = price_over_contract(
            &self.repositories,
            actor,
            &mut purchase,
            contract.as_ref(),
            self.typed_price,
            self.confirm_over_contract,
            self.over_contract_quantity,
        )
        .await?;
        let title = if purchase.value().is_some() {
            let category =
                system_category(&self.repositories, actor, SystemCategory::GrainPurchase).await?;
            let due_on = purchase_due(
                &self.repositories,
                &purchase,
                contract.as_ref(),
                self.due_on,
                purchase.purchased_on(),
            )
            .await?;
            purchase_title(
                &purchase,
                due_on,
                Some(&product.name),
                category.id(),
                request.installments.as_deref().map(drafts),
            )?
        } else {
            None
        };
        let months = month_changes(
            &self.repositories,
            actor,
            purchase.competence().month(),
            &added(&purchase),
        )
        .await?;
        let mut books = Vec::new();
        if let Some(contract) = &contract {
            books.extend(earn(&self.repositories, contract, &purchase_delivery(&purchase)).await?);
        }
        settle_books(&mut books, &self.repositories, &self.ports, actor).await?;
        let grain = ProducerGrain {
            company_id: actor.company_id(),
            producer_id: request.producer_id,
            product_id: product.id,
            harvest_id: request.harvest_id,
        };
        let purchases = self.repositories.purchases.of_grain(&grain).await?;
        let left = self
            .ports
            .stock
            .left_to_sell(&grain, &purchases.waiting)
            .await?;
        if request.quantity > left {
            return Err(above_balance(actor, &grain, left));
        }

        let action = ActionPerformed::new(
            actor,
            "finance.purchase.register",
            "purchase",
            purchase.id(),
        )
        .after(json!({
            "purchase": purchase_json(&purchase),
            "title_id": title.as_ref().map(|title| title.id()),
            "due_on": title.as_ref().and_then(single_due_on),
            "over_contract_excess": excess,
            "withholding_months": months_json(&months),
            "taxes_not_withheld": notice.as_ref().map(|notice| &notice.tax_name),
            "commissions": books_json(&books),
        }))
        .personal_fields(
            name_paths(&purchase, "/purchase")
                .into_iter()
                .chain(left_out_path(&notice)),
        )
        .subject_ids(
            std::iter::once(purchase.producer_id())
                .chain(payees(&months))
                .chain(brokers(&books)),
        );
        let mut changes = Changes::audited(action);
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), purchase.id()));
        changes.monthly_withholdings = months;
        changes.withholding_notices.extend(notice);
        changes.periods.extend(PeriodTouch::stock(
            actor.company_id(),
            purchase.purchased_on(),
        ));
        changes.periods.push(PeriodTouch::month(
            actor.company_id(),
            purchase.competence().month(),
        ));
        changes
            .periods
            .extend(note.map(|note| PeriodTouch::month(actor.company_id(), note.month())));
        changes.events.push(EventEnvelope::new(
            actor,
            &PurchaseRegistered {
                purchase_id: purchase.id(),
                company_id: actor.company_id(),
                producer_id: purchase.producer_id(),
                product_id: purchase.product_id(),
                harvest_id: purchase.harvest_id(),
                quantity: purchase.quantity(),
                occurred_at: start_of(purchase.purchased_on()),
                fiscal_invoice_id: purchase.fiscal_note().map(|note| note.invoice_id),
            },
        ));
        changes.purchases.push(Stored::New(purchase.clone()));
        changes.grain_bought = Some((grain, purchases.count));
        if let Some(title) = title {
            changes.periods.extend(due_months(&title));
            changes.titles.push(Stored::New(title));
        }
        if let Some(contract) = contract {
            changes.touched_contracts.push(contract);
        }
        write_books(&books, &mut changes);
        let saved = match &self.note {
            Some(note) => note.commit(&self.repositories, actor, changes).await,
            None => period_lock::commit(&self.repositories, changes).await,
        };
        saved.map_err(|error| match (&harvest, &error) {
            (Some(harvest), UseCaseError::Repository(RepositoryError::Conflict(code)))
                if code == HARVEST_CLOSED =>
            {
                closed_harvest(harvest)
            }
            _ => error,
        })?;

        self.respond(actor, purchase, false).await
    }

    /// Whether the company has an active tax to withhold.
    async fn withholds(&self, company_id: Uuid, producer_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(self
            .repositories
            .withholding_taxes
            .of_producer(company_id, producer_id)
            .await?
            .iter()
            .any(|producer_tax| producer_tax.tax.is_active()))
    }

    async fn respond(
        &self,
        actor: &Actor,
        purchase: Purchase,
        replayed: bool,
    ) -> Result<RegisterPurchaseResponse, UseCaseError> {
        let mut ids = label_ids(actor, std::iter::once(&purchase));
        if replayed && !actor.has("purchase:read") {
            ids.titles.clear();
        }
        let labels = load_labels(&self.repositories, &self.ports, actor.company_id(), ids).await?;
        let fiscal_note = match &self.note {
            Some(note) => note_of(note.reader.as_ref(), actor, &purchase).await?,
            None => None,
        };
        Ok(RegisterPurchaseResponse {
            data: purchase,
            labels,
            fiscal_note,
            replayed,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::contract::figures::view;
    use crate::application::usecases::fixtures::{
        Kit, assert_typed_text_is_personal, date, decode, moment, sacks,
    };
    use crate::application::usecases::harvest_closing::close::{
        CloseHarvestRequest, CloseHarvestUseCase,
    };
    use crate::application::usecases::harvest_closing::reopen::{
        ReopenHarvestClosingRequest, ReopenHarvestClosingUseCase,
    };
    use crate::enterprise::entities::board_price::BoardPrice;
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;
    use crate::enterprise::value_objects::commission_rate::CommissionRate;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;
    use crate::enterprise::value_objects::title_kind::TitleKind;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;
    use crate::enterprise::value_objects::withholding_rate::WithholdingRate;

    fn request(kit: &Kit, sacks_count: i64, purchased_on: &str) -> RegisterPurchaseRequest {
        RegisterPurchaseRequest {
            farm: false,
            retry: None,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            harvest_id: Some(kit.harvest.id),
            quantity: sacks(sacks_count),
            purchased_on: date(purchased_on),
            purchased_at: None,
            spot_price: None,
            contract: None,
            producer_note: Some(ProducerNote::WithNote),
            withholding_tax_ids: None,
            withholding_reason: None,
            installments: None,
        }
    }

    fn with_stock(kit: &Kit, sacks_count: i64) {
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            sacks(sacks_count),
        );
    }

    #[tokio::test]
    async fn a_closed_harvest_refuses_the_purchase_until_it_is_reopened() {
        let kit = Kit::new();
        with_stock(&kit, 1_000);
        let register = async |request: RegisterPurchaseRequest| {
            RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request)
                .await
        };
        let closing = CloseHarvestUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                CloseHarvestRequest {
                    harvest_id: Some(kit.harvest.id),
                    products: Vec::new(),
                },
            )
            .await
            .unwrap()
            .data
            .closing;

        let refused = register(request(&kit, 100, "2026-03-10")).await;

        match refused {
            Err(UseCaseError::Refused {
                code,
                message,
                harvest_id,
                ..
            }) => {
                assert_eq!(code, "harvest_closing_in_force");
                assert_eq!(
                    message,
                    "A safra Soja 2025/26 está fechada. Reabra o fechamento da safra antes de \
                     registrar esta compra."
                );
                assert_eq!(harvest_id, Some(kit.harvest.id));
            }
            other => panic!("expected the refusal, got {:?}", other.err()),
        }
        assert!(kit.store.state().purchases.is_empty());
        for harvest_id in [None, Some(kit.old_harvest.id)] {
            kit.stock.set(
                kit.company_id,
                kit.soybean.id,
                Some(kit.producer),
                harvest_id,
                sacks(100),
            );
            register(RegisterPurchaseRequest {
                harvest_id,
                ..request(&kit, 100, "2026-03-10")
            })
            .await
            .unwrap();
        }

        ReopenHarvestClosingUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                ReopenHarvestClosingRequest {
                    id: closing.id(),
                    reason: "Compra registrada depois".to_string(),
                },
            )
            .await
            .unwrap();
        register(request(&kit, 100, "2026-03-10")).await.unwrap();
        assert_eq!(kit.store.state().purchases.len(), 3);
    }

    #[tokio::test]
    async fn a_purchase_above_its_contract_is_confirmed_and_priced_by_it() {
        let kit = Kit::new();
        with_stock(&kit, 1_000);
        let contract = kit.contract(
            ContractKind::Purchase,
            300,
            Pricing::Fixed(11_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let above = || RegisterPurchaseRequest {
            contract: Some(ContractInput {
                contract_id: contract.id(),
                board_price_id: None,
            }),
            ..request(&kit, 400, "2026-03-10")
        };
        let usecase = || RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let refused = usecase().handle(&kit.owner(), above()).await;
        let saved = usecase()
            .confirming_over_contract(true)
            .handle(&kit.owner(), above())
            .await
            .unwrap();

        match refused {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "allocation_over_contract");
                assert!(message.contains("6.000 kg (100,00 sc)"), "{message}");
            }
            other => panic!("expected the question, got {:?}", other.err()),
        }
        assert_eq!(saved.data.value(), Some(4_400_000));
        assert_eq!(saved.data.over_contract(), None);
    }

    async fn buy_at(
        kit: &Kit,
        contract_id: Uuid,
        sacks_count: i64,
        price: i64,
        above: Option<i64>,
    ) -> Result<Purchase, UseCaseError> {
        let member = kit.member(&["purchase:create"]);
        buy_as(kit, &member, contract_id, sacks_count, price, above).await
    }

    /// `above`: the sacks above the contract the person saw and confirmed.
    async fn buy_as(
        kit: &Kit,
        actor: &Actor,
        contract_id: Uuid,
        sacks_count: i64,
        price: i64,
        above: Option<i64>,
    ) -> Result<Purchase, UseCaseError> {
        RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .typing_price(Some(price))
            .confirming_over_contract(above.is_some())
            .seeing_over_contract(above.map(sacks))
            .handle(
                actor,
                RegisterPurchaseRequest {
                    contract: Some(ContractInput {
                        contract_id,
                        board_price_id: None,
                    }),
                    ..request(kit, sacks_count, "2026-03-10")
                },
            )
            .await
            .map(|response| response.data)
    }

    fn fixed_contract(kit: &Kit) -> Uuid {
        with_stock(kit, 1_000);
        let contract = kit.contract(
            ContractKind::Purchase,
            300,
            Pricing::Fixed(11_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        kit.brokerage(
            &contract,
            CommissionRate::Percentage(100),
            Some("2026-06-30"),
        );
        contract.id()
    }

    #[tokio::test]
    async fn the_sacks_above_the_contract_take_the_price_typed_in_one_bill() {
        let kit = Kit::new();
        let contract_id = fixed_contract(&kit);
        kit.withholding_tax("Funrural", 163, true);

        assert!(matches!(
            buy_at(&kit, contract_id, 400, 12_000, None).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "allocation_over_contract",
                ..
            }))
        ));
        let split = buy_at(&kit, contract_id, 400, 12_000, Some(100))
            .await
            .unwrap();

        let over = split.over_contract().unwrap();
        assert_eq!(over.contract_price_per_sack, 11_000);
        assert_eq!((over.quantity, over.price_per_sack), (sacks(100), 12_000));
        assert_eq!(split.value(), Some(3_300_000 + 1_200_000));
        assert_eq!(split.withheld_value(), Some(73_350));
        assert_eq!(kit.payable_of(split.id()).amount(), 4_426_650);
        assert_eq!(kit.commissions()[0].value(), Some(45_000));
        let audited = kit.store.actions().pop().unwrap().after.unwrap();
        assert_eq!(
            audited["purchase"]["over_contract"]["value"],
            json!(1_200_000)
        );
        assert_eq!(audited["over_contract_excess"], json!(sacks(100)));

        let all_above = buy_at(&kit, contract_id, 50, 12_000, Some(50))
            .await
            .unwrap();
        assert_eq!(all_above.over_contract().unwrap().quantity, sacks(50));
        assert_eq!(all_above.value(), Some(600_000));
    }

    #[tokio::test]
    async fn a_purchase_saved_after_the_person_looked_asks_again_with_the_new_figure() {
        let kit = Kit::new();
        let contract_id = fixed_contract(&kit);
        buy_at(&kit, contract_id, 300, 11_000, None).await.unwrap();
        let refusal = |refused: Result<Purchase, UseCaseError>| -> Box<Detailed> {
            match refused {
                Err(UseCaseError::Detailed(refusal)) => refusal,
                other => panic!("expected the new figure, got {:?}", other.err()),
            }
        };

        let told = refusal(buy_as(&kit, &kit.owner(), contract_id, 400, 12_000, Some(100)).await);
        let untold = refusal(buy_at(&kit, contract_id, 400, 12_000, Some(100)).await);

        assert_eq!(told.status, DetailedStatus::Conflict);
        assert_eq!(told.over_contract[0].excess, sacks(400));
        assert!(
            told.message.contains("24.000 kg (400,00 sc)"),
            "{}",
            told.message
        );
        assert_eq!(
            (told.code, untold.code),
            ("over_contract_changed", "over_contract_changed")
        );
        assert!(untold.over_contract.is_empty());
        assert!(!untold.message.contains("400,00"), "{}", untold.message);
        assert_eq!(kit.store.state().purchases.len(), 1);

        let saved = buy_at(&kit, contract_id, 400, 12_000, Some(400))
            .await
            .unwrap();
        assert_eq!(saved.value(), Some(4_800_000));
    }

    #[tokio::test]
    async fn the_sacks_inside_the_contract_never_take_another_price() {
        let kit = Kit::new();
        let contract_id = fixed_contract(&kit);

        for above in [None, Some(0)] {
            assert!(matches!(
                buy_at(&kit, contract_id, 300, 12_000, above).await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "price_per_sack",
                    ..
                }))
            ));
        }
        assert!(kit.store.state().purchases.is_empty());

        let inside = buy_at(&kit, contract_id, 300, 11_000, None).await.unwrap();
        let above = buy_at(&kit, contract_id, 100, 11_000, Some(100))
            .await
            .unwrap();
        assert_eq!(inside.value(), Some(3_300_000));
        assert_eq!(above.value(), Some(1_100_000));
        assert_eq!(inside.over_contract().or(above.over_contract()), None);
    }

    #[tokio::test]
    async fn a_spot_purchase_takes_the_lousa_of_the_day_plus_the_premium_in_two_installments() {
        let kit = Kit::new();
        with_stock(&kit, 600);
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 5_900);

        let purchase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["purchase:create"]),
                RegisterPurchaseRequest {
                    retry: None,
                    spot_price: Some(SpotPriceInput {
                        board_price_id: None,
                        premium: Some(200),
                    }),
                    installments: Some(vec![
                        InstallmentInput {
                            due_on: date("2026-04-09"),
                            amount: 1_098_000,
                        },
                        InstallmentInput {
                            due_on: date("2026-05-09"),
                            amount: 1_098_000,
                        },
                    ]),
                    ..request(&kit, 360, "2026-03-10")
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(purchase.status(), CommercialStatus::Priced);
        assert_eq!(purchase.item().price_per_sack(), Some(6_100));
        assert_eq!(purchase.value(), Some(2_196_000));
        let titles = kit.store.titles();
        assert_eq!(titles.len(), 1);
        assert_eq!(titles[0].origin(), TitleOrigin::Purchase(purchase.id()));
        assert_eq!(titles[0].installments().len(), 2);
        assert_eq!(titles[0].description(), "Compra de Soja em 10/03/2026");
        assert_eq!(titles[0].partner_id(), Some(kit.producer));
        let event: PurchaseRegistered = decode(&kit.store.events()[0]);
        assert_eq!(event.quantity, sacks(360));
        assert_eq!(event.harvest_id, Some(kit.harvest.id));
        assert_eq!(
            event.occurred_at,
            "2026-03-10T03:00:00Z"
                .parse::<chrono::DateTime<chrono::Utc>>()
                .unwrap()
        );
    }

    fn at_the_lousa(kit: &Kit) -> RegisterPurchaseRequest {
        RegisterPurchaseRequest {
            spot_price: Some(SpotPriceInput {
                board_price_id: None,
                premium: None,
            }),
            ..request(kit, 100, "2026-03-10")
        }
    }

    #[tokio::test]
    async fn without_a_contract_the_payable_is_due_by_the_producers_term_or_on_the_typed_date() {
        for (term, typed, due) in [
            (None, None, "2026-03-10"),
            (Some(0), None, "2026-03-10"),
            (Some(5), None, "2026-03-17"),
            (Some(5), Some("2026-03-10"), "2026-03-10"),
            (None, Some("2026-04-30"), "2026-04-30"),
        ] {
            let kit = Kit::new();
            with_stock(&kit, 1_000);
            kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 6_000);
            kit.payment_terms(Some(30), term);

            RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .choosing_due_on(typed.map(date))
                .handle(&kit.owner(), at_the_lousa(&kit))
                .await
                .unwrap();

            let title = kit.store.titles().remove(0);
            assert_eq!(title.installments().len(), 1);
            assert_eq!(
                title.installments()[0].due_on(),
                date(due),
                "{term:?} {typed:?}"
            );
            let after = kit.store.actions().pop().unwrap().after.unwrap();
            assert_eq!(after["due_on"], due);
        }
    }

    #[tokio::test]
    async fn a_purchase_whose_bill_is_due_in_a_closed_month_is_not_registered() {
        let kit = Kit::new();
        with_stock(&kit, 1_000);
        kit.board_price(kit.soybean.id, "2026-02-27T11:00:00Z", 6_000);
        kit.payment_terms(None, Some(5));
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::Term,
            Some(10),
            None,
        );
        kit.store.close_month(kit.company_id, date("2026-03-01"));
        let bought = || request(&kit, 100, "2026-02-27");
        let by_term = || RegisterPurchaseRequest {
            spot_price: Some(SpotPriceInput {
                board_price_id: None,
                premium: None,
            }),
            ..bought()
        };
        let register = async |bought: RegisterPurchaseRequest, due_on: Option<&str>| {
            RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .choosing_due_on(due_on.map(date))
                .handle(&kit.owner(), bought)
                .await
        };

        for bought in [
            by_term(),
            RegisterPurchaseRequest {
                contract: Some(ContractInput {
                    contract_id: contract.id(),
                    board_price_id: None,
                }),
                ..bought()
            },
            RegisterPurchaseRequest {
                installments: Some(vec![InstallmentInput {
                    due_on: date("2026-03-30"),
                    amount: 600_000,
                }]),
                ..by_term()
            },
        ] {
            assert!(matches!(
                register(bought, None).await,
                Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-03-01")
            ));
        }
        assert!(kit.store.state().purchases.is_empty());

        register(by_term(), Some("2026-04-10")).await.unwrap();
        assert_eq!(kit.store.state().purchases.len(), 1);
    }

    #[tokio::test]
    async fn a_contract_and_typed_installments_keep_their_dates_whatever_the_term() {
        let kit = Kit::new();
        with_stock(&kit, 1_000);
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 6_000);
        kit.payment_terms(Some(30), Some(5));
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let usecase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        usecase
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    contract: Some(ContractInput {
                        contract_id: contract.id(),
                        board_price_id: None,
                    }),
                    ..request(&kit, 100, "2026-03-10")
                },
            )
            .await
            .unwrap();
        usecase
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    installments: Some(vec![InstallmentInput {
                        due_on: date("2026-05-09"),
                        amount: 600_000,
                    }]),
                    ..at_the_lousa(&kit)
                },
            )
            .await
            .unwrap();

        let mut due: Vec<_> = kit
            .store
            .titles()
            .iter()
            .map(|title| title.installments()[0].due_on())
            .collect();
        due.sort();
        assert_eq!(due, [date("2026-03-10"), date("2026-05-09")]);
    }

    #[tokio::test]
    async fn a_due_date_is_typed_only_with_a_price_without_contract_and_never_before_the_purchase()
    {
        let kit = Kit::new();
        with_stock(&kit, 1_000);
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 6_000);
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let without_contract =
            "O vencimento só pode ser escolhido junto com o preço de uma compra sem contrato.";
        for (request, due_on, message) in [
            (
                request(&kit, 100, "2026-03-10"),
                "2026-03-20",
                without_contract,
            ),
            (
                RegisterPurchaseRequest {
                    contract: Some(ContractInput {
                        contract_id: contract.id(),
                        board_price_id: None,
                    }),
                    ..request(&kit, 100, "2026-03-10")
                },
                "2026-03-20",
                without_contract,
            ),
            (
                RegisterPurchaseRequest {
                    installments: Some(vec![InstallmentInput {
                        due_on: date("2026-05-09"),
                        amount: 600_000,
                    }]),
                    ..at_the_lousa(&kit)
                },
                "2026-03-20",
                "Informe o vencimento ou as parcelas, não os dois.",
            ),
            (
                at_the_lousa(&kit),
                "2026-03-09",
                "O vencimento não pode ser antes da data da compra.",
            ),
        ] {
            let refused = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .choosing_due_on(Some(date(due_on)))
                .handle(&kit.owner(), request)
                .await
                .err();

            match refused {
                Some(UseCaseError::Domain(DomainError::Invalid {
                    field: "due_on",
                    message: said,
                })) => assert_eq!(said, message),
                other => panic!("expected the refusal, got {other:?}"),
            }
        }
        assert!(kit.store.state().purchases.is_empty());
    }

    #[tokio::test]
    async fn a_fixation_of_a_purchase_contract_takes_the_lousa_in_effect_at_that_moment() {
        let kit = Kit::new();
        with_stock(&kit, 800);
        let morning = kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
        kit.board_price(kit.soybean.id, "2026-03-10T17:00:00Z", 12_150);
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );

        let purchase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    retry: None,
                    contract: Some(ContractInput {
                        contract_id: contract.id(),
                        board_price_id: Some(morning.id()),
                    }),
                    ..request(&kit, 200, "2026-03-10")
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(purchase.item().price_per_sack(), Some(12_100));
        assert_eq!(purchase.item().board_price_id(), Some(morning.id()));
        assert_eq!(purchase.value(), Some(2_420_000));
        assert_eq!(purchase.contract_id(), Some(contract.id()));
        let title = &kit.store.titles()[0];
        assert_eq!(title.installments()[0].due_on(), date("2026-03-10"));
        assert_eq!(kit.store.state().contracts[0].version(), 1);
    }

    #[tokio::test]
    async fn a_later_lousa_entry_does_not_change_a_priced_purchase() {
        let kit = Kit::new();
        with_stock(&kit, 800);
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
        let usecase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let purchase = usecase
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    retry: None,
                    spot_price: Some(SpotPriceInput {
                        board_price_id: None,
                        premium: Some(100),
                    }),
                    ..request(&kit, 200, "2026-03-10")
                },
            )
            .await
            .unwrap()
            .data;

        kit.board_price(kit.soybean.id, "2026-03-10T20:00:00Z", 13_000);

        let stored = kit.store.state().purchases[0].clone();
        assert_eq!(stored.item().price_per_sack(), Some(12_100));
        assert_eq!(stored.spot_price().unwrap().board_price(), 12_000);
        assert_eq!(stored, purchase);
    }

    #[tokio::test]
    async fn the_named_entry_must_be_in_effect_on_that_date() {
        let kit = Kit::new();
        with_stock(&kit, 800);
        kit.board_price(kit.soybean.id, "2026-03-08T11:00:00Z", 11_000);
        let previous_day = kit.board_price(kit.soybean.id, "2026-03-09T11:00:00Z", 11_500);
        let next_day = kit.board_price(kit.soybean.id, "2026-03-11T11:00:00Z", 12_500);
        kit.board_price(kit.soybean.id, "2026-03-12T11:00:00Z", 13_000);
        let usecase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let spot = |board_price_id| SpotPriceInput {
            board_price_id: Some(board_price_id),
            premium: None,
        };

        let purchase = usecase
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    retry: None,
                    spot_price: Some(spot(previous_day.id())),
                    ..request(&kit, 10, "2026-03-10")
                },
            )
            .await
            .unwrap()
            .data;
        assert_eq!(purchase.item().price_per_sack(), Some(11_500));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        retry: None,
                        spot_price: Some(spot(next_day.id())),
                        ..request(&kit, 10, "2026-03-10")
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "board_price_not_in_effect",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn without_a_lousa_in_effect_it_is_refused() {
        let kit = Kit::new();
        with_stock(&kit, 800);

        match RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    retry: None,
                    spot_price: Some(SpotPriceInput {
                        board_price_id: None,
                        premium: None,
                    }),
                    ..request(&kit, 10, "2026-03-10")
                },
            )
            .await
        {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "board_price_missing");
                assert_eq!(message, "Não há lousa de Soja em vigor nesse momento.");
            }
            other => panic!("expected board_price_missing, got {:?}", other.err()),
        }
        assert_eq!(kit.store.commits(), 0);
    }

    fn agreed(kit: &Kit, at: &str, board_price_id: Option<Uuid>) -> RegisterPurchaseRequest {
        RegisterPurchaseRequest {
            purchased_at: Some(moment(at)),
            spot_price: Some(SpotPriceInput {
                board_price_id,
                premium: Some(100),
            }),
            ..request(kit, 10, "2026-03-10")
        }
    }

    fn two_prices_in_the_day(kit: &Kit) -> (BoardPrice, BoardPrice) {
        with_stock(kit, 800);
        (
            kit.board_price(kit.soybean.id, "2026-03-10T08:00:00-03:00", 12_000),
            kit.board_price(kit.soybean.id, "2026-03-10T14:00:00-03:00", 12_150),
        )
    }

    fn refused_rule(result: Result<RegisterPurchaseResponse, UseCaseError>) -> (String, String) {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                (code.to_string(), message)
            }
            other => panic!("expected a rule, got {:?}", other.err()),
        }
    }

    #[tokio::test]
    async fn the_last_lousa_prices_a_spot_purchase_and_a_fixation_alike() {
        let kit = Kit::new();
        two_prices_in_the_day(&kit);
        kit.board_price(kit.soybean.id, "2026-03-08T08:00:00-03:00", 11_900);
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );

        for at in [
            "2026-03-10T00:00:00-03:00",
            "2026-03-10T11:00:00-03:00",
            "2026-03-11T02:30:00Z",
        ] {
            let spot = register(&kit, agreed(&kit, at, None)).await;
            let fixation = register(
                &kit,
                RegisterPurchaseRequest {
                    spot_price: None,
                    contract: Some(ContractInput {
                        contract_id: contract.id(),
                        board_price_id: None,
                    }),
                    ..agreed(&kit, at, None)
                },
            )
            .await;

            assert_eq!(spot.item().price_per_sack(), Some(12_250), "{at}");
            assert_eq!(fixation.item().price_per_sack(), Some(12_250), "{at}");
            assert_eq!(spot.purchased_at(), Some(moment(at)));
        }
    }

    #[tokio::test]
    async fn a_purchase_before_the_first_lousa_of_the_day_takes_the_last_one() {
        let kit = Kit::new();
        two_prices_in_the_day(&kit);

        let purchase = register(&kit, agreed(&kit, "2026-03-10T07:00:00-03:00", None)).await;

        assert_eq!(purchase.item().price_per_sack(), Some(12_250));
    }

    #[tokio::test]
    async fn a_named_entry_must_be_the_one_in_effect_at_the_moment() {
        let kit = Kit::new();
        let (morning, afternoon) = two_prices_in_the_day(&kit);
        kit.board_price(kit.soybean.id, "2026-03-12T08:00:00-03:00", 13_000);
        let usecase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for (at, named) in [
            ("2026-03-10T14:00:00-03:00", &morning),
            ("2026-03-10T11:00:00-03:00", &afternoon),
            ("2026-03-10T07:00:00-03:00", &morning),
        ] {
            let refused = usecase
                .handle(&kit.owner(), agreed(&kit, at, Some(named.id())))
                .await;
            assert_eq!(
                refused_rule(refused),
                (
                    "board_price_not_in_effect".to_string(),
                    "Essa lousa não estava em vigor nesse horário para este produto.".to_string()
                ),
                "{at}"
            );
        }
        assert_eq!(kit.store.commits(), 0);

        let request = agreed(&kit, "2026-03-10T11:00:00-03:00", Some(morning.id()));
        let purchase = register(&kit, request).await;
        assert_eq!(purchase.item().board_price_id(), Some(morning.id()));
    }

    #[tokio::test]
    async fn without_a_moment_the_end_of_the_day_and_any_entry_of_the_day_still_count() {
        let kit = Kit::new();
        let (morning, afternoon) = two_prices_in_the_day(&kit);

        for (named, used) in [(None, &afternoon), (Some(morning.id()), &morning)] {
            let purchase = register(
                &kit,
                RegisterPurchaseRequest {
                    purchased_at: None,
                    ..agreed(&kit, "2026-03-10T11:00:00-03:00", named)
                },
            )
            .await;

            assert_eq!(purchase.item().board_price_id(), Some(used.id()));
            assert_eq!(purchase.purchased_at(), None);
            let after = kit.store.actions().pop().unwrap().after.unwrap();
            assert_eq!(after["purchase"]["purchased_at"], json!(null));
        }
    }

    #[tokio::test]
    async fn the_lousa_of_another_company_never_prices_a_purchase() {
        let kit = Kit::new();
        let foreign = kit.board_price_of(
            Uuid::now_v7(),
            kit.soybean.id,
            "2026-03-12T10:00:00-03:00",
            99_000,
        );
        with_stock(&kit, 800);
        let at = "2026-03-10T11:00:00-03:00";
        let without_its_own =
            RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), agreed(&kit, at, None))
                .await;
        two_prices_in_the_day(&kit);

        let purchase = register(&kit, agreed(&kit, at, None)).await;
        let named = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), agreed(&kit, at, Some(foreign.id())))
            .await;

        assert_eq!(refused_rule(without_its_own).0, "board_price_missing");
        assert_eq!(purchase.item().price_per_sack(), Some(12_250));
        assert!(matches!(named, Err(UseCaseError::NotFound("board_price"))));
    }

    #[tokio::test]
    async fn the_day_and_not_the_time_decides_the_month_closed_or_not() {
        let kit = Kit::new();
        two_prices_in_the_day(&kit);
        kit.withholding_tax("Funrural", 163, true);
        let late = "2026-03-31T23:30:00-03:00";

        let bought = |purchased_at| RegisterPurchaseRequest {
            purchased_on: date("2026-03-31"),
            purchased_at,
            ..agreed(&kit, late, None)
        };

        for purchased_at in [None, Some(moment(late))] {
            let purchase = register(&kit, bought(purchased_at)).await;

            assert_eq!(purchase.item().price_per_sack(), Some(12_250));
            assert_eq!(purchase.competence().month(), date("2026-03-01"));
            let payable = kit.payable_of(purchase.id());
            assert_eq!(payable.installments()[0].due_on(), date("2026-03-31"));
            assert_eq!(payable.description(), "Compra de Soja em 31/03/2026");
            let event: PurchaseRegistered = decode(kit.store.events().last().unwrap());
            assert_eq!(event.occurred_at, moment("2026-03-31T03:00:00Z"));
        }
        assert_eq!(kit.month_payables().len(), 1);

        kit.store.close_month(kit.company_id, date("2026-03-01"));
        for purchased_at in [None, Some(moment(late))] {
            let refused = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), bought(purchased_at))
                .await;

            assert!(matches!(
                refused,
                Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-03-01")
            ));
        }
        assert_eq!(kit.store.state().purchases.len(), 2);
    }

    async fn buy(
        kit: &Kit,
        actor: &Actor,
        quantity: i64,
        harvest_id: Option<Uuid>,
    ) -> Result<Purchase, UseCaseError> {
        RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                actor,
                RegisterPurchaseRequest {
                    quantity,
                    harvest_id,
                    ..request(kit, 0, "2026-03-10")
                },
            )
            .await
            .map(|response| response.data)
    }

    fn refused_above(result: Result<Purchase, UseCaseError>) -> String {
        match result {
            Err(UseCaseError::Detailed(refusal)) => {
                assert_eq!(refusal.status, DetailedStatus::UnprocessableEntity);
                assert_eq!(refusal.code, "purchase_above_balance");
                assert_eq!(refusal.field.as_deref(), Some("quantity"));
                refusal.message.clone()
            }
            other => panic!("expected the refusal, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn above_what_the_producer_has_it_says_how_much_that_is_and_writes_nothing() {
        let kit = Kit::new();
        with_stock(&kit, 100);
        for (harvest_id, sacks_count) in [(None, 50), (Some(kit.old_harvest.id), -5)] {
            kit.stock.set(
                kit.company_id,
                kit.soybean.id,
                Some(kit.producer),
                harvest_id,
                sacks(sacks_count),
            );
        }
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            kit.company_id,
            ["purchase:create", "stock_balance:read"]
                .map(str::to_string)
                .into(),
        );

        for (harvest_id, sacks_count, has) in [
            (
                Some(kit.harvest.id),
                150,
                "100,00 sc (6.000 kg) nesta safra",
            ),
            (None, 51, "50,00 sc (3.000 kg) sem safra"),
            (Some(kit.old_harvest.id), 1, "0,00 sc (0 kg) nesta safra"),
        ] {
            for actor in [&kit.owner(), &key] {
                let refused = buy(&kit, actor, sacks(sacks_count), harvest_id).await;

                assert_eq!(
                    refused_above(refused),
                    format!("O produtor tem {has}. A compra não pode passar disso.")
                );
            }
        }
        assert_eq!(kit.store.commits(), 0);
        assert!(kit.store.state().purchases.is_empty());
    }

    #[tokio::test]
    async fn who_does_not_read_the_balances_is_refused_without_a_figure() {
        let kit = Kit::new();
        with_stock(&kit, 100);
        let clerk = kit.member(&["purchase:create"]);

        for (harvest_id, harvest) in [(Some(kit.harvest.id), "nesta safra"), (None, "sem safra")] {
            let refused = buy(&kit, &clerk, sacks(101), harvest_id).await;

            assert_eq!(
                refused_above(refused),
                format!(
                    "O produtor não tem essa quantidade {harvest}. Confira o saldo dele com quem cuida do estoque."
                )
            );
        }
    }

    #[tokio::test]
    async fn the_whole_balance_is_accepted_and_one_gram_more_is_not() {
        let kit = Kit::new();
        let (balance, harvest_id) = (33_442_500, Some(kit.harvest.id));
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            Some(kit.producer),
            harvest_id,
            balance,
        );

        let above = buy(&kit, &kit.owner(), balance + 1, harvest_id).await;
        let whole = buy(&kit, &kit.owner(), balance, harvest_id).await;

        assert!(refused_above(above).contains("557,38 sc (33.442,5 kg)"));
        assert_eq!(whole.unwrap().quantity(), balance);
    }

    #[tokio::test]
    async fn the_closed_month_answers_before_the_balance() {
        let kit = Kit::new();
        kit.store.close_month(kit.company_id, date("2026-03-01"));

        let refused = buy(&kit, &kit.owner(), sacks(1), Some(kit.harvest.id)).await;

        assert!(matches!(refused, Err(UseCaseError::PeriodClosed { .. })));
    }

    /// A request that can never be saved would tell the balance, guess by guess, to who can't read
    /// it.
    #[tokio::test]
    async fn an_unknown_tax_answers_before_the_balance() {
        let kit = Kit::new();
        with_stock(&kit, 100);
        let clerk = kit.member(&["purchase:create"]);

        for sacks_count in [100, 101] {
            let refused = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &clerk,
                    RegisterPurchaseRequest {
                        withholding_tax_ids: Some(vec![Uuid::now_v7()]),
                        ..request(&kit, sacks_count, "2026-03-10")
                    },
                )
                .await
                .map(|response| response.data);

            assert!(matches!(
                refused,
                Err(UseCaseError::NotFound("withholding_tax"))
            ));
        }
    }

    #[tokio::test]
    async fn a_contract_buys_only_what_the_producer_has_and_stays_open_with_the_rest() {
        let kit = Kit::new();
        let contract_id = fixed_contract(&kit);
        with_stock(&kit, 100);
        let under = async |sacks_count: i64| {
            RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        contract: Some(ContractInput {
                            contract_id,
                            board_price_id: None,
                        }),
                        ..request(&kit, sacks_count, "2026-03-10")
                    },
                )
                .await
                .map(|response| response.data)
        };
        let before = kit.store.state().contracts.clone();

        let refused = under(150).await;

        assert!(refused_above(refused).contains("100,00 sc"));
        assert_eq!(kit.store.state().contracts, before);
        under(100).await.unwrap();
        let contract = kit.store.state().contracts[0].clone();
        assert!(contract.is_open());
        let left = view(&kit.repositories, kit.company_id, contract)
            .await
            .unwrap()
            .figures
            .missing;
        assert_eq!(left, Some(sacks(200)));
    }

    #[tokio::test]
    async fn grain_bought_and_not_moved_yet_is_taken_once_and_an_undone_purchase_gives_it_back() {
        let kit = Kit::new();
        let (owner, harvest_id) = (kit.owner(), Some(kit.harvest.id));
        with_stock(&kit, 100);
        let first = buy(&kit, &owner, sacks(80), harvest_id).await.unwrap();

        let waiting = buy(&kit, &owner, sacks(21), harvest_id).await;
        with_stock(&kit, 20);
        kit.stock.move_purchase(first.id());
        let moved = buy(&kit, &owner, sacks(21), harvest_id).await;

        for refused in [waiting, moved] {
            assert!(refused_above(refused).contains("20,00 sc (1.200 kg)"));
        }
        buy(&kit, &owner, sacks(20), harvest_id).await.unwrap();
        kit.store
            .seed(|state| state.purchases[1].undo(false, Some("insufficient_stock")));
        buy(&kit, &owner, sacks(20), harvest_id).await.unwrap();
    }

    fn another(kit: &Kit, sacks_count: i64) -> Purchase {
        Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(sacks_count),
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap()
    }

    #[tokio::test]
    async fn a_purchase_saved_meanwhile_takes_its_grain_first() {
        for (meanwhile, sacks_count, fits) in [(80, 80, false), (40, 60, true)] {
            let kit = Kit::new();
            with_stock(&kit, 100);
            kit.store
                .seed(|state| state.purchase_race.push(another(&kit, meanwhile)));

            let result = buy(&kit, &kit.owner(), sacks(sacks_count), Some(kit.harvest.id)).await;

            if fits {
                assert_eq!(result.unwrap().quantity(), sacks(sacks_count));
            } else {
                assert!(refused_above(result).contains("20,00 sc (1.200 kg)"));
                assert_eq!(kit.store.commits(), 0);
            }
        }
    }

    #[tokio::test]
    async fn purchases_that_keep_being_saved_meanwhile_answer_a_conflict() {
        let kit = Kit::new();
        with_stock(&kit, 100);
        kit.store
            .seed(|state| state.purchase_race = vec![another(&kit, 1); ROUNDS]);

        let result = buy(&kit, &kit.owner(), sacks(10), Some(kit.harvest.id)).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Conflict(code))) if code == "finance.contention"
        ));
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn a_contract_of_another_harvest_is_refused() {
        let kit = Kit::new();
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.old_harvest.id),
            sacks(500),
        );
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );

        assert!(matches!(
            RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        retry: None,
                        harvest_id: Some(kit.old_harvest.id),
                        contract: Some(ContractInput {
                            contract_id: contract.id(),
                            board_price_id: None,
                        }),
                        ..request(&kit, 100, "2026-03-10")
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_harvest_mismatch",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn due_dates_follow_the_contract_modality() {
        for (modality, days, due_on, expected) in [
            (PaymentModality::OnDelivery, None, None, "2026-03-10"),
            (PaymentModality::Term, Some(30), None, "2026-04-09"),
            (
                PaymentModality::Term,
                None,
                Some("2026-04-30"),
                "2026-04-30",
            ),
        ] {
            let kit = Kit::new();
            with_stock(&kit, 100);
            let contract = kit.contract(
                ContractKind::Purchase,
                500,
                Pricing::Fixed(6_000),
                modality,
                days,
                due_on,
            );

            RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        retry: None,
                        contract: Some(ContractInput {
                            contract_id: contract.id(),
                            board_price_id: None,
                        }),
                        ..request(&kit, 100, "2026-03-10")
                    },
                )
                .await
                .unwrap();

            assert_eq!(
                kit.store.titles()[0].installments()[0].due_on(),
                date(expected)
            );
        }
    }

    #[tokio::test]
    async fn a_fixation_is_due_the_days_after_it_and_a_fixed_date_never_before_the_purchase() {
        for (pricing, modality, days, due_on, expected) in [
            (
                Pricing::ToBeFixed,
                PaymentModality::OnFixation,
                Some(5),
                None,
                "2026-03-15",
            ),
            (
                Pricing::ToBeFixed,
                PaymentModality::OnFixation,
                None,
                None,
                "2026-03-10",
            ),
            (
                Pricing::ToBeFixed,
                PaymentModality::OnDelivery,
                None,
                None,
                "2026-03-10",
            ),
            (
                Pricing::ToBeFixed,
                PaymentModality::Term,
                Some(30),
                None,
                "2026-04-09",
            ),
            (
                Pricing::Fixed(6_000),
                PaymentModality::Term,
                None,
                Some("2026-03-01"),
                "2026-03-10",
            ),
            (
                Pricing::Fixed(6_000),
                PaymentModality::Term,
                Some(0),
                None,
                "2026-03-10",
            ),
        ] {
            let kit = Kit::new();
            with_stock(&kit, 100);
            kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
            let contract =
                kit.contract(ContractKind::Purchase, 500, pricing, modality, days, due_on);

            RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        retry: None,
                        contract: Some(ContractInput {
                            contract_id: contract.id(),
                            board_price_id: None,
                        }),
                        ..request(&kit, 100, "2026-03-10")
                    },
                )
                .await
                .unwrap();

            assert_eq!(
                kit.store.titles()[0].installments()[0].due_on(),
                date(expected),
                "{modality:?} {days:?} {due_on:?}"
            );
        }
    }

    #[tokio::test]
    async fn the_value_of_a_fixation_rounds_half_up_to_the_cent_with_the_premium() {
        let kit = Kit::new();
        with_stock(&kit, 100);
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_345);
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::ToBeFixed,
            PaymentModality::OnDelivery,
            None,
            None,
        );

        let purchase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    retry: None,
                    quantity: 30_000,
                    contract: Some(ContractInput {
                        contract_id: contract.id(),
                        board_price_id: None,
                    }),
                    ..request(&kit, 1, "2026-03-10")
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(purchase.item().price_per_sack(), Some(12_445));
        assert_eq!(purchase.value(), Some(6_223));
        assert_eq!(kit.store.titles()[0].amount(), 6_223);
    }

    #[tokio::test]
    async fn the_audit_of_a_purchase_names_the_producer_and_carries_no_name() {
        let kit = Kit::new();
        with_stock(&kit, 100);
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 6_000);

        RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    retry: None,
                    spot_price: Some(SpotPriceInput {
                        board_price_id: None,
                        premium: Some(50),
                    }),
                    ..request(&kit, 10, "2026-03-10")
                },
            )
            .await
            .unwrap();

        let actions = kit.store.actions();
        let purchase = actions
            .iter()
            .find(|action| action.action == "finance.purchase.register")
            .unwrap();
        assert_eq!(purchase.entity, "purchase");
        assert_eq!(purchase.subject_ids, [kit.producer]);
        assert!(purchase.before.is_none());
        assert!(purchase.personal_fields.is_empty());
        let after = purchase.after.as_ref().unwrap().to_string();
        assert!(!after.contains("João"));
        assert!(after.contains(&kit.producer.to_string()));
        assert_eq!(kit.store.events().len(), 1);
    }

    #[tokio::test]
    async fn a_product_a_harvest_or_a_contract_of_another_company_is_not_found() {
        let kit = Kit::new();
        let other = Kit::new();
        with_stock(&kit, 100);
        let usecase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let product = usecase
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    retry: None,
                    product_id: Uuid::now_v7(),
                    ..request(&kit, 10, "2026-03-10")
                },
            )
            .await;
        let harvest = usecase
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    retry: None,
                    harvest_id: Some(Uuid::now_v7()),
                    ..request(&kit, 10, "2026-03-10")
                },
            )
            .await;
        let foreign_contract = other.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let contract = usecase
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    retry: None,
                    contract: Some(ContractInput {
                        contract_id: foreign_contract.id(),
                        board_price_id: None,
                    }),
                    ..request(&kit, 10, "2026-03-10")
                },
            )
            .await;

        assert!(matches!(product, Err(UseCaseError::NotFound("product"))));
        assert!(matches!(harvest, Err(UseCaseError::NotFound("harvest"))));
        assert!(matches!(contract, Err(UseCaseError::NotFound("contract"))));
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn a_purchase_in_the_future_or_of_no_quantity_is_invalid() {
        let kit = Kit::new();
        with_stock(&kit, 100);
        let usecase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let tomorrow = crate::enterprise::value_objects::calendar::today()
            .succ_opt()
            .unwrap();

        for (quantity, purchased_on, field) in [
            (sacks(1), tomorrow, "purchased_on"),
            (0, date("2026-03-10"), "quantity"),
            (-1, date("2026-03-10"), "quantity"),
        ] {
            let result = usecase
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        retry: None,
                        quantity,
                        purchased_on,
                        ..request(&kit, 1, "2026-03-10")
                    },
                )
                .await;

            assert!(
                matches!(
                    result,
                    Err(UseCaseError::Domain(DomainError::Invalid { field: got, .. })) if got == field
                ),
                "{field}"
            );
        }
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn without_a_price_it_waits_and_installments_need_a_price() {
        let kit = Kit::new();
        with_stock(&kit, 100);
        let usecase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        retry: None,
                        installments: Some(vec![]),
                        ..request(&kit, 10, "2026-03-10")
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "installments",
                ..
            }))
        ));
        let purchase = usecase
            .handle(&kit.owner(), request(&kit, 10, "2026-03-10"))
            .await
            .unwrap()
            .data;
        assert_eq!(purchase.status(), CommercialStatus::Pending);
        assert!(kit.store.titles().is_empty());
        assert_eq!(kit.store.events().len(), 1);
    }

    #[tokio::test]
    async fn the_installments_must_add_up_to_the_value() {
        let kit = Kit::new();
        with_stock(&kit, 100);
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 6_000);

        assert!(matches!(
            RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        retry: None,
                        spot_price: Some(SpotPriceInput {
                            board_price_id: None,
                            premium: None
                        }),
                        installments: Some(vec![InstallmentInput {
                            due_on: date("2026-04-10"),
                            amount: 1,
                        }]),
                        ..request(&kit, 10, "2026-03-10")
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "installments_total_mismatch",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_producer_and_the_product_belong_to_the_company() {
        let kit = Kit::new();
        let usecase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        retry: None,
                        producer_id: Uuid::now_v7(),
                        ..request(&kit, 10, "2026-03-10")
                    }
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        retry: None,
                        product_id: kit.diesel.id,
                        harvest_id: None,
                        ..request(&kit, 10, "2026-03-10")
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "product_not_grain",
                ..
            }))
        ));
    }

    fn at_60(kit: &Kit, sacks_count: i64, purchased_on: &str) -> RegisterPurchaseRequest {
        RegisterPurchaseRequest {
            retry: None,
            spot_price: Some(SpotPriceInput {
                board_price_id: None,
                premium: None,
            }),
            ..request(kit, sacks_count, purchased_on)
        }
    }

    fn withholding_kit() -> Kit {
        let kit = Kit::new();
        with_stock(&kit, 5_000);
        kit.board_price(kit.soybean.id, "2026-01-01T11:00:00Z", 6_000);
        kit
    }

    async fn register(kit: &Kit, request: RegisterPurchaseRequest) -> Purchase {
        RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request)
            .await
            .unwrap()
            .data
    }

    fn amounts(purchase: &Purchase) -> Vec<(String, Option<i64>)> {
        purchase
            .withholdings()
            .iter()
            .map(|withholding| (withholding.name().to_string(), withholding.amount()))
            .collect()
    }

    #[tokio::test]
    async fn the_funrural_is_withheld_by_default_and_the_producer_payable_is_the_net() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);

        let purchase = register(&kit, at_60(&kit, 500, "2026-03-10")).await;

        assert_eq!(amounts(&purchase), [("Funrural".to_string(), Some(48_900))]);
        assert_eq!(purchase.withholdings()[0].tax_id(), funrural.id());
        assert_eq!(purchase.value(), Some(3_000_000));
        assert_eq!(purchase.withheld_value(), Some(48_900));
        assert_eq!(purchase.net_value(), Some(2_951_100));
        let payable = kit.payable_of(purchase.id());
        assert_eq!(payable.amount(), 2_951_100);
        assert_eq!(payable.description(), "Compra de Soja em 10/03/2026");
        assert_eq!(kit.store.state().purchases[0], purchase);
    }

    #[tokio::test]
    async fn the_month_payable_to_the_government_is_created_due_on_the_tax_day_of_the_next_month() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);

        register(&kit, at_60(&kit, 500, "2026-03-10")).await;

        let months = kit.month_payables();
        assert_eq!(months.len(), 1);
        assert_eq!(months[0].description(), "Funrural retido em 03/2026");
        assert_eq!(months[0].amount(), 48_900);
        assert_eq!(months[0].partner_id(), Some(kit.government));
        assert_eq!(months[0].kind(), TitleKind::Payable);
        assert_eq!(months[0].installments()[0].due_on(), date("2026-04-20"));
        assert_eq!(
            months[0].category_id(),
            kit.category("Impostos retidos").id()
        );
        assert_eq!(kit.store.state().monthly_withholdings.len(), 1);
    }

    fn month_due_dates(kit: &Kit) -> Vec<(String, NaiveDate, NaiveDate)> {
        let titles = kit.month_payables();
        let state = kit.store.state();
        titles
            .iter()
            .map(|title| {
                let month = state
                    .monthly_withholdings
                    .iter()
                    .find(|month| {
                        title.origin()
                            == crate::enterprise::value_objects::title_origin::TitleOrigin::MonthlyWithholding(month.id())
                    })
                    .unwrap();
                (
                    title.description().to_string(),
                    month.due_on(),
                    title.installments()[0].due_on(),
                )
            })
            .collect()
    }

    #[tokio::test]
    async fn funrural_for_november_is_due_on_december_20th() {
        use crate::enterprise::value_objects::due_day_adjustment::DueDayAdjustment;

        let kit = withholding_kit();
        let mut funrural = kit.withholding_tax("Funrural", 163, true);
        funrural.set_due_day_adjustment(DueDayAdjustment::None);
        kit.store_tax(&funrural);

        register(&kit, at_60(&kit, 500, "2026-11-10")).await;

        assert_eq!(
            month_due_dates(&kit),
            [(
                "Funrural retido em 11/2026".to_string(),
                date("2026-12-20"),
                date("2026-12-20")
            )]
        );
        assert_eq!(kit.month_payables()[0].installments().len(), 1);
    }

    #[tokio::test]
    async fn funrural_due_on_a_weekend_or_holiday_moves_to_the_previous_business_day() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);

        register(&kit, at_60(&kit, 500, "2026-11-10")).await;

        assert_eq!(
            month_due_dates(&kit),
            [(
                "Funrural retido em 11/2026".to_string(),
                date("2026-12-18"),
                date("2026-12-18")
            )]
        );
    }

    #[tokio::test]
    async fn funrural_due_day_comes_from_the_company_setting() {
        use crate::enterprise::value_objects::due_day_adjustment::DueDayAdjustment;

        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        let mut senar = kit.withholding_tax("Senar", 20, true);
        senar.set_due_day(15).unwrap();
        senar.set_due_day_adjustment(DueDayAdjustment::None);
        kit.store_tax(&senar);

        register(&kit, at_60(&kit, 500, "2026-11-10")).await;

        assert_eq!(
            month_due_dates(&kit),
            [
                (
                    "Senar retido em 11/2026".to_string(),
                    date("2026-12-15"),
                    date("2026-12-15")
                ),
                (
                    "Funrural retido em 11/2026".to_string(),
                    date("2026-12-18"),
                    date("2026-12-18")
                ),
            ]
        );
    }

    #[tokio::test]
    async fn a_month_payable_due_date_stays_when_purchases_grow_or_shrink_it() {
        use crate::application::usecases::purchase::update::{
            UpdatePurchaseRequest, UpdatePurchaseUseCase,
        };

        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        register(&kit, at_60(&kit, 500, "2026-11-10")).await;
        let due = |kit: &Kit| {
            let (_, month, installment) = month_due_dates(kit).remove(0);
            (kit.month_payables()[0].amount(), month, installment)
        };
        assert_eq!(due(&kit), (48_900, date("2026-12-18"), date("2026-12-18")));

        let second = register(&kit, at_60(&kit, 500, "2026-11-20")).await;
        assert_eq!(due(&kit), (97_800, date("2026-12-18"), date("2026-12-18")));

        UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdatePurchaseRequest {
                    id: second.id(),
                    withholding_tax_ids: Some(Vec::new()),
                    withholding_reason: Some("Produtor isento por liminar".to_string()),
                    ..UpdatePurchaseRequest::default()
                },
            )
            .await
            .unwrap();

        assert_eq!(due(&kit), (48_900, date("2026-12-18"), date("2026-12-18")));
    }

    #[tokio::test]
    async fn the_month_payable_grows_with_each_purchase_and_the_next_month_starts_its_own() {
        let kit = withholding_kit();
        let mut funrural = kit.withholding_tax("Funrural", 163, true);
        register(&kit, at_60(&kit, 500, "2026-03-10")).await;
        funrural.set_rate(WithholdingRate::new(150).unwrap());
        kit.store_tax(&funrural);

        register(&kit, at_60(&kit, 500, "2026-03-25")).await;
        register(&kit, at_60(&kit, 500, "2026-04-02")).await;

        let months: Vec<(String, i64, NaiveDate)> = kit
            .month_payables()
            .iter()
            .map(|title| {
                (
                    title.description().to_string(),
                    title.amount(),
                    title.installments()[0].due_on(),
                )
            })
            .collect();
        assert_eq!(
            months,
            [
                (
                    "Funrural retido em 03/2026".to_string(),
                    93_900,
                    date("2026-04-20")
                ),
                (
                    "Funrural retido em 04/2026".to_string(),
                    45_000,
                    date("2026-05-20")
                ),
            ]
        );
    }

    #[tokio::test]
    async fn a_month_keeps_its_due_date_and_payee_when_the_tax_changes_and_new_months_take_them() {
        let kit = withholding_kit();
        let mut funrural = kit.withholding_tax("Funrural", 163, true);
        register(&kit, at_60(&kit, 500, "2026-03-10")).await;
        funrural.set_due_day(31).unwrap();
        funrural.set_payee(kit.supplier);
        kit.store_tax(&funrural);

        register(&kit, at_60(&kit, 500, "2026-03-11")).await;
        register(&kit, at_60(&kit, 500, "2026-02-10")).await;

        let months: Vec<(i64, NaiveDate, Uuid)> = kit
            .month_payables()
            .iter()
            .map(|title| {
                (
                    title.amount(),
                    title.installments()[0].due_on(),
                    title.partner_id().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            months,
            [
                (48_900, date("2026-03-31"), kit.supplier),
                (97_800, date("2026-04-20"), kit.government),
            ]
        );
    }

    #[tokio::test]
    async fn a_producer_on_payroll_has_nothing_withheld_unless_the_request_names_the_tax() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        kit.producer_setting(&funrural, false);

        let payroll = register(&kit, at_60(&kit, 500, "2026-03-10")).await;
        let named = register(
            &kit,
            RegisterPurchaseRequest {
                retry: None,
                withholding_tax_ids: Some(vec![funrural.id()]),
                ..at_60(&kit, 500, "2026-03-10")
            },
        )
        .await;

        assert!(payroll.withholdings().is_empty());
        assert_eq!(kit.payable_of(payroll.id()).amount(), 3_000_000);
        assert_eq!(amounts(&named), [("Funrural".to_string(), Some(48_900))]);
        assert_eq!(kit.month_payables()[0].amount(), 48_900);
    }

    #[tokio::test]
    async fn a_tax_not_withheld_by_default_is_withheld_only_for_a_producer_set_to_it() {
        let kit = withholding_kit();
        let senar = kit.withholding_tax("Senar", 20, false);

        let without = register(&kit, at_60(&kit, 500, "2026-03-10")).await;
        kit.producer_setting(&senar, true);
        let with = register(&kit, at_60(&kit, 500, "2026-03-10")).await;

        assert!(without.withholdings().is_empty());
        assert_eq!(amounts(&with), [("Senar".to_string(), Some(6_000))]);
    }

    #[tokio::test]
    async fn without_the_producers_note_the_payable_is_the_gross_and_no_guide_opens() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);

        for withholding_tax_ids in [None, Some(vec![])] {
            let purchase = register(
                &kit,
                RegisterPurchaseRequest {
                    producer_note: Some(ProducerNote::WithoutNote),
                    withholding_tax_ids,
                    ..at_60(&kit, 100, "2026-03-10")
                },
            )
            .await;

            assert_eq!(purchase.producer_note(), Some(ProducerNote::WithoutNote));
            assert!(purchase.withholdings().is_empty());
            assert_eq!(kit.payable_of(purchase.id()).amount(), 600_000);
        }
        assert!(kit.month_payables().is_empty());
        let action = kit.store.actions().pop().unwrap();
        assert_eq!(
            action.after.unwrap()["purchase"]["producer_note"],
            "without_note"
        );
    }

    #[tokio::test]
    async fn without_the_producers_note_a_named_tax_is_refused_and_nothing_is_saved() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);

        let refused = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    producer_note: Some(ProducerNote::WithoutNote),
                    withholding_tax_ids: Some(vec![funrural.id()]),
                    ..at_60(&kit, 100, "2026-03-10")
                },
            )
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "withholding_tax_ids",
                ..
            }))
        ));
        assert!(kit.store.state().purchases.is_empty());
    }

    #[tokio::test]
    async fn with_the_producers_note_here_or_to_come_the_producers_setting_decides() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);

        for note in [ProducerNote::WithNote, ProducerNote::NoteToCome] {
            let purchase = register(
                &kit,
                RegisterPurchaseRequest {
                    producer_note: Some(note),
                    ..at_60(&kit, 100, "2026-03-10")
                },
            )
            .await;

            assert_eq!(purchase.producer_note(), Some(note));
            assert_eq!(amounts(&purchase), [("Funrural".to_string(), Some(9_780))]);
            assert_eq!(kit.payable_of(purchase.id()).amount(), 590_220);
        }
        kit.producer_setting(&funrural, false);
        let payroll = register(
            &kit,
            RegisterPurchaseRequest {
                producer_note: Some(ProducerNote::WithNote),
                ..at_60(&kit, 100, "2026-03-10")
            },
        )
        .await;
        assert!(payroll.withholdings().is_empty());
        assert_eq!(kit.payable_of(payroll.id()).amount(), 600_000);
    }

    #[tokio::test]
    async fn a_farm_withholds_nothing_and_answers_neither_about_the_note_nor_why() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);

        for withholding_tax_ids in [None, Some(vec![]), Some(vec![funrural.id()])] {
            let purchase = register(
                &kit,
                RegisterPurchaseRequest {
                    farm: true,
                    producer_note: None,
                    withholding_tax_ids,
                    ..at_60(&kit, 100, "2026-03-10")
                },
            )
            .await;

            assert!(purchase.withholdings().is_empty());
            assert_eq!(kit.payable_of(purchase.id()).amount(), 600_000);
        }
        assert!(kit.month_payables().is_empty());
        assert!(kit.store.state().withholding_notices.is_empty());
    }

    #[tokio::test]
    async fn only_a_company_that_withholds_must_answer_about_the_note() {
        let kit = withholding_kit();
        let unanswered = |withholding_tax_ids| RegisterPurchaseRequest {
            producer_note: None,
            withholding_tax_ids,
            ..at_60(&kit, 100, "2026-03-10")
        };
        let without_taxes = register(&kit, unanswered(None)).await;
        let mut funrural = kit.withholding_tax("Funrural", 163, true);

        for withholding_tax_ids in [None, Some(vec![]), Some(vec![funrural.id()])] {
            let refused = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), unanswered(withholding_tax_ids))
                .await;

            assert!(matches!(
                refused,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "producer_note",
                    ..
                }))
            ));
        }
        assert_eq!(kit.store.state().purchases.len(), 1);
        funrural.set_active(false);
        kit.store_tax(&funrural);
        let inactive = register(&kit, unanswered(None)).await;

        assert_eq!(without_taxes.producer_note(), None);
        assert_eq!(inactive.producer_note(), None);
    }

    #[tokio::test]
    async fn a_usual_tax_left_out_needs_a_reason_which_stays_on_the_purchase_and_tells_the_owner() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let senar = kit.withholding_tax("Senar", 20, true);
        let left_out = |reason: Option<&str>| RegisterPurchaseRequest {
            withholding_tax_ids: Some(vec![senar.id()]),
            withholding_reason: reason.map(str::to_string),
            ..at_60(&kit, 500, "2026-03-10")
        };
        let usecase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for reason in [None, Some("  "), Some("curto")] {
            assert!(matches!(
                usecase.handle(&kit.owner(), left_out(reason)).await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "withholding_reason",
                    ..
                }))
            ));
        }
        assert!(kit.store.state().purchases.is_empty());
        let actor = kit.member(&["purchase:create"]);
        let purchase = usecase
            .handle(&actor, left_out(Some(" Produtor isento por liminar ")))
            .await
            .unwrap()
            .data;

        assert_eq!(
            purchase.withholding_reason(),
            Some("Produtor isento por liminar")
        );
        let notices = kit.store.state().withholding_notices.clone();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].tax_name, funrural.name());
        assert_eq!(notices[0].changed_by, actor.user_id());
        assert_eq!(notices[0].change.kind(), "tax_removed");
        let actions = kit.store.actions();
        let action = actions
            .iter()
            .find(|action| action.action == "finance.purchase.register")
            .unwrap();
        assert_typed_text_is_personal(action, &[senar.name(), "Produtor isento por liminar"]);
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["taxes_not_withheld"], funrural.name());
    }

    #[tokio::test]
    async fn a_tax_the_producer_never_has_or_a_purchase_without_note_needs_no_reason() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let nothing = |producer_note| RegisterPurchaseRequest {
            producer_note: Some(producer_note),
            withholding_tax_ids: Some(vec![]),
            ..at_60(&kit, 100, "2026-03-10")
        };

        register(&kit, nothing(ProducerNote::WithoutNote)).await;
        kit.producer_setting(&funrural, false);
        let payroll = register(&kit, nothing(ProducerNote::WithNote)).await;

        assert_eq!(payroll.withholding_reason(), None);
        assert!(kit.store.state().withholding_notices.is_empty());
    }

    #[tokio::test]
    async fn an_empty_list_withholds_nothing() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);

        let purchase = register(
            &kit,
            RegisterPurchaseRequest {
                retry: None,
                withholding_tax_ids: Some(vec![]),
                withholding_reason: Some("Produtor isento por liminar".to_string()),
                ..at_60(&kit, 500, "2026-03-10")
            },
        )
        .await;

        assert!(purchase.withholdings().is_empty());
        assert!(kit.month_payables().is_empty());
    }

    #[tokio::test]
    async fn a_later_rate_keeps_the_purchase_copy_and_applies_to_the_next_purchase() {
        let kit = withholding_kit();
        let mut funrural = kit.withholding_tax("Funrural", 163, true);
        let first = register(&kit, at_60(&kit, 500, "2026-03-10")).await;
        funrural.set_rate(WithholdingRate::new(150).unwrap());
        kit.store_tax(&funrural);

        let next = register(&kit, at_60(&kit, 500, "2026-03-11")).await;

        let stored = kit.store.state().purchases[0].clone();
        assert_eq!(stored.id(), first.id());
        assert_eq!(stored.withholdings()[0].rate().hundredths(), 163);
        assert_eq!(stored.withholdings()[0].amount(), Some(48_900));
        assert_eq!(amounts(&next), [("Funrural".to_string(), Some(45_000))]);
    }

    #[tokio::test]
    async fn two_taxes_are_each_withheld_on_the_gross() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 150, true);
        kit.withholding_tax("Senar", 20, true);

        let purchase = register(&kit, at_60(&kit, 500, "2026-03-10")).await;

        assert_eq!(
            amounts(&purchase),
            [
                ("Funrural".to_string(), Some(45_000)),
                ("Senar".to_string(), Some(6_000))
            ]
        );
        assert_eq!(kit.payable_of(purchase.id()).amount(), 2_949_000);
        assert_eq!(kit.month_payables().len(), 2);
    }

    #[tokio::test]
    async fn each_amount_rounds_half_up_to_the_cent() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 5_900);

        let purchase = register(
            &kit,
            RegisterPurchaseRequest {
                retry: None,
                spot_price: Some(SpotPriceInput {
                    board_price_id: None,
                    premium: Some(200),
                }),
                ..request(&kit, 360, "2026-03-10")
            },
        )
        .await;

        assert_eq!(purchase.value(), Some(2_196_000));
        assert_eq!(amounts(&purchase), [("Funrural".to_string(), Some(35_795))]);
        assert_eq!(kit.payable_of(purchase.id()).amount(), 2_160_205);
    }

    #[tokio::test]
    async fn installments_must_add_up_to_the_net_value() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        let usecase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let halves = |amount| {
            Some(vec![
                InstallmentInput {
                    due_on: date("2026-04-10"),
                    amount,
                },
                InstallmentInput {
                    due_on: date("2026-05-10"),
                    amount,
                },
            ])
        };

        match usecase
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    retry: None,
                    installments: halves(1_500_000),
                    ..at_60(&kit, 500, "2026-03-10")
                },
            )
            .await
        {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "installments_total_mismatch");
                assert_eq!(
                    message,
                    "O total das parcelas deve ser igual ao valor a pagar ao produtor (o valor da compra menos os impostos retidos)."
                );
            }
            other => panic!(
                "expected installments_total_mismatch, got {:?}",
                other.err()
            ),
        }
        assert_eq!(kit.store.commits(), 0);
        let purchase = usecase
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    retry: None,
                    installments: halves(1_475_550),
                    ..at_60(&kit, 500, "2026-03-10")
                },
            )
            .await
            .unwrap()
            .data;
        assert_eq!(kit.payable_of(purchase.id()).installments().len(), 2);
    }

    #[tokio::test]
    async fn amounts_rounded_up_to_the_whole_value_are_refused() {
        let kit = withholding_kit();
        for name in ["A", "B", "C"] {
            kit.withholding_tax(name, 3_000, true);
        }

        match RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    retry: None,
                    quantity: 50,
                    ..at_60(&kit, 1, "2026-03-10")
                },
            )
            .await
        {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "withholding_tax_ids");
                assert_eq!(
                    message,
                    "Os impostos retidos não podem somar o valor total da compra."
                );
            }
            other => panic!(
                "expected invalid withholding_tax_ids, got {:?}",
                other.err()
            ),
        }
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn rates_reaching_100_percent_are_invalid() {
        let kit = withholding_kit();
        let half = kit.withholding_tax("A", 5_000, true);
        let other_half = kit.withholding_tax("B", 5_000, true);

        match RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    retry: None,
                    withholding_tax_ids: Some(vec![half.id(), other_half.id()]),
                    ..at_60(&kit, 500, "2026-03-10")
                },
            )
            .await
        {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "withholding_tax_ids");
                assert_eq!(
                    message,
                    "Os impostos retidos somam 100% ou mais do valor da compra."
                );
            }
            other => panic!(
                "expected invalid withholding_tax_ids, got {:?}",
                other.err()
            ),
        }
    }

    #[tokio::test]
    async fn an_inactive_tax_is_refused_a_repeated_one_is_invalid_and_a_foreign_one_not_found() {
        let kit = withholding_kit();
        let other = Kit::new();
        let mut inactive = kit.withholding_tax("Funrural", 163, true);
        inactive.set_active(false);
        kit.store_tax(&inactive);
        let active = kit.withholding_tax("Senar", 20, false);
        let foreign = other.withholding_tax("Funrural", 163, true);
        let usecase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let naming = |ids: Vec<Uuid>| RegisterPurchaseRequest {
            retry: None,
            withholding_tax_ids: Some(ids),
            ..at_60(&kit, 500, "2026-03-10")
        };

        assert!(matches!(
            usecase
                .handle(&kit.owner(), naming(vec![inactive.id()]))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "withholding_tax_inactive",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.owner(), naming(vec![active.id(), active.id()]))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "withholding_tax_ids",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.owner(), naming(vec![foreign.id()]))
                .await,
            Err(UseCaseError::NotFound("withholding_tax"))
        ));
        assert_eq!(kit.store.commits(), 0);
        let defaulted = register(&kit, at_60(&kit, 500, "2026-03-10")).await;
        assert!(defaulted.withholdings().is_empty());
    }

    #[tokio::test]
    async fn a_removed_tax_is_inactive_for_a_new_purchase_and_never_taken_by_default() {
        let kit = withholding_kit();
        let mut removed = kit.withholding_tax("Antigo", 100, true);
        removed.remove();
        kit.store_tax(&removed);

        assert!(matches!(
            RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        retry: None,
                        withholding_tax_ids: Some(vec![removed.id()]),
                        ..at_60(&kit, 500, "2026-03-10")
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "withholding_tax_inactive",
                ..
            }))
        ));
        let defaulted = register(&kit, at_60(&kit, 500, "2026-03-10")).await;
        assert!(defaulted.withholdings().is_empty());
    }

    #[tokio::test]
    async fn the_copied_name_and_rate_stay_when_the_tax_is_renamed_and_the_inactive_message_names_the_tax()
     {
        let kit = withholding_kit();
        let mut funrural = kit.withholding_tax("Funrural", 163, true);
        let first = register(&kit, at_60(&kit, 500, "2026-03-10")).await;
        funrural.rename("Funrural PF").unwrap();
        funrural.set_active(false);
        kit.store_tax(&funrural);

        match RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    retry: None,
                    withholding_tax_ids: Some(vec![funrural.id()]),
                    ..at_60(&kit, 500, "2026-03-11")
                },
            )
            .await
        {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "withholding_tax_inactive");
                assert_eq!(
                    message,
                    "O imposto Funrural PF está inativo e não é retido em novas compras."
                );
            }
            other => panic!("expected withholding_tax_inactive, got {:?}", other.err()),
        }
        let stored = kit.store.state().purchases[0].clone();
        assert_eq!(stored.id(), first.id());
        assert_eq!(stored.withholdings()[0].name(), "Funrural");
    }

    #[tokio::test]
    async fn a_fixation_of_a_purchase_contract_withholds_and_keeps_its_gross_value() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );

        let purchase = register(
            &kit,
            RegisterPurchaseRequest {
                retry: None,
                contract: Some(ContractInput {
                    contract_id: contract.id(),
                    board_price_id: None,
                }),
                ..request(&kit, 200, "2026-03-10")
            },
        )
        .await;

        assert_eq!(purchase.value(), Some(2_420_000));
        assert_eq!(purchase.item().value(), Some(2_420_000));
        assert_eq!(amounts(&purchase), [("Funrural".to_string(), Some(39_446))]);
        assert_eq!(kit.payable_of(purchase.id()).amount(), 2_380_554);
    }

    #[tokio::test]
    async fn an_unpriced_purchase_copies_its_taxes_without_amounts() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);

        let purchase = register(&kit, request(&kit, 500, "2026-03-10")).await;

        assert_eq!(amounts(&purchase), [("Funrural".to_string(), None)]);
        assert_eq!(purchase.net_value(), None);
        assert!(kit.store.live_titles().is_empty());
        assert!(kit.store.state().monthly_withholdings.is_empty());
    }

    #[tokio::test]
    async fn a_member_with_purchase_create_chooses_the_taxes() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, false);

        let purchase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["purchase:create"]),
                RegisterPurchaseRequest {
                    retry: None,
                    withholding_tax_ids: Some(vec![funrural.id()]),
                    ..at_60(&kit, 500, "2026-03-10")
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(purchase.withholdings().len(), 1);
    }

    #[tokio::test]
    async fn the_audit_marks_the_copied_tax_name_and_names_the_producer_and_the_payee() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);

        register(&kit, at_60(&kit, 500, "2026-03-10")).await;

        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.purchase.register")
            .unwrap();
        assert_eq!(action.subject_ids, [kit.producer, kit.government]);
        assert_typed_text_is_personal(&action, &["Funrural"]);
    }

    #[tokio::test]
    async fn the_report_by_category_shows_the_month_payable_under_impostos_retidos() {
        use crate::application::usecases::category::report::{
            CategoryReportRequest, CategoryReportUseCase,
        };

        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        register(&kit, at_60(&kit, 500, "2026-03-10")).await;

        let report = CategoryReportUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                CategoryReportRequest {
                    from: date("2026-04-01"),
                    to: date("2026-04-30"),
                },
            )
            .await
            .unwrap()
            .data;

        let line = report
            .iter()
            .find(|line| line.category.name() == "Impostos retidos")
            .unwrap();
        assert_eq!((line.due, line.done), (48_900, 0));
    }

    #[tokio::test]
    async fn the_month_payable_due_date_moves_by_hand_while_unpaid_and_its_total_stays() {
        use crate::application::usecases::title::update::{UpdateTitleRequest, UpdateTitleUseCase};

        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        register(&kit, at_60(&kit, 500, "2026-03-10")).await;
        let month = kit.month_payables()[0].clone();
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let move_to = |due_on: &str, amount: i64| UpdateTitleRequest {
            id: month.id(),
            version: None,
            description: None,
            category_id: None,
            installments: Some(vec![InstallmentInput {
                due_on: date(due_on),
                amount,
            }]),
            planting_id: None,
            machine_id: None,
            partner_id: None,
        };

        usecase
            .handle(&kit.owner(), move_to("2026-04-22", 48_900))
            .await
            .unwrap();
        assert_eq!(
            kit.month_payables()[0].installments()[0].due_on(),
            date("2026-04-22")
        );
        assert!(matches!(
            usecase
                .handle(&kit.owner(), move_to("2026-04-22", 40_000))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "title_total_fixed",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_purchase_create() {
        let kit = Kit::new();

        assert!(matches!(
            RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["purchase:read"]),
                    request(&kit, 1, "2026-03-10")
                )
                .await,
            Err(UseCaseError::Forbidden("purchase:create"))
        ));
    }

    mod brokerage {
        use super::*;
        use crate::application::usecases::purchase::ContractInput;
        use crate::enterprise::entities::contract::Contract;
        use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
        use crate::enterprise::value_objects::commission_status::CommissionStatus;

        fn purchase_contract(kit: &Kit) -> Contract {
            kit.contract(
                ContractKind::Purchase,
                1_000,
                Pricing::Fixed(6_000),
                PaymentModality::OnDelivery,
                None,
                None,
            )
        }

        async fn register(kit: &Kit, contract: &Contract) -> Purchase {
            with_stock(kit, 1_000);
            RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        retry: None,
                        contract: Some(ContractInput {
                            contract_id: contract.id(),
                            board_price_id: None,
                        }),
                        withholding_tax_ids: Some(Vec::new()),
                        ..request(kit, 500, "2026-03-10")
                    },
                )
                .await
                .unwrap()
                .data
        }

        #[tokio::test]
        async fn a_purchase_under_a_brokered_contract_earns_the_commission_the_company_pays() {
            let kit = Kit::new();
            let contract = purchase_contract(&kit);
            let brokerage =
                kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));

            let purchase = register(&kit, &contract).await;

            let commission = &kit.commissions()[0];
            assert_eq!(
                commission.origin(),
                CommissionOrigin::Purchase(purchase.id())
            );
            assert_eq!(commission.value(), Some(5_000));
            assert_eq!(commission.status(), CommissionStatus::Earned);
            let payable = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!(payable.kind(), TitleKind::Payable);
            assert_eq!(payable.partner_id(), Some(kit.broker));
            assert_eq!(payable.amount(), 5_000);
            assert_eq!(
                payable.description(),
                "Comissão de corretagem: contrato de compra de Soja (Soja 2025/26)"
            );
        }

        #[tokio::test]
        async fn a_percentage_on_a_purchase_is_valued_at_once_on_its_gross_value() {
            let kit = Kit::new();
            let contract = purchase_contract(&kit);
            let brokerage = kit.brokerage(
                &contract,
                CommissionRate::Percentage(50),
                Some("2026-06-30"),
            );
            let tax = kit.withholding_tax("Funrural", 150, true);
            with_stock(&kit, 1_000);

            let purchase =
                RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .handle(
                        &kit.owner(),
                        RegisterPurchaseRequest {
                            retry: None,
                            contract: Some(ContractInput {
                                contract_id: contract.id(),
                                board_price_id: None,
                            }),
                            withholding_tax_ids: Some(vec![tax.id()]),
                            ..request(&kit, 500, "2026-03-10")
                        },
                    )
                    .await
                    .unwrap()
                    .data;

            assert_eq!(purchase.value(), Some(3_000_000));
            assert_eq!(purchase.withheld_value(), Some(45_000));
            let commission = &kit.commissions()[0];
            assert_eq!(commission.status(), CommissionStatus::Earned);
            assert_eq!(commission.value(), Some(15_000));
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 15_000);
        }

        #[tokio::test]
        async fn a_purchase_under_a_contract_without_a_broker_earns_nothing() {
            let kit = Kit::new();
            let contract = purchase_contract(&kit);

            register(&kit, &contract).await;

            assert!(kit.commissions().is_empty());
            assert_eq!(kit.store.live_titles().len(), 1);
        }

        #[tokio::test]
        async fn the_record_of_the_purchase_names_the_broker_it_earns_for() {
            let kit = Kit::new();
            let contract = purchase_contract(&kit);
            kit.brokerage(&contract, CommissionRate::PerSack(10), None);

            register(&kit, &contract).await;

            let action = kit
                .store
                .actions()
                .into_iter()
                .find(|action| action.action == "finance.purchase.register")
                .unwrap();
            assert!(action.subject_ids.contains(&kit.broker));
            assert!(action.subject_ids.contains(&kit.producer));
        }
    }

    #[tokio::test]
    async fn a_purchase_dated_in_a_closed_month_is_refused_and_writes_nothing() {
        let kit = Kit::new();
        with_stock(&kit, 1_000);
        kit.store.close_month(kit.company_id, date("2026-02-01"));
        kit.store.close_month(Uuid::now_v7(), date("2026-03-01"));
        let usecase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let on = |day: &str| {
            let mut request = request(&kit, 100, "2026-03-10");
            request.purchased_on = date(day);
            request
        };

        let refused = usecase.handle(&kit.owner(), on("2026-02-28")).await;

        assert!(matches!(
            refused,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-02-01")
        ));
        assert_eq!(kit.store.commits(), 0);
        assert!(kit.store.events().is_empty());
        usecase
            .handle(&kit.owner(), on("2026-03-01"))
            .await
            .unwrap();
        assert_eq!(kit.store.commits(), 1);
    }
}
