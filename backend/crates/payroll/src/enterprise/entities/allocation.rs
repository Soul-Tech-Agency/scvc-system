use std::collections::HashSet;

use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::{AllocationOrigin, AllocationScope};

pub const FULL_SHARE: i32 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Share {
    pub cost_center_id: Uuid,
    pub share: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllocationSplit(Vec<Share>);

impl AllocationSplit {
    pub fn new(mut shares: Vec<Share>) -> Result<Self, DomainError> {
        if shares.is_empty() {
            return Err(sum_error());
        }
        let mut seen = HashSet::new();
        if !shares.iter().all(|share| seen.insert(share.cost_center_id)) {
            return Err(DomainError::Invalid {
                field: "lines",
                message: "Cada centro de custo aparece uma vez no rateio.".to_string(),
            });
        }
        if shares
            .iter()
            .any(|share| !(1..=FULL_SHARE).contains(&share.share))
        {
            return Err(DomainError::Invalid {
                field: "lines",
                message: "Cada percentual vai de 0,01% a 100%.".to_string(),
            });
        }
        if shares
            .iter()
            .map(|share| i64::from(share.share))
            .sum::<i64>()
            != i64::from(FULL_SHARE)
        {
            return Err(sum_error());
        }
        shares.sort_by_key(|share| share.cost_center_id);
        Ok(Self(shares))
    }

    pub fn whole(cost_center_id: Uuid) -> Self {
        Self(vec![Share {
            cost_center_id,
            share: FULL_SHARE,
        }])
    }

    pub fn shares(&self) -> &[Share] {
        &self.0
    }
}

fn sum_error() -> DomainError {
    DomainError::Rule {
        code: "allocation_sum",
        message: "O rateio precisa somar 100%.".to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allocation {
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    scope: AllocationScope,
    valid_from: Competence,
    origin: AllocationOrigin,
    split: AllocationSplit,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    superseded_at: Option<DateTime<Utc>>,
}

impl Allocation {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        company_id: Uuid,
        employee_id: Uuid,
        scope: AllocationScope,
        valid_from: Competence,
        origin: AllocationOrigin,
        split: AllocationSplit,
        created_by: Uuid,
        now: DateTime<Utc>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            employee_id,
            scope,
            valid_from,
            origin,
            split,
            created_by,
            created_at: now,
            superseded_at: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn by_user(
        company_id: Uuid,
        employee_id: Uuid,
        scope: AllocationScope,
        valid_from: Competence,
        split: AllocationSplit,
        current: Competence,
        created_by: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if scope == AllocationScope::Default && valid_from < current {
            return Err(DomainError::Invalid {
                field: "valid_from",
                message: "O rateio padrão vale a partir deste mês. Para um mês anterior, altere só aquele mês."
                    .to_string(),
            });
        }
        Ok(Self::new(
            company_id,
            employee_id,
            scope,
            valid_from,
            AllocationOrigin::User,
            split,
            created_by,
            now,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn restore(
        id: Uuid,
        company_id: Uuid,
        employee_id: Uuid,
        scope: AllocationScope,
        valid_from: Competence,
        origin: AllocationOrigin,
        split: AllocationSplit,
        created_by: Uuid,
        created_at: DateTime<Utc>,
        superseded_at: Option<DateTime<Utc>>,
    ) -> Self {
        Self {
            id,
            company_id,
            employee_id,
            scope,
            valid_from,
            origin,
            split,
            created_by,
            created_at,
            superseded_at,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn employee_id(&self) -> Uuid {
        self.employee_id
    }

    pub fn scope(&self) -> AllocationScope {
        self.scope
    }

    pub fn valid_from(&self) -> Competence {
        self.valid_from
    }

    pub fn origin(&self) -> AllocationOrigin {
        self.origin
    }

    pub fn split(&self) -> &AllocationSplit {
        &self.split
    }

    pub fn created_by(&self) -> Uuid {
        self.created_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn superseded_at(&self) -> Option<DateTime<Utc>> {
        self.superseded_at
    }

    pub fn is_live(&self) -> bool {
        self.superseded_at.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn share(share: i32) -> Share {
        Share {
            cost_center_id: Uuid::now_v7(),
            share,
        }
    }

    #[test]
    fn a_split_sums_to_one_hundred_percent() {
        assert!(AllocationSplit::new(vec![share(6000), share(4000)]).is_ok());
        assert!(matches!(
            AllocationSplit::new(vec![share(6000), share(3000)]),
            Err(DomainError::Rule {
                code: "allocation_sum",
                ..
            })
        ));
        assert!(AllocationSplit::new(vec![]).is_err());
        assert!(AllocationSplit::new(vec![share(0), share(10_000)]).is_err());
        let center = share(5000);
        assert!(AllocationSplit::new(vec![center, center]).is_err());
        assert_eq!(
            AllocationSplit::whole(Uuid::nil()).shares()[0].share,
            10_000
        );
    }

    #[test]
    fn a_default_split_applies_only_from_the_current_month_on() {
        let november = Competence::of(2026, 11).unwrap();
        let october = Competence::of(2026, 10).unwrap();
        let split = AllocationSplit::whole(Uuid::nil());
        let new = |scope, valid_from| {
            Allocation::by_user(
                Uuid::nil(),
                Uuid::nil(),
                scope,
                valid_from,
                split.clone(),
                november,
                Uuid::nil(),
                Utc::now(),
            )
        };

        assert!(matches!(
            new(AllocationScope::Default, october),
            Err(DomainError::Invalid {
                field: "valid_from",
                ..
            })
        ));
        assert!(new(AllocationScope::Default, november).is_ok());
        assert!(new(AllocationScope::Month, october).is_ok());
    }
}
