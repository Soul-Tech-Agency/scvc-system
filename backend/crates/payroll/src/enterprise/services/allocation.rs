use uuid::Uuid;

use crate::enterprise::entities::allocation::{Allocation, AllocationSplit, FULL_SHARE};
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::{AllocationOrigin, AllocationScope};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllocationSource {
    Month,
    Default,
    EmployeeField,
    Fallback,
}

impl AllocationSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Month => "month",
            Self::Default => "default",
            Self::EmployeeField => "employee_field",
            Self::Fallback => "fallback",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Effective {
    pub source: AllocationSource,
    pub split: AllocationSplit,
    pub pending: bool,
    pub allocation_id: Option<Uuid>,
}

/// The latest default from this month or before, even in a month that has a division of its own.
pub fn default_in_effect(
    allocations: &[Allocation],
    employee_id: Uuid,
    competence: Competence,
) -> Option<&Allocation> {
    allocations
        .iter()
        .filter(|allocation| {
            allocation.is_live()
                && allocation.employee_id() == employee_id
                && allocation.scope() == AllocationScope::Default
                && allocation.valid_from() <= competence
        })
        .max_by_key(|allocation| allocation.valid_from())
}

/// The split a cost goes by. A default that still has a center of `removed` is pending: the
/// employee came back after his center was removed.
pub fn effective(
    allocations: &[Allocation],
    employee_id: Uuid,
    competence: Competence,
    employee_field: Option<Uuid>,
    administrative: Uuid,
    removed: &[Uuid],
) -> Effective {
    if let Some(month) = allocations.iter().find(|allocation| {
        allocation.is_live()
            && allocation.employee_id() == employee_id
            && allocation.scope() == AllocationScope::Month
            && allocation.valid_from() == competence
    }) {
        return Effective {
            source: AllocationSource::Month,
            split: month.split().clone(),
            pending: month.origin() == AllocationOrigin::Fallback,
            allocation_id: Some(month.id()),
        };
    }
    if let Some(default) = default_in_effect(allocations, employee_id, competence) {
        return Effective {
            source: AllocationSource::Default,
            split: default.split().clone(),
            pending: default
                .split()
                .shares()
                .iter()
                .any(|share| removed.contains(&share.cost_center_id)),
            allocation_id: Some(default.id()),
        };
    }
    match employee_field {
        Some(center) => Effective {
            source: AllocationSource::EmployeeField,
            split: AllocationSplit::whole(center),
            pending: false,
            allocation_id: None,
        },
        None => Effective {
            source: AllocationSource::Fallback,
            split: AllocationSplit::whole(administrative),
            pending: true,
            allocation_id: None,
        },
    }
}

pub fn needs_snapshot(
    allocations: &[Allocation],
    employee_id: Uuid,
    competence: Competence,
) -> bool {
    !allocations.iter().any(|allocation| {
        allocation.is_live()
            && allocation.employee_id() == employee_id
            && match allocation.scope() {
                AllocationScope::Month => allocation.valid_from() == competence,
                AllocationScope::Default => allocation.valid_from() <= competence,
            }
    })
}

pub fn prorate(amount: i64, weights: &[i64]) -> Vec<i64> {
    let total: i128 = weights
        .iter()
        .map(|weight| i128::from((*weight).max(0)))
        .sum();
    if weights.is_empty() {
        return Vec::new();
    }
    if total == 0 {
        return vec![0; weights.len()];
    }
    let mut parts: Vec<i64> = weights
        .iter()
        .map(|weight| {
            let numerator = i128::from(amount) * i128::from((*weight).max(0));
            let half = total / 2;
            let rounded = if numerator >= 0 {
                (numerator + half) / total
            } else {
                -((-numerator + half) / total)
            };
            i64::try_from(rounded).unwrap_or(0)
        })
        .collect();
    let assigned: i64 = parts[..parts.len() - 1].iter().sum();
    if let Some(last) = parts.last_mut() {
        *last = amount - assigned;
    }
    parts
}

pub fn allocate(amount: i64, split: &AllocationSplit) -> Vec<(Uuid, i64)> {
    let weights: Vec<i64> = split
        .shares()
        .iter()
        .map(|share| i64::from(share.share))
        .collect();
    debug_assert_eq!(weights.iter().sum::<i64>(), i64::from(FULL_SHARE));
    split
        .shares()
        .iter()
        .map(|share| share.cost_center_id)
        .zip(prorate(amount, &weights))
        .collect()
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::enterprise::entities::allocation::Share;

    fn month(year: i32, month: u32) -> Competence {
        Competence::of(year, month).unwrap()
    }

    fn allocation(
        scope: AllocationScope,
        from: Competence,
        origin: AllocationOrigin,
        center: Uuid,
        employee: Uuid,
    ) -> Allocation {
        Allocation::new(
            Uuid::nil(),
            employee,
            scope,
            from,
            origin,
            AllocationSplit::whole(center),
            Uuid::nil(),
            Utc::now(),
        )
    }

    #[test]
    fn the_effective_split_is_month_then_default_then_staff_field_then_administrativo() {
        let employee = Uuid::now_v7();
        let (admin, field, default, override_) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let october = month(2026, 10);

        let fallback = effective(&[], employee, october, None, admin, &[]);
        assert_eq!(
            (fallback.source, fallback.pending),
            (AllocationSource::Fallback, true)
        );
        assert_eq!(fallback.split.shares()[0].cost_center_id, admin);

        let staff = effective(&[], employee, october, Some(field), admin, &[]);
        assert_eq!(
            (staff.source, staff.pending),
            (AllocationSource::EmployeeField, false)
        );

        let mut allocations = vec![allocation(
            AllocationScope::Default,
            month(2026, 9),
            AllocationOrigin::User,
            default,
            employee,
        )];
        let by_default = effective(&allocations, employee, october, Some(field), admin, &[]);
        assert_eq!(by_default.source, AllocationSource::Default);
        assert_eq!(by_default.split.shares()[0].cost_center_id, default);
        assert_eq!(
            effective(&allocations, employee, month(2026, 8), None, admin, &[]).source,
            AllocationSource::Fallback
        );

        allocations.push(allocation(
            AllocationScope::Month,
            october,
            AllocationOrigin::User,
            override_,
            employee,
        ));
        let by_month = effective(&allocations, employee, october, Some(field), admin, &[]);
        assert_eq!(by_month.split.shares()[0].cost_center_id, override_);
        assert_eq!(
            effective(&allocations, employee, month(2026, 11), None, admin, &[]).source,
            AllocationSource::Default
        );
        let returned = effective(
            &allocations,
            employee,
            month(2026, 11),
            None,
            admin,
            &[default],
        );
        assert_eq!(
            (returned.source, returned.pending),
            (AllocationSource::Default, true)
        );
        assert_eq!(
            default_in_effect(&allocations, employee, october).map(Allocation::id),
            returned.allocation_id
        );
        assert!(!needs_snapshot(&allocations, employee, october));
        assert!(needs_snapshot(&allocations, Uuid::now_v7(), october));

        let snapshot = vec![allocation(
            AllocationScope::Month,
            october,
            AllocationOrigin::Fallback,
            admin,
            employee,
        )];
        assert!(effective(&snapshot, employee, october, None, admin, &[]).pending);
    }

    #[test]
    fn proration_rounds_half_up_and_the_last_part_absorbs_the_remainder() {
        assert_eq!(prorate(100, &[1, 1, 1]), [33, 33, 34]);
        assert_eq!(
            prorate(122_000, &[29_666, 31_258, 5_852, 19_160, 35_258])
                .iter()
                .sum::<i64>(),
            122_000
        );
        assert_eq!(prorate(10, &[0, 0]), [0, 0]);
        assert_eq!(prorate(10, &[]), Vec::<i64>::new());
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let split = AllocationSplit::new(vec![
            Share {
                cost_center_id: b,
                share: 4000,
            },
            Share {
                cost_center_id: a,
                share: 6000,
            },
        ])
        .unwrap();
        assert_eq!(allocate(1_001, &split), [(a, 601), (b, 400)]);
    }
}
