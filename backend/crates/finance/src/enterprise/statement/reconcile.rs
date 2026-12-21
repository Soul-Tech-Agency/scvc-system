use std::collections::{HashMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

pub const MATCH_WINDOW_DAYS: i64 = 3;
pub const MAX_SYSTEM_ROWS: usize = 10_000;
pub const MAX_CANDIDATE_PAIRS: usize = 50_000;
pub const MAX_SUGGESTIONS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolLine {
    pub id: Uuid,
    pub posted_on: NaiveDate,
    pub amount: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolTransaction {
    pub id: Uuid,
    pub occurred_on: NaiveDate,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualMatch {
    pub id: Uuid,
    pub line_ids: Vec<Uuid>,
    pub transaction_ids: Vec<Uuid>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Exclusion {
    pub line_id: Uuid,
    pub transaction_id: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchKind {
    Automatic,
    Manual {
        created_by: Uuid,
        created_at: DateTime<Utc>,
    },
}

impl MatchKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            MatchKind::Automatic => "automatic",
            MatchKind::Manual { .. } => "manual",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Matched {
    pub id: Uuid,
    pub kind: MatchKind,
    pub line_ids: Vec<Uuid>,
    pub transaction_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnmatchedLine {
    pub line_id: Uuid,
    pub suggestions: Vec<Uuid>,
    pub suggestions_truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ListTotal {
    pub count: usize,
    pub total: i64,
}

impl ListTotal {
    fn add(&mut self, amount: i64) {
        self.count += 1;
        self.total += amount;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reconciliation {
    pub matched: Vec<Matched>,
    pub matched_total: ListTotal,
    pub missing_in_system: Vec<UnmatchedLine>,
    pub missing_in_system_total: ListTotal,
    pub missing_in_statement: Vec<Uuid>,
    pub missing_in_statement_total: ListTotal,
}

impl Reconciliation {
    pub fn automatic_matches(&self) -> usize {
        self.matched
            .iter()
            .filter(|found| found.kind == MatchKind::Automatic)
            .count()
    }

    pub fn differences(&self) -> usize {
        self.missing_in_system.len() + self.missing_in_statement.len()
    }

    pub fn automatic_pair(&self, line_id: Uuid) -> Option<Uuid> {
        self.matched
            .iter()
            .find(|found| found.kind == MatchKind::Automatic && found.id == line_id)
            .and_then(|found| found.transaction_ids.first().copied())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooLarge;

fn sorted_unique<T: Copy>(items: &[T], id: impl Fn(&T) -> Uuid) -> Vec<T> {
    let mut seen = HashSet::new();
    let mut unique: Vec<T> = items
        .iter()
        .copied()
        .filter(|item| seen.insert(id(item)))
        .collect();
    unique.sort_by_key(|item| id(item));
    unique
}

fn window(day: NaiveDate) -> (NaiveDate, NaiveDate) {
    let days = chrono::Days::new(MATCH_WINDOW_DAYS.unsigned_abs());
    (
        day.checked_sub_days(days).unwrap_or(NaiveDate::MIN),
        day.checked_add_days(days).unwrap_or(NaiveDate::MAX),
    )
}

fn distance(one: NaiveDate, other: NaiveDate) -> i64 {
    (one - other).num_days().abs()
}

pub fn reconcile(
    lines: &[PoolLine],
    transactions: &[PoolTransaction],
    manual_matches: &[ManualMatch],
    exclusions: &[Exclusion],
) -> Result<Reconciliation, TooLarge> {
    reconcile_with(lines, transactions, manual_matches, exclusions, true)
}

pub fn count_differences(
    lines: &[PoolLine],
    transactions: &[PoolTransaction],
    manual_matches: &[ManualMatch],
    exclusions: &[Exclusion],
) -> Result<usize, TooLarge> {
    reconcile_with(lines, transactions, manual_matches, exclusions, false)
        .map(|reconciliation| reconciliation.differences())
}

fn reconcile_with(
    lines: &[PoolLine],
    transactions: &[PoolTransaction],
    manual_matches: &[ManualMatch],
    exclusions: &[Exclusion],
    suggestions: bool,
) -> Result<Reconciliation, TooLarge> {
    let lines = sorted_unique(lines, |line| line.id);
    let transactions = sorted_unique(transactions, |transaction| transaction.id);
    if transactions.len() > MAX_SYSTEM_ROWS {
        return Err(TooLarge);
    }
    let line_by_id: HashMap<Uuid, PoolLine> = lines.iter().map(|line| (line.id, *line)).collect();
    let transaction_by_id: HashMap<Uuid, PoolTransaction> = transactions
        .iter()
        .map(|transaction| (transaction.id, *transaction))
        .collect();

    let mut taken_lines: HashSet<Uuid> = HashSet::new();
    let mut taken_transactions: HashSet<Uuid> = HashSet::new();
    let mut matched: Vec<Matched> = Vec::new();
    let mut manual: Vec<&ManualMatch> = manual_matches.iter().collect();
    manual.sort_by_key(|found| found.id);
    for found in manual {
        let mut line_ids: Vec<Uuid> = found
            .line_ids
            .iter()
            .copied()
            .filter(|id| line_by_id.contains_key(id) && !taken_lines.contains(id))
            .collect();
        let mut transaction_ids: Vec<Uuid> = found
            .transaction_ids
            .iter()
            .copied()
            .filter(|id| transaction_by_id.contains_key(id) && !taken_transactions.contains(id))
            .collect();
        line_ids.sort();
        line_ids.dedup();
        transaction_ids.sort();
        transaction_ids.dedup();
        if line_ids.is_empty() || transaction_ids.is_empty() {
            continue;
        }
        taken_lines.extend(&line_ids);
        taken_transactions.extend(&transaction_ids);
        matched.push(Matched {
            id: found.id,
            kind: MatchKind::Manual {
                created_by: found.created_by,
                created_at: found.created_at,
            },
            line_ids,
            transaction_ids,
        });
    }

    let excluded: HashSet<Exclusion> = exclusions.iter().copied().collect();
    let mut buckets: HashMap<i64, Vec<PoolTransaction>> = HashMap::new();
    for transaction in transactions
        .iter()
        .filter(|transaction| !taken_transactions.contains(&transaction.id))
    {
        buckets
            .entry(transaction.amount)
            .or_default()
            .push(*transaction);
    }
    for bucket in buckets.values_mut() {
        bucket.sort_by_key(|transaction| (transaction.occurred_on, transaction.id));
    }

    let pool_lines: Vec<PoolLine> = lines
        .iter()
        .copied()
        .filter(|line| !taken_lines.contains(&line.id))
        .collect();
    let mut pairs = 0usize;
    let mut candidates_of_line: Vec<Vec<PoolTransaction>> = Vec::with_capacity(pool_lines.len());
    let mut lines_of_transaction: HashMap<Uuid, usize> = HashMap::new();
    for line in &pool_lines {
        let mut candidates = Vec::new();
        if let Some(bucket) = buckets.get(&line.amount) {
            let (from, to) = window(line.posted_on);
            let start = bucket.partition_point(|transaction| transaction.occurred_on < from);
            for transaction in bucket[start..]
                .iter()
                .take_while(|transaction| transaction.occurred_on <= to)
            {
                let pair = Exclusion {
                    line_id: line.id,
                    transaction_id: transaction.id,
                };
                if excluded.contains(&pair) {
                    continue;
                }
                pairs += 1;
                if pairs > MAX_CANDIDATE_PAIRS {
                    return Err(TooLarge);
                }
                *lines_of_transaction.entry(transaction.id).or_default() += 1;
                candidates.push(*transaction);
            }
        }
        candidates_of_line.push(candidates);
    }

    let mut missing_in_system: Vec<(NaiveDate, UnmatchedLine)> = Vec::new();
    for (line, mut candidates) in pool_lines.iter().zip(candidates_of_line) {
        let only = match candidates.as_slice() {
            [single] if lines_of_transaction.get(&single.id) == Some(&1) => Some(single.id),
            _ => None,
        };
        if let Some(transaction_id) = only {
            taken_transactions.insert(transaction_id);
            matched.push(Matched {
                id: line.id,
                kind: MatchKind::Automatic,
                line_ids: vec![line.id],
                transaction_ids: vec![transaction_id],
            });
            continue;
        }
        if !suggestions {
            candidates.clear();
        }
        candidates.sort_by_key(|transaction| {
            (
                distance(transaction.occurred_on, line.posted_on),
                transaction.occurred_on,
                transaction.id,
            )
        });
        let suggestions_truncated = candidates.len() > MAX_SUGGESTIONS;
        missing_in_system.push((
            line.posted_on,
            UnmatchedLine {
                line_id: line.id,
                suggestions: candidates
                    .iter()
                    .take(MAX_SUGGESTIONS)
                    .map(|transaction| transaction.id)
                    .collect(),
                suggestions_truncated,
            },
        ));
    }
    missing_in_system.sort_by_key(|(posted_on, line)| (*posted_on, line.line_id));

    let mut missing_in_statement: Vec<PoolTransaction> = transactions
        .iter()
        .copied()
        .filter(|transaction| !taken_transactions.contains(&transaction.id))
        .collect();
    missing_in_statement.sort_by_key(|transaction| (transaction.occurred_on, transaction.id));

    let earliest = |found: &Matched| {
        found
            .line_ids
            .iter()
            .filter_map(|id| line_by_id.get(id))
            .map(|line| line.posted_on)
            .min()
            .unwrap_or(NaiveDate::MIN)
    };
    matched.sort_by_key(|found| (earliest(found), found.id));

    let mut matched_total = ListTotal::default();
    for line in matched
        .iter()
        .flat_map(|found| &found.line_ids)
        .filter_map(|id| line_by_id.get(id))
    {
        matched_total.add(line.amount);
    }
    let mut missing_in_system_total = ListTotal::default();
    for (_, unmatched) in &missing_in_system {
        if let Some(line) = line_by_id.get(&unmatched.line_id) {
            missing_in_system_total.add(line.amount);
        }
    }
    let mut missing_in_statement_total = ListTotal::default();
    for transaction in &missing_in_statement {
        missing_in_statement_total.add(transaction.amount);
    }

    Ok(Reconciliation {
        matched,
        matched_total,
        missing_in_system: missing_in_system
            .into_iter()
            .map(|(_, line)| line)
            .collect(),
        missing_in_system_total,
        missing_in_statement: missing_in_statement
            .iter()
            .map(|transaction| transaction.id)
            .collect(),
        missing_in_statement_total,
    })
}

#[cfg(test)]
mod tests;
