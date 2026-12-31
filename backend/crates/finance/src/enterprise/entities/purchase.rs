use chrono::{DateTime, Duration, NaiveDate, SubsecRound, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::withholding_tax::WithholdingTax;
use crate::enterprise::value_objects::calendar::{date_of, today};
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::competence::{Competence, PendingReason};
use crate::enterprise::value_objects::money::{cents, round_div, value_of};
use crate::enterprise::value_objects::producer_note::ProducerNote;
use crate::enterprise::value_objects::text::NAME;
use crate::enterprise::value_objects::withholding_rate::{FULL_RATE, WithholdingRate};
use crate::enterprise::value_objects::withholding_reason::WithholdingReason;
use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

/// How far ahead of the server's clock a caller's may be.
const CLOCK_AHEAD_MINUTES: i64 = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseWithholding {
    tax_id: Uuid,
    name: String,
    rate: WithholdingRate,
    amount: Option<i64>,
    status: WithholdingStatus,
    guide_title_id: Option<Uuid>,
    parts: Vec<WithheldPart>,
}

/// What a withheld amount has on a guide of the month besides its own. `amount` is the whole, and
/// what isn't in a part is on its own guide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WithheldPart {
    pub guide_title_id: Uuid,
    pub amount: i64,
}

impl PurchaseWithholding {
    fn of(tax: &WithholdingTax) -> Self {
        Self {
            tax_id: tax.id(),
            name: tax.name().to_string(),
            rate: tax.rate(),
            amount: None,
            status: WithholdingStatus::Withheld,
            guide_title_id: None,
            parts: Vec::new(),
        }
    }

    pub fn restore(
        tax_id: Uuid,
        name: &str,
        rate: WithholdingRate,
        amount: Option<i64>,
        status: WithholdingStatus,
    ) -> Result<Self, DomainError> {
        if amount.is_some_and(|amount| amount < 0) {
            return Err(DomainError::Invalid {
                field: "withholdings",
                message: "Retenção da compra inválida.".to_string(),
            });
        }
        Ok(Self {
            tax_id,
            name: NAME.required(name)?,
            rate,
            amount,
            status,
            guide_title_id: None,
            parts: Vec::new(),
        })
    }

    pub fn on_guide(self, guide_title_id: Option<Uuid>) -> Self {
        Self {
            guide_title_id,
            ..self
        }
    }

    pub fn with_parts(self, parts: Vec<WithheldPart>) -> Self {
        Self { parts, ..self }
    }

    /// What it has on each guide, its own first and then the older parts; `None` is the month's first
    /// guide.
    pub fn by_guide(&self) -> Vec<(Option<Uuid>, i64)> {
        let Some(amount) = self.amount else {
            return Vec::new();
        };
        let own = amount - self.parts.iter().map(|part| part.amount).sum::<i64>();
        (self.parts.is_empty() || own > 0)
            .then_some((self.guide_title_id, own))
            .into_iter()
            .chain(
                self.parts
                    .iter()
                    .map(|part| (Some(part.guide_title_id), part.amount)),
            )
            .collect()
    }

    /// Without what left each of these guides, out of `amount` and of the parts alike.
    pub fn less(&self, left: &[(Option<Uuid>, i64)]) -> Self {
        let mut kept = self.clone();
        for (guide, value) in left {
            kept.amount = kept.amount.map(|amount| amount - value);
            for part in &mut kept.parts {
                if *guide == Some(part.guide_title_id) {
                    part.amount -= value;
                }
            }
        }
        kept.parts.retain(|part| part.amount > 0);
        kept
    }

    pub fn parts(&self) -> &[WithheldPart] {
        &self.parts
    }

    /// The month's payable (guia) it is on; `None` on the month's first one.
    pub fn guide_title_id(&self) -> Option<Uuid> {
        self.guide_title_id
    }

    pub fn tax_id(&self) -> Uuid {
        self.tax_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn rate(&self) -> WithholdingRate {
        self.rate
    }

    pub fn amount(&self) -> Option<i64> {
        self.amount
    }

    pub fn status(&self) -> WithholdingStatus {
        self.status
    }

    pub fn counts(&self) -> bool {
        self.status != WithholdingStatus::Canceled
    }
}

fn invalid_taxes(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "withholding_tax_ids",
        message: message.to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpotPrice {
    board_price_id: Uuid,
    board_price: i64,
    premium: i64,
}

impl SpotPrice {
    pub fn new(board_price_id: Uuid, board_price: i64, premium: i64) -> Result<Self, DomainError> {
        if premium < 0 {
            return Err(DomainError::Invalid {
                field: "premium",
                message: "O adicional não pode ser negativo.".to_string(),
            });
        }
        if board_price <= 0 {
            return Err(DomainError::Invalid {
                field: "board_price_id",
                message: "Lousa inválida.".to_string(),
            });
        }
        cents(i128::from(board_price) + i128::from(premium))?;
        Ok(Self {
            board_price_id,
            board_price,
            premium,
        })
    }

    pub fn board_price_id(&self) -> Uuid {
        self.board_price_id
    }

    pub fn board_price(&self) -> i64 {
        self.board_price
    }

    pub fn premium(&self) -> i64 {
        self.premium
    }

    pub fn price_per_sack(&self) -> i64 {
        self.board_price + self.premium
    }
}

/// The lousa a typed price was compared with, when the spot price (lousa plus a premium of at
/// least zero) cannot hold it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LousaReference {
    pub board_price_id: Uuid,
    pub board_price: i64,
}

/// The sacks above a fixed-price contract, at the price a person typed for them. The item has the
/// whole purchase: its value is the two parts', and its price, their average.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverContract {
    pub contract_price_per_sack: i64,
    pub quantity: i64,
    pub price_per_sack: i64,
    pub value: i64,
}

/// The received note a purchase was opened from (its `fiscal.invoices` id and its number then),
/// never one linked to it by hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseNote {
    pub invoice_id: Uuid,
    pub number: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PurchaseItem {
    quantity: i64,
    price_per_sack: Option<i64>,
    board_price_id: Option<Uuid>,
    value: Option<i64>,
}

impl PurchaseItem {
    fn unpriced(quantity: i64) -> Self {
        Self {
            quantity,
            price_per_sack: None,
            board_price_id: None,
            value: None,
        }
    }

    pub fn restore(
        quantity: i64,
        price_per_sack: Option<i64>,
        board_price_id: Option<Uuid>,
        value: Option<i64>,
    ) -> Result<Self, DomainError> {
        if price_per_sack.is_some() != value.is_some()
            || (price_per_sack.is_none() && board_price_id.is_some())
        {
            return Err(DomainError::Invalid {
                field: "items",
                message: "Item da compra inválido.".to_string(),
            });
        }
        Ok(Self {
            quantity,
            price_per_sack,
            board_price_id,
            value,
        })
    }

    pub fn quantity(&self) -> i64 {
        self.quantity
    }

    pub fn price_per_sack(&self) -> Option<i64> {
        self.price_per_sack
    }

    pub fn board_price_id(&self) -> Option<Uuid> {
        self.board_price_id
    }

    pub fn value(&self) -> Option<i64> {
        self.value
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Purchase {
    id: Uuid,
    company_id: Uuid,
    producer_id: Uuid,
    product_id: Uuid,
    quantity: i64,
    purchased_on: NaiveDate,
    purchased_at: Option<DateTime<Utc>>,
    harvest_id: Option<Uuid>,
    spot_price: Option<SpotPrice>,
    lousa_reference: Option<LousaReference>,
    contract_id: Option<Uuid>,
    over_contract: Option<OverContract>,
    item: PurchaseItem,
    producer_note: Option<ProducerNote>,
    fiscal_note: Option<PurchaseNote>,
    withholdings: Vec<PurchaseWithholding>,
    withholding_reason: Option<String>,
    status: CommercialStatus,
    stock_movement_id: Option<Uuid>,
    rejection_code: Option<String>,
    competence: Competence,
    version: i64,
    created_at: DateTime<Utc>,
}

pub struct PurchaseDraft {
    pub company_id: Uuid,
    pub producer_id: Uuid,
    pub product_id: Uuid,
    pub quantity: i64,
    pub purchased_on: NaiveDate,
    pub purchased_at: Option<DateTime<Utc>>,
    pub harvest_id: Option<Uuid>,
}

pub struct PurchaseRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub producer_id: Uuid,
    pub product_id: Uuid,
    pub quantity: i64,
    pub purchased_on: NaiveDate,
    pub purchased_at: Option<DateTime<Utc>>,
    pub harvest_id: Option<Uuid>,
    pub spot_price: Option<SpotPrice>,
    pub contract_id: Option<Uuid>,
    pub item: PurchaseItem,
    pub producer_note: Option<ProducerNote>,
    pub withholdings: Vec<PurchaseWithholding>,
    pub withholding_reason: Option<String>,
    pub status: CommercialStatus,
    pub stock_movement_id: Option<Uuid>,
    pub rejection_code: Option<String>,
    pub competence: Competence,
    pub version: i64,
    pub created_at: DateTime<Utc>,
}

fn check_quantity(quantity: i64) -> Result<(), DomainError> {
    if quantity <= 0 {
        return Err(DomainError::Invalid {
            field: "quantity",
            message: "A quantidade deve ser maior que zero.".to_string(),
        });
    }
    Ok(())
}

/// The moment to save: a caller's clock a little ahead becomes `now`, before the day is checked.
fn agreed_moment(
    moment: DateTime<Utc>,
    purchased_on: NaiveDate,
    now: DateTime<Utc>,
) -> Result<DateTime<Utc>, DomainError> {
    if moment > now + Duration::minutes(CLOCK_AHEAD_MINUTES) {
        return Err(DomainError::Invalid {
            field: "purchased_at",
            message: "A data e a hora da compra não podem estar no futuro.".to_string(),
        });
    }
    let moment = moment.min(now).trunc_subsecs(6);
    if date_of(moment) != purchased_on {
        return Err(DomainError::Invalid {
            field: "purchased_at",
            message: "A hora informada não é do dia da compra.".to_string(),
        });
    }
    Ok(moment)
}

fn check_typed_price(price_per_sack: i64) -> Result<(), DomainError> {
    if price_per_sack <= 0 {
        return Err(DomainError::Invalid {
            field: "price_per_sack",
            message: "O preço deve ser maior que zero.".to_string(),
        });
    }
    Ok(())
}

impl Purchase {
    pub fn new(draft: PurchaseDraft) -> Result<Self, DomainError> {
        check_quantity(draft.quantity)?;
        let purchased_at = draft
            .purchased_at
            .map(|moment| agreed_moment(moment, draft.purchased_on, shared_kernel::now()))
            .transpose()?;
        if draft.purchased_on > today() {
            return Err(DomainError::Invalid {
                field: "purchased_on",
                message: "A data da compra não pode estar no futuro.".to_string(),
            });
        }
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            producer_id: draft.producer_id,
            product_id: draft.product_id,
            quantity: draft.quantity,
            purchased_on: draft.purchased_on,
            purchased_at,
            harvest_id: draft.harvest_id,
            spot_price: None,
            lousa_reference: None,
            contract_id: None,
            over_contract: None,
            item: PurchaseItem::unpriced(draft.quantity),
            producer_note: None,
            fiscal_note: None,
            withholdings: Vec::new(),
            withholding_reason: None,
            status: CommercialStatus::Pending,
            stock_movement_id: None,
            rejection_code: None,
            competence: Competence::of_purchase(draft.purchased_on),
            version: 0,
            created_at: shared_kernel::now(),
        })
    }

    pub fn restore(record: PurchaseRecord) -> Result<Self, DomainError> {
        check_quantity(record.quantity)?;
        if record.spot_price.is_some() && record.contract_id.is_some() {
            return Err(DomainError::Invalid {
                field: "contract_id",
                message: "Compra com lousa e contrato ao mesmo tempo.".to_string(),
            });
        }
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            producer_id: record.producer_id,
            product_id: record.product_id,
            quantity: record.quantity,
            purchased_on: record.purchased_on,
            purchased_at: record.purchased_at,
            harvest_id: record.harvest_id,
            spot_price: record.spot_price,
            lousa_reference: None,
            contract_id: record.contract_id,
            over_contract: None,
            item: record.item,
            producer_note: record.producer_note,
            fiscal_note: None,
            withholdings: record.withholdings,
            withholding_reason: record.withholding_reason,
            status: record.status,
            stock_movement_id: record.stock_movement_id,
            rejection_code: record.rejection_code,
            competence: record.competence,
            version: record.version,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn producer_id(&self) -> Uuid {
        self.producer_id
    }

    pub fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub fn quantity(&self) -> i64 {
        self.quantity
    }

    pub fn purchased_on(&self) -> NaiveDate {
        self.purchased_on
    }

    /// The moment it was agreed; `None` when the time is unknown.
    pub fn purchased_at(&self) -> Option<DateTime<Utc>> {
        self.purchased_at
    }

    pub fn harvest_id(&self) -> Option<Uuid> {
        self.harvest_id
    }

    pub fn spot_price(&self) -> Option<SpotPrice> {
        self.spot_price
    }

    pub fn contract_id(&self) -> Option<Uuid> {
        self.contract_id
    }

    pub fn item(&self) -> &PurchaseItem {
        &self.item
    }

    pub fn status(&self) -> CommercialStatus {
        self.status
    }

    pub fn stock_movement_id(&self) -> Option<Uuid> {
        self.stock_movement_id
    }

    pub fn rejection_code(&self) -> Option<&str> {
        self.rejection_code.as_deref()
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn competence(&self) -> &Competence {
        &self.competence
    }

    pub fn set_competence(&mut self, competence: Competence) {
        self.competence = competence;
    }

    #[cfg(test)]
    pub fn next_version(mut self) -> Self {
        self.version += 1;
        self
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn value(&self) -> Option<i64> {
        self.item.value
    }

    /// Whether it has the producer's note; `None` in a purchase nobody answered it for.
    pub fn producer_note(&self) -> Option<ProducerNote> {
        self.producer_note
    }

    pub fn withholdings(&self) -> &[PurchaseWithholding] {
        &self.withholdings
    }

    /// Why a tax left this purchase, while it has the producer's note.
    pub fn withholding_reason(&self) -> Option<&str> {
        self.withholding_reason.as_deref()
    }

    pub fn explain_withholdings(&mut self, reason: &WithholdingReason) {
        self.withholding_reason = Some(reason.as_str().to_string());
    }

    /// A tax taken off a live purchase and kept as `Reverted` is no longer taken from the producer.
    pub fn withheld_value(&self) -> Option<i64> {
        self.value()?;
        let canceled = self.status == CommercialStatus::Canceled;
        Some(
            self.withholdings
                .iter()
                .filter(|withholding| canceled || withholding.status != WithholdingStatus::Reverted)
                .filter_map(PurchaseWithholding::amount)
                .sum(),
        )
    }

    pub fn net_value(&self) -> Option<i64> {
        Some(self.value()? - self.withheld_value()?)
    }

    pub fn check_open(&self) -> Result<(), DomainError> {
        if matches!(
            self.status,
            CommercialStatus::Pending | CommercialStatus::Priced
        ) {
            return Ok(());
        }
        self.check_pending()
    }

    /// Without the producer's note nothing is withheld, so the taxes it had leave it and the
    /// answer is their reason. A purchase opened from its note takes no other answer.
    pub fn answer_note(&mut self, note: ProducerNote) -> Result<(), DomainError> {
        self.check_open()?;
        if self.fiscal_note.is_some() && note != ProducerNote::WithNote {
            return Err(DomainError::Invalid {
                field: "producer_note",
                message: "Esta compra foi aberta a partir da nota do produtor. Para mudar esta resposta, estorne a compra.".to_string(),
            });
        }
        if note == ProducerNote::WithoutNote {
            self.withholdings
                .retain(|withholding| withholding.status == WithholdingStatus::Reverted);
            self.withholding_reason = None;
        }
        self.producer_note = Some(note);
        Ok(())
    }

    /// A tax that comes in clears the reason one had left for.
    pub fn withhold(&mut self, taxes: &[WithholdingTax]) -> Result<(), DomainError> {
        self.check_open()?;
        if self.producer_note == Some(ProducerNote::WithoutNote) && !taxes.is_empty() {
            return Err(invalid_taxes(
                "Compra sem nota do produtor não tem imposto retido.",
            ));
        }
        let mut ids: Vec<Uuid> = taxes.iter().map(WithholdingTax::id).collect();
        ids.sort();
        ids.dedup();
        if ids.len() != taxes.len() {
            return Err(invalid_taxes("Um imposto foi informado mais de uma vez."));
        }
        let mut withholdings = Vec::with_capacity(taxes.len());
        let mut gained = false;
        for tax in taxes {
            let kept = self
                .withholdings
                .iter()
                .find(|withholding| withholding.tax_id == tax.id() && withholding.counts());
            match kept {
                Some(kept) => {
                    gained |= kept.status == WithholdingStatus::Reverted;
                    withholdings.push(PurchaseWithholding {
                        amount: None,
                        status: WithholdingStatus::Withheld,
                        ..kept.clone()
                    });
                }
                None => {
                    tax.check_withholdable()?;
                    withholdings.push(PurchaseWithholding::of(tax));
                    gained = true;
                }
            }
        }
        let total: i32 = withholdings
            .iter()
            .map(|withholding| withholding.rate.hundredths())
            .sum();
        if total >= FULL_RATE {
            return Err(invalid_taxes(
                "Os impostos retidos somam 100% ou mais do valor da compra.",
            ));
        }
        withholdings.extend(
            self.withholdings
                .iter()
                .filter(|withholding| {
                    withholding.status == WithholdingStatus::Reverted
                        && !ids.contains(&withholding.tax_id)
                })
                .cloned(),
        );
        withholdings.sort_by(|a, b| (&a.name, a.tax_id).cmp(&(&b.name, b.tax_id)));
        self.withholdings = withholdings;
        if gained {
            self.withholding_reason = None;
        }
        self.compute_withholdings()
    }

    /// The tax left the purchase, but its month's guide has something paid: the amount stays on that
    /// guide, in sight, as `Reverted`.
    pub fn keep_reverted(&mut self, withholding: &PurchaseWithholding) {
        self.withholdings.push(PurchaseWithholding {
            status: WithholdingStatus::Reverted,
            ..withholding.clone()
        });
        self.withholdings
            .sort_by(|a, b| (&a.name, a.tax_id).cmp(&(&b.name, b.tax_id)));
    }

    /// What of this tax is still on its guides, after some of it left them.
    pub fn keep_on_guides(&mut self, kept: &PurchaseWithholding) {
        for withholding in &mut self.withholdings {
            if withholding.tax_id == kept.tax_id {
                withholding.amount = kept.amount;
                withholding.parts = kept.parts.clone();
            }
        }
    }

    /// A `Reverted` amount is what stayed on a guide, whatever the price.
    fn compute_withholdings(&mut self) -> Result<(), DomainError> {
        let gross = self.item.value;
        for withholding in self
            .withholdings
            .iter_mut()
            .filter(|withholding| withholding.status != WithholdingStatus::Reverted)
        {
            withholding.amount = match gross {
                Some(gross) => Some(withholding.rate.amount_of(gross)?),
                None => None,
            };
        }
        if let (Some(gross), Some(withheld)) = (gross, self.withheld_value())
            && withheld > 0
            && withheld >= gross
        {
            return Err(invalid_taxes(
                "Os impostos retidos não podem somar o valor total da compra.",
            ));
        }
        Ok(())
    }

    /// The withholdings stay in their month until the owner's recompute.
    pub fn hold_withholdings(&mut self, reason: PendingReason) {
        self.competence = self.competence.held(self.competence.month(), reason);
    }

    pub fn cancel_withholdings(&mut self, reverted: &[Uuid]) {
        self.competence = self.competence.without_pending();
        for withholding in &mut self.withholdings {
            if withholding.status != WithholdingStatus::Withheld {
                continue;
            }
            withholding.status = if reverted.contains(&withholding.tax_id) {
                WithholdingStatus::Reverted
            } else {
                withholding.parts.clear();
                WithholdingStatus::Canceled
            };
        }
    }

    pub fn check_pending(&self) -> Result<(), DomainError> {
        if self.status == CommercialStatus::Pending {
            return Ok(());
        }
        Err(DomainError::Rule {
            code: "purchase_not_pending",
            message: "Esta compra já tem preço ou foi cancelada.".to_string(),
        })
    }

    fn price(
        &mut self,
        price_per_sack: i64,
        board_price_id: Option<Uuid>,
    ) -> Result<(), DomainError> {
        self.check_pending()?;
        self.item = PurchaseItem {
            quantity: self.quantity,
            price_per_sack: Some(price_per_sack),
            board_price_id,
            value: Some(value_of(self.quantity, price_per_sack)?),
        };
        self.lousa_reference = None;
        self.over_contract = None;
        self.status = CommercialStatus::Priced;
        self.compute_withholdings()
    }

    pub fn price_at_spot(&mut self, spot: SpotPrice) -> Result<(), DomainError> {
        self.price(spot.price_per_sack(), Some(spot.board_price_id()))?;
        self.spot_price = Some(spot);
        self.contract_id = None;
        Ok(())
    }

    pub fn price_by_contract(
        &mut self,
        contract_id: Uuid,
        price_per_sack: i64,
        board_price_id: Option<Uuid>,
    ) -> Result<(), DomainError> {
        self.price(price_per_sack, board_price_id)?;
        self.contract_id = Some(contract_id);
        self.spot_price = None;
        Ok(())
    }

    /// A spot purchase at the price a person typed, above, below or without a lousa.
    pub fn price_typed(
        &mut self,
        price_per_sack: i64,
        lousa: Option<LousaReference>,
    ) -> Result<(), DomainError> {
        check_typed_price(price_per_sack)?;
        if let Some(lousa) = lousa
            && price_per_sack >= lousa.board_price
        {
            return self.price_at_spot(SpotPrice::new(
                lousa.board_price_id,
                lousa.board_price,
                price_per_sack - lousa.board_price,
            )?);
        }
        self.price(price_per_sack, lousa.map(|lousa| lousa.board_price_id))?;
        self.spot_price = None;
        self.contract_id = None;
        self.lousa_reference = lousa;
        Ok(())
    }

    /// The price a person typed for a purchase contract to be fixed.
    pub fn price_typed_by_contract(
        &mut self,
        contract_id: Uuid,
        price_per_sack: i64,
        lousa: Option<LousaReference>,
    ) -> Result<(), DomainError> {
        check_typed_price(price_per_sack)?;
        self.price_by_contract(
            contract_id,
            price_per_sack,
            lousa.map(|lousa| lousa.board_price_id),
        )?;
        self.lousa_reference = lousa;
        Ok(())
    }

    /// The `excess` above a fixed-price contract takes the price a person typed; what fits keeps
    /// the contract's. A contract already passed leaves nothing inside it.
    pub fn price_over_contract(
        &mut self,
        contract_price_per_sack: i64,
        excess: i64,
        price_per_sack: i64,
    ) -> Result<(), DomainError> {
        check_typed_price(price_per_sack)?;
        let quantity = excess.min(self.quantity);
        let inside = self.quantity - quantity;
        let value = value_of(quantity, price_per_sack)?;
        let total = i128::from(value_of(inside, contract_price_per_sack)?) + i128::from(value);
        let weighted = i128::from(inside) * i128::from(contract_price_per_sack)
            + i128::from(quantity) * i128::from(price_per_sack);
        self.item.price_per_sack = Some(cents(round_div(weighted, i128::from(self.quantity)))?);
        self.item.value = Some(cents(total)?);
        self.over_contract = Some(OverContract {
            contract_price_per_sack,
            quantity,
            price_per_sack,
            value,
        });
        self.compute_withholdings()
    }

    pub fn over_contract(&self) -> Option<OverContract> {
        self.over_contract
    }

    pub fn with_over_contract(mut self, over_contract: Option<OverContract>) -> Self {
        self.over_contract = over_contract;
        self
    }

    pub fn lousa_reference(&self) -> Option<LousaReference> {
        self.lousa_reference
    }

    pub fn with_lousa_reference(mut self, reference: Option<LousaReference>) -> Self {
        self.lousa_reference = reference;
        self
    }

    pub fn fiscal_note(&self) -> Option<&PurchaseNote> {
        self.fiscal_note.as_ref()
    }

    pub fn with_fiscal_note(mut self, note: Option<PurchaseNote>) -> Self {
        self.fiscal_note = note;
        self
    }

    /// Without what `inventory` and the fiscal notes brought after the register.
    pub fn without_later_events(mut self) -> Self {
        self.stock_movement_id = None;
        self.competence = Competence::of_purchase(self.purchased_on);
        self
    }

    pub fn is_undone(&self) -> bool {
        matches!(
            self.status,
            CommercialStatus::Canceled | CommercialStatus::Reverted
        )
    }

    pub fn undo(&mut self, title_kept: bool, rejection_code: Option<&str>) {
        self.status = if title_kept {
            CommercialStatus::Reverted
        } else {
            CommercialStatus::Canceled
        };
        if let Some(code) = rejection_code {
            self.rejection_code = Some(code.to_string());
        }
    }

    pub fn record_movement(&mut self, movement_id: Uuid) {
        self.stock_movement_id = Some(movement_id);
    }
}

#[cfg(test)]
impl Purchase {
    pub fn put_part_on_guide(&mut self, guide_title_id: Uuid, amount: i64) {
        for withholding in &mut self.withholdings {
            withholding.parts.push(WithheldPart {
                guide_title_id,
                amount,
            });
        }
    }

    pub fn put_on_guide(&mut self, guide_title_id: Uuid) {
        for withholding in &mut self.withholdings {
            withholding.guide_title_id = Some(guide_title_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::Days;

    use super::*;

    #[test]
    fn a_typed_price_keeps_the_lousa_above_below_or_without_one() {
        let lousa = LousaReference {
            board_price_id: Uuid::now_v7(),
            board_price: 12_000,
        };
        let typed = |price: i64, lousa: Option<LousaReference>| {
            let mut purchase = purchase(6_000_000);
            purchase.price_typed(price, lousa).map(|()| purchase)
        };

        let above = typed(12_200, Some(lousa)).unwrap();
        assert_eq!(above.spot_price().unwrap().premium(), 200);
        assert_eq!(above.lousa_reference(), None);

        let below = typed(11_000, Some(lousa)).unwrap();
        assert_eq!(below.spot_price(), None);
        assert_eq!(below.lousa_reference(), Some(lousa));
        assert_eq!(below.value(), Some(1_100_000));

        let without = typed(11_500, None).unwrap();
        assert_eq!(without.lousa_reference(), None);
        assert_eq!(without.item().board_price_id(), None);
        assert!(typed(0, None).is_err());
    }

    #[test]
    fn only_the_sacks_above_the_contract_take_the_typed_price() {
        let by_contract = |sacks: i64, excess: i64, price: i64| {
            let mut purchase = purchase(sacks * 60_000);
            purchase.withhold(&[tax("Funrural", 163)]).unwrap();
            purchase
                .price_by_contract(Uuid::now_v7(), 11_000, None)
                .unwrap();
            purchase
                .price_over_contract(11_000, excess * 60_000, price)
                .map(|()| purchase)
        };

        let split = by_contract(400, 100, 12_000).unwrap();
        let over = split.over_contract().unwrap();
        assert_eq!((over.quantity, over.value), (6_000_000, 1_200_000));
        assert_eq!(split.value(), Some(3_300_000 + 1_200_000));
        assert_eq!(split.item().quantity(), 24_000_000);
        assert_eq!(split.item().price_per_sack(), Some(11_250));
        assert_eq!(split.withheld_value(), Some(73_350));

        let all_above = by_contract(100, 250, 12_000).unwrap();
        assert_eq!(all_above.over_contract().unwrap().quantity, 6_000_000);
        assert_eq!(all_above.item().price_per_sack(), Some(12_000));
        assert_eq!(all_above.value(), Some(1_200_000));

        assert!(by_contract(400, 100, 0).is_err());
    }

    #[test]
    fn a_grain_of_dust_above_the_contract_still_has_a_price() {
        let mut dust = purchase(2);
        dust.price_by_contract(Uuid::now_v7(), 11_000, None)
            .unwrap();
        dust.price_over_contract(11_000, 1, 12_000).unwrap();

        assert_eq!(dust.value(), Some(0));
        assert_eq!(dust.item().price_per_sack(), Some(11_500));
    }

    fn purchase(quantity: i64) -> Purchase {
        Purchase::new(PurchaseDraft {
            company_id: Uuid::now_v7(),
            producer_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            quantity,
            purchased_on: "2026-03-10".parse().unwrap(),
            purchased_at: None,
            harvest_id: None,
        })
        .unwrap()
    }

    #[test]
    fn a_new_purchase_waits_for_its_price() {
        let purchase = purchase(21_600_000);

        assert_eq!(purchase.status(), CommercialStatus::Pending);
        assert_eq!(purchase.item().quantity(), 21_600_000);
        assert_eq!(purchase.value(), None);
    }

    #[test]
    fn a_spot_price_is_the_board_price_plus_the_premium() {
        let mut purchase = purchase(21_600_000);
        let board_price_id = Uuid::now_v7();
        purchase
            .price_at_spot(SpotPrice::new(board_price_id, 5_900, 200).unwrap())
            .unwrap();

        assert_eq!(purchase.status(), CommercialStatus::Priced);
        assert_eq!(purchase.item().price_per_sack(), Some(6_100));
        assert_eq!(purchase.item().board_price_id(), Some(board_price_id));
        assert_eq!(purchase.value(), Some(2_196_000));
    }

    #[test]
    fn a_priced_purchase_is_not_priced_again() {
        let mut purchase = purchase(1_000);
        purchase
            .price_by_contract(Uuid::now_v7(), 6_000, None)
            .unwrap();

        assert!(matches!(
            purchase.price_by_contract(Uuid::now_v7(), 6_000, None),
            Err(DomainError::Rule {
                code: "purchase_not_pending",
                ..
            })
        ));
    }

    #[test]
    fn a_purchase_is_not_in_the_future_and_has_a_quantity() {
        let tomorrow = today().checked_add_days(Days::new(1)).unwrap();
        for (quantity, purchased_on, field) in
            [(1, tomorrow, "purchased_on"), (0, today(), "quantity")]
        {
            match Purchase::new(PurchaseDraft {
                company_id: Uuid::now_v7(),
                producer_id: Uuid::now_v7(),
                product_id: Uuid::now_v7(),
                quantity,
                purchased_on,
                purchased_at: None,
                harvest_id: None,
            }) {
                Err(DomainError::Invalid { field: got, .. }) => assert_eq!(got, field),
                other => panic!("expected invalid {field}, got {other:?}"),
            }
        }
    }

    fn agreed(
        purchased_on: NaiveDate,
        purchased_at: DateTime<Utc>,
    ) -> Result<Purchase, DomainError> {
        Purchase::new(PurchaseDraft {
            company_id: Uuid::now_v7(),
            producer_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            quantity: 1_000,
            purchased_on,
            purchased_at: Some(purchased_at),
            harvest_id: None,
        })
    }

    fn refusal<T: std::fmt::Debug>(result: Result<T, DomainError>) -> String {
        match result {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "purchased_at");
                message
            }
            other => panic!("expected invalid purchased_at, got {other:?}"),
        }
    }

    #[test]
    fn the_moment_is_of_the_purchases_day_in_brasilia() {
        let day: NaiveDate = "2026-03-10".parse().unwrap();
        for inside in [
            "2026-03-10T00:00:00-03:00",
            "2026-03-10T23:30:00-03:00",
            "2026-03-10T23:59:59.999999999-03:00",
            "2026-03-11T02:30:00Z",
        ] {
            let purchase = agreed(day, inside.parse().unwrap()).unwrap();
            assert_eq!(purchase.purchased_on(), day, "{inside}");
            assert_eq!(date_of(purchase.purchased_at().unwrap()), day, "{inside}");
            assert_eq!(
                purchase.competence(),
                &Competence::of_purchase(day),
                "{inside}"
            );
        }
        for outside in [
            "2026-03-09T23:59:59-03:00",
            "2026-03-11T00:00:00-03:00",
            "2026-03-10T02:59:59Z",
        ] {
            assert_eq!(
                refusal(agreed(day, outside.parse().unwrap())),
                "A hora informada não é do dia da compra.",
                "{outside}"
            );
        }
    }

    #[test]
    fn the_moment_is_not_in_the_future_and_may_be_now() {
        let now = shared_kernel::now();
        let later = now + Duration::hours(30);

        let purchase = agreed(date_of(now), now).unwrap();
        assert_eq!(purchase.purchased_at(), Some(now));
        assert_eq!(
            refusal(agreed(date_of(later), later)),
            "A data e a hora da compra não podem estar no futuro."
        );
    }

    #[test]
    fn a_clock_up_to_five_minutes_ahead_is_saved_as_now() {
        let now: DateTime<Utc> = "2026-03-10T11:00:00-03:00".parse().unwrap();
        let day = date_of(now);
        let limit = now + Duration::minutes(5);

        for ahead in [now, now + Duration::seconds(40), limit] {
            assert_eq!(agreed_moment(ahead, day, now).unwrap(), now, "{ahead}");
        }
        let before = now - Duration::microseconds(1);
        assert_eq!(agreed_moment(before, day, now).unwrap(), before);
        for over in [
            limit + Duration::nanoseconds(1),
            limit + Duration::seconds(1),
        ] {
            assert_eq!(
                refusal(agreed_moment(over, day, now)),
                "A data e a hora da compra não podem estar no futuro.",
                "{over}"
            );
        }
        let saved = agreed(
            date_of(shared_kernel::now()),
            shared_kernel::now() + Duration::minutes(2),
        )
        .unwrap();
        assert!(saved.purchased_at().unwrap() <= shared_kernel::now());
    }

    #[test]
    fn a_clock_ahead_across_midnight_is_still_of_the_servers_day() {
        let now: DateTime<Utc> = "2026-03-10T23:59:50-03:00".parse().unwrap();
        let ahead: DateTime<Utc> = "2026-03-11T00:00:20-03:00".parse().unwrap();
        let today = date_of(now);
        let tomorrow = date_of(ahead);

        assert_eq!(agreed_moment(ahead, today, now).unwrap(), now);
        assert_eq!(
            refusal(agreed_moment(ahead, tomorrow, now)),
            "A hora informada não é do dia da compra."
        );
        let after = ahead + Duration::seconds(10);
        assert_eq!(agreed_moment(ahead, tomorrow, after).unwrap(), ahead);
        assert_eq!(agreed_moment(now, today, after).unwrap(), now);
    }

    #[test]
    fn without_a_moment_the_time_is_unknown() {
        assert_eq!(purchase(1_000).purchased_at(), None);
    }

    #[test]
    fn undoing_cancels_or_reverts_and_keeps_the_rejection_code() {
        let mut canceled = purchase(1_000);
        canceled.undo(false, Some("insufficient_stock"));
        let mut reverted = purchase(1_000);
        reverted.undo(true, None);

        assert_eq!(canceled.status(), CommercialStatus::Canceled);
        assert_eq!(canceled.rejection_code(), Some("insufficient_stock"));
        assert_eq!(reverted.status(), CommercialStatus::Reverted);
        assert!(reverted.is_undone());
    }

    fn tax(name: &str, rate: i32) -> WithholdingTax {
        use crate::enterprise::entities::withholding_tax::WithholdingTaxDraft;

        WithholdingTax::new(WithholdingTaxDraft {
            company_id: Uuid::now_v7(),
            name,
            rate: WithholdingRate::new(rate).unwrap(),
            withheld_by_default: true,
            active: true,
            payee_id: Uuid::now_v7(),
            due_day: 20,
            due_day_adjustment:
                crate::enterprise::value_objects::due_day_adjustment::DueDayAdjustment::default(),
        })
        .unwrap()
    }

    fn priced_at_60(sacks: i64) -> Purchase {
        let mut purchase = purchase(sacks * 60_000);
        purchase
            .price_by_contract(Uuid::now_v7(), 6_000, None)
            .unwrap();
        purchase
    }

    #[test]
    fn each_tax_is_withheld_on_the_gross_and_the_net_is_what_is_left() {
        let mut purchase = priced_at_60(500);
        purchase
            .withhold(&[tax("Funrural", 150), tax("Senar", 20)])
            .unwrap();

        let amounts: Vec<(&str, Option<i64>)> = purchase
            .withholdings()
            .iter()
            .map(|withholding| (withholding.name(), withholding.amount()))
            .collect();
        assert_eq!(
            amounts,
            [("Funrural", Some(45_000)), ("Senar", Some(6_000))]
        );
        assert_eq!(purchase.value(), Some(3_000_000));
        assert_eq!(purchase.withheld_value(), Some(51_000));
        assert_eq!(purchase.net_value(), Some(2_949_000));
    }

    #[test]
    fn an_unpriced_purchase_withholds_with_the_copied_rate_once_priced() {
        let mut purchase = purchase(500 * 60_000);
        let mut funrural = tax("Funrural", 163);
        purchase.withhold(std::slice::from_ref(&funrural)).unwrap();
        funrural.set_rate(WithholdingRate::new(150).unwrap());

        assert_eq!(purchase.withholdings()[0].amount(), None);
        assert_eq!(purchase.net_value(), None);
        purchase
            .price_by_contract(Uuid::now_v7(), 6_000, None)
            .unwrap();
        assert_eq!(purchase.withholdings()[0].rate().hundredths(), 163);
        assert_eq!(purchase.withholdings()[0].amount(), Some(48_900));
        assert_eq!(purchase.net_value(), Some(2_951_100));
    }

    #[test]
    fn rates_reaching_100_percent_or_a_tax_named_twice_are_invalid() {
        let funrural = tax("Funrural", 163);
        for taxes in [
            vec![tax("A", 5_000), tax("B", 5_000)],
            vec![funrural.clone(), funrural],
        ] {
            assert!(matches!(
                priced_at_60(1).withhold(&taxes),
                Err(DomainError::Invalid {
                    field: "withholding_tax_ids",
                    ..
                })
            ));
        }
        assert!(
            priced_at_60(1)
                .withhold(&[tax("A", 5_000), tax("B", 4_999)])
                .is_ok()
        );
    }

    #[test]
    fn a_tax_already_on_the_purchase_keeps_its_copy_and_a_new_one_copies_the_current_values() {
        let mut funrural = tax("Funrural", 163);
        let mut senar = tax("Senar", 20);
        let mut purchase = priced_at_60(500);
        purchase.withhold(std::slice::from_ref(&funrural)).unwrap();
        funrural.set_rate(WithholdingRate::new(150).unwrap());
        funrural.rename("Funrural PF").unwrap();
        senar.set_rate(WithholdingRate::new(25).unwrap());

        purchase.withhold(&[funrural, senar]).unwrap();

        let copies: Vec<(&str, i32, Option<i64>)> = purchase
            .withholdings()
            .iter()
            .map(|withholding| {
                (
                    withholding.name(),
                    withholding.rate().hundredths(),
                    withholding.amount(),
                )
            })
            .collect();
        assert_eq!(
            copies,
            [("Funrural", 163, Some(48_900)), ("Senar", 25, Some(7_500))]
        );
    }

    #[test]
    fn an_inactive_tax_is_refused_unless_the_purchase_already_withholds_it() {
        let mut funrural = tax("Funrural", 163);
        let mut purchase = priced_at_60(500);
        purchase.withhold(std::slice::from_ref(&funrural)).unwrap();
        funrural.set_active(false);
        let mut senar = tax("Senar", 20);
        senar.set_active(false);

        purchase.withhold(std::slice::from_ref(&funrural)).unwrap();
        assert_eq!(purchase.withholdings().len(), 1);
        assert!(matches!(
            purchase.withhold(&[funrural.clone(), senar]),
            Err(DomainError::Rule {
                code: "withholding_tax_inactive",
                ..
            })
        ));
        assert!(matches!(
            priced_at_60(1).withhold(&[funrural]),
            Err(DomainError::Rule {
                code: "withholding_tax_inactive",
                ..
            })
        ));
    }

    #[test]
    fn a_tax_left_out_of_the_new_set_leaves_the_purchase_and_is_not_kept_as_canceled() {
        let funrural = tax("Funrural", 163);
        let senar = tax("Senar", 20);
        let mut purchase = priced_at_60(500);
        purchase
            .withhold(&[funrural.clone(), senar.clone()])
            .unwrap();
        assert_eq!(purchase.withheld_value(), Some(54_900));

        purchase.withhold(std::slice::from_ref(&senar)).unwrap();

        let left: Vec<(&str, WithholdingStatus)> = purchase
            .withholdings()
            .iter()
            .map(|withholding| (withholding.name(), withholding.status()))
            .collect();
        assert_eq!(left, [("Senar", WithholdingStatus::Withheld)]);
        assert_eq!(purchase.withheld_value(), Some(6_000));
        assert_eq!(purchase.net_value(), Some(2_994_000));
        purchase.withhold(&[]).unwrap();
        assert!(purchase.withholdings().is_empty());
        assert_eq!(purchase.withheld_value(), Some(0));
        assert_eq!(purchase.net_value(), Some(3_000_000));
    }

    #[test]
    fn a_stored_withholding_has_a_name_and_no_negative_amount() {
        let rate = WithholdingRate::new(163).unwrap();

        assert!(
            PurchaseWithholding::restore(
                Uuid::now_v7(),
                "Funrural",
                rate,
                Some(0),
                WithholdingStatus::Withheld
            )
            .is_ok()
        );
        assert!(matches!(
            PurchaseWithholding::restore(
                Uuid::now_v7(),
                "Funrural",
                rate,
                Some(-1),
                WithholdingStatus::Withheld
            ),
            Err(DomainError::Invalid {
                field: "withholdings",
                ..
            })
        ));
        assert!(matches!(
            PurchaseWithholding::restore(
                Uuid::now_v7(),
                "  ",
                rate,
                None,
                WithholdingStatus::Withheld
            ),
            Err(DomainError::Invalid { field: "name", .. })
        ));
    }

    #[test]
    fn amounts_rounded_up_to_the_gross_or_beyond_are_refused() {
        for (grams, rates) in [(30, vec![5_000, 4_999]), (50, vec![3_000, 3_000, 3_000])] {
            let taxes: Vec<WithholdingTax> = rates.iter().map(|rate| tax("T", *rate)).collect();
            let mut priced = purchase(grams);
            priced
                .price_by_contract(Uuid::now_v7(), 6_000, None)
                .unwrap();
            let mut pending = purchase(grams);
            pending.withhold(&taxes).unwrap();

            for result in [
                priced.withhold(&taxes),
                pending.price_by_contract(Uuid::now_v7(), 6_000, None),
            ] {
                match result {
                    Err(DomainError::Invalid { field, message }) => {
                        assert_eq!(field, "withholding_tax_ids");
                        assert_eq!(
                            message,
                            "Os impostos retidos não podem somar o valor total da compra."
                        );
                    }
                    other => panic!("expected invalid withholding_tax_ids, got {other:?}"),
                }
            }
        }
    }

    #[test]
    fn a_purchase_worth_nothing_keeps_its_zero_withholdings() {
        let mut purchase = purchase(1);
        purchase.withhold(&[tax("Funrural", 163)]).unwrap();
        purchase
            .price_by_contract(Uuid::now_v7(), 6_000, None)
            .unwrap();

        assert_eq!(purchase.value(), Some(0));
        assert_eq!(purchase.withheld_value(), Some(0));
    }

    #[test]
    fn an_undone_purchase_takes_no_taxes() {
        let mut purchase = priced_at_60(1);
        purchase.undo(false, None);

        assert!(matches!(
            purchase.withhold(&[]),
            Err(DomainError::Rule {
                code: "purchase_not_pending",
                ..
            })
        ));
    }

    #[test]
    fn without_the_producers_note_the_taxes_leave_and_none_enters() {
        let funrural = tax("Funrural", 163);
        let mut purchase = priced_at_60(100);
        purchase.withhold(std::slice::from_ref(&funrural)).unwrap();
        assert_eq!(purchase.net_value(), Some(590_220));

        purchase.answer_note(ProducerNote::WithoutNote).unwrap();

        assert!(purchase.withholdings().is_empty());
        assert_eq!(purchase.net_value(), Some(600_000));
        assert!(matches!(
            purchase.withhold(std::slice::from_ref(&funrural)),
            Err(DomainError::Invalid {
                field: "withholding_tax_ids",
                ..
            })
        ));
        purchase.withhold(&[]).unwrap();
        purchase.answer_note(ProducerNote::WithNote).unwrap();
        purchase.withhold(&[funrural]).unwrap();
        assert_eq!(purchase.net_value(), Some(590_220));
    }

    #[test]
    fn an_undone_purchase_takes_no_answer_about_the_note() {
        let mut purchase = priced_at_60(1);
        purchase.undo(false, None);

        assert!(matches!(
            purchase.answer_note(ProducerNote::WithNote),
            Err(DomainError::Rule {
                code: "purchase_not_pending",
                ..
            })
        ));
        assert_eq!(purchase.producer_note(), None);
    }

    #[test]
    fn canceling_marks_each_withholding_canceled_or_reverted() {
        let funrural = tax("Funrural", 163);
        let senar = tax("Senar", 20);
        let mut purchase = priced_at_60(500);
        purchase.withhold(&[funrural.clone(), senar]).unwrap();

        purchase.undo(false, None);
        purchase.cancel_withholdings(&[funrural.id()]);

        let statuses: Vec<WithholdingStatus> = purchase
            .withholdings()
            .iter()
            .map(PurchaseWithholding::status)
            .collect();
        assert_eq!(
            statuses,
            [WithholdingStatus::Reverted, WithholdingStatus::Canceled]
        );
        assert_eq!(purchase.withheld_value(), Some(54_900));
    }

    #[test]
    fn what_leaves_a_guide_leaves_the_amount_and_its_part_and_never_comes_back_by_itself() {
        let funrural = tax("Funrural", 163);
        let mut purchase = priced_at_60(500);
        purchase.withhold(std::slice::from_ref(&funrural)).unwrap();
        let [second, third] = [(); 2].map(|()| Uuid::now_v7());
        purchase.put_part_on_guide(second, 3_260);
        purchase.put_part_on_guide(third, 1_000);
        let split = purchase.withholdings()[0].clone();
        assert_eq!(
            split.by_guide(),
            [(None, 44_640), (Some(second), 3_260), (Some(third), 1_000)]
        );

        assert_eq!(
            split
                .less(&[(Some(third), 1_000), (Some(second), 260)])
                .by_guide(),
            [(None, 44_640), (Some(second), 3_000)]
        );
        let kept = split.less(&[(None, 44_640), (Some(third), 1_000)]);
        assert_eq!(kept.by_guide(), [(Some(second), 3_260)]);
        purchase.withhold(&[]).unwrap();
        purchase.keep_reverted(&kept);
        purchase.withhold(&[tax("Senar", 20)]).unwrap();
        assert_eq!(purchase.withholdings()[0], {
            let mut reverted = kept.clone();
            reverted.status = WithholdingStatus::Reverted;
            reverted
        });

        purchase.withhold(&[funrural]).unwrap();
        assert_eq!(
            purchase.withholdings()[0].by_guide(),
            [(None, 45_640), (Some(second), 3_260)]
        );
    }

    #[test]
    fn a_tax_kept_as_reverted_stays_through_the_changes_and_never_counts_in_the_net() {
        let funrural = tax("Funrural", 163);
        let senar = tax("Senar", 20);
        let mut purchase = priced_at_60(500);
        purchase.withhold(std::slice::from_ref(&funrural)).unwrap();
        let taken_off = purchase.withholdings()[0].clone();
        purchase.withhold(&[]).unwrap();

        purchase.keep_reverted(&taken_off);
        purchase.withhold(&[senar]).unwrap();

        let rows: Vec<_> = purchase
            .withholdings()
            .iter()
            .map(|withholding| (withholding.name(), withholding.status()))
            .collect();
        assert_eq!(
            rows,
            [
                ("Funrural", WithholdingStatus::Reverted),
                ("Senar", WithholdingStatus::Withheld)
            ]
        );
        assert_eq!(purchase.withheld_value(), Some(6_000));

        purchase.answer_note(ProducerNote::WithoutNote).unwrap();
        assert_eq!(purchase.withholdings().len(), 1);
        assert_eq!(purchase.net_value(), Some(3_000_000));

        purchase.answer_note(ProducerNote::WithNote).unwrap();
        purchase.withhold(&[funrural]).unwrap();
        assert_eq!(
            purchase.withholdings()[0].status(),
            WithholdingStatus::Withheld
        );
        assert_eq!(purchase.withheld_value(), Some(48_900));
    }

    #[test]
    fn a_negative_premium_is_invalid() {
        assert!(matches!(
            SpotPrice::new(Uuid::now_v7(), 5_900, -1),
            Err(DomainError::Invalid {
                field: "premium",
                ..
            })
        ));
    }

    #[test]
    fn a_new_purchase_counts_in_its_purchase_month() {
        use crate::enterprise::value_objects::competence::CompetenceSource;

        let purchase = purchase(1_000);

        assert_eq!(purchase.competence().month(), "2026-03-01".parse().unwrap());
        assert_eq!(
            purchase.competence().source(),
            CompetenceSource::PurchasedOn
        );
        assert_eq!(purchase.competence().pending(), None);
    }

    #[test]
    fn canceling_the_withholdings_clears_a_pending_competence() {
        use crate::enterprise::value_objects::competence::{CompetenceSource, Resolution};

        let mut purchase = priced_at_60(10);
        purchase.withhold(&[tax("Funrural", 163)]).unwrap();
        let resolution = Resolution {
            month: "2026-04-01".parse().unwrap(),
            source: CompetenceSource::AccessKey,
            warnings: vec![],
            ignored: vec![],
        };
        let held = purchase
            .competence()
            .held(resolution.month, PendingReason::HeldLeavingSettled);
        purchase.set_competence(held);

        purchase.cancel_withholdings(&[]);

        assert_eq!(purchase.competence().pending(), None);
        assert_eq!(purchase.competence().month(), "2026-03-01".parse().unwrap());
    }
}
