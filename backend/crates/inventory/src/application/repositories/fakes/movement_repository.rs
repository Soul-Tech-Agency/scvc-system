use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use chrono_tz::America::Sao_Paulo;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::idempotency::{Attempt, CLAIMED, Stored};
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use crate::application::ports::undo_check::UndoAccounts;
use crate::application::repositories::traits::movement_repository::{
    AcceptedByFinance, BatchLimits, Checked, Confirmation, ExitReversal, LineBalance,
    MovementFilter, MovementRepository, NegativeBalance, PARTNER_DEBT, RecordMovements,
    Registration, Shortfall, Taken, UsedItem,
};

type Staged = (
    HashMap<BalanceKey, (i64, i64)>,
    Vec<Movement>,
    Vec<NegativeBalance>,
    Vec<LineBalance>,
);
use crate::enterprise::entities::harvest::Harvest;
pub use crate::enterprise::entities::movement::BalanceKey;
use crate::enterprise::entities::movement::{Movement, MovementLine};
use crate::enterprise::entities::product::Product;
use crate::enterprise::stock_policy::{self, NegativePolicy};
use crate::enterprise::value_objects::movement::entry_reversal_acceptance::EntryReversalAcceptance;
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::{MovementOrigin, OriginKind};

#[derive(Default)]
pub struct FakeMovementRepository {
    pub(super) movements: Mutex<Vec<Movement>>,
    pub(super) balances: Mutex<HashMap<BalanceKey, (i64, i64)>>,
    pub(super) products: Mutex<HashMap<Uuid, Product>>,
    harvests: Mutex<HashMap<Uuid, Harvest>>,
    purged: Mutex<HashSet<Uuid>>,
    inbox: Mutex<HashSet<(Uuid, &'static str)>>,
    pub(super) actions: Mutex<Vec<ActionPerformed>>,
    pub(super) dismissed: Mutex<HashMap<(Uuid, BalanceKey), i64>>,
    events: Mutex<Vec<EventEnvelope>>,
    attempts: Mutex<Vec<(Attempt, Uuid)>>,
    covering: Mutex<HashMap<(Uuid, Uuid), (Uuid, String)>>,
    moves: Mutex<HashMap<Uuid, Uuid>>,
    acceptances: Mutex<Vec<EntryReversalAcceptance>>,
    held: Mutex<Vec<UndoAccounts>>,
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

    /// The company's exit covers the ticket with this code.
    pub fn covering(self, company_id: Uuid, exit_id: Uuid, id: Uuid, code: &str) -> Self {
        self.covering
            .lock()
            .unwrap()
            .insert((company_id, exit_id), (id, code.to_string()));
        self
    }

    pub fn with_movement(self, movement: Movement) -> Self {
        self.movements.lock().unwrap().push(movement);
        self
    }

    /// A correction that moved the grain of this ticket's entry.
    pub fn with_move_of(self, entry_id: Uuid, correction: Movement) -> Self {
        self.moves.lock().unwrap().insert(correction.id(), entry_id);
        self.with_movement(correction)
    }

    pub fn with_acceptance(self, acceptance: EntryReversalAcceptance) -> Self {
        self.acceptances.lock().unwrap().push(acceptance);
        self
    }

    pub fn acceptances(&self) -> Vec<EntryReversalAcceptance> {
        self.acceptances.lock().unwrap().clone()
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

    /// The accounts each reversal written held, in order.
    pub fn held(&self) -> Vec<UndoAccounts> {
        self.held.lock().unwrap().clone()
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
            .map(Product::id)
            .collect();
        let mut settled = Vec::new();
        let mut negatives = Vec::new();
        let mut lines = Vec::new();
        for (index, movement) in movements.iter().enumerate() {
            let covers_debt = movement.lines().iter().any(|line| {
                line.quantity() > 0
                    && line.owner_id().is_some()
                    && balances
                        .get(&line.balance_key())
                        .is_some_and(|balance| balance.0 < 0)
            });
            if movement.keeps_partner_debt() && covers_debt {
                return Err(RepositoryError::Conflict(format!("{PARTNER_DEBT}{index}")));
            }
            let costs = match Self::apply(
                &mut balances,
                &grains,
                index,
                movement,
                &mut negatives,
                confirmation,
                &mut lines,
            ) {
                Ok(costs) => costs,
                Err(refused) => return Ok(Err(refused)),
            };
            settled.push(
                movement
                    .clone()
                    .settle(&costs)
                    .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?,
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

    fn apply(
        balances: &mut HashMap<BalanceKey, (i64, i64)>,
        grains: &HashSet<Uuid>,
        index: usize,
        movement: &Movement,
        negatives: &mut Vec<NegativeBalance>,
        confirmation: Confirmation,
        lines: &mut Vec<LineBalance>,
    ) -> Result<Vec<i64>, Registration> {
        let mut costs = Vec::new();
        let mut origin_cost = 0;
        for (number, line) in movement.lines().iter().enumerate() {
            let balance = balances.entry(line.balance_key()).or_insert((0, 0));
            let policy = stock_policy::negative_policy(
                movement,
                number,
                grains.contains(&line.product_id()),
            );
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
            if let NegativePolicy::Accepted(accepted) = policy
                && below
                && shortfall.resulting != accepted
            {
                return Err(Registration::InsufficientStock(shortfall));
            }
            if matches!(policy, NegativePolicy::Always | NegativePolicy::Accepted(_))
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
                // Like Pg: the average cost while covered (its own for what a ticket put in), the
                // whole remaining value when the exit crosses zero, and no value at or below 0.
                let moved = -line.quantity();
                let taken = if balance.0 <= moved {
                    balance.1
                } else if movement.undone_from().is_some()
                    || movement.reversed_origin() == Some(OriginKind::TicketResidue)
                {
                    (-line.cost().known().unwrap_or_default()).min(balance.1)
                } else {
                    average_cost(balance.1, moved, balance.0)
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

    async fn find_moves_of(
        &self,
        company_id: Uuid,
        entry_id: Uuid,
    ) -> Result<Vec<Movement>, RepositoryError> {
        let moves = self.moves.lock().unwrap().clone();
        let mut corrections: Vec<Movement> = self
            .stored()
            .into_iter()
            .filter(|movement| {
                movement.company_id() == company_id
                    && movement.reversed_by_id().is_none()
                    && moves.get(&movement.id()) == Some(&entry_id)
            })
            .collect();
        corrections
            .sort_by_key(|movement| std::cmp::Reverse((movement.created_at(), movement.id())));
        Ok(corrections)
    }

    async fn taken_since(
        &self,
        entry: &Movement,
        balance: BalanceKey,
        page: &PageRequest,
    ) -> Result<Taken, RepositoryError> {
        let moves = self.moves.lock().unwrap().clone();
        let day = |movement: &Movement| {
            movement
                .occurred_at()
                .with_timezone(&Sao_Paulo)
                .date_naive()
        };
        let taken = |movement: &Movement| {
            movement
                .lines()
                .iter()
                .filter(|line| line.balance_key() == balance && line.quantity() < 0)
                .map(|line| -line.quantity())
                .sum::<i64>()
        };
        let mut movements: Vec<Movement> = self
            .stored()
            .into_iter()
            .filter(|movement| {
                taken(movement) > 0
                    && movement.kind() != MovementKind::Reversal
                    && movement.reversed_by_id().is_none()
                    && moves.get(&movement.id()) != Some(&entry.id())
                    && (movement.created_at() >= entry.created_at() || day(movement) >= day(entry))
            })
            .collect();
        movements
            .sort_by_key(|movement| std::cmp::Reverse((movement.occurred_at(), movement.id())));
        let purchased = movements
            .iter()
            .filter(|movement| movement.transfer_purpose() == Some(TransferPurpose::Purchase))
            .map(taken)
            .sum();
        Ok(Taken {
            page: paginate(movements, page),
            purchased,
        })
    }

    async fn accept_entry_reversal(
        &self,
        acceptance: &EntryReversalAcceptance,
        action: ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut acceptances = self.acceptances.lock().unwrap();
        acceptances.retain(|earlier| {
            (earlier.movement_id, earlier.accepted_by)
                != (acceptance.movement_id, acceptance.accepted_by)
        });
        acceptances.push(acceptance.clone());
        self.actions.lock().unwrap().push(action);
        Ok(())
    }

    async fn find_entry_reversal_acceptance(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
        accepted_by: Uuid,
    ) -> Result<Option<EntryReversalAcceptance>, RepositoryError> {
        Ok(self.acceptances().into_iter().find(|acceptance| {
            (
                acceptance.company_id,
                acceptance.movement_id,
                acceptance.accepted_by,
            ) == (company_id, movement_id, accepted_by)
        }))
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

    async fn register_reversal(
        &self,
        reversals: &[Movement],
        inbox: Option<&InboxEntry>,
        records: RecordMovements<'_>,
        accounts: &UndoAccounts,
    ) -> Result<Registration, RepositoryError> {
        let registration = self.register(reversals, inbox, records).await?;
        if matches!(registration, Registration::Registered(..)) {
            self.held.lock().unwrap().push(accounts.clone());
        }
        Ok(registration)
    }

    async fn register_exit_reversal(
        &self,
        company_id: Uuid,
        exit_id: Uuid,
        reversals: &[Movement],
        records: RecordMovements<'_>,
        accounts: &UndoAccounts,
    ) -> Result<ExitReversal, RepositoryError> {
        let covered = self
            .covering
            .lock()
            .unwrap()
            .get(&(company_id, exit_id))
            .cloned();
        match covered {
            Some((id, code)) => Ok(ExitReversal::CoversTicket { id, code }),
            None => Ok(ExitReversal::Answered(
                self.register_reversal(reversals, None, records, accounts)
                    .await?,
            )),
        }
    }

    async fn register_accepted(
        &self,
        _accepted: AcceptedByFinance,
        movements: &[Movement],
        inbox: &InboxEntry,
        records: RecordMovements<'_>,
    ) -> Result<Registration, RepositoryError> {
        self.register(movements, Some(inbox), records).await
    }

    async fn register_attempt(
        &self,
        movement: &Movement,
        attempt: &Attempt,
        records: RecordMovements<'_>,
    ) -> Result<Registration, RepositoryError> {
        if self.find_attempt(attempt).await?.is_some() {
            return Err(RepositoryError::Conflict(CLAIMED.to_string()));
        }
        let registration = self
            .register(std::slice::from_ref(movement), None, records)
            .await?;
        if matches!(registration, Registration::Registered(..)) {
            self.attempts
                .lock()
                .unwrap()
                .push((attempt.clone(), movement.id()));
        }
        Ok(registration)
    }

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        Ok(self
            .attempts
            .lock()
            .unwrap()
            .iter()
            .find(|(saved, _)| {
                (saved.company_id, saved.caller_id, saved.key)
                    == (attempt.company_id, attempt.caller_id, attempt.key)
            })
            .map(|(saved, record_id)| Stored {
                request_hash: saved.request_hash.clone(),
                record_id: *record_id,
            }))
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
