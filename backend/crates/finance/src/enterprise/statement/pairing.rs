use std::collections::HashMap;

use chrono::NaiveDate;
use uuid::Uuid;

use crate::enterprise::entities::bank_statement::StatementLine;

type Key<'a> = (&'a str, NaiveDate, i64);

fn grouped(lines: &[StatementLine]) -> HashMap<Key<'_>, Vec<&StatementLine>> {
    let mut groups: HashMap<Key<'_>, Vec<&StatementLine>> = HashMap::new();
    for line in lines {
        groups
            .entry((line.fitid.as_str(), line.posted_on, line.amount))
            .or_default()
            .push(line);
    }
    for group in groups.values_mut() {
        group.sort_by_key(|line| (line.position, line.id));
    }
    groups
}

pub fn paired_lines(old: &[StatementLine], new: &[StatementLine]) -> HashMap<Uuid, Uuid> {
    let fresh = grouped(new);
    grouped(old)
        .into_iter()
        .filter_map(|(key, olds)| fresh.get(&key).map(|news| (olds, news)))
        .flat_map(|(olds, news)| {
            olds.into_iter()
                .zip(news.iter())
                .map(|(old, new)| (old.id, new.id))
                .collect::<Vec<_>>()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(position: i32, fitid: &str, posted_on: &str, amount: i64) -> StatementLine {
        StatementLine {
            id: Uuid::now_v7(),
            position,
            posted_on: NaiveDate::parse_from_str(posted_on, "%Y-%m-%d").unwrap(),
            amount,
            fitid: fitid.to_string(),
            memo: String::new(),
        }
    }

    #[test]
    fn pairs_lines_with_the_same_fitid_date_and_amount() {
        let old = [
            line(0, "A", "2026-07-01", 10),
            line(1, "B", "2026-07-02", 20),
        ];
        let new = [
            line(5, "B", "2026-07-02", 20),
            line(6, "A", "2026-07-01", 11),
        ];
        let paired = paired_lines(&old, &new);
        assert_eq!(paired.len(), 1);
        assert_eq!(paired[&old[1].id], new[0].id);
    }

    #[test]
    fn pairs_duplicates_one_to_one_by_position() {
        let old = [
            line(3, "A", "2026-07-01", 10),
            line(1, "A", "2026-07-01", 10),
            line(2, "A", "2026-07-01", 10),
        ];
        let new = [
            line(9, "A", "2026-07-01", 10),
            line(4, "A", "2026-07-01", 10),
        ];
        let paired = paired_lines(&old, &new);
        assert_eq!(paired.len(), 2);
        assert_eq!(paired[&old[1].id], new[1].id);
        assert_eq!(paired[&old[2].id], new[0].id);
        assert!(!paired.contains_key(&old[0].id));
    }
}
