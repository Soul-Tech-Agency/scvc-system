use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;
use uuid::Uuid;

use crate::enterprise::entities::monthly_withholding::{MonthGuide, receiving_guide};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::competence::{
    Competence, CompetenceSource, CompetenceWarning, PendingCompetence, PendingReason, Resolved,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanMode {
    Live,
    Replay,
    Recompute { force: bool },
}

impl PlanMode {
    pub fn forced(&self) -> bool {
        matches!(self, Self::Recompute { force: true })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outcome {
    Move,
    ForcedMove,
    HeldLeavingSettled,
    HeldEnteringSettled,
    EmptyingSettledMonth,
    HeldInstallments,
    HeldPeriodClosed,
    PendingCleared,
    CompetenceOnly,
    IssueDateUnknown,
    AwaitingRecompute,
}

text_enum!(Outcome, "outcome", "Resultado inválido.", {
    Move => "move",
    ForcedMove => "forced_move",
    HeldLeavingSettled => "held_leaving_settled",
    HeldEnteringSettled => "held_entering_settled",
    EmptyingSettledMonth => "emptying_settled_month",
    HeldInstallments => "held_installments",
    HeldPeriodClosed => "held_period_closed",
    PendingCleared => "pending_cleared",
    CompetenceOnly => "competence_only",
    IssueDateUnknown => "issue_date_unknown",
    AwaitingRecompute => "awaiting_recompute",
});

impl Outcome {
    pub fn moves_money(&self) -> bool {
        matches!(self, Self::Move | Self::ForcedMove)
    }

    fn pending_reason(&self) -> Option<PendingReason> {
        match self {
            Self::HeldLeavingSettled => Some(PendingReason::HeldLeavingSettled),
            Self::HeldEnteringSettled => Some(PendingReason::HeldEnteringSettled),
            Self::EmptyingSettledMonth => Some(PendingReason::EmptyingSettledMonth),
            Self::HeldInstallments => Some(PendingReason::HeldInstallments),
            Self::HeldPeriodClosed => Some(PendingReason::HeldPeriodClosed),
            Self::AwaitingRecompute => Some(PendingReason::AwaitingRecompute),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlanPurchase {
    pub id: Uuid,
    pub producer_id: Uuid,
    pub purchased_on: NaiveDate,
    pub canceled: bool,
    pub reverted: bool,
    /// Its month or the resolved one is closed: a move is held in every mode, forced included.
    pub period_closed: bool,
    pub stored: Competence,
    pub resolved: Resolved,
    pub counted: Vec<(Uuid, i64)>,
}

impl PlanPurchase {
    /// Undone while its month was closed: its withholdings still count there, and leave it without
    /// entering another month.
    pub fn undone_held(&self) -> bool {
        self.canceled && !self.counted.is_empty()
    }

    fn target(&self) -> NaiveDate {
        self.resolved
            .resolution()
            .filter(|_| !self.undone_held())
            .map_or(self.stored.month(), |resolution| resolution.month)
    }
}

#[derive(Debug, Clone)]
pub struct ApartAmount {
    pub purchase_id: Uuid,
    pub guide: MonthGuide,
    pub amount: i64,
}

/// What leaves a guide; `guide_id` is `None` in a month without one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeavingAmount {
    pub tax_id: Uuid,
    pub guide_id: Option<Uuid>,
    pub amount: i64,
}

/// A month by the guide its new amounts go to. An amount on others leaves each, when none has a
/// payment.
#[derive(Debug, Clone)]
pub struct PlanMonth {
    pub tax_id: Uuid,
    pub month: NaiveDate,
    pub withheld: i64,
    pub payable: Option<MonthGuide>,
    pub referenced: Vec<i16>,
    /// The purchases whose amount, or a part of one, is on another guide of the month.
    pub elsewhere: Vec<Uuid>,
    /// What each amount has on another guide than `payable` (#155, FIN-P7).
    pub apart: Vec<ApartAmount>,
    /// What leaves a guide with nothing paid is a reversal (#155) and, forced, also what leaves one
    /// with a payment (#172).
    pub guide_reversal: bool,
    /// What enters a month whose guide has a payment opens another guide (#155).
    pub second_guide: bool,
    /// All its guides, from the first to the newest.
    pub guides: Vec<MonthGuide>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanItem {
    pub purchase_id: Uuid,
    pub producer_id: Uuid,
    pub purchased_on: NaiveDate,
    pub competence: NaiveDate,
    /// `None` with an outcome that moves money: an undone purchase that only leaves its month.
    pub resolved: Option<NaiveDate>,
    pub source: Option<CompetenceSource>,
    pub warnings: Vec<CompetenceWarning>,
    pub amounts: Vec<(Uuid, i64)>,
    /// The taxes of an undone purchase that stay in the month as `Reverted`: they were paid on its
    /// guide, or on one of them, which keeps only its part.
    pub reverted: Vec<Uuid>,
    /// What leaves each guide of its month, of a purchase that moves money.
    pub leaves: Vec<LeavingAmount>,
    pub outcome: Option<Outcome>,
    pub before: Competence,
    pub after: Option<Competence>,
}

impl PlanItem {
    pub fn moves_money(&self) -> bool {
        self.outcome.is_some_and(|outcome| outcome.moves_money())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthFigures {
    pub tax_id: Uuid,
    pub month: NaiveDate,
    pub withheld_before: i64,
    pub withheld_after: i64,
    pub payable_id: Option<Uuid>,
    pub payable_version: Option<i64>,
    pub payable_before: i64,
    pub payable_after: i64,
    pub settled: i64,
    pub overpaid_after: i64,
    pub delta: i64,
    /// What the held purchases would change in this month if they moved: shown, never applied.
    pub held_difference: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GuideAmounts {
    pub original: i64,
    pub reversed: i64,
    pub paid: i64,
}

impl GuideAmounts {
    fn of(guide: &MonthGuide) -> Self {
        Self {
            original: guide.title.amount(),
            reversed: guide.reversed,
            paid: guide.paid(),
        }
    }

    pub fn open(&self) -> i64 {
        self.original - self.reversed - self.paid
    }
}

/// Why an amount stays on a guide it would leave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldBy {
    /// The guide has a payment, and the move isn't forced.
    Payment,
    /// The guide has a payment, and the month has a newer one.
    NewerGuide,
    Installments,
    /// Another guide the same purchase is on, which can't lose it.
    OtherGuide,
}

/// One guide of a month, before and after the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideFigures {
    pub tax_id: Uuid,
    pub month: NaiveDate,
    /// Its place among the month's, 1 the first.
    pub number: usize,
    /// `None` for the guide that opens, with its version and description.
    pub guide_id: Option<Uuid>,
    pub version: Option<i64>,
    pub description: Option<String>,
    pub before: GuideAmounts,
    pub after: GuideAmounts,
    /// What would leave it and stays.
    pub held: i64,
    /// Set exactly when `held` is above 0: of the first purchase held.
    pub held_by: Option<HeldBy>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Plan {
    pub items: Vec<PlanItem>,
    pub months: Vec<MonthFigures>,
    /// Empty while no guide loses by reversal nor is followed by another (#155).
    pub guides: Vec<GuideFigures>,
}

impl Plan {
    pub fn changed(&self) -> impl Iterator<Item = &PlanItem> {
        self.items.iter().filter(|item| item.after.is_some())
    }
}

type MonthKey = (Uuid, NaiveDate);

fn settled_of(month: Option<&PlanMonth>) -> i64 {
    month
        .and_then(|month| month.payable.as_ref())
        .map_or(0, MonthGuide::paid)
}

fn apart_of<'a>(
    figures: &BTreeMap<MonthKey, &'a PlanMonth>,
    purchase: &PlanPurchase,
    tax_id: Uuid,
) -> Vec<&'a ApartAmount> {
    let month = figures.get(&(tax_id, purchase.stored.month())).copied();
    month
        .into_iter()
        .flat_map(|month| &month.apart)
        .filter(|apart| apart.purchase_id == purchase.id)
        .collect()
}

fn held(purchase: &PlanPurchase, outcome: Outcome) -> Option<Competence> {
    let month = purchase.target();
    let reason = outcome.pending_reason()?;
    let wanted = PendingCompetence::new(month, reason).ok()?;
    if purchase.stored.pending() == Some(wanted) {
        return None;
    }
    Some(purchase.stored.held(month, reason))
}

fn initial(purchase: &PlanPurchase, mode: PlanMode) -> (Option<Outcome>, Option<Competence>, bool) {
    if purchase.undone_held() {
        if purchase.period_closed {
            return (
                Some(Outcome::HeldPeriodClosed),
                held(purchase, Outcome::HeldPeriodClosed),
                false,
            );
        }
        return (None, None, matches!(mode, PlanMode::Recompute { .. }));
    }
    let Some(resolution) = purchase.resolved.resolution() else {
        return (Some(Outcome::IssueDateUnknown), None, false);
    };
    let stored = &purchase.stored;
    let refreshed = Competence::resolved(resolution);
    if resolution.month == stored.month() {
        if stored.pending().is_some() {
            return (Some(Outcome::PendingCleared), Some(refreshed), false);
        }
        let differs = stored.source() != resolution.source
            || stored.warnings() != resolution.warnings.as_slice();
        return (None, differs.then_some(refreshed), false);
    }
    if purchase.reverted && purchase.counted.is_empty() {
        return (None, None, false);
    }
    if purchase.canceled || purchase.counted.is_empty() {
        return (Some(Outcome::CompetenceOnly), Some(refreshed), false);
    }
    if purchase.period_closed {
        return (
            Some(Outcome::HeldPeriodClosed),
            held(purchase, Outcome::HeldPeriodClosed),
            false,
        );
    }
    if mode == PlanMode::Replay {
        return (
            Some(Outcome::AwaitingRecompute),
            held(purchase, Outcome::AwaitingRecompute),
            false,
        );
    }
    if purchase.reverted {
        return (
            Some(Outcome::HeldLeavingSettled),
            held(purchase, Outcome::HeldLeavingSettled),
            false,
        );
    }
    (None, None, true)
}

/// Option (a) (user, F-7): the payable is set to `max(W, S)`. A growth or a shrink the last
/// installment can take goes through `adjust`; any other shrink through `force_shrink`.
pub fn settle_to(title: &Title, target: i64, referenced: &[i16]) -> Option<i64> {
    let mut after = title.clone();
    let delta = target - title.amount();
    if after.can_adjust(delta) {
        after.adjust(delta).ok()?;
    } else {
        after.force_shrink(-delta, referenced).ok()?;
    }
    Some(if after.is_removed() {
        0
    } else {
        after.amount()
    })
}

/// Forced, the withholdings of undone purchases whose month's guide has anything paid: they stay in
/// the month, `Reverted`, as in the undo of a purchase in an open one.
fn reverting(
    purchases: &[PlanPurchase],
    candidates: &[usize],
    figures: &BTreeMap<MonthKey, &PlanMonth>,
) -> BTreeSet<(usize, Uuid)> {
    candidates
        .iter()
        .filter(|&&index| purchases[index].undone_held())
        .flat_map(|&index| {
            let month = purchases[index].stored.month();
            purchases[index]
                .counted
                .iter()
                .map(|(tax_id, _)| *tax_id)
                .filter(move |tax_id| settled_of(figures.get(&(*tax_id, month)).copied()) > 0)
                .map(move |tax_id| (index, tax_id))
        })
        .collect()
}

fn hold_leavers(
    purchases: &[PlanPurchase],
    reverting: &BTreeSet<(usize, Uuid)>,
    admitted: &mut Vec<usize>,
    outcomes: &mut [Option<Outcome>],
    held: &BTreeMap<MonthKey, Outcome>,
) -> bool {
    let before = admitted.len();
    admitted.retain(|&index| {
        let purchase = &purchases[index];
        let breaks = purchase
            .counted
            .iter()
            .filter(|(tax_id, _)| !reverting.contains(&(index, *tax_id)))
            .filter_map(|(tax_id, _)| held.get(&(*tax_id, purchase.stored.month())))
            .min_by_key(|outcome| **outcome != Outcome::EmptyingSettledMonth);
        if let Some(outcome) = breaks {
            outcomes[index] = Some(*outcome);
        }
        breaks.is_none()
    });
    admitted.len() != before
}

/// Each guide of the months of the plan, as `apply_months` leaves it, and the one that opens.
fn guide_figures(
    figures: &BTreeMap<MonthKey, &PlanMonth>,
    months: &[MonthFigures],
    items: &[PlanItem],
    held: &BTreeMap<Uuid, (i64, HeldBy)>,
    forced: bool,
) -> Vec<GuideFigures> {
    let mut found = Vec::new();
    for after_plan in months {
        let Some(month) = figures
            .get(&(after_plan.tax_id, after_plan.month))
            .filter(|month| month.guide_reversal || month.second_guide)
        else {
            continue;
        };
        let moving = || items.iter().filter(|item| item.moves_money());
        let entering: i64 = moving()
            .filter(|item| item.resolved == Some(month.month))
            .flat_map(|item| &item.amounts)
            .filter(|(tax_id, _)| *tax_id == month.tax_id)
            .map(|(_, amount)| amount)
            .sum();
        let leaving = |guide: &MonthGuide| -> Vec<i64> {
            moving()
                .flat_map(|item| &item.leaves)
                .filter(|left| left.guide_id == Some(guide.title.id()))
                .map(|left| left.amount)
                .collect()
        };
        let by_reversal =
            |guide: &MonthGuide| guide.moves_by_reversal(month.guide_reversal, forced);
        let standing: Vec<MonthGuide> = month
            .guides
            .iter()
            .filter(|guide| {
                let left: i64 = leaving(guide).iter().sum();
                let emptied = by_reversal(guide)
                    && guide.paid() == 0
                    && left > 0
                    && left == guide.title.open_amount();
                !guide.title.is_reversed() && !emptied
            })
            .cloned()
            .collect();
        let receiving = receiving_guide(&standing)
            .filter(|guide| !guide.is_followed(month.second_guide))
            .map(|guide| guide.title.id());
        for (index, guide) in month.guides.iter().enumerate() {
            if guide.title.is_reversed() {
                continue;
            }
            let guide_id = guide.title.id();
            let before = GuideAmounts::of(guide);
            let mut after = before;
            let left: i64 = leaving(guide).iter().sum();
            if by_reversal(guide) {
                after.reversed += left;
            } else {
                after.original -= left;
            }
            if receiving == Some(guide_id) {
                after.original = if after_plan.payable_id == receiving {
                    after_plan.payable_after + after.reversed
                } else {
                    after.original + entering
                };
            }
            found.push(GuideFigures {
                tax_id: month.tax_id,
                month: month.month,
                number: index + 1,
                guide_id: Some(guide_id),
                version: Some(guide.title.version()),
                description: Some(guide.title.description().to_string()),
                before,
                after,
                held: held.get(&guide_id).map_or(0, |(amount, _)| *amount),
                held_by: held.get(&guide_id).map(|(_, by)| *by),
            });
        }
        if receiving.is_none() && entering > 0 {
            found.push(GuideFigures {
                tax_id: month.tax_id,
                month: month.month,
                number: month.guides.len() + 1,
                guide_id: None,
                version: None,
                description: None,
                before: GuideAmounts::default(),
                after: GuideAmounts {
                    original: if standing.is_empty() {
                        after_plan.withheld_after
                    } else {
                        entering
                    },
                    ..GuideAmounts::default()
                },
                held: 0,
                held_by: None,
            });
        }
    }
    found
}

/// A live trigger moves by itself, so it never takes anything out of a month with a payment;
/// the owner's recompute may, down to what was paid. No mode touches a closed month.
pub fn plan(purchases: &[PlanPurchase], months: &[PlanMonth], mode: PlanMode) -> Plan {
    let figures: BTreeMap<MonthKey, &PlanMonth> = months
        .iter()
        .map(|month| ((month.tax_id, month.month), month))
        .collect();
    let mut outcomes: Vec<Option<Outcome>> = Vec::with_capacity(purchases.len());
    let mut afters: Vec<Option<Competence>> = Vec::with_capacity(purchases.len());
    let mut candidates: Vec<usize> = Vec::new();
    for (index, purchase) in purchases.iter().enumerate() {
        let (outcome, after, candidate) = initial(purchase, mode);
        outcomes.push(outcome);
        afters.push(after);
        if candidate {
            candidates.push(index);
        }
    }
    let reverting = if mode.forced() {
        reverting(purchases, &candidates, &figures)
    } else {
        BTreeSet::new()
    };
    let leaves = |index: usize| {
        let (reverting, figures) = (&reverting, &figures);
        let purchase = &purchases[index];
        purchase
            .counted
            .iter()
            .filter(move |(tax_id, _)| !reverting.contains(&(index, *tax_id)))
            .map(move |(tax_id, amount)| {
                let apart: i64 = apart_of(figures, purchase, *tax_id)
                    .iter()
                    .map(|apart| apart.amount)
                    .sum();
                (*tax_id, amount - apart, *amount)
            })
    };
    let lost_elsewhere = |purchase: &PlanPurchase| {
        purchase.counted.iter().any(|(tax_id, _)| {
            figures
                .get(&(*tax_id, purchase.stored.month()))
                .is_some_and(|month| month.elsewhere.contains(&purchase.id))
                && apart_of(&figures, purchase, *tax_id).is_empty()
        })
    };
    let mut kept_apart: BTreeSet<(usize, Uuid)> = BTreeSet::new();
    let mut leaving_apart: BTreeMap<usize, Vec<(&ApartAmount, bool)>> = BTreeMap::new();
    let mut forced_entry: BTreeSet<usize> = BTreeSet::new();
    let mut leaving: Vec<usize> = Vec::new();
    for &index in &candidates {
        let purchase = &purchases[index];
        let apart: Vec<(&ApartAmount, bool)> = purchase
            .counted
            .iter()
            .filter_map(|(tax_id, _)| figures.get(&(*tax_id, purchase.stored.month())).copied())
            .flat_map(|month| {
                month
                    .apart
                    .iter()
                    .filter(|apart| apart.purchase_id == purchase.id)
                    .map(|apart| (apart, month.guide_reversal))
            })
            .collect();
        let (stay, leave): (Vec<_>, Vec<_>) = apart
            .into_iter()
            .partition(|(apart, _)| apart.guide.paid() > 0);
        let may_stay = mode.forced() && purchase.undone_held();
        if lost_elsewhere(purchase) || (!stay.is_empty() && !may_stay) {
            outcomes[index] = Some(Outcome::HeldLeavingSettled);
            continue;
        }
        let to = purchase.target();
        let paid = !purchase.undone_held()
            && purchase
                .counted
                .iter()
                .any(|(tax_id, _)| settled_of(figures.get(&(*tax_id, to)).copied()) > 0);
        if paid && !mode.forced() {
            outcomes[index] = Some(Outcome::HeldEnteringSettled);
            continue;
        }
        if paid {
            forced_entry.insert(index);
        }
        leaving_apart.insert(index, leave);
        kept_apart.extend(
            stay.iter()
                .map(|(apart, _)| (index, apart.guide.title.id())),
        );
        leaving.push(index);
    }
    let mut admitted: Vec<usize> = leaving;
    let opens_next = |key: &MonthKey| {
        figures.get(key).is_some_and(|month| {
            month
                .payable
                .as_ref()
                .is_some_and(|guide| guide.is_followed(month.second_guide))
        })
    };
    let deltas = |admitted: &[usize]| {
        let mut deltas: BTreeMap<MonthKey, i64> = BTreeMap::new();
        for &index in admitted {
            let purchase = &purchases[index];
            for (tax_id, here, amount) in leaves(index) {
                *deltas.entry((tax_id, purchase.stored.month())).or_default() -= here;
                let entered = (tax_id, purchase.target());
                if !purchase.undone_held() && !opens_next(&entered) {
                    *deltas.entry(entered).or_default() += amount;
                }
            }
        }
        deltas
    };
    let gross_of = |admitted: &[usize]| {
        let mut gross: BTreeMap<MonthKey, i64> = BTreeMap::new();
        for &index in admitted {
            for (tax_id, here, _) in leaves(index) {
                *gross
                    .entry((tax_id, purchases[index].stored.month()))
                    .or_default() += here;
            }
        }
        gross
    };
    let moves_by_reversal = |month: &PlanMonth| {
        month
            .payable
            .as_ref()
            .filter(|guide| guide.moves_by_reversal(month.guide_reversal, mode.forced()))
            .map(|guide| guide.title.open_amount())
    };
    let shrink_of = |key: &MonthKey, delta: i64| {
        let month = figures.get(key).copied()?;
        let payable = month.payable.as_ref()?;
        let shrink = -payable.delta_to(month.withheld + delta);
        let can_lose = match moves_by_reversal(month) {
            Some(open) => shrink <= open,
            None => payable.can_lose(shrink, month.guide_reversal),
        };
        (delta < 0 && shrink > 0 && !can_lose).then_some((month, shrink))
    };
    loop {
        let mut lost: BTreeMap<Uuid, i64> = BTreeMap::new();
        admitted.retain(|index| {
            let leave = leaving_apart
                .get(index)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let fits = leave.iter().all(|(apart, guide_reversal)| {
                let before = lost.get(&apart.guide.title.id()).copied().unwrap_or(0);
                apart.guide.can_lose(before + apart.amount, *guide_reversal)
            });
            if fits {
                for (apart, _) in leave {
                    *lost.entry(apart.guide.title.id()).or_default() += apart.amount;
                }
            } else {
                outcomes[*index] = Some(Outcome::HeldInstallments);
            }
            fits
        });
        let fitting = admitted.len();
        loop {
            let gross = gross_of(&admitted);
            let protected: BTreeMap<MonthKey, Outcome> = deltas(&admitted)
                .iter()
                .filter_map(|(key, delta)| {
                    let month = figures.get(key).copied();
                    let settled = settled_of(month);
                    let net = month.map_or(0, |month| month.withheld) + delta;
                    let fits = month
                        .and_then(moves_by_reversal)
                        .is_none_or(|open| gross.get(key).copied().unwrap_or(0) <= open);
                    if settled <= 0 || (net >= settled && fits && (mode.forced() || *delta >= 0)) {
                        return None;
                    }
                    let outcome = if net <= 0 {
                        Outcome::EmptyingSettledMonth
                    } else {
                        Outcome::HeldLeavingSettled
                    };
                    Some((*key, outcome))
                })
                .collect();
            if !hold_leavers(
                purchases,
                &reverting,
                &mut admitted,
                &mut outcomes,
                &protected,
            ) {
                break;
            }
        }
        let blocked: BTreeMap<MonthKey, Outcome> = deltas(&admitted)
            .iter()
            .filter_map(|(key, delta)| {
                let (month, shrink) = shrink_of(key, *delta)?;
                if !mode.forced() {
                    return Some((*key, Outcome::HeldInstallments));
                }
                month
                    .payable
                    .clone()?
                    .title
                    .force_shrink(shrink, &month.referenced)
                    .is_err()
                    .then_some((*key, Outcome::HeldInstallments))
            })
            .collect();
        hold_leavers(
            purchases,
            &reverting,
            &mut admitted,
            &mut outcomes,
            &blocked,
        );
        if admitted.len() == fitting {
            break;
        }
    }
    let final_deltas = deltas(&admitted);
    let mut opened: BTreeMap<MonthKey, i64> = BTreeMap::new();
    for &index in &admitted {
        let purchase = &purchases[index];
        for (tax_id, _, amount) in leaves(index) {
            let entered = (tax_id, purchase.target());
            if !purchase.undone_held() && opens_next(&entered) {
                *opened.entry(entered).or_default() += amount;
            }
        }
    }
    let gross_out = gross_of(&admitted);
    let leaves_apart = |index: usize, tax_id: Uuid| {
        apart_of(&figures, &purchases[index], tax_id)
            .into_iter()
            .map(|apart| (apart.guide.title.id(), apart.amount))
            .filter(|(guide_id, _)| !kept_apart.contains(&(index, *guide_id)))
            .collect::<Vec<_>>()
    };
    let mut left_apart: BTreeMap<MonthKey, i64> = BTreeMap::new();
    for &index in &admitted {
        let purchase = &purchases[index];
        for (tax_id, _) in &purchase.counted {
            for (_, amount) in leaves_apart(index, *tax_id) {
                *left_apart
                    .entry((*tax_id, purchase.stored.month()))
                    .or_default() += amount;
            }
        }
    }
    let needs_force: BTreeSet<MonthKey> = gross_out
        .iter()
        .filter(|(key, gross)| {
            let month = figures.get(key).copied();
            let withheld = month.map_or(0, |month| month.withheld);
            let delta = final_deltas.get(key).copied().unwrap_or(0);
            settled_of(month) > 0 || withheld < **gross || shrink_of(key, delta).is_some()
        })
        .map(|(key, _)| *key)
        .collect();
    for &index in &admitted {
        let purchase = &purchases[index];
        let forced_leave = purchase.counted.iter().any(|(tax_id, _)| {
            reverting.contains(&(index, *tax_id))
                || needs_force.contains(&(*tax_id, purchase.stored.month()))
        }) || kept_apart.iter().any(|(kept, _)| *kept == index);
        outcomes[index] = Some(if forced_entry.contains(&index) || forced_leave {
            Outcome::ForcedMove
        } else {
            Outcome::Move
        });
        afters[index] = if purchase.undone_held() {
            Some(purchase.stored.without_pending())
        } else {
            purchase.resolved.resolution().map(Competence::resolved)
        };
    }
    for &index in &candidates {
        if let Some(outcome) = outcomes[index].filter(|outcome| !outcome.moves_money()) {
            afters[index] = held(&purchases[index], outcome);
        }
    }
    let mut held_differences: BTreeMap<MonthKey, i64> = BTreeMap::new();
    for (purchase, outcome) in purchases.iter().zip(&outcomes) {
        if outcome
            .and_then(|outcome| outcome.pending_reason())
            .is_none()
        {
            continue;
        }
        for (tax_id, amount) in &purchase.counted {
            *held_differences
                .entry((*tax_id, purchase.stored.month()))
                .or_default() -= amount;
            if !purchase.undone_held() {
                *held_differences
                    .entry((*tax_id, purchase.target()))
                    .or_default() += amount;
            }
        }
    }
    let mut touched: BTreeSet<MonthKey> = held_differences.keys().copied().collect();
    for &index in &candidates {
        let purchase = &purchases[index];
        for (tax_id, _) in &purchase.counted {
            touched.insert((*tax_id, purchase.stored.month()));
            touched.insert((*tax_id, purchase.target()));
        }
    }
    let month_figures: Vec<MonthFigures> = touched
        .into_iter()
        .map(|key| {
            let month = figures.get(&key).copied();
            let delta = final_deltas.get(&key).copied().unwrap_or(0);
            let opened = opened.get(&key).copied().unwrap_or(0);
            let left_apart = left_apart.get(&key).copied().unwrap_or(0);
            let withheld_before = month.map_or(0, |month| month.withheld);
            let payable = month.and_then(|month| month.payable.as_ref());
            let settled = payable.map_or(0, MonthGuide::paid);
            let payable_before = payable.map_or(0, MonthGuide::in_force);
            let withheld_after = withheld_before + delta;
            let target = withheld_after.max(settled);
            let payable_after = match payable {
                Some(_) if delta != 0 && month.and_then(moves_by_reversal).is_some() => target,
                Some(guide) if delta != 0 => {
                    let referenced = month
                        .map(|month| month.referenced.as_slice())
                        .unwrap_or_default();
                    settle_to(&guide.title, target + guide.reversed, referenced)
                        .map_or(payable_before, |amount| amount - guide.reversed)
                }
                Some(_) => payable_before,
                None => target,
            };
            MonthFigures {
                tax_id: key.0,
                month: key.1,
                withheld_before: withheld_before + left_apart,
                withheld_after: withheld_after + opened,
                payable_id: payable.map(|guide| guide.title.id()),
                payable_version: payable.map(|guide| guide.title.version()),
                payable_before: payable_before + left_apart,
                payable_after: payable_after + opened,
                settled,
                overpaid_after: (settled - withheld_after).max(0),
                delta: delta + opened - left_apart,
                held_difference: held_differences.get(&key).copied().unwrap_or(0),
            }
        })
        .collect();
    let items: Vec<PlanItem> = purchases
        .iter()
        .zip(outcomes)
        .zip(afters)
        .enumerate()
        .map(|(index, ((purchase, outcome), after))| {
            let resolution = purchase
                .resolved
                .resolution()
                .filter(|_| !purchase.undone_held());
            let mut left = Vec::new();
            let mut reverted = Vec::new();
            if outcome.is_some_and(|outcome| outcome.moves_money()) {
                for (tax_id, here, _) in leaves(index).filter(|(_, here, _)| *here > 0) {
                    left.push(LeavingAmount {
                        tax_id,
                        guide_id: figures
                            .get(&(tax_id, purchase.stored.month()))
                            .and_then(|month| month.payable.as_ref())
                            .map(|guide| guide.title.id()),
                        amount: here,
                    });
                }
                for (tax_id, _) in &purchase.counted {
                    let apart = leaves_apart(index, *tax_id);
                    if reverting.contains(&(index, *tax_id))
                        || apart.len() < apart_of(&figures, purchase, *tax_id).len()
                    {
                        reverted.push(*tax_id);
                    }
                    left.extend(apart.into_iter().map(|(guide_id, amount)| LeavingAmount {
                        tax_id: *tax_id,
                        guide_id: Some(guide_id),
                        amount,
                    }));
                }
            }
            PlanItem {
                purchase_id: purchase.id,
                producer_id: purchase.producer_id,
                purchased_on: purchase.purchased_on,
                competence: purchase.stored.month(),
                resolved: resolution.map(|resolution| resolution.month),
                source: resolution.map(|resolution| resolution.source),
                warnings: resolution
                    .map(|resolution| resolution.warnings.clone())
                    .unwrap_or_default(),
                amounts: purchase.counted.clone(),
                reverted,
                leaves: left,
                outcome,
                before: purchase.stored.clone(),
                after,
            }
        })
        .collect();
    let mut held_on: BTreeMap<Uuid, (i64, HeldBy)> = BTreeMap::new();
    for (index, item) in items.iter().enumerate() {
        let purchase = &purchases[index];
        let stays = matches!(
            item.outcome,
            Some(
                Outcome::HeldLeavingSettled
                    | Outcome::EmptyingSettledMonth
                    | Outcome::HeldInstallments
            )
        );
        if !stays || lost_elsewhere(purchase) {
            continue;
        }
        for (tax_id, here, _) in leaves(index) {
            let payable = figures
                .get(&(tax_id, purchase.stored.month()))
                .and_then(|month| month.payable.as_ref())
                .map(|guide| (guide, here, false));
            let apart = apart_of(&figures, purchase, tax_id)
                .into_iter()
                .map(|apart| (&apart.guide, apart.amount, true));
            for (guide, amount, older) in payable.into_iter().chain(apart) {
                if amount == 0 {
                    continue;
                }
                let by = if guide.paid() > 0 && older {
                    HeldBy::NewerGuide
                } else if guide.paid() > 0 && !mode.forced() {
                    HeldBy::Payment
                } else if item.outcome == Some(Outcome::HeldInstallments) {
                    HeldBy::Installments
                } else {
                    HeldBy::OtherGuide
                };
                held_on.entry(guide.title.id()).or_insert((0, by)).0 += amount;
            }
        }
    }
    let guides = guide_figures(&figures, &month_figures, &items, &held_on, mode.forced());
    Plan {
        items,
        months: month_figures,
        guides,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
    use crate::enterprise::value_objects::competence::Resolution;
    use crate::enterprise::value_objects::title_kind::TitleKind;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    text_enum_tests!(Outcome);

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn sep() -> NaiveDate {
        date("2026-09-01")
    }

    fn oct() -> NaiveDate {
        date("2026-10-01")
    }

    fn payable(amount: i64, settled: i64) -> Title {
        let mut title = Title::new(TitleDraft {
            company_id: Uuid::nil(),
            kind: TitleKind::Payable,
            partner_id: Some(Uuid::now_v7()),
            description: "Funrural retido",
            category_id: Uuid::now_v7(),
            origin: TitleOrigin::MonthlyWithholding(Uuid::now_v7()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-10-20"),
                amount,
            }],
        })
        .unwrap();
        if settled > 0 {
            title.settle(1, settled).unwrap();
        }
        title
    }

    fn guide(title: Title, reversed: i64) -> MonthGuide {
        MonthGuide { title, reversed }
    }

    fn month(tax: Uuid, month: NaiveDate, withheld: i64, settled: i64) -> PlanMonth {
        let payable = (withheld > 0).then(|| guide(payable(withheld, settled), 0));
        PlanMonth {
            tax_id: tax,
            month,
            withheld,
            guides: payable.iter().cloned().collect(),
            payable,
            referenced: if settled > 0 { vec![1] } else { vec![] },
            elsewhere: vec![],
            apart: vec![],
            guide_reversal: false,
            second_guide: false,
        }
    }

    fn to(month: NaiveDate) -> Resolved {
        Resolved::Known(Resolution {
            month,
            source: CompetenceSource::FiscalInvoice,
            warnings: vec![],
            ignored: vec![],
        })
    }

    fn purchase(tax: Uuid, day: &str, amount: i64, resolved: Resolved) -> PlanPurchase {
        PlanPurchase {
            id: Uuid::now_v7(),
            producer_id: Uuid::now_v7(),
            purchased_on: date(day),
            canceled: false,
            reverted: false,
            period_closed: false,
            stored: Competence::of_purchase(date(day)),
            resolved,
            counted: vec![(tax, amount)],
        }
    }

    fn outcomes(plan: &Plan) -> Vec<Option<Outcome>> {
        plan.items.iter().map(|item| item.outcome).collect()
    }

    fn figures(plan: &Plan, tax: Uuid, month: NaiveDate) -> &MonthFigures {
        plan.months
            .iter()
            .find(|figures| (figures.tax_id, figures.month) == (tax, month))
            .unwrap()
    }

    #[test]
    fn a_move_between_unpaid_months_takes_the_amount_out_and_in() {
        let tax = Uuid::now_v7();
        let plan = plan(
            &[purchase(tax, "2026-09-28", 48_900, to(oct()))],
            &[month(tax, sep(), 48_900, 0)],
            PlanMode::Live,
        );

        assert_eq!(outcomes(&plan), [Some(Outcome::Move)]);
        assert_eq!(plan.items[0].after.as_ref().unwrap().month(), oct());
        let september = figures(&plan, tax, sep());
        assert_eq!((september.withheld_after, september.payable_after), (0, 0));
        let october = figures(&plan, tax, oct());
        assert_eq!(
            (october.withheld_after, october.payable_after),
            (48_900, 48_900)
        );
    }

    #[test]
    fn what_a_reversal_took_from_the_guide_is_no_payment() {
        let tax = Uuid::now_v7();
        let purchases = [
            purchase(tax, "2026-09-10", 200, to(oct())),
            purchase(tax, "2026-10-10", 100, to(sep())),
        ];
        let mut september = month(tax, sep(), 700, 0);
        september.payable = Some(guide(payable(1_000, 300), 300));

        let plan = plan(
            &purchases,
            &[september, month(tax, oct(), 100, 0)],
            PlanMode::Live,
        );

        assert_eq!(outcomes(&plan), [Some(Outcome::Move); 2]);
        let september = figures(&plan, tax, sep());
        assert_eq!(
            (september.withheld_before, september.withheld_after),
            (700, 600)
        );
        assert_eq!(
            (september.payable_before, september.payable_after),
            (700, 600)
        );
        assert_eq!((september.settled, september.overpaid_after), (0, 0));
    }

    #[test]
    fn the_recompute_holds_what_is_on_another_guide_of_the_month() {
        let tax = Uuid::now_v7();
        let there = purchase(tax, "2026-09-10", 300, to(oct()));
        let here = purchase(tax, "2026-09-11", 200, to(oct()));
        let mut undone = purchase(tax, "2026-09-12", 100, to(oct()));
        undone.canceled = true;
        let mut september = month(tax, sep(), 200, 0);
        september.elsewhere = vec![there.id, undone.id];
        for force in [false, true] {
            let plan = plan(
                &[there.clone(), here.clone(), undone.clone()],
                std::slice::from_ref(&september),
                PlanMode::Recompute { force },
            );

            assert_eq!(
                outcomes(&plan),
                [
                    Some(Outcome::HeldLeavingSettled),
                    Some(Outcome::Move),
                    Some(Outcome::HeldLeavingSettled)
                ]
            );
            let september = figures(&plan, tax, sep());
            assert_eq!((september.withheld_after, september.payable_after), (0, 0));
            assert_eq!(september.held_difference, -400);
        }
    }

    #[test]
    fn an_amount_on_two_guides_leaves_both_and_waits_when_the_other_cannot_lose_it() {
        let tax = Uuid::now_v7();
        let purchases = [
            purchase(tax, "2026-09-10", 500, to(oct())),
            purchase(tax, "2026-09-11", 300, to(oct())),
        ];
        let other = two_installments_unpaid(tax).payable.unwrap();
        let mut september = month(tax, sep(), 200, 0);
        september.elsewhere = purchases.iter().map(|purchase| purchase.id).collect();
        september.apart = [400, 200]
            .iter()
            .zip(&purchases)
            .map(|(amount, purchase)| ApartAmount {
                purchase_id: purchase.id,
                guide: other.clone(),
                amount: *amount,
            })
            .collect();

        let plan = plan(&purchases, std::slice::from_ref(&september), PlanMode::Live);

        assert_eq!(
            outcomes(&plan),
            [Some(Outcome::Move), Some(Outcome::HeldInstallments)]
        );
        let receiving = september.payable.as_ref().unwrap().title.id();
        assert_eq!(
            plan.items[0].leaves,
            [(receiving, 100), (other.title.id(), 400)].map(|(guide_id, amount)| LeavingAmount {
                tax_id: tax,
                guide_id: Some(guide_id),
                amount,
            })
        );
        let september = figures(&plan, tax, sep());
        assert_eq!(
            (september.withheld_before, september.withheld_after),
            (600, 100)
        );
        assert_eq!(september.delta, -500);
        assert_eq!(figures(&plan, tax, oct()).payable_after, 500);
    }

    #[test]
    fn what_another_guide_loses_is_counted_again_without_the_purchases_held() {
        let (tax, paid_tax) = (Uuid::now_v7(), Uuid::now_v7());
        let mut held = purchase(tax, "2026-09-10", 400, to(oct()));
        held.counted.push((paid_tax, 100));
        let alone = purchase(tax, "2026-09-11", 600, to(oct()));
        let other = two_installments_unpaid(tax).payable.unwrap();
        let mut september = month(tax, sep(), 200, 0);
        september.apart = [(&held, 400), (&alone, 600)]
            .map(|(purchase, amount)| ApartAmount {
                purchase_id: purchase.id,
                guide: other.clone(),
                amount,
            })
            .to_vec();
        september.elsewhere = vec![held.id, alone.id];
        let purchases = [held, alone];

        let unpaid = month(paid_tax, sep(), 500, 0);
        let both = plan(&purchases, &[september.clone(), unpaid], PlanMode::Live);
        assert_eq!(outcomes(&both), [Some(Outcome::Move), Some(Outcome::Move)]);

        let paid = month(paid_tax, sep(), 500, 500);
        let plan = plan(&purchases, &[september, paid], PlanMode::Live);
        assert_eq!(
            outcomes(&plan),
            [
                Some(Outcome::HeldLeavingSettled),
                Some(Outcome::HeldInstallments)
            ]
        );
        assert_eq!(figures(&plan, tax, sep()).delta, 0);
    }

    #[test]
    fn a_live_trigger_takes_nothing_out_of_a_month_with_any_payment() {
        let tax = Uuid::now_v7();
        let purchases = [purchase(tax, "2026-09-10", 300, to(oct()))];
        let months = [month(tax, sep(), 1_000, 1)];

        let live = plan(&purchases, &months, PlanMode::Live);
        let forced = plan(&purchases, &months, PlanMode::Recompute { force: true });

        assert_eq!(outcomes(&live), [Some(Outcome::HeldLeavingSettled)]);
        assert_eq!(figures(&live, tax, sep()).withheld_after, 1_000);
        assert_eq!(outcomes(&forced), [Some(Outcome::ForcedMove)]);
    }

    #[test]
    fn a_move_into_a_month_with_any_settlement_is_held_unless_forced() {
        let tax = Uuid::now_v7();
        let purchases = [purchase(tax, "2026-09-28", 100, to(oct()))];
        let months = [month(tax, sep(), 100, 0), month(tax, oct(), 500, 1)];

        let live = plan(&purchases, &months, PlanMode::Live);
        let forced = plan(&purchases, &months, PlanMode::Recompute { force: true });

        assert_eq!(outcomes(&live), [Some(Outcome::HeldEnteringSettled)]);
        let pending = live.items[0].after.as_ref().unwrap().pending().unwrap();
        assert_eq!(
            (pending.month(), pending.reason()),
            (oct(), PendingReason::HeldEnteringSettled)
        );
        assert_eq!(live.items[0].after.as_ref().unwrap().month(), sep());
        assert_eq!(outcomes(&forced), [Some(Outcome::ForcedMove)]);
        assert_eq!(figures(&forced, tax, oct()).payable_after, 600);
    }

    const EVERY_MODE: [PlanMode; 3] = [
        PlanMode::Live,
        PlanMode::Recompute { force: false },
        PlanMode::Recompute { force: true },
    ];

    const UNFORCED: [PlanMode; 2] = [PlanMode::Live, PlanMode::Recompute { force: false }];

    fn outcome_by_id(plan: &Plan) -> BTreeMap<Uuid, Option<Outcome>> {
        plan.items
            .iter()
            .map(|item| (item.purchase_id, item.outcome))
            .collect()
    }

    fn two_installments_half_paid(tax: Uuid) -> PlanMonth {
        let mut month = two_installments_unpaid(tax);
        if let Some(guide) = month.payable.as_mut() {
            guide.title.settle(1, 500).unwrap();
        }
        month.referenced = vec![1, 2];
        month
    }

    fn two_installments_unpaid(tax: Uuid) -> PlanMonth {
        let title = Title::new(TitleDraft {
            company_id: Uuid::nil(),
            kind: TitleKind::Payable,
            partner_id: Some(Uuid::now_v7()),
            description: "Funrural retido",
            category_id: Uuid::now_v7(),
            origin: TitleOrigin::MonthlyWithholding(Uuid::now_v7()),
            installments: vec![
                InstallmentDraft {
                    due_on: date("2026-10-20"),
                    amount: 500,
                },
                InstallmentDraft {
                    due_on: date("2026-10-21"),
                    amount: 500,
                },
            ],
        })
        .unwrap();
        PlanMonth {
            tax_id: tax,
            month: sep(),
            withheld: 1_000,
            payable: Some(guide(title, 0)),
            referenced: vec![],
            elsewhere: vec![],
            apart: vec![],
            guide_reversal: false,
            second_guide: false,
            guides: vec![],
        }
    }

    #[test]
    fn without_force_leavers_of_an_unpaid_month_whose_last_installment_cannot_take_the_shrink_are_held_installments()
     {
        let tax = Uuid::now_v7();
        let purchases = [
            purchase(tax, "2026-09-10", 300, to(oct())),
            purchase(tax, "2026-09-11", 300, to(oct())),
        ];
        for mode in [PlanMode::Live, PlanMode::Recompute { force: false }] {
            let plan = plan(&purchases, &[two_installments_unpaid(tax)], mode);

            assert_eq!(
                outcomes(&plan),
                [Some(Outcome::HeldInstallments); 2],
                "{mode:?}"
            );
            assert_eq!(
                plan.items[0]
                    .after
                    .as_ref()
                    .unwrap()
                    .pending()
                    .unwrap()
                    .reason(),
                PendingReason::HeldInstallments
            );
            assert_eq!(figures(&plan, tax, sep()).withheld_after, 1_000);
        }
    }

    #[test]
    fn the_installments_of_a_guide_that_loses_by_reversal_hold_nothing() {
        let tax = Uuid::now_v7();
        let purchases = [
            purchase(tax, "2026-09-10", 300, to(oct())),
            purchase(tax, "2026-09-11", 300, to(oct())),
        ];
        for mode in [PlanMode::Live, PlanMode::Recompute { force: true }] {
            let september = PlanMonth {
                guide_reversal: true,
                ..two_installments_unpaid(tax)
            };

            let plan = plan(&purchases, &[september], mode);

            assert_eq!(outcomes(&plan), [Some(Outcome::Move); 2], "{mode:?}");
            assert_eq!(figures(&plan, tax, sep()).payable_after, 400);
        }
    }

    #[test]
    fn what_a_forced_move_puts_in_a_paid_month_opens_another_guide_and_covers_no_leaver() {
        let tax = Uuid::now_v7();
        let entering = purchase(tax, "2026-09-10", 300, to(oct()));
        let leaving = purchase(tax, "2026-10-10", 300, to(date("2026-11-01")));
        let months = |second_guide| {
            [
                month(tax, sep(), 300, 0),
                PlanMonth {
                    second_guide,
                    ..month(tax, oct(), 1_000, 1_000)
                },
            ]
        };
        let force = PlanMode::Recompute { force: true };
        let purchases = [entering, leaving];

        let grown = plan(&purchases, &months(false), force);
        let followed = plan(&purchases, &months(true), force);

        assert_eq!(outcomes(&grown), [Some(Outcome::ForcedMove); 2]);
        assert_eq!(
            outcomes(&followed),
            [Some(Outcome::ForcedMove), Some(Outcome::HeldLeavingSettled)]
        );
        let october = figures(&followed, tax, oct());
        assert_eq!(
            (
                october.withheld_after,
                october.payable_after,
                october.overpaid_after,
                october.delta
            ),
            (1_300, 1_300, 0, 300)
        );
    }

    const FORCED: PlanMode = PlanMode::Recompute { force: true };

    fn by_guide(tax: Uuid, first: NaiveDate, withheld: i64, paid: i64) -> PlanMonth {
        PlanMonth {
            guide_reversal: true,
            second_guide: true,
            ..month(tax, first, withheld, paid)
        }
    }

    type Line = (usize, [i64; 4], [i64; 4], i64);

    fn lines(plan: &Plan, month: NaiveDate) -> Vec<Line> {
        let amounts = |of: GuideAmounts| [of.original, of.reversed, of.paid, of.open()];
        plan.guides
            .iter()
            .filter(|guide| guide.month == month)
            .map(|guide| {
                (
                    guide.number,
                    amounts(guide.before),
                    amounts(guide.after),
                    guide.held,
                )
            })
            .collect()
    }

    #[test]
    fn what_a_forced_move_takes_from_a_guide_paid_in_part_is_a_reversal() {
        let tax = Uuid::now_v7();
        let purchases = [purchase(tax, "2026-09-10", 16_300, to(oct()))];
        let months = [
            by_guide(tax, sep(), 48_900, 20_000),
            by_guide(tax, oct(), 32_600, 0),
        ];

        let forced = plan(&purchases, &months, FORCED);

        assert_eq!(outcomes(&forced), [Some(Outcome::ForcedMove)]);
        let september = [48_900, 0, 20_000, 28_900];
        assert_eq!(
            lines(&forced, sep()),
            [(1, september, [48_900, 16_300, 20_000, 12_600], 0)]
        );
        assert_eq!(
            lines(&forced, oct()),
            [(1, [32_600, 0, 0, 32_600], [48_900, 0, 0, 48_900], 0)]
        );
        assert_eq!(figures(&forced, tax, sep()).payable_after, 32_600);

        let unforced = plan(&purchases, &months, PlanMode::Recompute { force: false });
        assert_eq!(outcomes(&unforced), [Some(Outcome::HeldLeavingSettled)]);
        assert_eq!(lines(&unforced, sep()), [(1, september, september, 16_300)]);
    }

    #[test]
    fn what_does_not_fit_in_what_a_guide_owes_stays_whole_even_forced() {
        let tax = Uuid::now_v7();
        for (amounts, paid) in [
            (vec![32_600], 20_000),
            (vec![16_300, 16_300], 20_000),
            (vec![16_300], 48_900),
            (vec![48_900], 20_000),
        ] {
            let purchases: Vec<PlanPurchase> = amounts
                .iter()
                .map(|amount| purchase(tax, "2026-09-10", *amount, to(oct())))
                .collect();
            let months = [
                by_guide(tax, sep(), 48_900, paid),
                by_guide(tax, oct(), 0, 0),
            ];

            let plan = plan(&purchases, &months, FORCED);

            assert!(plan.items.iter().all(|item| !item.moves_money()));
            let kept = [48_900, 0, paid, 48_900 - paid];
            assert_eq!(
                lines(&plan, sep()),
                [(1, kept, kept, amounts.iter().sum::<i64>())]
            );
            assert!(lines(&plan, oct()).is_empty());
        }
    }

    #[test]
    fn a_guide_that_holds_an_amount_says_what_holds_it() {
        let (tax, other_tax) = (Uuid::now_v7(), Uuid::now_v7());
        let held_by = |plan: &Plan| -> Vec<(i64, Option<HeldBy>)> {
            plan.guides
                .iter()
                .filter(|guide| guide.month == sep())
                .map(|guide| (guide.held, guide.held_by))
                .collect()
        };
        let one = purchase(tax, "2026-09-10", 16_300, to(oct()));
        let partly_paid = by_guide(tax, sep(), 48_900, 20_000);

        let unforced = plan(
            std::slice::from_ref(&one),
            std::slice::from_ref(&partly_paid),
            PlanMode::Recompute { force: false },
        );
        assert_eq!(held_by(&unforced), [(16_300, Some(HeldBy::Payment))]);

        let mut two_taxes = one.clone();
        two_taxes.counted.push((other_tax, 2_000));
        let months = [partly_paid, by_guide(other_tax, sep(), 6_000, 6_000)];
        let forced = plan(std::slice::from_ref(&two_taxes), &months, FORCED);
        assert_eq!(outcomes(&forced), [Some(Outcome::HeldLeavingSettled)]);
        let mut found = held_by(&forced);
        found.sort_by_key(|(held, _)| *held);
        assert_eq!(
            found,
            [
                (2_000, Some(HeldBy::OtherGuide)),
                (16_300, Some(HeldBy::OtherGuide))
            ]
        );

        let older = guide(payable(48_900, 20_000), 0);
        let mut newer = by_guide(tax, sep(), 9_780, 0);
        newer.guides.insert(0, older.clone());
        newer.elsewhere = vec![one.id];
        newer.apart = vec![ApartAmount {
            purchase_id: one.id,
            guide: older,
            amount: 16_300,
        }];
        let forced = plan(std::slice::from_ref(&one), &[newer], FORCED);
        assert_eq!(
            held_by(&forced),
            [(16_300, Some(HeldBy::NewerGuide)), (0, None)]
        );

        let split = PlanMonth {
            second_guide: true,
            ..two_installments_unpaid(tax)
        };
        let split = PlanMonth {
            guides: split.payable.iter().cloned().collect(),
            ..split
        };
        let whole_parcela = purchase(tax, "2026-09-10", 600, to(oct()));
        let plan = plan(&[whole_parcela], &[split], PlanMode::Live);
        assert_eq!(held_by(&plan), [(600, Some(HeldBy::Installments))]);
    }

    #[test]
    fn what_enters_a_guide_never_makes_room_for_what_leaves_it() {
        let tax = Uuid::now_v7();
        let purchases = [
            purchase(tax, "2026-09-10", 300, to(oct())),
            purchase(tax, "2026-10-10", 300, to(sep())),
        ];
        let september = |guide_reversal| PlanMonth {
            guide_reversal,
            ..month(tax, sep(), 1_000, 800)
        };
        let october = month(tax, oct(), 1_000, 0);

        let in_place = plan(&purchases, &[september(false), october.clone()], FORCED);
        let reversing = plan(&purchases, &[september(true), october], FORCED);

        assert_eq!(outcomes(&in_place), [Some(Outcome::ForcedMove); 2]);
        assert_eq!(
            outcomes(&reversing),
            [Some(Outcome::HeldLeavingSettled), Some(Outcome::ForcedMove)]
        );
    }

    #[test]
    fn the_parcelas_of_a_paid_guide_hold_no_forced_reversal() {
        let tax = Uuid::now_v7();
        let purchases = [purchase(tax, "2026-09-10", 500, to(oct()))];
        let in_place = two_installments_half_paid(tax);
        let reversing = PlanMonth {
            guide_reversal: true,
            ..in_place.clone()
        };

        assert_eq!(
            outcomes(&plan(&purchases, &[in_place], FORCED)),
            [Some(Outcome::HeldInstallments)]
        );
        assert_eq!(
            outcomes(&plan(&purchases, &[reversing], FORCED)),
            [Some(Outcome::ForcedMove)]
        );
    }

    #[test]
    fn what_enters_a_month_shows_the_guide_it_opens_and_leaves_the_others_as_they_are() {
        let tax = Uuid::now_v7();
        let (out, into) = (
            purchase(tax, "2026-10-10", 9_780, to(sep())),
            purchase(tax, "2026-11-10", 300, to(oct())),
        );
        let paid = [48_900, 0, 48_900, 0];
        let opened = (2, [0; 4], [9_780, 0, 0, 9_780], 0);

        let months = [
            by_guide(tax, sep(), 48_900, 48_900),
            by_guide(tax, oct(), 42_380, 0),
        ];
        let forced = plan(std::slice::from_ref(&out), &months, FORCED);
        assert_eq!(lines(&forced, sep()), [(1, paid, paid, 0), opened]);
        assert_eq!(
            lines(&forced, oct()),
            [(1, [42_380, 0, 0, 42_380], [42_380, 9_780, 0, 32_600], 0)]
        );

        let months = [
            by_guide(tax, sep(), 48_900, 48_900),
            by_guide(tax, oct(), 9_780, 0),
            by_guide(tax, date("2026-11-01"), 300, 0),
        ];
        let forced = plan(&[out, into], &months, FORCED);
        assert_eq!(
            lines(&forced, oct()),
            [
                (1, [9_780, 0, 0, 9_780], [9_780, 9_780, 0, 0], 0),
                (2, [0; 4], [300, 0, 0, 300], 0)
            ]
        );
    }

    #[test]
    fn what_enters_a_guide_that_several_purchases_empty_opens_the_next_one() {
        let tax = Uuid::now_v7();
        let purchases = [
            purchase(tax, "2026-10-10", 9_780, to(sep())),
            purchase(tax, "2026-10-11", 300, to(sep())),
            purchase(tax, "2026-11-10", 500, to(oct())),
        ];
        let months = [
            by_guide(tax, sep(), 48_900, 48_900),
            by_guide(tax, oct(), 10_080, 0),
            by_guide(tax, date("2026-11-01"), 500, 0),
        ];

        let forced = plan(&purchases, &months, FORCED);

        assert_eq!(
            lines(&forced, oct()),
            [
                (1, [10_080, 0, 0, 10_080], [10_080, 10_080, 0, 0], 0),
                (2, [0; 4], [500, 0, 0, 500], 0)
            ]
        );
    }

    #[test]
    fn no_guide_is_shown_apart_while_the_switches_are_off() {
        let tax = Uuid::now_v7();
        let purchases = [purchase(tax, "2026-09-10", 16_300, to(oct()))];
        let months = [
            month(tax, sep(), 48_900, 20_000),
            month(tax, oct(), 32_600, 0),
        ];

        let plan = plan(&purchases, &months, FORCED);

        assert!(plan.guides.is_empty());
        assert_eq!(outcomes(&plan), [Some(Outcome::ForcedMove)]);
        assert_eq!(figures(&plan, tax, sep()).payable_after, 32_600);
    }

    #[test]
    fn leavers_that_together_leave_a_paid_month_below_what_was_paid_are_all_held_in_every_mode() {
        let tax = Uuid::now_v7();
        let purchases = [
            purchase(tax, "2026-09-10", 300, to(oct())),
            purchase(tax, "2026-09-11", 200, to(oct())),
            purchase(tax, "2026-09-12", 100, to(oct())),
        ];
        let months = [month(tax, sep(), 1_000, 600)];
        for mode in EVERY_MODE {
            let plan = plan(&purchases, &months, mode);

            assert_eq!(
                outcomes(&plan),
                [Some(Outcome::HeldLeavingSettled); 3],
                "{mode:?}"
            );
            let september = figures(&plan, tax, sep());
            assert_eq!(september.withheld_after, 1_000);
            assert_eq!(september.overpaid_after, 0);
            assert_eq!(figures(&plan, tax, oct()).withheld_after, 0);
        }
    }

    #[test]
    fn the_leaving_guard_gives_the_same_outcome_whatever_the_order_of_the_purchases() {
        let tax = Uuid::now_v7();
        let november = date("2026-11-01");
        let forward = vec![
            purchase(tax, "2026-09-10", 300, to(oct())),
            purchase(tax, "2026-09-11", 200, to(oct())),
            purchase(tax, "2026-09-12", 100, to(oct())),
            purchase(tax, "2026-11-10", 100, to(oct())),
        ];
        let mut reverse = forward.clone();
        reverse.reverse();
        let months = [month(tax, sep(), 1_000, 600), month(tax, november, 100, 0)];
        for mode in EVERY_MODE {
            let first = plan(&forward, &months, mode);
            let second = plan(&reverse, &months, mode);

            assert_eq!(outcome_by_id(&first), outcome_by_id(&second), "{mode:?}");
            assert_eq!(
                outcomes(&first),
                [
                    Some(Outcome::HeldLeavingSettled),
                    Some(Outcome::HeldLeavingSettled),
                    Some(Outcome::HeldLeavingSettled),
                    Some(Outcome::Move)
                ],
                "{mode:?}"
            );
        }
    }

    #[test]
    fn leavers_that_together_leave_a_paid_month_exactly_at_what_was_paid_all_move_only_when_forced()
    {
        let tax = Uuid::now_v7();
        let purchases = [
            purchase(tax, "2026-09-10", 300, to(oct())),
            purchase(tax, "2026-09-11", 200, to(oct())),
            purchase(tax, "2026-09-12", 100, to(oct())),
        ];
        let months = [month(tax, sep(), 1_000, 400)];
        for mode in UNFORCED {
            let plan = plan(&purchases, &months, mode);

            assert_eq!(
                outcomes(&plan),
                [Some(Outcome::HeldLeavingSettled); 3],
                "{mode:?}"
            );
            assert_eq!(figures(&plan, tax, sep()).payable_after, 1_000);
        }

        let plan = plan(&purchases, &months, PlanMode::Recompute { force: true });

        assert_eq!(outcomes(&plan), [Some(Outcome::ForcedMove); 3]);
        let september = figures(&plan, tax, sep());
        assert_eq!(
            (september.withheld_after, september.payable_after),
            (400, 400)
        );
        assert_eq!(september.overpaid_after, 0);
        assert_eq!(figures(&plan, tax, oct()).withheld_after, 600);
    }

    #[test]
    fn a_guide_paid_in_part_is_never_changed_without_force_and_the_difference_is_answered() {
        let tax = Uuid::now_v7();
        let november = date("2026-11-01");
        let purchases = [
            purchase(tax, "2026-09-10", 300, to(oct())),
            purchase(tax, "2026-11-10", 200, to(oct())),
        ];
        let months = [month(tax, sep(), 1_000, 1), month(tax, november, 200, 0)];
        for mode in UNFORCED {
            let plan = plan(&purchases, &months, mode);

            assert_eq!(
                outcomes(&plan),
                [Some(Outcome::HeldLeavingSettled), Some(Outcome::Move)],
                "{mode:?}"
            );
            let september = figures(&plan, tax, sep());
            assert_eq!(
                (
                    september.withheld_after,
                    september.payable_after,
                    september.held_difference
                ),
                (1_000, 1_000, -300)
            );
            let october = figures(&plan, tax, oct());
            assert_eq!((october.payable_after, october.held_difference), (200, 300));
            assert_eq!(figures(&plan, tax, november).held_difference, 0);
        }
    }

    #[test]
    fn the_reference_leavers_of_r_101_30_and_r_83_10_are_both_held_in_every_mode() {
        let tax = Uuid::now_v7();
        let purchases = [
            purchase(tax, "2026-09-05", 2_323_385, to(sep())),
            purchase(tax, "2026-09-25", 10_130, to(oct())),
            purchase(tax, "2026-09-29", 8_310, to(oct())),
            purchase(tax, "2026-10-10", 1_724_010, to(oct())),
        ];
        let months = [
            month(tax, sep(), 2_341_825, 2_341_825),
            month(tax, oct(), 1_724_010, 0),
        ];
        for mode in EVERY_MODE {
            let plan = plan(&purchases, &months, mode);

            assert_eq!(
                outcomes(&plan),
                [
                    None,
                    Some(Outcome::HeldLeavingSettled),
                    Some(Outcome::HeldLeavingSettled),
                    None
                ],
                "{mode:?}"
            );
            let september = figures(&plan, tax, sep());
            assert_eq!(
                (
                    september.withheld_after,
                    september.payable_after,
                    september.overpaid_after
                ),
                (2_341_825, 2_341_825, 0)
            );
            assert_eq!(figures(&plan, tax, oct()).withheld_after, 1_724_010);
        }
    }

    #[test]
    fn ac_19_leavers_of_r_8_and_r_5_leaving_r_100_with_r_90_paid_are_both_held_in_every_mode() {
        let tax = Uuid::now_v7();
        let purchases = [
            purchase(tax, "2026-09-10", 800, to(oct())),
            purchase(tax, "2026-09-11", 500, to(oct())),
        ];
        let months = [month(tax, sep(), 10_000, 9_000)];
        for mode in EVERY_MODE {
            let plan = plan(&purchases, &months, mode);

            assert_eq!(
                outcomes(&plan),
                [Some(Outcome::HeldLeavingSettled); 2],
                "{mode:?}"
            );
            assert_eq!(figures(&plan, tax, sep()).withheld_after, 10_000);
        }
    }

    #[test]
    fn ac_19_a_leaver_of_r_8_alone_leaving_r_100_with_r_90_paid_moves_only_when_forced() {
        let tax = Uuid::now_v7();
        let purchases = [purchase(tax, "2026-09-10", 800, to(oct()))];
        let months = [month(tax, sep(), 10_000, 9_000)];
        for (mode, outcome, after) in [
            (PlanMode::Live, Outcome::HeldLeavingSettled, 10_000),
            (
                PlanMode::Recompute { force: false },
                Outcome::HeldLeavingSettled,
                10_000,
            ),
            (
                PlanMode::Recompute { force: true },
                Outcome::ForcedMove,
                9_200,
            ),
        ] {
            let plan = plan(&purchases, &months, mode);

            assert_eq!(outcomes(&plan), [Some(outcome)], "{mode:?}");
            let september = figures(&plan, tax, sep());
            assert_eq!(
                (september.withheld_after, september.payable_after),
                (after, after)
            );
        }
    }

    #[test]
    fn without_force_a_month_whose_last_installment_cannot_take_the_outflow_holds_every_leaver() {
        let tax = Uuid::now_v7();
        let purchases = [
            purchase(tax, "2026-09-10", 250, to(oct())),
            purchase(tax, "2026-09-11", 250, to(oct())),
        ];
        for mode in [PlanMode::Live, PlanMode::Recompute { force: false }] {
            let plan = plan(&purchases, &[two_installments_half_paid(tax)], mode);

            assert_eq!(
                outcomes(&plan),
                [Some(Outcome::HeldLeavingSettled); 2],
                "{mode:?}"
            );
            assert_eq!(figures(&plan, tax, sep()).withheld_after, 1_000);
        }
    }

    #[test]
    fn a_forced_leaver_held_by_the_paid_month_rule_is_never_told_to_fix_the_installments() {
        let tax = Uuid::now_v7();
        let plan = plan(
            &[purchase(tax, "2026-09-10", 600, to(oct()))],
            &[two_installments_half_paid(tax)],
            PlanMode::Recompute { force: true },
        );

        assert_eq!(outcomes(&plan), [Some(Outcome::HeldLeavingSettled)]);
    }

    #[test]
    fn a_forced_leaver_whose_shrink_an_inflow_covers_is_never_told_to_fix_the_installments() {
        let tax = Uuid::now_v7();
        let august = date("2026-08-01");
        let plan = plan(
            &[
                purchase(tax, "2026-09-10", 500, to(oct())),
                purchase(tax, "2026-08-10", 500, to(sep())),
            ],
            &[two_installments_half_paid(tax), month(tax, august, 500, 0)],
            PlanMode::Recompute { force: true },
        );

        assert_eq!(
            outcomes(&plan),
            [Some(Outcome::ForcedMove), Some(Outcome::ForcedMove)]
        );
        let september = figures(&plan, tax, sep());
        assert_eq!((september.withheld_after, september.delta), (1_000, 0));
    }

    #[test]
    fn a_competence_move_never_leaves_a_paid_month_below_what_was_paid() {
        let tax = Uuid::now_v7();
        for mode in [
            PlanMode::Live,
            PlanMode::Recompute { force: false },
            PlanMode::Recompute { force: true },
        ] {
            let plan = plan(
                &[purchase(tax, "2026-09-10", 300, to(oct()))],
                &[month(tax, sep(), 1_000, 1_000)],
                mode,
            );

            assert_eq!(outcomes(&plan), [Some(Outcome::HeldLeavingSettled)]);
            let september = figures(&plan, tax, sep());
            assert_eq!(september.withheld_after, 1_000);
            assert_eq!(september.payable_after, 1_000);
            assert_eq!(september.overpaid_after, 0);
            assert_eq!(
                plan.items[0]
                    .after
                    .as_ref()
                    .unwrap()
                    .pending()
                    .unwrap()
                    .reason(),
                PendingReason::HeldLeavingSettled
            );
        }
    }

    #[test]
    fn a_forced_apply_holds_every_leaver_of_a_month_left_below_what_was_paid_and_applies_the_rest()
    {
        let tax = Uuid::now_v7();
        let november = date("2026-11-01");
        let plan = plan(
            &[
                purchase(tax, "2026-09-10", 300, to(oct())),
                purchase(tax, "2026-09-11", 200, to(oct())),
                purchase(tax, "2026-11-10", 100, to(oct())),
            ],
            &[month(tax, sep(), 1_000, 900), month(tax, november, 100, 0)],
            PlanMode::Recompute { force: true },
        );

        assert_eq!(
            outcomes(&plan),
            [
                Some(Outcome::HeldLeavingSettled),
                Some(Outcome::HeldLeavingSettled),
                Some(Outcome::Move)
            ]
        );
        assert_eq!(figures(&plan, tax, sep()).withheld_after, 1_000);
        assert_eq!(figures(&plan, tax, oct()).withheld_after, 100);
    }

    #[test]
    fn a_forced_apply_holds_all_purchases_leaving_a_paid_month_not_a_minimal_subset_because_their_tax_was_paid_on_that_months_guide()
     {
        let tax = Uuid::now_v7();
        let plan = plan(
            &[
                purchase(tax, "2026-09-10", 50, to(oct())),
                purchase(tax, "2026-09-11", 100, to(oct())),
            ],
            &[month(tax, sep(), 1_000, 900)],
            PlanMode::Recompute { force: true },
        );

        assert_eq!(
            outcomes(&plan),
            [
                Some(Outcome::HeldLeavingSettled),
                Some(Outcome::HeldLeavingSettled)
            ]
        );
        let september = figures(&plan, tax, sep());
        assert_eq!(september.withheld_after, 1_000);
        assert_eq!(september.overpaid_after, 0);
        assert_eq!(figures(&plan, tax, oct()).withheld_after, 0);
    }

    #[test]
    fn a_paid_month_kept_above_what_was_paid_by_an_inflow_lets_the_move_through() {
        let tax = Uuid::now_v7();
        let august = date("2026-08-01");
        let plan = plan(
            &[
                purchase(tax, "2026-09-10", 300, to(oct())),
                purchase(tax, "2026-08-10", 300, to(sep())),
            ],
            &[month(tax, sep(), 1_000, 1_000), month(tax, august, 300, 0)],
            PlanMode::Recompute { force: true },
        );

        assert_eq!(
            outcomes(&plan),
            [Some(Outcome::ForcedMove), Some(Outcome::ForcedMove)]
        );
        let september = figures(&plan, tax, sep());
        assert_eq!(september.withheld_after, 1_000);
        assert_eq!(september.overpaid_after, 0);
        assert_eq!(figures(&plan, tax, oct()).withheld_after, 300);
    }

    #[test]
    fn a_forced_leave_the_installments_cannot_take_is_held_installments() {
        let tax = Uuid::now_v7();
        let mut september = month(tax, sep(), 1_000, 0);
        let mut title = Title::new(TitleDraft {
            company_id: Uuid::nil(),
            kind: TitleKind::Payable,
            partner_id: Some(Uuid::now_v7()),
            description: "Funrural retido",
            category_id: Uuid::now_v7(),
            origin: TitleOrigin::MonthlyWithholding(Uuid::now_v7()),
            installments: vec![
                InstallmentDraft {
                    due_on: date("2026-10-20"),
                    amount: 500,
                },
                InstallmentDraft {
                    due_on: date("2026-10-21"),
                    amount: 500,
                },
            ],
        })
        .unwrap();
        title.settle(1, 500).unwrap();
        september.payable = Some(guide(title, 0));
        september.referenced = vec![1, 2];

        let plan = plan(
            &[purchase(tax, "2026-09-10", 500, to(oct()))],
            &[september],
            PlanMode::Recompute { force: true },
        );

        assert_eq!(outcomes(&plan), [Some(Outcome::HeldInstallments)]);
        assert_eq!(
            plan.items[0]
                .after
                .as_ref()
                .unwrap()
                .pending()
                .unwrap()
                .reason(),
            PendingReason::HeldInstallments
        );
    }

    #[test]
    fn a_paid_month_left_empty_is_held_even_forced_and_the_rest_applies() {
        let tax = Uuid::now_v7();
        let november = date("2026-11-01");
        let plan = plan(
            &[
                purchase(tax, "2026-09-10", 300, to(oct())),
                purchase(tax, "2026-11-10", 200, to(oct())),
            ],
            &[month(tax, sep(), 300, 300), month(tax, november, 200, 0)],
            PlanMode::Recompute { force: true },
        );

        assert_eq!(
            outcomes(&plan),
            [Some(Outcome::EmptyingSettledMonth), Some(Outcome::Move)]
        );
        assert_eq!(figures(&plan, tax, sep()).withheld_after, 300);
        assert_eq!(figures(&plan, tax, oct()).withheld_after, 200);
    }

    #[test]
    fn a_paid_month_that_would_go_below_zero_counts_as_emptied() {
        let tax = Uuid::now_v7();
        let plan = plan(
            &[purchase(tax, "2026-09-10", 300, to(oct()))],
            &[month(tax, sep(), 250, 250)],
            PlanMode::Recompute { force: true },
        );

        assert_eq!(outcomes(&plan), [Some(Outcome::EmptyingSettledMonth)]);
        assert_eq!(figures(&plan, tax, sep()).withheld_after, 250);
    }

    #[test]
    fn a_growth_below_the_overpaid_amount_leaves_the_payable_at_what_was_paid() {
        let paid = {
            let mut title = Title::new(TitleDraft {
                company_id: Uuid::nil(),
                kind: TitleKind::Payable,
                partner_id: Some(Uuid::now_v7()),
                description: "Funrural retido",
                category_id: Uuid::now_v7(),
                origin: TitleOrigin::MonthlyWithholding(Uuid::now_v7()),
                installments: vec![InstallmentDraft {
                    due_on: date("2026-10-20"),
                    amount: 150,
                }],
            })
            .unwrap();
            title.settle(1, 150).unwrap();
            title
        };

        let settled = paid.settled();
        let target = |withheld_after: i64| withheld_after.max(settled);

        assert_eq!(settle_to(&paid, target(100 + 30), &[1]), Some(150));
        assert_eq!(settle_to(&paid, target(100 + 80), &[1]), Some(180));
    }

    #[test]
    fn a_canceled_or_uncounted_purchase_only_changes_its_competence() {
        let tax = Uuid::now_v7();
        let mut canceled = purchase(tax, "2026-09-10", 300, to(oct()));
        canceled.canceled = true;
        canceled.counted.clear();
        let mut unpriced = purchase(tax, "2026-09-10", 0, to(oct()));
        unpriced.counted.clear();

        let plan = plan(&[canceled, unpriced], &[], PlanMode::Live);

        assert_eq!(
            outcomes(&plan),
            [Some(Outcome::CompetenceOnly), Some(Outcome::CompetenceOnly)]
        );
        assert!(plan.months.is_empty());
        assert!(plan.items.iter().all(|item| {
            let after = item.after.as_ref().unwrap();
            after.month() == oct() && after.pending().is_none()
        }));
    }

    #[test]
    fn a_purchase_with_a_reverted_withholding_keeps_its_month_in_every_mode() {
        let tax = Uuid::now_v7();
        for mode in [
            PlanMode::Live,
            PlanMode::Replay,
            PlanMode::Recompute { force: false },
            PlanMode::Recompute { force: true },
        ] {
            let mut reverted = purchase(tax, "2026-09-10", 0, to(oct()));
            reverted.canceled = true;
            reverted.reverted = true;
            reverted.counted.clear();

            let plan = plan(&[reverted], &[month(tax, sep(), 300, 300)], mode);

            assert_eq!(outcomes(&plan), [None]);
            assert!(plan.changed().next().is_none());
        }
    }

    #[test]
    fn a_live_purchase_with_one_tax_reverted_holds_the_other_in_sight_in_every_mode() {
        let tax = Uuid::now_v7();
        let mut purchase = purchase(tax, "2026-09-10", 60, to(oct()));
        purchase.reverted = true;
        for mode in EVERY_MODE {
            let plan = plan(
                std::slice::from_ref(&purchase),
                &[month(tax, sep(), 60, 0)],
                mode,
            );

            assert_eq!(
                outcomes(&plan),
                [Some(Outcome::HeldLeavingSettled)],
                "{mode:?}"
            );
            let after = plan.items[0].after.as_ref().unwrap();
            let pending = after.pending().unwrap();
            assert_eq!(
                (after.month(), pending.month(), pending.reason()),
                (sep(), oct(), PendingReason::HeldLeavingSettled)
            );
            let september = figures(&plan, tax, sep());
            assert_eq!((september.delta, september.held_difference), (0, -60));
            assert_eq!(figures(&plan, tax, oct()).held_difference, 60);
        }
    }

    #[test]
    fn a_reverted_withholding_in_the_same_month_still_refreshes_the_source_in_every_mode() {
        let tax = Uuid::now_v7();
        for mode in [
            PlanMode::Live,
            PlanMode::Replay,
            PlanMode::Recompute { force: false },
            PlanMode::Recompute { force: true },
        ] {
            let mut reverted = purchase(tax, "2026-09-10", 0, to(sep()));
            reverted.canceled = true;
            reverted.reverted = true;
            reverted.counted.clear();

            let plan = plan(&[reverted], &[month(tax, sep(), 300, 300)], mode);

            assert_eq!(outcomes(&plan), [None]);
            let changed: Vec<_> = plan.changed().collect();
            assert_eq!(changed.len(), 1);
            let after = changed[0].after.as_ref().unwrap();
            assert_eq!(after.month(), sep());
            assert_eq!(after.source(), CompetenceSource::FiscalInvoice);
        }
    }

    #[test]
    fn a_reverted_purchase_with_an_unknown_issue_date_is_reported_and_not_moved() {
        let tax = Uuid::now_v7();
        let mut reverted = purchase(tax, "2026-09-10", 0, Resolved::Unknown { ignored: vec![] });
        reverted.canceled = true;
        reverted.reverted = true;
        reverted.counted.clear();

        let plan = plan(&[reverted], &[month(tax, sep(), 300, 300)], PlanMode::Live);

        assert_eq!(outcomes(&plan), [Some(Outcome::IssueDateUnknown)]);
        assert!(plan.changed().next().is_none());
    }

    #[test]
    fn a_replay_marks_awaiting_recompute_and_moves_nothing() {
        let tax = Uuid::now_v7();
        let purchases = [purchase(tax, "2026-09-10", 300, to(oct()))];
        let months = [month(tax, sep(), 300, 0)];

        let first = plan(&purchases, &months, PlanMode::Replay);
        let mut marked = purchases[0].clone();
        marked.stored = first.items[0].after.clone().unwrap();
        let again = plan(&[marked], &months, PlanMode::Replay);

        assert_eq!(outcomes(&first), [Some(Outcome::AwaitingRecompute)]);
        assert_eq!(
            first.items[0]
                .after
                .as_ref()
                .unwrap()
                .pending()
                .unwrap()
                .reason(),
            PendingReason::AwaitingRecompute
        );
        assert!(first.months.iter().all(|figures| figures.delta == 0));
        assert_eq!(again.items[0].after, None);
    }

    #[test]
    fn a_move_out_of_or_into_a_closed_month_is_held_in_every_mode() {
        let tax = Uuid::now_v7();
        let mut closed = purchase(tax, "2026-09-10", 300, to(oct()));
        closed.period_closed = true;
        let months = [month(tax, sep(), 300, 0)];

        for mode in [
            PlanMode::Live,
            PlanMode::Replay,
            PlanMode::Recompute { force: false },
            PlanMode::Recompute { force: true },
        ] {
            let plan = plan(std::slice::from_ref(&closed), &months, mode);

            assert_eq!(outcomes(&plan), [Some(Outcome::HeldPeriodClosed)]);
            let after = plan.items[0].after.as_ref().unwrap();
            assert_eq!(after.month(), sep());
            assert_eq!(
                after.pending().unwrap().reason(),
                PendingReason::HeldPeriodClosed
            );
            assert!(plan.months.iter().all(|figures| figures.delta == 0));
            assert_eq!(figures(&plan, tax, sep()).held_difference, -300);
            assert_eq!(figures(&plan, tax, oct()).held_difference, 300);
        }
    }

    #[test]
    fn an_undone_purchase_leaves_its_reopened_month_only_by_the_recompute() {
        let tax = Uuid::now_v7();
        let mut undone = purchase(tax, "2026-09-10", 300, to(oct()));
        undone.canceled = true;
        undone.stored = undone.stored.held(sep(), PendingReason::HeldPeriodClosed);
        let months = [month(tax, sep(), 500, 0), month(tax, oct(), 700, 100)];
        let of =
            |purchase: &PlanPurchase, mode| plan(std::slice::from_ref(purchase), &months, mode);

        let mut closed = undone.clone();
        closed.period_closed = true;
        let held = of(&closed, PlanMode::Recompute { force: true });
        assert_eq!(outcomes(&held), [Some(Outcome::HeldPeriodClosed)]);
        assert_eq!(held.items[0].after, None);
        for mode in [PlanMode::Live, PlanMode::Replay] {
            assert_eq!(outcomes(&of(&undone, mode)), [None]);
        }

        let left = of(&undone, PlanMode::Recompute { force: false });

        assert_eq!(outcomes(&left), [Some(Outcome::Move)]);
        assert_eq!(left.items[0].resolved, None);
        let after = left.items[0].after.as_ref().unwrap();
        assert_eq!((after.month(), after.pending()), (sep(), None));
        assert_eq!(figures(&left, tax, sep()).withheld_after, 200);
        assert_eq!(left.months.len(), 1);
    }

    #[test]
    fn an_undone_purchase_paid_on_the_guide_is_held_and_forced_it_stays_as_reverted() {
        let (paid, unpaid) = (Uuid::now_v7(), Uuid::now_v7());
        let mut undone = purchase(paid, "2026-09-10", 300, to(oct()));
        undone.canceled = true;
        undone.counted.push((unpaid, 50));
        undone.stored = undone.stored.held(sep(), PendingReason::HeldPeriodClosed);
        let entering = purchase(paid, "2026-10-10", 300, to(sep()));
        let purchases = [undone, entering];
        let months = [
            month(paid, sep(), 500, 100),
            month(unpaid, sep(), 50, 0),
            month(paid, oct(), 300, 0),
        ];

        let held = plan(&purchases, &months, PlanMode::Recompute { force: false });
        let pending = held.items[0].after.as_ref().unwrap().pending().unwrap();
        assert_eq!(
            (pending.month(), pending.reason()),
            (sep(), PendingReason::HeldLeavingSettled)
        );
        assert!(held.items[0].reverted.is_empty());

        let forced = plan(&purchases, &months, PlanMode::Recompute { force: true });
        assert_eq!(outcomes(&forced), [Some(Outcome::ForcedMove); 2]);
        assert_eq!(forced.items[0].reverted, [paid]);
        assert_eq!(forced.items[0].after.as_ref().unwrap().pending(), None);
        assert_eq!(figures(&forced, paid, sep()).withheld_after, 800);
        assert_eq!(figures(&forced, unpaid, sep()).withheld_after, 0);
    }

    #[test]
    fn a_resolution_back_to_the_stored_month_clears_the_pending() {
        let tax = Uuid::now_v7();
        let mut pending = purchase(tax, "2026-09-10", 300, to(sep()));
        pending.stored = pending
            .stored
            .held(oct(), PendingReason::HeldLeavingSettled);

        let plan = plan(&[pending], &[], PlanMode::Live);

        assert_eq!(outcomes(&plan), [Some(Outcome::PendingCleared)]);
        assert_eq!(plan.items[0].after.as_ref().unwrap().pending(), None);
    }

    #[test]
    fn an_unknown_issue_date_changes_nothing() {
        let tax = Uuid::now_v7();
        let plan = plan(
            &[purchase(
                tax,
                "2026-09-10",
                300,
                Resolved::Unknown { ignored: vec![] },
            )],
            &[month(tax, sep(), 300, 0)],
            PlanMode::Live,
        );

        assert_eq!(outcomes(&plan), [Some(Outcome::IssueDateUnknown)]);
        assert_eq!(plan.items[0].after, None);
    }

    #[test]
    fn a_held_purchase_already_pending_for_the_same_month_writes_nothing_again() {
        let tax = Uuid::now_v7();
        let mut held = purchase(tax, "2026-09-10", 300, to(oct()));
        held.stored = held.stored.held(oct(), PendingReason::HeldEnteringSettled);

        let plan = plan(
            &[held],
            &[month(tax, sep(), 300, 0), month(tax, oct(), 500, 1)],
            PlanMode::Live,
        );

        assert_eq!(outcomes(&plan), [Some(Outcome::HeldEnteringSettled)]);
        assert_eq!(plan.items[0].after, None);
    }

    #[test]
    fn a_paid_month_emptied_only_after_another_emptying_purchase_is_held_stays_non_empty() {
        let tax = Uuid::now_v7();
        let november = date("2026-11-01");
        let plan = plan(
            &[
                purchase(tax, "2026-09-10", 100, to(november)),
                purchase(tax, "2026-10-05", 50, to(sep())),
            ],
            &[month(tax, sep(), 100, 100), month(tax, oct(), 50, 50)],
            PlanMode::Recompute { force: true },
        );

        assert_eq!(plan.items[1].outcome, Some(Outcome::EmptyingSettledMonth));
        for figures in &plan.months {
            assert!(
                figures.settled == 0 || figures.withheld_after > 0,
                "paid month {} emptied: {figures:?}",
                figures.month
            );
        }
        assert_eq!(plan.items[0].outcome, Some(Outcome::HeldLeavingSettled));
    }

    #[test]
    fn a_three_month_chain_of_emptying_purchases_is_held_whole_when_forced() {
        let tax = Uuid::now_v7();
        let november = date("2026-11-01");
        let december = date("2026-12-01");
        let plan = plan(
            &[
                purchase(tax, "2026-09-10", 100, to(december)),
                purchase(tax, "2026-10-10", 100, to(sep())),
                purchase(tax, "2026-11-10", 100, to(oct())),
            ],
            &[
                month(tax, sep(), 100, 100),
                month(tax, oct(), 100, 100),
                month(tax, november, 100, 100),
            ],
            PlanMode::Recompute { force: true },
        );

        assert_eq!(outcomes(&plan), [Some(Outcome::EmptyingSettledMonth); 3]);
        for month in [sep(), oct(), november] {
            let figures = figures(&plan, tax, month);
            assert_eq!((figures.withheld_after, figures.delta), (100, 0));
        }
    }

    #[test]
    fn a_hold_that_re_empties_a_month_already_checked_holds_its_leavers_too() {
        let tax = Uuid::now_v7();
        let december = date("2026-12-01");
        let plan = plan(
            &[
                purchase(tax, "2026-09-10", 60, to(december)),
                purchase(tax, "2026-09-12", 40, to(december)),
                purchase(tax, "2026-10-10", 30, to(sep())),
            ],
            &[month(tax, sep(), 100, 100), month(tax, oct(), 30, 30)],
            PlanMode::Recompute { force: true },
        );

        assert_eq!(
            outcomes(&plan),
            [
                Some(Outcome::HeldLeavingSettled),
                Some(Outcome::HeldLeavingSettled),
                Some(Outcome::EmptyingSettledMonth)
            ]
        );
        assert_eq!(figures(&plan, tax, sep()).withheld_after, 100);
        assert_eq!(figures(&plan, tax, oct()).withheld_after, 30);
    }

    #[test]
    fn a_paid_month_that_keeps_a_partner_inflow_is_not_held_by_the_cascade() {
        let tax = Uuid::now_v7();
        let december = date("2026-12-01");
        let plan = plan(
            &[
                purchase(tax, "2026-09-10", 100, to(december)),
                purchase(tax, "2026-10-10", 40, to(sep())),
            ],
            &[month(tax, sep(), 100, 100), month(tax, oct(), 80, 40)],
            PlanMode::Recompute { force: true },
        );

        assert_eq!(
            outcomes(&plan),
            [Some(Outcome::HeldLeavingSettled), Some(Outcome::ForcedMove)]
        );
        assert_eq!(figures(&plan, tax, sep()).withheld_after, 140);
        assert_eq!(figures(&plan, tax, oct()).withheld_after, 40);
    }

    #[test]
    fn no_paid_month_is_left_empty_or_below_what_was_paid_and_the_total_is_kept_in_any_cascade() {
        let tax = Uuid::now_v7();
        let months = [sep(), oct(), date("2026-11-01"), date("2026-12-01")];
        let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = move |bound: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % bound
        };
        for round in 0..600 {
            let count = 1 + next(6) as usize;
            let mut purchases = Vec::new();
            let mut stored = [0_i64; 4];
            for _ in 0..count {
                let from = next(4) as usize;
                let amount = 10 * (1 + next(5) as i64);
                let target = next(4) as usize;
                let day = format!("2026-{:02}-10", 9 + from);
                stored[from] += amount;
                purchases.push(purchase(tax, &day, amount, to(months[target])));
            }
            let paid: Vec<bool> = (0..4).map(|_| next(2) == 0).collect();
            let plan_months: Vec<PlanMonth> = (0..4)
                .filter(|&index| stored[index] > 0)
                .map(|index| {
                    let settled = if paid[index] {
                        1 + next(stored[index] as u64) as i64
                    } else {
                        0
                    };
                    month(tax, months[index], stored[index], settled)
                })
                .collect();
            for mode in [
                PlanMode::Live,
                PlanMode::Recompute { force: false },
                PlanMode::Recompute { force: true },
            ] {
                let plan = plan(&purchases, &plan_months, mode);
                let delta: i64 = plan.months.iter().map(|figures| figures.delta).sum();
                assert_eq!(delta, 0, "round {round}");
                for figures in &plan.months {
                    assert!(
                        figures.settled == 0 || figures.withheld_after > 0,
                        "round {round}: paid month emptied: {figures:?}"
                    );
                    assert!(
                        mode.forced() || figures.settled == 0 || figures.delta == 0,
                        "round {round}: paid month changed without force: {figures:?}"
                    );
                    assert!(
                        figures.settled == 0 || figures.withheld_after >= figures.settled,
                        "round {round}: paid month left below what was paid: {figures:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_paid_month_left_exactly_at_what_was_paid_lets_only_a_forced_move_through() {
        let tax = Uuid::now_v7();
        let plan = plan(
            &[purchase(tax, "2026-09-10", 300, to(oct()))],
            &[month(tax, sep(), 1_000, 700)],
            PlanMode::Recompute { force: true },
        );

        assert_eq!(outcomes(&plan), [Some(Outcome::ForcedMove)]);
        let september = figures(&plan, tax, sep());
        assert_eq!(september.withheld_after, 700);
        assert_eq!(september.payable_after, 700);
        assert_eq!(september.overpaid_after, 0);
    }

    #[test]
    fn a_paid_month_left_one_cent_below_what_was_paid_holds_the_move_in_every_mode() {
        let tax = Uuid::now_v7();
        for mode in [
            PlanMode::Live,
            PlanMode::Recompute { force: false },
            PlanMode::Recompute { force: true },
        ] {
            let plan = plan(
                &[purchase(tax, "2026-09-10", 301, to(oct()))],
                &[month(tax, sep(), 1_000, 700)],
                mode,
            );

            assert_eq!(outcomes(&plan), [Some(Outcome::HeldLeavingSettled)]);
            assert_eq!(figures(&plan, tax, sep()).withheld_after, 1_000);
        }
    }

    #[test]
    fn a_purchase_with_two_taxes_is_held_whole_when_one_of_them_would_leave_its_paid_month_below_what_was_paid()
     {
        let first = Uuid::now_v7();
        let second = Uuid::now_v7();
        let mut both = purchase(first, "2026-09-10", 100, to(oct()));
        both.counted = vec![(first, 100), (second, 100)];
        for mode in [
            PlanMode::Live,
            PlanMode::Recompute { force: false },
            PlanMode::Recompute { force: true },
        ] {
            let plan = plan(
                std::slice::from_ref(&both),
                &[
                    month(first, sep(), 1_000, 0),
                    month(second, sep(), 150, 100),
                ],
                mode,
            );

            assert_eq!(outcomes(&plan), [Some(Outcome::HeldLeavingSettled)]);
            assert_eq!(figures(&plan, first, sep()).withheld_after, 1_000);
            assert_eq!(figures(&plan, second, sep()).withheld_after, 150);
        }
    }

    #[test]
    fn a_forced_purchase_with_two_taxes_that_would_empty_one_paid_month_is_held_as_emptying() {
        let first = Uuid::now_v7();
        let second = Uuid::now_v7();
        let mut both = purchase(first, "2026-09-10", 100, to(oct()));
        both.counted = vec![(first, 100), (second, 100)];

        let plan = plan(
            std::slice::from_ref(&both),
            &[
                month(first, sep(), 1_000, 0),
                month(second, sep(), 100, 100),
            ],
            PlanMode::Recompute { force: true },
        );

        assert_eq!(outcomes(&plan), [Some(Outcome::EmptyingSettledMonth)]);
        assert_eq!(figures(&plan, first, sep()).withheld_after, 1_000);
        assert_eq!(figures(&plan, second, sep()).withheld_after, 100);
    }

    #[test]
    fn a_forced_cascade_through_two_paid_months_holds_each_leaver_in_turn() {
        let tax = Uuid::now_v7();
        let plan = plan(
            &[
                purchase(tax, "2026-09-10", 300, to(oct())),
                purchase(tax, "2026-10-10", 300, to(date("2026-11-01"))),
            ],
            &[month(tax, sep(), 1_000, 800), month(tax, oct(), 500, 400)],
            PlanMode::Recompute { force: true },
        );

        assert_eq!(
            outcomes(&plan),
            [
                Some(Outcome::HeldLeavingSettled),
                Some(Outcome::HeldLeavingSettled)
            ]
        );
        assert_eq!(figures(&plan, tax, sep()).withheld_after, 1_000);
        assert_eq!(figures(&plan, tax, oct()).withheld_after, 500);
        assert!(plan.months.iter().all(|figures| figures.delta == 0));
    }

    #[test]
    fn a_single_purchase_that_would_empty_a_paid_month_is_emptying_in_every_mode() {
        let tax = Uuid::now_v7();
        for mode in EVERY_MODE {
            let plan = plan(
                &[purchase(tax, "2026-09-10", 300, to(oct()))],
                &[month(tax, sep(), 300, 300)],
                mode,
            );

            assert_eq!(
                outcomes(&plan),
                [Some(Outcome::EmptyingSettledMonth)],
                "{mode:?}"
            );
            assert_eq!(figures(&plan, tax, sep()).withheld_after, 300);
            assert_eq!(figures(&plan, tax, oct()).withheld_after, 0);
        }
    }

    #[test]
    fn an_unpaid_month_is_never_held_leaving_settled_and_its_leavers_move_when_the_installments_take_them()
     {
        let tax = Uuid::now_v7();
        let purchases = [
            purchase(tax, "2026-09-10", 200, to(oct())),
            purchase(tax, "2026-09-11", 300, to(oct())),
        ];
        for mode in EVERY_MODE {
            let plan = plan(&purchases, &[month(tax, sep(), 1_000, 0)], mode);

            assert_eq!(outcomes(&plan), [Some(Outcome::Move); 2], "{mode:?}");
            assert_eq!(figures(&plan, tax, sep()).withheld_after, 500);
        }
    }

    #[test]
    fn a_forced_held_installments_hold_removing_an_inflow_holds_the_leavers_of_the_month_it_was_entering()
     {
        let tax = Uuid::now_v7();
        let november = date("2026-11-01");
        let inflow = purchase(tax, "2026-09-10", 500, to(oct()));
        let leaver = purchase(tax, "2026-10-10", 300, to(november));
        let (inflow_id, leaver_id) = (inflow.id, leaver.id);
        let plan = plan(
            &[inflow, leaver],
            &[two_installments_half_paid(tax), month(tax, oct(), 500, 500)],
            PlanMode::Recompute { force: true },
        );

        let by_id = outcome_by_id(&plan);
        assert_eq!(by_id[&inflow_id], Some(Outcome::HeldInstallments));
        assert_eq!(by_id[&leaver_id], Some(Outcome::HeldLeavingSettled));
        assert!(plan.months.iter().all(|figures| figures.delta == 0));
        assert_eq!(figures(&plan, tax, oct()).withheld_after, 500);
        assert_eq!(figures(&plan, tax, sep()).withheld_after, 1_000);
    }
}
