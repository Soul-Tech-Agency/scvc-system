use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::brokerage::Brokerage;
use crate::enterprise::entities::commission_reversal::CommissionReversal;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::commission_rate::CommissionRate;
use crate::enterprise::value_objects::commission_status::CommissionStatus;
use crate::enterprise::value_objects::reversal_cause::ReversalCause;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Delivery {
    pub origin: CommissionOrigin,
    pub date: NaiveDate,
    pub quantity: i64,
    pub gross: Option<i64>,
    /// The taxes withheld from the gross: a purchase's; 0 for the others.
    pub withheld: i64,
    /// The other origin the same delivery's commission may be under (ADR 0037 R2 moves no row).
    pub alternate: Option<CommissionOrigin>,
    /// The sale's ticket or, without one, the sale itself: the same load, undone, may come back
    /// under another origin. A purchase registered again is another one.
    pub load: Option<Uuid>,
}

/// What became of the load a commission is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommissionLoad {
    /// The same as [`Delivery::load`], or the purchase.
    pub id: Uuid,
    /// Whether it was undone or left the contract. One whose commission a "Não cobrar" took back
    /// was not.
    pub undone: bool,
    /// When. `None` for a purchase undone by a version that removed its bill instead of reversing it.
    pub undone_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commission {
    id: Uuid,
    company_id: Uuid,
    brokerage_id: Uuid,
    origin: CommissionOrigin,
    earned_on: NaiveDate,
    rate: CommissionRate,
    value: Option<i64>,
    status: CommissionStatus,
    created_at: DateTime<Utc>,
}

pub struct CommissionRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub brokerage_id: Uuid,
    pub origin: CommissionOrigin,
    pub earned_on: NaiveDate,
    pub rate: CommissionRate,
    pub value: Option<i64>,
    pub status: CommissionStatus,
    pub created_at: DateTime<Utc>,
}

fn corrupt(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "commission",
        message: message.to_string(),
    }
}

fn status_of(value: Option<i64>) -> CommissionStatus {
    match value {
        Some(_) => CommissionStatus::Earned,
        None => CommissionStatus::Pending,
    }
}

impl Commission {
    #[cfg(test)]
    pub fn on_delivery(
        brokerage: &Brokerage,
        delivery: &Delivery,
    ) -> Result<Option<Self>, DomainError> {
        Self::by_rate(brokerage, brokerage.rate(), delivery)
    }

    /// The brokerage's commission on a load, by another one's rate when it was passed on from there.
    pub fn by_rate(
        brokerage: &Brokerage,
        rate: CommissionRate,
        delivery: &Delivery,
    ) -> Result<Option<Self>, DomainError> {
        if rate.is_fixed() || delivery.origin == CommissionOrigin::Fixed {
            return Ok(None);
        }
        let value = rate.delivery_value(delivery.quantity, delivery.gross)?;
        Ok(Some(Self {
            id: Uuid::now_v7(),
            company_id: brokerage.company_id(),
            brokerage_id: brokerage.id(),
            origin: delivery.origin,
            earned_on: delivery.date,
            rate,
            value,
            status: status_of(value),
            created_at: Utc::now(),
        }))
    }

    pub fn fixed(brokerage: &Brokerage) -> Option<Self> {
        match brokerage.rate() {
            CommissionRate::Fixed(amount) => Some(Self::passed_on(brokerage, amount)),
            _ => None,
        }
    }

    /// One amount of the brokerage's that no delivery earns, whatever its rate: what the broker
    /// before still had to receive and was passed on.
    pub fn passed_on(brokerage: &Brokerage, amount: i64) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id: brokerage.company_id(),
            brokerage_id: brokerage.id(),
            origin: CommissionOrigin::Fixed,
            earned_on: brokerage.started_on(),
            rate: CommissionRate::Fixed(amount),
            value: Some(amount),
            status: CommissionStatus::Earned,
            created_at: Utc::now(),
        }
    }

    pub fn restore(record: CommissionRecord) -> Result<Self, DomainError> {
        if record.value.is_some_and(|value| value < 0) {
            return Err(corrupt("O valor da comissão não pode ser negativo."));
        }
        let valued = match record.status {
            CommissionStatus::Pending => record.value.is_none(),
            CommissionStatus::Earned | CommissionStatus::Reverted | CommissionStatus::Reversed => {
                record.value.is_some()
            }
            CommissionStatus::Canceled => true,
        };
        if !valued || (record.origin == CommissionOrigin::Fixed) != record.rate.is_fixed() {
            return Err(corrupt("Comissão inconsistente."));
        }
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            brokerage_id: record.brokerage_id,
            origin: record.origin,
            earned_on: record.earned_on,
            rate: record.rate,
            value: record.value,
            status: record.status,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn brokerage_id(&self) -> Uuid {
        self.brokerage_id
    }

    pub fn origin(&self) -> CommissionOrigin {
        self.origin
    }

    pub fn earned_on(&self) -> NaiveDate {
        self.earned_on
    }

    pub fn rate(&self) -> CommissionRate {
        self.rate
    }

    pub fn value(&self) -> Option<i64> {
        self.value
    }

    pub fn status(&self) -> CommissionStatus {
        self.status
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn counted(&self) -> i64 {
        if self.status.counts() {
            self.value.unwrap_or(0)
        } else {
            0
        }
    }

    pub fn is_pending(&self) -> bool {
        self.status == CommissionStatus::Pending
    }

    pub fn price(&mut self, gross: i64) -> Result<(), DomainError> {
        if !self.is_pending() {
            return Ok(());
        }
        let value = self.rate.delivery_value(0, Some(gross))?;
        self.value = value;
        self.status = status_of(value);
        Ok(())
    }

    pub fn revalue(
        &mut self,
        rate: CommissionRate,
        delivery: &Delivery,
    ) -> Result<(), DomainError> {
        if !self.status.is_active() || rate.is_fixed() != self.rate.is_fixed() {
            return Ok(());
        }
        let value = match rate {
            CommissionRate::Fixed(amount) => Some(amount),
            rate => rate.delivery_value(delivery.quantity, delivery.gross)?,
        };
        self.rate = rate;
        self.value = value;
        if self.status != CommissionStatus::Reverted || value.is_none() {
            self.status = status_of(value);
        }
        Ok(())
    }

    pub fn cancel(&mut self) {
        if self.status != CommissionStatus::Reversed {
            self.status = CommissionStatus::Canceled;
        }
    }

    /// Leaves its broker only `amount` of it, when he leaves the contract; nothing cancels it, and
    /// its value says so in case its load is undone and comes back. Answers whether it changed.
    pub fn keep(&mut self, amount: i64) -> bool {
        if amount >= self.counted() {
            return false;
        }
        self.value = Some(amount.max(0));
        if amount <= 0 {
            self.cancel();
        } else if self.rate.is_fixed() {
            self.rate = CommissionRate::Fixed(amount);
        }
        true
    }

    /// Goes on under the load that came back in place of its own, with what its broker had left of
    /// it: nothing stays nothing.
    pub fn follow(&mut self, delivery: &Delivery) {
        self.origin = delivery.origin;
        self.earned_on = delivery.date;
        if self.value != Some(0) {
            self.status = CommissionStatus::Earned;
        }
    }

    /// `amount` of this reversed commission, owed again on the load that came back.
    pub fn again(&self, amount: i64, delivery: &Delivery) -> Self {
        Self {
            id: Uuid::now_v7(),
            origin: delivery.origin,
            earned_on: delivery.date,
            value: Some(amount),
            status: CommissionStatus::Earned,
            created_at: Utc::now(),
            ..self.clone()
        }
    }

    /// This commission, still without a price, given to the broker who comes next, by the same rate.
    pub fn passed_to(&self, brokerage: &Brokerage) -> Self {
        Self {
            id: Uuid::now_v7(),
            brokerage_id: brokerage.id(),
            status: CommissionStatus::Pending,
            created_at: Utc::now(),
            ..self.clone()
        }
    }

    /// Takes the whole commission back for good, whatever was paid of it (ADR 0037 R2 12.2). One
    /// with nothing earned has nothing to take back: it is canceled.
    pub fn reverse(&mut self, cause: ReversalCause) -> Result<CommissionReversal, DomainError> {
        let amount = self.counted();
        if amount <= 0 {
            return Err(corrupt("Esta comissão não tem valor a estornar."));
        }
        self.status = CommissionStatus::Reversed;
        Ok(CommissionReversal::new(self, amount, cause))
    }

    pub fn revert(&mut self) {
        if self.status.counts() {
            self.status = CommissionStatus::Reverted;
        } else {
            self.cancel();
        }
    }
}

/// What a payment marked as paying of a commission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommissionMark {
    pub company_id: Uuid,
    pub settlement_id: Uuid,
    pub commission_id: Uuid,
    pub amount: i64,
}

/// What each commission was paid: first what payments marked on it, then the rest of what its
/// brokerage's payable settled, oldest first. `settled` is by brokerage; a mark on a commission
/// that no longer counts goes to the rest.
pub fn paid_shares<'a>(
    commissions: impl IntoIterator<Item = &'a Commission>,
    settled: &HashMap<Uuid, i64>,
    marks: &[CommissionMark],
) -> HashMap<Uuid, i64> {
    let mut counted: Vec<&Commission> = commissions
        .into_iter()
        .filter(|commission| commission.status().counts())
        .collect();
    counted.sort_by_key(|commission| (commission.earned_on, commission.created_at, commission.id));
    let marked = |commission: &Commission| {
        marks
            .iter()
            .filter(|mark| mark.commission_id == commission.id)
            .map(|mark| mark.amount)
            .sum::<i64>()
            .min(commission.counted())
    };
    let mut left = settled.clone();
    for commission in &counted {
        if let Some(left) = left.get_mut(&commission.brokerage_id) {
            *left -= marked(commission);
        }
    }
    let mut shares = HashMap::new();
    for commission in counted {
        let own = marked(commission);
        let left = left.entry(commission.brokerage_id).or_insert(0);
        let extra = (commission.counted() - own).min((*left).max(0));
        *left -= extra;
        shares.insert(commission.id, own + extra);
    }
    shares
}

/// What a broker's bill keeps above his live commissions: the settled part of reversed ones, which
/// it can never go below (ADR 0037 R2 12.3). A part no longer settled isn't kept.
pub fn carried<'a>(bill: &Title, commissions: impl IntoIterator<Item = &'a Commission>) -> i64 {
    let (mut live, mut reversed) = (0, false);
    for commission in commissions {
        live += commission.counted();
        reversed |= commission.status == CommissionStatus::Reversed;
    }
    if reversed {
        (bill.amount() - live).clamp(0, bill.held())
    } else {
        0
    }
}

/// What a broker's bill settled of his live commissions: what it keeps for reversed ones pays no
/// later one.
pub fn settled_of_live<'a>(
    bill: &Title,
    commissions: impl IntoIterator<Item = &'a Commission>,
) -> i64 {
    (bill.settled() - carried(bill, commissions)).max(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::brokerage::BrokerageTerms;
    use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
    use crate::enterprise::value_objects::reversal_reason::ReversalReason;
    use crate::enterprise::value_objects::title_kind::TitleKind;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn brokerage(rate: CommissionRate) -> Brokerage {
        Brokerage::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            BrokerageTerms {
                broker_id: Uuid::now_v7(),
                rate,
                due_on: None,
                on_net: false,
            },
        )
    }

    fn sale(quantity: i64, gross: Option<i64>) -> Delivery {
        Delivery {
            origin: CommissionOrigin::Sale(Uuid::now_v7()),
            date: date("2026-03-10"),
            quantity,
            gross,
            alternate: None,
            withheld: 0,
            load: None,
        }
    }

    #[test]
    fn a_delivery_earns_its_commission_per_sack_at_once() {
        let commission = Commission::on_delivery(
            &brokerage(CommissionRate::PerSack(10)),
            &sale(30_000_000, None),
        )
        .unwrap()
        .unwrap();

        assert_eq!(commission.value(), Some(5_000));
        assert_eq!(commission.status(), CommissionStatus::Earned);
        assert_eq!(commission.earned_on(), date("2026-03-10"));
        assert_eq!(commission.counted(), 5_000);
    }

    #[test]
    fn a_percentage_waits_for_the_price_of_its_delivery() {
        let mut commission = Commission::on_delivery(
            &brokerage(CommissionRate::Percentage(50)),
            &sale(30_000_000, None),
        )
        .unwrap()
        .unwrap();
        assert_eq!(commission.status(), CommissionStatus::Pending);
        assert_eq!(commission.counted(), 0);

        commission.price(3_250_000).unwrap();

        assert_eq!(commission.value(), Some(16_250));
        assert_eq!(commission.status(), CommissionStatus::Earned);
    }

    #[test]
    fn a_fixed_amount_is_one_commission_for_the_brokerage_and_none_per_delivery() {
        let fixed = brokerage(CommissionRate::Fixed(50_000));

        let commission = Commission::fixed(&fixed).unwrap();

        assert_eq!(commission.origin(), CommissionOrigin::Fixed);
        assert_eq!(commission.value(), Some(50_000));
        assert_eq!(commission.earned_on(), fixed.started_on());
        assert!(
            Commission::on_delivery(&fixed, &sale(30_000_000, None))
                .unwrap()
                .is_none()
        );
        assert!(Commission::fixed(&brokerage(CommissionRate::PerSack(10))).is_none());
    }

    #[test]
    fn a_broker_who_leaves_keeps_all_a_part_or_nothing_of_a_commission() {
        let earned = Commission::on_delivery(
            &brokerage(CommissionRate::PerSack(10)),
            &sale(30_000_000, None),
        )
        .unwrap()
        .unwrap();
        let kept = |commission: &Commission, amount| {
            let mut commission = commission.clone();
            let changed = commission.keep(amount);
            (changed, commission.status(), commission.value())
        };

        assert_eq!(
            kept(&earned, 5_000),
            (false, CommissionStatus::Earned, Some(5_000))
        );
        assert_eq!(
            kept(&earned, 2_000),
            (true, CommissionStatus::Earned, Some(2_000))
        );
        assert_eq!(
            kept(&earned, 0),
            (true, CommissionStatus::Canceled, Some(0))
        );

        let mut passed = Commission::passed_on(&brokerage(CommissionRate::PerSack(10)), 4_575);
        assert_eq!(passed.origin(), CommissionOrigin::Fixed);
        assert_eq!(passed.counted(), 4_575);
        assert!(passed.keep(1_000));
        assert_eq!(passed.rate(), CommissionRate::Fixed(1_000));
    }

    #[test]
    fn a_commission_follows_its_load_with_what_its_broker_had_left_of_it() {
        let earned = Commission::on_delivery(
            &brokerage(CommissionRate::PerSack(10)),
            &sale(30_000_000, None),
        )
        .unwrap()
        .unwrap();
        let back = Delivery {
            date: date("2026-03-12"),
            ..sale(60_000_000, None)
        };

        for (keeps, status) in [
            (2_000, CommissionStatus::Earned),
            (0, CommissionStatus::Canceled),
        ] {
            let mut followed = earned.clone();
            followed.keep(keeps);
            followed.revert();

            followed.follow(&back);

            assert_eq!(
                (followed.id(), followed.origin()),
                (earned.id(), back.origin)
            );
            assert_eq!(followed.earned_on(), back.date);
            assert_eq!((followed.value(), followed.status()), (Some(keeps), status));
        }
    }

    #[test]
    fn a_new_rate_values_the_commission_again_but_never_a_canceled_one() {
        let delivery = sale(30_000_000, Some(3_250_000));
        let mut earned =
            Commission::on_delivery(&brokerage(CommissionRate::PerSack(10)), &delivery)
                .unwrap()
                .unwrap();
        let mut canceled = earned.clone();
        canceled.cancel();

        earned
            .revalue(CommissionRate::PerSack(12), &delivery)
            .unwrap();
        canceled
            .revalue(CommissionRate::PerSack(12), &delivery)
            .unwrap();

        assert_eq!(earned.value(), Some(6_000));
        assert_eq!(earned.rate(), CommissionRate::PerSack(12));
        assert_eq!(canceled.value(), Some(5_000));
        assert_eq!(canceled.status(), CommissionStatus::Canceled);
    }

    #[test]
    fn a_reverted_commission_stays_reverted_and_still_counts() {
        let mut commission = Commission::on_delivery(
            &brokerage(CommissionRate::PerSack(10)),
            &sale(30_000_000, None),
        )
        .unwrap()
        .unwrap();

        commission.revert();

        assert_eq!(commission.status(), CommissionStatus::Reverted);
        assert_eq!(commission.counted(), 5_000);
    }

    #[test]
    fn a_reversed_commission_counts_nothing_and_never_changes() {
        let delivery = sale(30_000_000, Some(3_250_000));
        let earned = Commission::on_delivery(&brokerage(CommissionRate::PerSack(10)), &delivery)
            .unwrap()
            .unwrap();
        let record = |value| CommissionRecord {
            id: earned.id(),
            company_id: earned.company_id(),
            brokerage_id: earned.brokerage_id(),
            origin: earned.origin(),
            earned_on: earned.earned_on(),
            rate: earned.rate(),
            value,
            status: CommissionStatus::Reversed,
            created_at: earned.created_at(),
        };
        assert!(Commission::restore(record(None)).is_err());
        let reversed = Commission::restore(record(Some(5_000))).unwrap();
        let mut touched = reversed.clone();

        touched
            .revalue(CommissionRate::PerSack(12), &delivery)
            .unwrap();
        touched.price(9_999_999).unwrap();
        touched.revert();
        touched.cancel();

        assert_eq!(touched, reversed);
        assert_eq!(touched.value(), Some(5_000));
        assert_eq!(touched.counted(), 0);
    }

    #[test]
    fn what_a_bill_keeps_for_a_reversed_commission_pays_no_later_one() {
        let brokerage = brokerage(CommissionRate::PerSack(10));
        let earned = || {
            Commission::on_delivery(&brokerage, &sale(30_000_000, None))
                .unwrap()
                .unwrap()
        };
        let (mut first, later) = (earned(), earned());
        let bill = |settled: &[(i16, i64)]| {
            let installment = InstallmentDraft {
                due_on: date("2026-06-30"),
                amount: 5_000,
            };
            let mut bill = Title::new(TitleDraft {
                company_id: brokerage.company_id(),
                kind: TitleKind::Payable,
                partner_id: Some(brokerage.broker_id()),
                description: "Comissão de corretagem",
                category_id: Uuid::now_v7(),
                origin: TitleOrigin::Brokerage(brokerage.id()),
                installments: vec![installment, installment],
            })
            .unwrap();
            for (number, amount) in settled {
                bill.settle(*number, *amount).unwrap();
            }
            bill
        };
        let paid = bill(&[(1, 5_000)]);
        assert_eq!(settled_of_live(&paid, [&first, &later]), 5_000);

        first
            .reverse(ReversalCause {
                reason: ReversalReason::TicketReversed,
                settled_on: date("2026-04-02"),
                month_closed: false,
                created_by: None,
                offset_id: None,
            })
            .unwrap();

        let live = |bill: &Title| settled_of_live(bill, [&first, &later]);
        assert_eq!(carried(&paid, [&first, &later]), 5_000);
        assert_eq!(live(&paid), 0);
        assert_eq!(live(&bill(&[(1, 5_000), (2, 1_000)])), 1_000);
        assert_eq!(live(&bill(&[])), 0);
        assert_eq!(carried(&bill(&[(1, 2_000)]), [&first, &later]), 2_000);
        assert_eq!(carried(&bill(&[]), [&first, &later]), 0);
        let mut owed = bill(&[]);
        owed.reimburse(1, Uuid::now_v7(), date("2026-04-01"))
            .unwrap();
        assert_eq!(carried(&owed, [&first, &later]), 5_000);
    }

    #[test]
    fn a_stored_commission_is_consistent() {
        let record = |status, value, origin, rate| CommissionRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            brokerage_id: Uuid::now_v7(),
            origin,
            earned_on: date("2026-03-10"),
            rate,
            value,
            status,
            created_at: Utc::now(),
        };
        let sale = CommissionOrigin::Sale(Uuid::now_v7());
        let per_sack = CommissionRate::PerSack(10);

        assert!(
            Commission::restore(record(
                CommissionStatus::Earned,
                Some(5_000),
                sale,
                per_sack
            ))
            .is_ok()
        );
        assert!(
            Commission::restore(record(CommissionStatus::Earned, None, sale, per_sack)).is_err()
        );
        assert!(
            Commission::restore(record(CommissionStatus::Pending, Some(1), sale, per_sack))
                .is_err()
        );
        assert!(
            Commission::restore(record(CommissionStatus::Earned, Some(-1), sale, per_sack))
                .is_err()
        );
        assert!(
            Commission::restore(record(
                CommissionStatus::Earned,
                Some(1),
                CommissionOrigin::Fixed,
                per_sack
            ))
            .is_err()
        );
    }

    #[test]
    fn a_reverted_commission_keeps_its_status_when_valued_again() {
        let delivery = sale(30_000_000, Some(3_250_000));
        let mut commission =
            Commission::on_delivery(&brokerage(CommissionRate::PerSack(10)), &delivery)
                .unwrap()
                .unwrap();
        commission.revert();

        commission
            .revalue(CommissionRate::PerSack(12), &delivery)
            .unwrap();

        assert_eq!(commission.status(), CommissionStatus::Reverted);
        assert_eq!(commission.value(), Some(6_000));
        assert_eq!(commission.counted(), 6_000);
    }

    #[test]
    fn a_pending_percentage_becomes_earned_when_the_rate_turns_per_sack() {
        let delivery = sale(30_000_000, None);
        let mut commission =
            Commission::on_delivery(&brokerage(CommissionRate::Percentage(50)), &delivery)
                .unwrap()
                .unwrap();

        commission
            .revalue(CommissionRate::PerSack(10), &delivery)
            .unwrap();

        assert_eq!(commission.status(), CommissionStatus::Earned);
        assert_eq!(commission.value(), Some(5_000));
    }

    #[test]
    fn an_earned_commission_waits_again_when_the_rate_turns_a_percentage_of_an_unpriced_delivery() {
        let delivery = sale(30_000_000, None);
        let mut commission =
            Commission::on_delivery(&brokerage(CommissionRate::PerSack(10)), &delivery)
                .unwrap()
                .unwrap();

        commission
            .revalue(CommissionRate::Percentage(50), &delivery)
            .unwrap();

        assert_eq!(commission.status(), CommissionStatus::Pending);
        assert_eq!(commission.value(), None);
        assert_eq!(commission.counted(), 0);
    }

    #[test]
    fn a_rate_of_another_family_never_values_a_commission_again() {
        let delivery = sale(30_000_000, None);
        let mut commission =
            Commission::on_delivery(&brokerage(CommissionRate::PerSack(10)), &delivery)
                .unwrap()
                .unwrap();

        commission
            .revalue(CommissionRate::Fixed(50_000), &delivery)
            .unwrap();

        assert_eq!(commission.rate(), CommissionRate::PerSack(10));
        assert_eq!(commission.value(), Some(5_000));
    }

    #[test]
    fn a_pending_commission_that_is_undone_is_canceled_and_never_reverted() {
        let mut commission = Commission::on_delivery(
            &brokerage(CommissionRate::Percentage(50)),
            &sale(30_000_000, None),
        )
        .unwrap()
        .unwrap();

        commission.revert();

        assert_eq!(commission.status(), CommissionStatus::Canceled);
        assert_eq!(commission.counted(), 0);
    }

    #[test]
    fn pricing_only_values_a_pending_commission() {
        let mut earned = Commission::on_delivery(
            &brokerage(CommissionRate::PerSack(10)),
            &sale(30_000_000, None),
        )
        .unwrap()
        .unwrap();
        let mut canceled = earned.clone();
        canceled.cancel();

        earned.price(9_999_999).unwrap();
        canceled.price(9_999_999).unwrap();

        assert_eq!(earned.value(), Some(5_000));
        assert_eq!(canceled.value(), Some(5_000));
        assert_eq!(canceled.status(), CommissionStatus::Canceled);
        assert_eq!(canceled.counted(), 0);
    }

    #[test]
    fn a_delivery_with_the_fixed_origin_never_earns_a_commission() {
        let delivery = Delivery {
            origin: CommissionOrigin::Fixed,
            ..sale(30_000_000, None)
        };

        assert!(
            Commission::on_delivery(&brokerage(CommissionRate::PerSack(10)), &delivery)
                .unwrap()
                .is_none()
        );
    }
}
