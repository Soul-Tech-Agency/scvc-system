use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::events::InboxEntry;
use shared_kernel::idempotency::{Attempt, Stored};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use crate::application::repositories::traits::grain_debt_repository::{
    ChargeOutcome, GrainDebtHistoryFilter, GrainDebtRepository, OpenDebt, OpenDebtFilter,
    PartnerBalance, ProductDebtTotals, RecordForgotten,
};
use crate::application::repositories::traits::movement_repository::{
    MovementRecords, NegativeBalance, RecordMovements, Shortfall,
};
use crate::enterprise::entities::grain_debt_action::GrainDebtAction;
use crate::enterprise::entities::movement::Movement;
use crate::enterprise::stock_policy::{NegativePolicy, negative_policy};
use crate::enterprise::value_objects::grain_debt_action_kind::GrainDebtActionKind;
use crate::enterprise::value_objects::grain_debt_reason::FORGOTTEN_REASON;

type Balance = (Uuid, Uuid, Option<Uuid>, Option<Uuid>, i64);

#[derive(Default)]
pub struct FakeGrainDebtRepository {
    balances: Vec<Balance>,
    residues: HashSet<(Uuid, Uuid)>,
    actions: Vec<(Uuid, GrainDebtAction)>,
    charges: Mutex<Vec<(GrainDebtAction, Movement)>>,
    records: Mutex<Vec<MovementRecords>>,
}

impl FakeGrainDebtRepository {
    pub fn with_balance(
        mut self,
        (company_id, product_id, owner_id, harvest_id): (Uuid, Uuid, Option<Uuid>, Option<Uuid>),
        quantity: i64,
    ) -> Self {
        self.balances
            .push((company_id, product_id, owner_id, harvest_id, quantity));
        self
    }

    pub fn with_residue(mut self, company_id: Uuid, product_id: Uuid) -> Self {
        self.residues.insert((company_id, product_id));
        self
    }

    pub fn charges(&self) -> Vec<(GrainDebtAction, Movement)> {
        self.charges.lock().unwrap().clone()
    }

    pub fn records(&self) -> std::sync::MutexGuard<'_, Vec<MovementRecords>> {
        self.records.lock().unwrap()
    }

    fn quantity_of(&self, key: (Uuid, Uuid, Option<Uuid>, Option<Uuid>)) -> Option<i64> {
        self.balances
            .iter()
            .find(|(company, product, owner, harvest, _)| {
                (*company, *product, *owner, *harvest) == key
            })
            .map(|balance| balance.4)
    }

    pub fn with_action(mut self, company_id: Uuid, action: GrainDebtAction) -> Self {
        self.actions.push((company_id, action));
        self
    }
}

#[async_trait]
impl GrainDebtRepository for FakeGrainDebtRepository {
    async fn open_debts(
        &self,
        company_id: Uuid,
        filter: &OpenDebtFilter,
    ) -> Result<Vec<OpenDebt>, RepositoryError> {
        Ok(self
            .balances
            .iter()
            .filter_map(|&(company, product_id, owner_id, harvest_id, quantity)| {
                let owner_id = owner_id?;
                (company == company_id
                    && quantity < 0
                    && filter.product_id.is_none_or(|id| id == product_id)
                    && filter.owner_id.is_none_or(|id| id == owner_id)
                    && filter.harvest_id.is_none_or(|id| Some(id) == harvest_id))
                .then_some(OpenDebt {
                    product_id,
                    owner_id,
                    harvest_id,
                    open_quantity: -quantity,
                })
            })
            .collect())
    }

    async fn residue_product_ids(
        &self,
        company_id: Uuid,
        product_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError> {
        Ok(product_ids
            .iter()
            .copied()
            .filter(|id| self.residues.contains(&(company_id, *id)))
            .collect())
    }

    async fn totals(&self, company_id: Uuid) -> Result<Vec<ProductDebtTotals>, RepositoryError> {
        let mut totals: BTreeMap<Uuid, (i64, i64)> = BTreeMap::new();
        for &(company, product_id, owner_id, _, quantity) in &self.balances {
            if company != company_id {
                continue;
            }
            let entry = totals.entry(product_id).or_default();
            if owner_id.is_some() && quantity < 0 {
                entry.0 -= quantity;
            }
            entry.1 += quantity;
        }
        Ok(totals
            .into_iter()
            .filter(|(_, (open, _))| *open > 0)
            .map(
                |(product_id, (open_quantity, system_total_quantity))| ProductDebtTotals {
                    product_id,
                    open_quantity,
                    system_total_quantity,
                },
            )
            .collect())
    }

    async fn history(
        &self,
        company_id: Uuid,
        filter: &GrainDebtHistoryFilter,
        page: &PageRequest,
    ) -> Result<Page<GrainDebtAction>, RepositoryError> {
        let mut found: Vec<GrainDebtAction> = self
            .actions
            .iter()
            .filter(|(company, action)| {
                *company == company_id
                    && filter.period.contains(action.created_at())
                    && filter.product_id.is_none_or(|id| id == action.product_id())
                    && filter.owner_id.is_none_or(|id| id == action.owner_id())
                    && filter.kind.is_none_or(|kind| kind == action.kind())
            })
            .map(|(_, action)| action.clone())
            .collect();
        found.sort_by_key(|action| std::cmp::Reverse((action.created_at(), action.id())));
        Ok(paginate(found, page))
    }

    async fn charge(
        &self,
        action: &GrainDebtAction,
        movement: &Movement,
        expected_open_quantity: i64,
        _attempt: Option<&Attempt>,
        records: RecordMovements<'_>,
    ) -> Result<ChargeOutcome, RepositoryError> {
        let company_id = movement.company_id();
        let residue = self.residues.contains(&(company_id, action.product_id()));
        if residue && action.kind() == GrainDebtActionKind::Charge {
            return Ok(ChargeOutcome::Residue);
        }
        let partner = self.quantity_of((
            company_id,
            action.product_id(),
            Some(action.owner_id()),
            action.harvest_id(),
        ));
        let Some(open_quantity) = partner
            .filter(|quantity| *quantity < 0)
            .map(|quantity| -quantity)
        else {
            return Ok(ChargeOutcome::DebtNotFound);
        };
        if open_quantity != expected_open_quantity {
            return Ok(ChargeOutcome::DebtChanged);
        }
        if action.quantity() > open_quantity {
            return Ok(ChargeOutcome::DebtExceeded { open_quantity });
        }
        let own = self
            .quantity_of((company_id, action.product_id(), None, action.harvest_id()))
            .unwrap_or_default();
        let own_after = own - action.quantity();
        if own_after < 0
            && (residue || negative_policy(movement, 0, true) != NegativePolicy::Always)
        {
            return Ok(ChargeOutcome::InsufficientStock(Shortfall {
                index: 0,
                line: 0,
                company_id,
                product_id: action.product_id(),
                owner_id: None,
                harvest_id: action.harvest_id(),
                current: own,
                resulting: own_after,
            }));
        }
        let negative = (own_after < 0).then(|| NegativeBalance {
            movement_id: movement.id(),
            company_id,
            product_id: action.product_id(),
            owner_id: None,
            harvest_id: action.harvest_id(),
            quantity: own_after,
        });
        let settled = movement
            .clone()
            .settle(&vec![0; movement.lines().len()])
            .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?;
        self.records
            .lock()
            .unwrap()
            .push(records(std::slice::from_ref(&settled), negative.as_slice()));
        self.charges
            .lock()
            .unwrap()
            .push((action.clone(), settled.clone()));
        Ok(ChargeOutcome::Charged(
            Box::new(settled),
            negative.map(Box::new),
        ))
    }

    async fn positive_balances(
        &self,
        company_id: Uuid,
        owner_ids: &[Uuid],
    ) -> Result<Vec<PartnerBalance>, RepositoryError> {
        Ok(self
            .balances
            .iter()
            .filter_map(|&(company, product_id, owner_id, harvest_id, quantity)| {
                let owner_id = owner_id?;
                (company == company_id && quantity > 0 && owner_ids.contains(&owner_id)).then_some(
                    PartnerBalance {
                        product_id,
                        owner_id,
                        harvest_id,
                        quantity,
                    },
                )
            })
            .collect())
    }

    async fn offset(
        &self,
        action: &GrainDebtAction,
        movement: &Movement,
        expected_open_quantity: i64,
        records: RecordMovements<'_>,
    ) -> Result<ChargeOutcome, RepositoryError> {
        let company_id = movement.company_id();
        let balance_of = |harvest_id| {
            self.quantity_of((
                company_id,
                action.product_id(),
                Some(action.owner_id()),
                harvest_id,
            ))
            .unwrap_or_default()
        };
        let debt = balance_of(action.harvest_id());
        if debt >= 0 {
            return Ok(ChargeOutcome::DebtNotFound);
        }
        let open_quantity = -debt;
        if open_quantity != expected_open_quantity {
            return Ok(ChargeOutcome::DebtChanged);
        }
        if action.quantity() > open_quantity {
            return Ok(ChargeOutcome::DebtExceeded { open_quantity });
        }
        let source = balance_of(action.source_harvest_id());
        if source < action.quantity() {
            return Ok(ChargeOutcome::InsufficientStock(Shortfall {
                index: 0,
                line: 0,
                company_id,
                product_id: action.product_id(),
                owner_id: Some(action.owner_id()),
                harvest_id: action.source_harvest_id(),
                current: source,
                resulting: source - action.quantity(),
            }));
        }
        let settled = movement
            .clone()
            .settle(&vec![0; movement.lines().len()])
            .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?;
        self.records
            .lock()
            .unwrap()
            .push(records(std::slice::from_ref(&settled), &[]));
        self.charges
            .lock()
            .unwrap()
            .push((action.clone(), settled.clone()));
        Ok(ChargeOutcome::Charged(Box::new(settled), None))
    }

    /// The keys are tested with Postgres (`grain_debt_retry_tests`).
    async fn forget_waiver_reasons(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        _: &InboxEntry,
        record: RecordForgotten<'_>,
    ) -> Result<Option<u64>, RepositoryError> {
        let typed = |action: &GrainDebtAction| {
            action
                .reason()
                .is_some_and(|reason| reason != FORGOTTEN_REASON)
        };
        let changed: u64 = self
            .actions
            .iter()
            .filter(|(company, action)| {
                *company == company_id && action.owner_id() == partner_id && typed(action)
            })
            .map(|_| 1)
            .sum();
        if changed > 0 {
            self.records.lock().unwrap().push(MovementRecords {
                actions: vec![record(changed)],
                events: Vec::new(),
            });
        }
        Ok(Some(changed))
    }

    async fn find_attempt(&self, _attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        Ok(None)
    }

    async fn find_action(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<GrainDebtAction>, RepositoryError> {
        Ok(self
            .actions
            .iter()
            .find(|(company, action)| *company == company_id && action.id() == id)
            .map(|(_, action)| action.clone()))
    }
}
