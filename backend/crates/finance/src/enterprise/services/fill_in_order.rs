use uuid::Uuid;

use crate::enterprise::value_objects::allocation::AllocationLine;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FillCandidate {
    pub contract_id: Uuid,
    pub remaining: i64,
    pub complete: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fill {
    pub lines: Vec<AllocationLine>,
    pub left: i64,
}

pub fn fill_in_order(candidates: &[FillCandidate], quantity: i64) -> Fill {
    let mut fill = Fill {
        lines: Vec::new(),
        left: quantity.max(0),
    };
    for candidate in candidates {
        if fill.left == 0 {
            break;
        }
        if candidate.complete || candidate.remaining <= 0 {
            continue;
        }
        let take = candidate.remaining.min(fill.left);
        fill.lines.push(AllocationLine {
            target_id: candidate.contract_id,
            quantity: take,
        });
        fill.left -= take;
    }
    fill
}

#[cfg(test)]
mod tests {
    use super::*;

    const SACK: i64 = 60_000;

    fn candidate(remaining_sacks: i64, complete: bool) -> FillCandidate {
        FillCandidate {
            contract_id: Uuid::now_v7(),
            remaining: remaining_sacks * SACK,
            complete,
        }
    }

    #[test]
    fn fills_the_oldest_contract_up_to_what_it_lacks_before_the_next() {
        let a = candidate(100, false);
        let b = candidate(1_000, false);

        let fill = fill_in_order(&[a, b], 400 * SACK);

        assert_eq!(
            fill.lines,
            vec![
                AllocationLine {
                    target_id: a.contract_id,
                    quantity: 100 * SACK,
                },
                AllocationLine {
                    target_id: b.contract_id,
                    quantity: 300 * SACK,
                },
            ]
        );
        assert_eq!(fill.left, 0);
    }

    #[test]
    fn never_fills_a_complete_contract_or_one_with_nothing_left() {
        let complete = candidate(10, true);
        let full = candidate(0, false);
        let open = candidate(50, false);

        let fill = fill_in_order(&[complete, full, open], 80 * SACK);

        assert_eq!(fill.lines.len(), 1);
        assert_eq!(fill.lines[0].target_id, open.contract_id);
        assert_eq!(fill.lines[0].quantity, 50 * SACK);
        assert_eq!(fill.left, 30 * SACK);
    }

    #[test]
    fn stops_once_the_quantity_is_placed() {
        let a = candidate(500, false);
        let b = candidate(500, false);

        let fill = fill_in_order(&[a, b], 200 * SACK);

        assert_eq!(fill.lines.len(), 1);
        assert_eq!(fill.left, 0);
    }
}
