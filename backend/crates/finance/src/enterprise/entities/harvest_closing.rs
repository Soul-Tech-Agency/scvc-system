use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::calendar::{date_of, format_date};
use crate::enterprise::value_objects::closing_status::ClosingStatus;
use crate::enterprise::value_objects::harvest_position::HarvestPosition;
use crate::enterprise::value_objects::money::value_of;
use crate::enterprise::value_objects::owner_group::OwnerGroup;
use crate::enterprise::value_objects::surplus_status::SurplusStatus;

const REASON_MIN: usize = 10;
const REASON_MAX: usize = 10_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClosingFigures {
    pub bought: i64,
    pub bought_unpriced: i64,
    pub average_purchase_price: Option<i64>,
    pub sold: i64,
    pub sold_unpriced: i64,
    pub average_sale_price: Option<i64>,
    pub gain_per_sack: Option<i64>,
    pub gross_result: Option<i64>,
    pub to_deliver: i64,
    pub to_receive: i64,
    pub company_stock: i64,
    pub uncovered: i64,
}

impl ClosingFigures {
    pub fn of(position: &HarvestPosition) -> Result<Self, DomainError> {
        Ok(Self {
            bought: position.bought.quantity(),
            bought_unpriced: position.bought.unpriced(),
            average_purchase_price: position.bought.average_price(),
            sold: position.sold.quantity(),
            sold_unpriced: position.sold.unpriced(),
            average_sale_price: position.sold.average_price(),
            gain_per_sack: position.gain_per_sack(),
            gross_result: position.gross_result(),
            to_deliver: position.to_deliver,
            to_receive: position.to_receive,
            company_stock: position.company_stock,
            uncovered: position.uncovered()?,
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClosingSurplus {
    pub quantity: i64,
    pub price_per_sack: Option<i64>,
    pub value: i64,
    pub status: Option<SurplusStatus>,
    pub movement_id: Option<Uuid>,
    pub rejection_code: Option<String>,
}

impl ClosingSurplus {
    pub fn quantity_of(tickets_quantity: i64, company_stock: i64) -> i64 {
        tickets_quantity.saturating_sub(company_stock.max(0)).max(0)
    }

    pub fn new(quantity: i64, price_per_sack: Option<i64>) -> Result<Self, DomainError> {
        if quantity <= 0 {
            return Ok(Self::default());
        }
        let price =
            price_per_sack
                .filter(|price| *price > 0)
                .ok_or_else(|| DomainError::Invalid {
                    field: "surplus_price_per_sack",
                    message: "Informe o preço por saca da sobra, maior que zero.".to_string(),
                })?;
        Ok(Self {
            quantity,
            price_per_sack: Some(price),
            value: value_of(quantity, price)?,
            status: Some(SurplusStatus::Requested),
            movement_id: None,
            rejection_code: None,
        })
    }

    pub fn known_value(&self) -> Option<i64> {
        (self.quantity == 0 || self.price_per_sack.is_some()).then_some(self.value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosingProduct {
    pub product_id: Uuid,
    pub figures: ClosingFigures,
    pub carried_surplus_quantity: i64,
    pub carried_surplus_value: i64,
    pub surplus: ClosingSurplus,
    /// Grams of the included refused loads beyond the company's stock, only for a grain without
    /// sobra.
    pub missing_quantity: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosingOwner {
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub quantity: i64,
    pub group: OwnerGroup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusedLoad {
    /// Beyond the stock: its entry is not recorded yet.
    LacksEntry,
    /// Unticked by the owner.
    LeftOut,
}

impl RefusedLoad {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LacksEntry => "lacks_entry",
            Self::LeftOut => "left_out",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosingTicket {
    pub ticket_id: Uuid,
    pub product_id: Uuid,
    pub quantity: i64,
    pub second_weighing_at: DateTime<Utc>,
    pub customer_id: Option<Uuid>,
    /// Why the load stayed refused, only for a grain without sobra; `None` when posted again.
    pub refused: Option<RefusedLoad>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarvestClosing {
    id: Uuid,
    company_id: Uuid,
    harvest_id: Uuid,
    closed_at: DateTime<Utc>,
    closed_by: Uuid,
    partial: bool,
    reopened_at: Option<DateTime<Utc>>,
    reopened_by: Option<Uuid>,
    reopen_reason: Option<String>,
    products: Vec<ClosingProduct>,
    owners: Vec<ClosingOwner>,
    tickets: Vec<ClosingTicket>,
    version: i64,
}

pub struct HarvestClosingDraft {
    pub company_id: Uuid,
    pub harvest_id: Uuid,
    pub closed_at: DateTime<Utc>,
    pub closed_by: Uuid,
    pub products: Vec<ClosingProduct>,
    pub owners: Vec<ClosingOwner>,
    pub tickets: Vec<ClosingTicket>,
}

pub struct HarvestClosingRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub harvest_id: Uuid,
    pub closed_at: DateTime<Utc>,
    pub closed_by: Uuid,
    pub partial: bool,
    pub reopened_at: Option<DateTime<Utc>>,
    pub reopened_by: Option<Uuid>,
    pub reopen_reason: Option<String>,
    pub products: Vec<ClosingProduct>,
    pub owners: Vec<ClosingOwner>,
    pub tickets: Vec<ClosingTicket>,
    pub version: i64,
}

pub enum SurplusAnswer<'a> {
    Recorded(&'a [(Uuid, Uuid)]),
    Rejected(&'a str),
}

fn rule(code: &'static str, message: String) -> DomainError {
    DomainError::Rule { code, message }
}

impl HarvestClosing {
    pub fn new(draft: HarvestClosingDraft) -> Self {
        let partial = draft.products.iter().any(|product| {
            product.figures.bought_unpriced > 0 || product.figures.sold_unpriced > 0
        });
        Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            harvest_id: draft.harvest_id,
            closed_at: draft.closed_at,
            closed_by: draft.closed_by,
            partial,
            reopened_at: None,
            reopened_by: None,
            reopen_reason: None,
            products: draft.products,
            owners: draft.owners,
            tickets: draft.tickets,
            version: 0,
        }
    }

    pub fn restore(record: HarvestClosingRecord) -> Self {
        Self {
            id: record.id,
            company_id: record.company_id,
            harvest_id: record.harvest_id,
            closed_at: record.closed_at,
            closed_by: record.closed_by,
            partial: record.partial,
            reopened_at: record.reopened_at,
            reopened_by: record.reopened_by,
            reopen_reason: record.reopen_reason,
            products: record.products,
            owners: record.owners,
            tickets: record.tickets,
            version: record.version,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn harvest_id(&self) -> Uuid {
        self.harvest_id
    }

    pub fn closed_at(&self) -> DateTime<Utc> {
        self.closed_at
    }

    pub fn closed_by(&self) -> Uuid {
        self.closed_by
    }

    pub fn partial(&self) -> bool {
        self.partial
    }

    pub fn reopened_at(&self) -> Option<DateTime<Utc>> {
        self.reopened_at
    }

    pub fn reopened_by(&self) -> Option<Uuid> {
        self.reopened_by
    }

    pub fn reopen_reason(&self) -> Option<&str> {
        self.reopen_reason.as_deref()
    }

    pub fn products(&self) -> &[ClosingProduct] {
        &self.products
    }

    pub fn owners(&self) -> &[ClosingOwner] {
        &self.owners
    }

    pub fn tickets(&self) -> &[ClosingTicket] {
        &self.tickets
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    #[cfg(test)]
    pub fn next_version(mut self) -> Self {
        self.version += 1;
        self
    }

    pub fn status(&self) -> ClosingStatus {
        if self.reopened_at.is_some() {
            ClosingStatus::Reopened
        } else {
            ClosingStatus::Closed
        }
    }

    pub fn total_result(&self) -> Option<i64> {
        self.products.iter().try_fold(0_i64, |total, product| {
            total
                .checked_add(product.figures.gross_result.unwrap_or(0))?
                .checked_add(product.carried_surplus_value)?
                .checked_add(product.surplus.known_value()?)
        })
    }

    pub fn surplus_status(&self, status: SurplusStatus) -> bool {
        self.products
            .iter()
            .any(|product| product.surplus.status == Some(status))
    }

    pub fn reopen(&mut self, by: Uuid, reason: &str, at: DateTime<Utc>) -> Result<(), DomainError> {
        if let Some(reopened_at) = self.reopened_at {
            return Err(rule(
                "harvest_closing_reopened",
                format!(
                    "Este fechamento já foi reaberto em {}.",
                    format_date(date_of(reopened_at))
                ),
            ));
        }
        if self.surplus_status(SurplusStatus::Requested) {
            return Err(rule(
                "harvest_closing_surplus_pending",
                "O estoque ainda está lançando a sobra deste fechamento. Tente de novo em instantes."
                    .to_string(),
            ));
        }
        let reason = reason.trim();
        let length = reason.chars().count();
        if length > REASON_MAX {
            return Err(DomainError::Invalid {
                field: "reason",
                message: "O motivo é longo demais. Resuma o texto.".to_string(),
            });
        }
        if length < REASON_MIN
            || reason
                .chars()
                .any(|char| char.is_control() && char != '\n' && char != '\r')
        {
            return Err(DomainError::Invalid {
                field: "reason",
                message: "Informe o motivo da reabertura, com pelo menos 10 caracteres."
                    .to_string(),
            });
        }
        self.reopened_at = Some(at);
        self.reopened_by = Some(by);
        self.reopen_reason = Some(reason.to_string());
        Ok(())
    }

    pub fn apply_surplus(&mut self, answer: SurplusAnswer<'_>) -> bool {
        let mut changed = false;
        for product in &mut self.products {
            if product.surplus.status != Some(SurplusStatus::Requested) {
                continue;
            }
            changed = true;
            match answer {
                SurplusAnswer::Recorded(movements) => {
                    product.surplus.status = Some(SurplusStatus::Recorded);
                    product.surplus.movement_id = movements
                        .iter()
                        .find(|(product_id, _)| *product_id == product.product_id)
                        .map(|(_, movement_id)| *movement_id);
                }
                SurplusAnswer::Rejected(code) => {
                    product.surplus.status = Some(SurplusStatus::Rejected);
                    product.surplus.rejection_code = Some(code.to_string());
                }
            }
        }
        changed
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use chrono::TimeZone;

    use super::*;

    const SACK: i64 = 60_000;

    pub fn product(gross_result: Option<i64>, surplus: ClosingSurplus) -> ClosingProduct {
        ClosingProduct {
            product_id: Uuid::now_v7(),
            figures: ClosingFigures {
                gross_result,
                ..ClosingFigures::default()
            },
            carried_surplus_quantity: 0,
            carried_surplus_value: 0,
            surplus,
            missing_quantity: None,
        }
    }

    pub fn closing(products: Vec<ClosingProduct>) -> HarvestClosing {
        HarvestClosing::new(HarvestClosingDraft {
            company_id: Uuid::now_v7(),
            harvest_id: Uuid::now_v7(),
            closed_at: Utc.with_ymd_and_hms(2026, 4, 30, 15, 0, 0).unwrap(),
            closed_by: Uuid::now_v7(),
            products,
            owners: Vec::new(),
            tickets: Vec::new(),
        })
    }

    fn may_15() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 5, 15, 14, 0, 0).unwrap()
    }

    #[test]
    fn the_sobra_is_what_the_tickets_take_beyond_the_company_balance() {
        assert_eq!(ClosingSurplus::quantity_of(20_799_000, 0), 20_799_000);
        assert_eq!(
            ClosingSurplus::quantity_of(20_799_000, 6_000_000),
            14_799_000
        );
        assert_eq!(ClosingSurplus::quantity_of(5_000_000, 6_000_000), 0);
        assert_eq!(ClosingSurplus::quantity_of(0, 0), 0);
        assert_eq!(
            ClosingSurplus::quantity_of(20_799_000, -6_000_000),
            20_799_000,
            "the company's negative stays in the stock, out of the sobra"
        );
        assert_eq!(ClosingSurplus::quantity_of(0, -6_000_000), 0);
    }

    #[test]
    fn the_sobra_is_valued_at_its_price_per_sack() {
        let surplus = ClosingSurplus::new(20_799_000, Some(12_000)).unwrap();

        assert_eq!(surplus.value, 4_159_800);
        assert_eq!(surplus.status, Some(SurplusStatus::Requested));
        assert_eq!(surplus.quantity * 100 / SACK, 34_665);
    }

    #[test]
    fn a_sobra_needs_a_price_above_zero_and_none_needs_no_price() {
        for price in [None, Some(0), Some(-1)] {
            assert!(matches!(
                ClosingSurplus::new(SACK, price),
                Err(DomainError::Invalid {
                    field: "surplus_price_per_sack",
                    ..
                })
            ));
        }
        assert_eq!(
            ClosingSurplus::new(0, None).unwrap(),
            ClosingSurplus::default()
        );
        assert_eq!(
            ClosingSurplus::new(0, Some(12_000)).unwrap().price_per_sack,
            None
        );
    }

    #[test]
    fn the_total_adds_the_results_and_the_sobras_over_the_parts_that_exist() {
        let mut first = product(
            Some(1_900_000),
            ClosingSurplus::new(20_799_000, Some(12_000)).unwrap(),
        );
        first.carried_surplus_value = 100;
        let second = product(None, ClosingSurplus::default());

        assert_eq!(closing(vec![first, second]).total_result(), Some(6_059_900));
        assert_eq!(closing(Vec::new()).total_result(), Some(0));
        assert_eq!(
            closing(vec![
                product(Some(i64::MAX), ClosingSurplus::default()),
                product(Some(1), ClosingSurplus::default())
            ])
            .total_result(),
            None
        );
    }

    #[test]
    fn a_sobra_without_a_price_has_no_value_and_leaves_no_total() {
        let unpriced = ClosingSurplus {
            quantity: 20_799_000,
            ..ClosingSurplus::default()
        };
        let priced = ClosingSurplus::new(20_799_000, Some(12_000)).unwrap();

        assert_eq!(unpriced.known_value(), None);
        assert_eq!(priced.known_value(), Some(4_159_800));
        assert_eq!(ClosingSurplus::default().known_value(), Some(0));
        let products = vec![product(Some(1_900_000), priced), product(None, unpriced)];
        assert_eq!(closing(products).total_result(), None);
    }

    #[test]
    fn unpriced_sacks_make_the_closing_partial() {
        let mut unpriced = product(None, ClosingSurplus::default());
        unpriced.figures.sold_unpriced = 300 * SACK;

        assert!(closing(vec![unpriced]).partial());
        assert!(!closing(vec![product(Some(1), ClosingSurplus::default())]).partial());
    }

    #[test]
    fn reopening_keeps_the_reason_and_marks_the_closing_reopened() {
        let mut closed = closing(vec![product(Some(1), ClosingSurplus::default())]);
        let by = Uuid::now_v7();

        closed
            .reopen(
                by,
                "  Compra de 200 sc registrada depois do fechamento \n",
                may_15(),
            )
            .unwrap();

        assert_eq!(closed.status(), ClosingStatus::Reopened);
        assert_eq!(closed.reopened_by(), Some(by));
        assert_eq!(closed.reopened_at(), Some(may_15()));
        assert_eq!(
            closed.reopen_reason(),
            Some("Compra de 200 sc registrada depois do fechamento")
        );
    }

    #[test]
    fn a_reason_needs_ten_to_five_hundred_characters_and_may_break_lines() {
        let mut closed = closing(Vec::new());
        for reason in ["ab", "  Oito car ", &"a".repeat(10_001), "abc\u{0}"] {
            assert!(matches!(
                closed.reopen(Uuid::now_v7(), reason, may_15()),
                Err(DomainError::Invalid {
                    field: "reason",
                    ..
                })
            ));
        }
        assert_eq!(closed.status(), ClosingStatus::Closed);
        closed
            .reopen(
                Uuid::now_v7(),
                &format!("a\nb{}", "c".repeat(497)),
                may_15(),
            )
            .unwrap();
    }

    #[test]
    fn a_reopened_closing_cannot_reopen_again() {
        let mut closed = closing(Vec::new());
        closed
            .reopen(Uuid::now_v7(), "Compra lançada depois", may_15())
            .unwrap();

        match closed.reopen(Uuid::now_v7(), "Outro motivo", may_15()) {
            Err(DomainError::Rule { code, message }) => {
                assert_eq!(code, "harvest_closing_reopened");
                assert_eq!(message, "Este fechamento já foi reaberto em 15/05/2026.");
            }
            other => panic!("expected harvest_closing_reopened, got {other:?}"),
        }
    }

    #[test]
    fn a_sobra_waiting_for_the_stock_blocks_the_reopening() {
        let mut closed = closing(vec![product(
            Some(1),
            ClosingSurplus::new(SACK, Some(12_000)).unwrap(),
        )]);

        assert!(matches!(
            closed.reopen(Uuid::now_v7(), "Motivo", may_15()),
            Err(DomainError::Rule {
                code: "harvest_closing_surplus_pending",
                ..
            })
        ));
        assert!(closed.apply_surplus(SurplusAnswer::Rejected("product_not_found")));
        closed
            .reopen(Uuid::now_v7(), "Compra lançada depois", may_15())
            .unwrap();
    }

    #[test]
    fn the_stock_answer_records_each_requested_sobra_with_its_movement() {
        let requested = product(None, ClosingSurplus::new(SACK, Some(12_000)).unwrap());
        let product_id = requested.product_id;
        let mut closed = closing(vec![requested, product(None, ClosingSurplus::default())]);
        let movement_id = Uuid::now_v7();

        assert!(closed.apply_surplus(SurplusAnswer::Recorded(&[(product_id, movement_id)])));

        assert_eq!(
            closed.products()[0].surplus.status,
            Some(SurplusStatus::Recorded)
        );
        assert_eq!(closed.products()[0].surplus.movement_id, Some(movement_id));
        assert_eq!(closed.products()[1].surplus.status, None);
        assert!(!closed.apply_surplus(SurplusAnswer::Rejected("invalid")));
        assert_eq!(
            closed.products()[0].surplus.status,
            Some(SurplusStatus::Recorded)
        );
    }

    #[test]
    fn a_refused_sobra_keeps_the_code() {
        let mut closed = closing(vec![product(
            None,
            ClosingSurplus::new(SACK, Some(12_000)).unwrap(),
        )]);

        assert!(closed.apply_surplus(SurplusAnswer::Rejected("harvest_not_found")));

        let surplus = &closed.products()[0].surplus;
        assert_eq!(surplus.status, Some(SurplusStatus::Rejected));
        assert_eq!(surplus.rejection_code.as_deref(), Some("harvest_not_found"));
        assert_eq!(surplus.movement_id, None);
    }
}
