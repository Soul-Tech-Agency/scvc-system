use std::collections::{BTreeSet, HashMap, HashSet};

use super::*;

fn day(offset: u64) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 7, 1)
        .unwrap()
        .checked_add_days(chrono::Days::new(offset))
        .unwrap()
}

fn id(seed: u128) -> Uuid {
    Uuid::from_u128(seed)
}

fn line(seed: u128, offset: u64, amount: i64) -> PoolLine {
    PoolLine {
        id: id(seed),
        posted_on: day(offset),
        amount,
    }
}

fn transaction(seed: u128, offset: u64, amount: i64) -> PoolTransaction {
    PoolTransaction {
        id: id(seed),
        occurred_on: day(offset),
        amount,
    }
}

fn manual(seed: u128, line_ids: &[u128], transaction_ids: &[u128]) -> ManualMatch {
    ManualMatch {
        id: id(seed),
        line_ids: line_ids.iter().map(|seed| id(*seed)).collect(),
        transaction_ids: transaction_ids.iter().map(|seed| id(*seed)).collect(),
        created_by: id(9_999),
        created_at: DateTime::<Utc>::UNIX_EPOCH,
    }
}

#[test]
fn matches_the_only_candidate_with_the_same_amount_within_three_days() {
    let result = reconcile(
        &[line(1, 10, -5_200)],
        &[transaction(101, 13, -5_200)],
        &[],
        &[],
    )
    .unwrap();
    assert_eq!(result.matched.len(), 1);
    assert_eq!(result.matched[0].id, id(1));
    assert_eq!(result.matched[0].kind, MatchKind::Automatic);
    assert_eq!(result.matched[0].transaction_ids, vec![id(101)]);
    assert_eq!(result.automatic_pair(id(1)), Some(id(101)));
    assert!(result.missing_in_system.is_empty());
    assert!(result.missing_in_statement.is_empty());
}

#[test]
fn leaves_a_candidate_four_days_away_or_of_the_other_direction_unmatched() {
    let result = reconcile(
        &[line(1, 10, -5_200), line(2, 10, 700)],
        &[transaction(101, 14, -5_200), transaction(102, 10, -700)],
        &[],
        &[],
    )
    .unwrap();
    assert!(result.matched.is_empty());
    assert_eq!(result.differences(), 4);
    assert!(
        result
            .missing_in_system
            .iter()
            .all(|line| line.suggestions.is_empty())
    );
}

#[test]
fn two_candidate_transactions_match_nothing_and_are_suggested() {
    let result = reconcile(
        &[line(1, 10, -5_200)],
        &[transaction(101, 9, -5_200), transaction(102, 11, -5_200)],
        &[],
        &[],
    )
    .unwrap();
    assert!(result.matched.is_empty());
    assert_eq!(
        result.missing_in_system[0].suggestions,
        vec![id(101), id(102)]
    );
    assert!(!result.missing_in_system[0].suggestions_truncated);
}

#[test]
fn a_transaction_wanted_by_two_lines_matches_neither() {
    let result = reconcile(
        &[line(1, 10, -5_200), line(2, 12, -5_200)],
        &[transaction(101, 11, -5_200)],
        &[],
        &[],
    )
    .unwrap();
    assert!(result.matched.is_empty());
    assert!(
        result
            .missing_in_system
            .iter()
            .all(|line| line.suggestions == vec![id(101)])
    );
}

#[test]
fn suggests_the_closest_ten_and_says_there_are_more() {
    let transactions: Vec<PoolTransaction> = (0..12)
        .map(|index| transaction(100 + index, 7 + (index as u64 % 7), 900))
        .collect();
    let result = reconcile(&[line(1, 10, 900)], &transactions, &[], &[]).unwrap();
    let unmatched = &result.missing_in_system[0];
    assert_eq!(unmatched.suggestions.len(), MAX_SUGGESTIONS);
    assert!(unmatched.suggestions_truncated);
    assert_eq!(unmatched.suggestions[0], id(103));
}

#[test]
fn an_excluded_pair_is_not_proposed_again() {
    let result = reconcile(
        &[line(1, 10, -5_200)],
        &[transaction(101, 10, -5_200)],
        &[],
        &[Exclusion {
            line_id: id(1),
            transaction_id: id(101),
        }],
    )
    .unwrap();
    assert!(result.matched.is_empty());
    assert!(result.missing_in_system[0].suggestions.is_empty());
    assert_eq!(result.missing_in_statement, vec![id(101)]);
}

#[test]
fn an_exclusion_leaves_the_other_candidate_alone_to_match() {
    let result = reconcile(
        &[line(1, 10, -5_200)],
        &[transaction(101, 10, -5_200), transaction(102, 11, -5_200)],
        &[],
        &[Exclusion {
            line_id: id(1),
            transaction_id: id(101),
        }],
    )
    .unwrap();
    assert_eq!(result.automatic_pair(id(1)), Some(id(102)));
}

#[test]
fn a_manual_match_takes_its_sides_out_of_the_pool_first() {
    let result = reconcile(
        &[line(1, 10, -10_000), line(2, 10, -5_200)],
        &[
            transaction(101, 10, -6_000),
            transaction(102, 10, -4_000),
            transaction(103, 10, -5_200),
        ],
        &[manual(500, &[1], &[101, 102])],
        &[],
    )
    .unwrap();
    assert_eq!(result.matched.len(), 2);
    let group = result
        .matched
        .iter()
        .find(|found| found.id == id(500))
        .unwrap();
    assert!(matches!(group.kind, MatchKind::Manual { .. }));
    assert_eq!(group.transaction_ids, vec![id(101), id(102)]);
    assert_eq!(result.automatic_pair(id(2)), Some(id(103)));
    assert_eq!(result.automatic_matches(), 1);
    assert_eq!(
        result.matched_total,
        ListTotal {
            count: 2,
            total: -15_200
        }
    );
}

#[test]
fn a_manual_match_with_a_missing_side_returns_its_items_to_the_lists() {
    let result = reconcile(
        &[line(1, 10, -10_000)],
        &[transaction(101, 25, -9_000)],
        &[manual(500, &[1], &[777])],
        &[],
    )
    .unwrap();
    assert!(result.matched.is_empty());
    assert_eq!(result.differences(), 2);
}

#[test]
fn refuses_more_than_ten_thousand_system_rows() {
    let transactions: Vec<PoolTransaction> = (0..=MAX_SYSTEM_ROWS as u128)
        .map(|index| transaction(index + 1, 0, 1))
        .collect();
    assert_eq!(reconcile(&[], &transactions, &[], &[]), Err(TooLarge));
    assert!(reconcile(&[], &transactions[..MAX_SYSTEM_ROWS], &[], &[]).is_ok());
}

#[test]
fn refuses_more_than_fifty_thousand_candidate_pairs() {
    let transactions: Vec<PoolTransaction> = (0..1_000u128)
        .map(|index| transaction(100_000 + index, 10, 300))
        .collect();
    let lines: Vec<PoolLine> = (0..50u128).map(|index| line(index + 1, 10, 300)).collect();
    assert!(reconcile(&lines, &transactions, &[], &[]).is_ok());
    let more: Vec<PoolLine> = (0..51u128).map(|index| line(index + 1, 10, 300)).collect();
    assert_eq!(reconcile(&more, &transactions, &[], &[]), Err(TooLarge));
}

struct Generator(u64);

impl Generator {
    fn next(&mut self) -> u64 {
        let mut value = self.0;
        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;
        self.0 = value;
        value
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for index in (1..items.len()).rev() {
            let other = self.below(index as u64 + 1) as usize;
            items.swap(index, other);
        }
    }
}

const AMOUNTS: [i64; 6] = [-5_200, -1_000, 300, 1_000, 2_500, 5_200];

struct Case {
    lines: Vec<PoolLine>,
    transactions: Vec<PoolTransaction>,
    manual: Vec<ManualMatch>,
    exclusions: Vec<Exclusion>,
}

fn case(generator: &mut Generator) -> Case {
    let line_count = generator.below(25) as u128;
    let transaction_count = generator.below(25) as u128;
    let lines: Vec<PoolLine> = (0..line_count)
        .map(|index| {
            line(
                1 + index,
                generator.below(20),
                AMOUNTS[generator.below(6) as usize],
            )
        })
        .collect();
    let transactions: Vec<PoolTransaction> = (0..transaction_count)
        .map(|index| {
            transaction(
                1_000 + index,
                generator.below(20),
                AMOUNTS[generator.below(6) as usize],
            )
        })
        .collect();
    let mut manual = Vec::new();
    let mut free_lines: Vec<u128> = (1..=line_count).collect();
    let mut free_transactions: Vec<u128> = (1_000..1_000 + transaction_count).collect();
    generator.shuffle(&mut free_lines);
    generator.shuffle(&mut free_transactions);
    for index in 0..generator.below(4) as u128 {
        let many = 1 + generator.below(3) as usize;
        let (line_side, transaction_side) = if generator.below(2) == 0 {
            (1, many)
        } else {
            (many, 1)
        };
        if free_lines.len() < line_side || free_transactions.len() < transaction_side {
            break;
        }
        let line_ids: Vec<u128> = free_lines.drain(..line_side).collect();
        let transaction_ids: Vec<u128> = free_transactions.drain(..transaction_side).collect();
        manual.push(manual_match(50_000 + index, &line_ids, &transaction_ids));
    }
    let mut exclusions = Vec::new();
    if line_count > 0 && transaction_count > 0 {
        for _ in 0..generator.below(6) {
            exclusions.push(Exclusion {
                line_id: id(1 + generator.below(line_count as u64) as u128),
                transaction_id: id(1_000 + generator.below(transaction_count as u64) as u128),
            });
        }
    }
    Case {
        lines,
        transactions,
        manual,
        exclusions,
    }
}

fn manual_match(seed: u128, line_ids: &[u128], transaction_ids: &[u128]) -> ManualMatch {
    manual(seed, line_ids, transaction_ids)
}

fn cases() -> impl Iterator<Item = Case> {
    (1..=400u64).map(|seed| case(&mut Generator(0x9E37_79B9_7F4A_7C15 ^ seed)))
}

#[test]
fn the_result_does_not_depend_on_the_input_order() {
    let mut generator = Generator(42);
    for mut case in cases() {
        let expected = reconcile(
            &case.lines,
            &case.transactions,
            &case.manual,
            &case.exclusions,
        );
        generator.shuffle(&mut case.lines);
        generator.shuffle(&mut case.transactions);
        generator.shuffle(&mut case.manual);
        generator.shuffle(&mut case.exclusions);
        for found in &mut case.manual {
            generator.shuffle(&mut found.line_ids);
            generator.shuffle(&mut found.transaction_ids);
        }
        let shuffled = reconcile(
            &case.lines,
            &case.transactions,
            &case.manual,
            &case.exclusions,
        );
        assert_eq!(expected, shuffled);
    }
}

#[test]
fn each_line_and_transaction_is_in_at_most_one_place() {
    for case in cases() {
        let result = reconcile(
            &case.lines,
            &case.transactions,
            &case.manual,
            &case.exclusions,
        )
        .unwrap();
        let mut lines: Vec<Uuid> = result
            .matched
            .iter()
            .flat_map(|found| found.line_ids.clone())
            .collect();
        lines.extend(result.missing_in_system.iter().map(|line| line.line_id));
        let unique: BTreeSet<Uuid> = lines.iter().copied().collect();
        assert_eq!(unique.len(), lines.len());
        assert_eq!(unique.len(), case.lines.len());
        let mut transactions: Vec<Uuid> = result
            .matched
            .iter()
            .flat_map(|found| found.transaction_ids.clone())
            .collect();
        transactions.extend(result.missing_in_statement.iter().copied());
        let unique: BTreeSet<Uuid> = transactions.iter().copied().collect();
        assert_eq!(unique.len(), transactions.len());
        assert_eq!(unique.len(), case.transactions.len());
    }
}

#[test]
fn an_automatic_match_has_equal_amounts_and_at_most_three_days() {
    for case in cases() {
        let result = reconcile(
            &case.lines,
            &case.transactions,
            &case.manual,
            &case.exclusions,
        )
        .unwrap();
        let lines: HashMap<Uuid, PoolLine> =
            case.lines.iter().map(|line| (line.id, *line)).collect();
        let transactions: HashMap<Uuid, PoolTransaction> = case
            .transactions
            .iter()
            .map(|transaction| (transaction.id, *transaction))
            .collect();
        for found in result
            .matched
            .iter()
            .filter(|found| found.kind == MatchKind::Automatic)
        {
            let line = lines[&found.line_ids[0]];
            let transaction = transactions[&found.transaction_ids[0]];
            assert_eq!(found.line_ids.len(), 1);
            assert_eq!(found.transaction_ids.len(), 1);
            assert_eq!(line.amount, transaction.amount);
            assert!(distance(line.posted_on, transaction.occurred_on) <= MATCH_WINDOW_DAYS);
            assert!(!case.exclusions.contains(&Exclusion {
                line_id: line.id,
                transaction_id: transaction.id
            }));
        }
    }
}

fn candidates(case: &Case, manual_ids: &HashSet<Uuid>) -> Vec<(Uuid, Uuid)> {
    let mut pairs = Vec::new();
    for line in case
        .lines
        .iter()
        .filter(|line| !manual_ids.contains(&line.id))
    {
        for transaction in case
            .transactions
            .iter()
            .filter(|transaction| !manual_ids.contains(&transaction.id))
        {
            let pair = Exclusion {
                line_id: line.id,
                transaction_id: transaction.id,
            };
            if line.amount == transaction.amount
                && distance(line.posted_on, transaction.occurred_on) <= MATCH_WINDOW_DAYS
                && !case.exclusions.contains(&pair)
            {
                pairs.push((line.id, transaction.id));
            }
        }
    }
    pairs
}

#[test]
fn matches_exactly_the_mutually_unique_candidates_and_nothing_with_two() {
    for case in cases() {
        let result = reconcile(
            &case.lines,
            &case.transactions,
            &case.manual,
            &case.exclusions,
        )
        .unwrap();
        let manual_ids: HashSet<Uuid> = result
            .matched
            .iter()
            .filter(|found| found.kind != MatchKind::Automatic)
            .flat_map(|found| found.line_ids.iter().chain(&found.transaction_ids))
            .copied()
            .collect();
        let pairs = candidates(&case, &manual_ids);
        let expected: BTreeSet<(Uuid, Uuid)> = pairs
            .iter()
            .copied()
            .filter(|(line_id, transaction_id)| {
                pairs.iter().filter(|(line, _)| line == line_id).count() == 1
                    && pairs
                        .iter()
                        .filter(|(_, transaction)| transaction == transaction_id)
                        .count()
                        == 1
            })
            .collect();
        let automatic: BTreeSet<(Uuid, Uuid)> = result
            .matched
            .iter()
            .filter(|found| found.kind == MatchKind::Automatic)
            .map(|found| (found.line_ids[0], found.transaction_ids[0]))
            .collect();
        assert_eq!(automatic, expected);
    }
}

#[test]
fn the_totals_of_the_three_lists_add_up_to_the_inputs() {
    for case in cases() {
        let result = reconcile(
            &case.lines,
            &case.transactions,
            &case.manual,
            &case.exclusions,
        )
        .unwrap();
        let line_sum: i64 = case.lines.iter().map(|line| line.amount).sum();
        assert_eq!(
            result.matched_total.total + result.missing_in_system_total.total,
            line_sum
        );
        assert_eq!(
            result.matched_total.count + result.missing_in_system_total.count,
            case.lines.len()
        );
        let amounts: HashMap<Uuid, i64> = case
            .transactions
            .iter()
            .map(|transaction| (transaction.id, transaction.amount))
            .collect();
        let matched_transactions: i64 = result
            .matched
            .iter()
            .flat_map(|found| &found.transaction_ids)
            .map(|id| amounts[id])
            .sum();
        let transaction_sum: i64 = amounts.values().sum();
        assert_eq!(
            matched_transactions + result.missing_in_statement_total.total,
            transaction_sum
        );
        assert_eq!(
            result.missing_in_statement_total.count,
            result.missing_in_statement.len()
        );
    }
}

#[test]
fn matches_at_exactly_three_days_in_both_directions_and_not_at_four() {
    for offset in [7, 13] {
        let result = reconcile(
            &[line(1, 10, 500)],
            &[transaction(2, offset, 500)],
            &[],
            &[],
        )
        .unwrap();
        assert_eq!(result.matched.len(), 1, "{offset}");
    }
    for offset in [6, 14] {
        let result = reconcile(
            &[line(1, 10, 500)],
            &[transaction(2, offset, 500)],
            &[],
            &[],
        )
        .unwrap();
        assert!(result.matched.is_empty(), "{offset}");
        assert_eq!(result.differences(), 2);
    }
}

#[test]
fn repeated_ids_count_once() {
    let result = reconcile(
        &[line(1, 10, 500), line(1, 10, 500)],
        &[transaction(2, 10, 500), transaction(2, 10, 500)],
        &[],
        &[],
    )
    .unwrap();
    assert_eq!(result.matched.len(), 1);
    assert_eq!(result.matched_total.count, 1);
    assert_eq!(result.matched_total.total, 500);
}

#[test]
fn the_largest_realistic_month_is_reconciled() {
    let lines: Vec<PoolLine> = (0..5_000u128)
        .map(|index| line(index + 1, (index % 28) as u64, 1_000 + index as i64))
        .collect();
    let transactions: Vec<PoolTransaction> = (0..MAX_SYSTEM_ROWS as u128)
        .map(|index| {
            transaction(
                100_000 + index,
                (index % 28) as u64,
                1_000 + (index % 5_000) as i64,
            )
        })
        .collect();
    let result = reconcile(&lines, &transactions, &[], &[]).unwrap();
    assert_eq!(
        result.matched.len() + result.missing_in_system.len(),
        lines.len()
    );
    assert_eq!(
        result.matched_total.count + result.missing_in_system_total.count,
        lines.len()
    );
}

#[test]
fn a_manual_match_wins_over_an_automatic_pair_of_its_items() {
    let result = reconcile(
        &[line(1, 10, 500), line(2, 10, 500)],
        &[transaction(3, 10, 500)],
        &[manual(9, &[1], &[3])],
        &[],
    )
    .unwrap();
    assert_eq!(result.matched.len(), 1);
    assert_eq!(result.matched[0].kind.as_str(), "manual");
    assert_eq!(result.missing_in_system.len(), 1);
    assert_eq!(result.missing_in_system[0].line_id, id(2));
    assert!(result.missing_in_system[0].suggestions.is_empty());
}

#[test]
fn the_count_only_mode_gives_the_same_differences_as_the_full_reconciliation() {
    for case in cases() {
        let full = reconcile(
            &case.lines,
            &case.transactions,
            &case.manual,
            &case.exclusions,
        )
        .unwrap();
        let counted = count_differences(
            &case.lines,
            &case.transactions,
            &case.manual,
            &case.exclusions,
        )
        .unwrap();
        assert_eq!(counted, full.differences());
    }
}
