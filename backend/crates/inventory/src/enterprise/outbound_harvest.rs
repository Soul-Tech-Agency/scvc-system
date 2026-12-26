use uuid::Uuid;

/// ADR 0055: which harvests an outbound grain ticket without a harvest of its own takes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutboundHarvest {
    /// ADR 0013 D2: one harvest, the most recent one with enough.
    MostRecent,
    /// ADR 0055: sem safra, then the oldest harvest first, one exit per harvest.
    OldestFirst,
}

/// What one exit takes from one harvest. A `covered` portion fits in the balance it was computed
/// from, so its exit may never leave that balance below zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Portion {
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
    pub covered: bool,
}

/// Splits `quantity` over the balances, in their order. What they don't cover goes to `current`,
/// or gives `None` when the owner's balance may not go below zero.
pub fn oldest_first(
    quantity: i64,
    balances: &[(Option<Uuid>, i64)],
    current: Option<Uuid>,
    may_go_negative: bool,
) -> Option<Vec<Portion>> {
    let mut left = quantity;
    let mut portions = Vec::new();
    for (harvest_id, balance) in balances {
        let taken = left.min(*balance);
        if taken > 0 {
            portions.push(Portion {
                harvest_id: *harvest_id,
                quantity: taken,
                covered: true,
            });
            left -= taken;
        }
    }
    if left == 0 {
        return Some(portions);
    }
    if !may_go_negative {
        return None;
    }
    let taken = portions
        .iter()
        .position(|portion| portion.harvest_id == current)
        .map_or(0, |index| portions.remove(index).quantity);
    portions.push(Portion {
        harvest_id: current,
        quantity: taken + left,
        covered: false,
    });
    Some(portions)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn covered(harvest_id: Option<Uuid>, quantity: i64) -> Portion {
        Portion {
            harvest_id,
            quantity,
            covered: true,
        }
    }

    #[test]
    fn takes_sem_safra_then_the_oldest_harvest_until_the_quantity_is_met() {
        let (old, current) = (Some(Uuid::now_v7()), Some(Uuid::now_v7()));
        let balances = [(None, 30), (old, 100), (current, 300)];

        assert_eq!(
            oldest_first(50, &balances, current, true),
            Some(vec![covered(None, 30), covered(old, 20)])
        );
        assert_eq!(
            oldest_first(130, &balances, current, false),
            Some(vec![covered(None, 30), covered(old, 100)])
        );
    }

    #[test]
    fn skips_a_balance_at_or_below_zero() {
        let (old, current) = (Some(Uuid::now_v7()), Some(Uuid::now_v7()));

        assert_eq!(
            oldest_first(40, &[(None, 0), (old, -70), (current, 40)], current, true),
            Some(vec![covered(current, 40)])
        );
    }

    #[test]
    fn what_no_balance_covers_joins_the_portion_of_the_current_harvest() {
        let (old, current) = (Some(Uuid::now_v7()), Some(Uuid::now_v7()));
        let rest = |harvest_id, quantity| Portion {
            harvest_id,
            quantity,
            covered: false,
        };

        assert_eq!(
            oldest_first(200, &[(None, 0), (old, 100), (current, 50)], current, true),
            Some(vec![covered(old, 100), rest(current, 100)])
        );
        assert_eq!(
            oldest_first(200, &[(old, 100), (current, -5)], current, true),
            Some(vec![covered(old, 100), rest(current, 100)])
        );
        assert_eq!(
            oldest_first(200, &[(None, 30)], None, true),
            Some(vec![rest(None, 200)])
        );
    }

    #[test]
    fn a_balance_that_may_not_go_negative_gives_nothing_beyond_the_total() {
        let old = Some(Uuid::now_v7());

        assert_eq!(oldest_first(101, &[(old, 100)], old, false), None);
        assert_eq!(oldest_first(1, &[], old, false), None);
    }
}
