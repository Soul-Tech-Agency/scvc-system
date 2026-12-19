use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use crate::application::repositories::traits::movement_repository::{
    BatchLimits, Checked, Confirmation, LineBalance, MovementFilter, MovementRepository,
    NegativeBalance, RecordMovements, Registration, Shortfall, UsedItem,
};

type Staged = (
    HashMap<BalanceKey, (i64, i64)>,
    Vec<Movement>,
    Vec<NegativeBalance>,
    Vec<LineBalance>,
);
use crate::enterprise::entities::harvest::Harvest;
use crate::enterprise::entities::movement::{Movement, MovementLine};
use crate::enterprise::entities::product::Product;
use crate::enterprise::stock_policy::{self, NegativePolicy};
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

pub type BalanceKey = (Uuid, Uuid, Option<Uuid>, Option<Uuid>);

#[derive(Default)]
pub struct FakeMovementRepository {
    pub(super) movements: Mutex<Vec<Movement>>,
    pub(super) balances: Mutex<HashMap<BalanceKey, (i64, i64)>>,
    pub(super) products: Mutex<HashMap<Uuid, Product>>,
    harvests: Mutex<HashMap<Uuid, Harvest>>,
    purged: Mutex<HashSet<Uuid>>,
    inbox: Mutex<HashSet<(Uuid, &'static str)>>,
    actions: Mutex<Vec<ActionPerformed>>,
    events: Mutex<Vec<EventEnvelope>>,
}

fn average_cost(value: i64, moved: i64, quantity: i64) -> i64 {
    let numerator = i128::from(value) * i128::from(moved);
    let denominator = i128::from(quantity);
    i64::try_from((2 * numerator + denominator) / (2 * denominator)).unwrap()
}

fn prorated(value: i64, kept: i64, entered: i64) -> i64 {
    let numerator = i128::from(value) * i128::from(kept);
    let denominator = i128::from(entered);
    i64::try_from((2 * numerator + denominator) / (2 * denominator)).unwrap()
}

impl FakeMovementRepository {
    pub fn with_balance(self, key: BalanceKey, quantity: i64, value: i64) -> Self {
        self.balances.lock().unwrap().insert(key, (quantity, value));
        self
    }

    pub fn with_products(self, products: &[Product]) -> Self {
        self.products.lock().unwrap().extend(
            products
                .iter()
                .map(|product| (product.id(), product.clone())),
        );
        self
    }

    pub fn with_harvests(self, harvests: &[Harvest]) -> Self {
        self.harvests.lock().unwrap().extend(
            harvests
                .iter()
                .map(|harvest| (harvest.id(), harvest.clone())),
        );
        self
    }

    pub fn with_purged(self, ids: &[Uuid]) -> Self {
        self.purged.lock().unwrap().extend(ids.iter().copied());
        self
    }

    pub fn with_movement(self, movement: Movement) -> Self {
        self.movements.lock().unwrap().push(movement);
        self
    }

    pub fn balance(&self, key: BalanceKey) -> (i64, i64) {
        self.balances
            .lock()
            .unwrap()
            .get(&key)
            .copied()
            .unwrap_or_default()
    }

    pub fn stored(&self) -> Vec<Movement> {
        let movements = self.movements.lock().unwrap().clone();
        movements
            .iter()
            .map(|movement| self.view(movement))
            .collect()
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<EventEnvelope> {
        self.events.lock().unwrap().clone()
    }

    pub fn recorded(&self, inbox: &InboxEntry) -> bool {
        self.inbox
            .lock()
            .unwrap()
            .contains(&(inbox.event_id, inbox.subscriber))
    }

    fn view(&self, movement: &Movement) -> Movement {
        let mut view = movement.clone();
        let reversal = self
            .movements
            .lock()
            .unwrap()
            .iter()
            .find(|stored| stored.origin() == MovementOrigin::Reversal(movement.id()))
            .map(Movement::id);
        if let Some(reversal) = reversal {
            view.mark_reversed_by(reversal);
        }
        view
    }

    fn staged(
        &self,
        movements: &[Movement],
        confirmation: Confirmation,
    ) -> Result<Result<Staged, Registration>, RepositoryError> {
        let mut balances = self.balances.lock().unwrap().clone();
        let grains: HashSet<Uuid> = self
            .products
            .lock()
            .unwrap()
            .values()
            .filter(|product| product.is_grain())
            .map(|product| product.id())
            .collect();
        let stored = self.movements.lock().unwrap().clone();
        let mut settled = Vec::new();
        let mut negatives = Vec::new();
        let mut lines = Vec::new();
        for (index, movement) in movements.iter().enumerate() {
            let netting = movement
                .netted_surplus()
                .is_some_and(|netted| Self::netting_holds(&stored, movement, netted.closing_id()));
            let covered = movement.negative_cover().map_or(0, |cover| {
                Self::covered(&stored, movement, cover.closing_id())
            });
            let mut remaining = None;
            let costs = match Self::apply(
                &mut balances,
                &grains,
                (index, netting, covered, &mut remaining),
                movement,
                &mut negatives,
                confirmation,
                &mut lines,
            ) {
                Ok(costs) => costs,
                Err(refused) => return Ok(Err(refused)),
            };
            let cover = movement
                .negative_cover()
                .zip(remaining)
                .map(|(cover, remaining)| cover.with_remaining(remaining));
            settled.push(
                movement
                    .clone()
                    .settle(&costs)
                    .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?
                    .covering_negative(cover),
            );
        }
        Ok(Ok((balances, settled, negatives, lines)))
    }

    fn unique_origin(movement: &Movement) -> Option<MovementOrigin> {
        match movement.origin() {
            origin @ (MovementOrigin::Purchase(_) | MovementOrigin::Reversal(_)) => Some(origin),
            _ => None,
        }
    }

    fn covered(stored: &[Movement], movement: &Movement, closing_id: Uuid) -> i64 {
        let Some(line) = movement.lines().first() else {
            return 0;
        };
        stored
            .iter()
            .filter(|candidate| {
                candidate
                    .negative_cover()
                    .is_some_and(|cover| cover.closing_id() == closing_id)
                    && !stored
                        .iter()
                        .any(|other| other.origin() == MovementOrigin::Reversal(candidate.id()))
            })
            .flat_map(Movement::lines)
            .filter(|covered| {
                covered.company_id() == line.company_id()
                    && covered.product_id() == line.product_id()
                    && covered.owner_id().is_none()
                    && covered.harvest_id() == line.harvest_id()
            })
            .map(MovementLine::quantity)
            .sum()
    }

    fn netting_holds(stored: &[Movement], movement: &Movement, closing_id: Uuid) -> bool {
        let Some(line) = movement.lines().first() else {
            return false;
        };
        let adjusted = stored.iter().any(|candidate| {
            candidate.kind() == MovementKind::Adjustment
                && candidate.origin() == MovementOrigin::HarvestClosing(closing_id)
                && candidate.lines().iter().any(|adjusted| {
                    adjusted.company_id() == line.company_id()
                        && adjusted.product_id() == line.product_id()
                        && adjusted.owner_id().is_none()
                        && adjusted.harvest_id() == line.harvest_id()
                        && adjusted.quantity() > 0
                })
        });
        let posted = stored
            .iter()
            .any(|candidate| candidate.origin() == movement.origin());
        adjusted && !posted
    }

    fn apply(
        balances: &mut HashMap<BalanceKey, (i64, i64)>,
        grains: &HashSet<Uuid>,
        (index, netting, covered, remaining): (usize, bool, i64, &mut Option<i64>),
        movement: &Movement,
        negatives: &mut Vec<NegativeBalance>,
        confirmation: Confirmation,
        lines: &mut Vec<LineBalance>,
    ) -> Result<Vec<i64>, Registration> {
        let mut costs = Vec::new();
        let mut origin_cost = 0;
        for (number, line) in movement.lines().iter().enumerate() {
            let balance = balances.entry(line.balance_key()).or_insert((0, 0));
            let mut policy = stock_policy::negative_policy(
                movement,
                number,
                grains.contains(&line.product_id()),
            );
            if movement.netted_surplus().is_some()
                && policy == NegativePolicy::Always
                && line.owner_id().is_none()
                && !netting
            {
                policy = NegativePolicy::Never;
            }
            let (company_id, product_id, owner_id, harvest_id) = line.balance_key();
            let shortfall = Shortfall {
                index,
                line: number,
                company_id,
                product_id,
                owner_id,
                harvest_id,
                current: balance.0,
                resulting: balance.0.saturating_add(line.quantity()),
            };
            let below = balance.0 < -line.quantity();
            let confirmed =
                movement.negative_balance_confirmed() || confirmation == Confirmation::Assume;
            if policy == NegativePolicy::OnConfirmation && below && !confirmed {
                return Err(Registration::NegativeUnconfirmed(shortfall));
            }
            if policy == NegativePolicy::Always
                || (policy == NegativePolicy::OnConfirmation && confirmed)
            {
                lines.push(LineBalance {
                    index,
                    line: number,
                    company_id,
                    product_id,
                    owner_id,
                    harvest_id,
                    current: shortfall.current,
                    resulting: shortfall.resulting,
                    confirmation_required: below
                        && policy == NegativePolicy::OnConfirmation
                        && !movement.negative_balance_confirmed(),
                });
                let Some(left) = balance.0.checked_add(line.quantity()) else {
                    return Err(Registration::Overflow(index, number));
                };
                // Like Pg: the average cost while covered, the whole remaining
                // value when the exit crosses zero, and no value at or below 0.
                let moved = -line.quantity();
                let taken = if balance.0 > moved {
                    average_cost(balance.1, moved, balance.0)
                } else {
                    balance.1
                };
                balance.1 = if balance.0 > moved {
                    balance.1 - taken
                } else {
                    0
                };
                balance.0 = left;
                if left < 0 {
                    let (company_id, product_id, owner_id, harvest_id) = line.balance_key();
                    negatives.push(NegativeBalance {
                        movement_id: movement.id(),
                        company_id,
                        product_id,
                        owner_id,
                        harvest_id,
                        quantity: left,
                    });
                }
                origin_cost = taken;
                costs.push(-taken);
            } else if line.quantity() < 0 {
                let moved = -line.quantity();
                if balance.0 < moved {
                    return Err(Registration::InsufficientStock(shortfall));
                }
                lines.push(LineBalance {
                    index,
                    line: number,
                    company_id,
                    product_id,
                    owner_id,
                    harvest_id,
                    current: shortfall.current,
                    resulting: shortfall.resulting,
                    confirmation_required: false,
                });
                let taken = match line.cost() {
                    LineCost::Known(cost) => -cost,
                    LineCost::Average | LineCost::FromOrigin => {
                        average_cost(balance.1, moved, balance.0)
                    }
                };
                balance.1 = if balance.0 == moved {
                    0
                } else {
                    (balance.1 - taken).max(0)
                };
                balance.0 -= moved;
                origin_cost = taken;
                costs.push(-taken);
            } else {
                if let Some(cover) = movement.negative_cover()
                    && owner_id.is_none()
                {
                    match cover.admit(line.quantity(), balance.0, covered) {
                        Ok(left) => *remaining = Some(left),
                        Err(refusal) => return Err(Registration::CoverRefused(shortfall, refusal)),
                    }
                }
                let added = match line.cost() {
                    LineCost::Known(cost) => cost,
                    LineCost::FromOrigin => origin_cost,
                    LineCost::Average => 0,
                };
                let (Some(quantity), Some(value)) = (
                    balance.0.checked_add(line.quantity()),
                    balance.1.checked_add(added),
                ) else {
                    return Err(Registration::Overflow(index, number));
                };
                // Like Pg: only the part of the entry above zero keeps its cost,
                // except a reversal, which gives back the whole cost the exit took.
                let reversal = matches!(movement.origin(), MovementOrigin::Reversal(_));
                let kept = if quantity <= 0 {
                    0
                } else if balance.0 >= 0 || reversal {
                    value
                } else {
                    prorated(added, quantity, line.quantity())
                };
                *balance = (quantity, kept);
                costs.push(added);
            }
        }
        Ok(costs)
    }
}

#[async_trait]
impl MovementRepository for FakeMovementRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Movement>, RepositoryError> {
        Ok(self.stored().into_iter().find(|movement| {
            movement.id() == id
                && movement
                    .lines()
                    .iter()
                    .any(|line| line.company_id() == company_id)
        }))
    }

    async fn find_by_origin(
        &self,
        company_id: Uuid,
        origin: MovementOrigin,
    ) -> Result<Vec<Movement>, RepositoryError> {
        let mut movements: Vec<Movement> = self
            .stored()
            .into_iter()
            .filter(|movement| movement.company_id() == company_id && movement.origin() == origin)
            .collect();
        movements.sort_by_key(|movement| (movement.created_at(), movement.id()));
        Ok(movements)
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &MovementFilter,
        page: &PageRequest,
    ) -> Result<Page<Movement>, RepositoryError> {
        let mut movements: Vec<Movement> = self
            .stored()
            .into_iter()
            .filter(|movement| {
                movement.lines().iter().any(|line| {
                    line.company_id() == company_id
                        && filter
                            .product_id
                            .is_none_or(|product_id| line.product_id() == product_id)
                        && filter.owner.matches(line.owner_id())
                        && filter.harvest.matches(line.harvest_id())
                })
            })
            .filter(|movement| filter.kind.is_none_or(|kind| movement.kind() == kind))
            .filter(|movement| {
                filter
                    .used_in_harvest_id
                    .is_none_or(|id| movement.used_in_harvest_id() == Some(id))
            })
            .filter(|movement| {
                filter
                    .origin
                    .is_none_or(|origin| movement.origin().kind() == origin)
            })
            .filter(|movement| {
                filter
                    .origin_id
                    .is_none_or(|id| movement.origin().id() == Some(id))
            })
            .filter(|movement| filter.period.contains(movement.occurred_at()))
            .collect();
        movements.sort_by_key(|movement| std::cmp::Reverse((movement.created_at(), movement.id())));
        Ok(paginate(movements, page))
    }

    async fn used_in(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<Vec<UsedItem>, RepositoryError> {
        let stored = self.stored();
        let used_in = |movement: &Movement| match movement.origin() {
            MovementOrigin::Reversal(original) => stored
                .iter()
                .find(|candidate| candidate.id() == original)
                .and_then(Movement::used_in_harvest_id),
            _ => movement.used_in_harvest_id(),
        };
        let mut totals: BTreeMap<Uuid, (i64, i64)> = BTreeMap::new();
        for movement in stored.iter().filter(|movement| {
            matches!(
                movement.kind(),
                MovementKind::Exit | MovementKind::Loss | MovementKind::Reversal
            ) && used_in(movement) == Some(harvest_id)
        }) {
            for line in movement
                .lines()
                .iter()
                .filter(|line| line.company_id() == company_id)
            {
                let total = totals.entry(line.product_id()).or_default();
                total.0 -= line.quantity();
                total.1 -= line.cost().known().unwrap_or_default();
            }
        }
        Ok(totals
            .into_iter()
            .filter(|(_, (quantity, cost))| *quantity != 0 || *cost != 0)
            .map(|(product_id, (quantity, cost))| UsedItem {
                product_id,
                quantity,
                cost,
            })
            .collect())
    }

    async fn register(
        &self,
        movements: &[Movement],
        inbox: Option<&InboxEntry>,
        records: RecordMovements<'_>,
    ) -> Result<Registration, RepositoryError> {
        if let Some(entry) = inbox
            && self.recorded(entry)
        {
            return Ok(Registration::AlreadyProcessed);
        }

        let stored = self.movements.lock().unwrap().clone();
        let mut taken: Vec<MovementOrigin> =
            stored.iter().filter_map(Self::unique_origin).collect();
        for origin in movements.iter().filter_map(Self::unique_origin) {
            if taken.contains(&origin) {
                return Err(RepositoryError::Conflict(
                    "movements_reversal_key".to_string(),
                ));
            }
            taken.push(origin);
        }

        let products = self.products.lock().unwrap().clone();
        let harvests = self.harvests.lock().unwrap().clone();
        let purged = self.purged.lock().unwrap().clone();
        for movement in movements {
            let needs_active = movement.needs_active_references();
            if movement.lines().iter().any(|line| {
                purged.contains(&line.product_id())
                    || (needs_active
                        && products
                            .get(&line.product_id())
                            .is_some_and(Product::is_removed))
            }) {
                return Ok(Registration::Unavailable("product"));
            }
            if movement
                .lines()
                .iter()
                .filter_map(MovementLine::harvest_id)
                .chain(movement.used_in_harvest_id())
                .any(|id| {
                    purged.contains(&id)
                        || (needs_active && harvests.get(&id).is_some_and(Harvest::is_removed))
                })
            {
                return Ok(Registration::Unavailable("harvest"));
            }
        }

        let (balances, settled, negatives, _) =
            match self.staged(movements, Confirmation::AsSent)? {
                Ok(staged) => staged,
                Err(refused) => return Ok(refused),
            };

        let written = records(&settled, &negatives);
        *self.balances.lock().unwrap() = balances;
        self.movements
            .lock()
            .unwrap()
            .extend(settled.iter().cloned());
        if let Some(entry) = inbox {
            self.inbox
                .lock()
                .unwrap()
                .insert((entry.event_id, entry.subscriber));
        }
        self.actions.lock().unwrap().extend(written.actions);
        self.events.lock().unwrap().extend(written.events);
        Ok(Registration::Registered(settled, negatives))
    }

    async fn register_batch(
        &self,
        movements: &[Movement],
        records: RecordMovements<'_>,
        _limits: BatchLimits,
    ) -> Result<Registration, RepositoryError> {
        self.register(movements, None, records).await
    }

    async fn check_register(
        &self,
        movements: &[Movement],
        records: RecordMovements<'_>,
        _limits: BatchLimits,
    ) -> Result<Checked, RepositoryError> {
        Ok(match self.staged(movements, Confirmation::Assume)? {
            Ok((_, settled, negatives, lines)) => {
                let _ = records(&settled, &negatives);
                Checked::Passed(lines)
            }
            Err(refused) => Checked::Refused(refused),
        })
    }

    async fn answer(
        &self,
        inbox: &InboxEntry,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        if !self
            .inbox
            .lock()
            .unwrap()
            .insert((inbox.event_id, inbox.subscriber))
        {
            return Ok(false);
        }
        self.events.lock().unwrap().extend_from_slice(events);
        Ok(true)
    }
}
