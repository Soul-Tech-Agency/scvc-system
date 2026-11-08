use chrono::{Datelike, Days, Months, NaiveDate};

pub const FISCAL_DOCUMENT_YEARS: i32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counting {
    FromDocumentDate,
    FromNextJanuaryFirst,
}

pub const COUNTING: Counting = Counting::FromNextJanuaryFirst;

const RETENTION_MONTHS: u32 = FISCAL_DOCUMENT_YEARS as u32 * 12;

pub fn retained_until(document_date: NaiveDate) -> NaiveDate {
    retained_until_by(COUNTING, document_date)
}

pub fn purgeable_through(today_brasilia: NaiveDate) -> NaiveDate {
    purgeable_through_by(COUNTING, today_brasilia)
}

fn last_day_of_year(year: i32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, 12, 31).unwrap_or(NaiveDate::MAX)
}

pub fn retained_until_by(counting: Counting, document_date: NaiveDate) -> NaiveDate {
    match counting {
        Counting::FromDocumentDate => document_date
            .checked_add_months(Months::new(RETENTION_MONTHS))
            .unwrap_or(NaiveDate::MAX),
        Counting::FromNextJanuaryFirst => {
            last_day_of_year(document_date.year() + FISCAL_DOCUMENT_YEARS)
        }
    }
}

pub fn purgeable_through_by(counting: Counting, today_brasilia: NaiveDate) -> NaiveDate {
    match counting {
        Counting::FromDocumentDate => {
            let Some(yesterday) = today_brasilia.checked_sub_days(Days::new(1)) else {
                return NaiveDate::MIN;
            };
            let mut latest = yesterday
                .checked_sub_months(Months::new(RETENTION_MONTHS))
                .unwrap_or(NaiveDate::MIN);
            while let Some(next) = latest.succ_opt() {
                if retained_until_by(counting, next) >= today_brasilia {
                    break;
                }
                latest = next;
            }
            latest
        }
        Counting::FromNextJanuaryFirst => {
            last_day_of_year(today_brasilia.year() - FISCAL_DOCUMENT_YEARS - 1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn fiscal_documents_are_kept_five_years_counted_from_the_next_january_first() {
        assert_eq!(FISCAL_DOCUMENT_YEARS, 5);
        assert_eq!(COUNTING, Counting::FromNextJanuaryFirst);
        assert_eq!(retained_until(day("2026-03-15")), day("2031-12-31"));
        assert_eq!(retained_until(day("2028-02-29")), day("2033-12-31"));
        assert_eq!(purgeable_through(day("2032-01-01")), day("2026-12-31"));
        assert_eq!(purgeable_through(day("2031-12-31")), day("2025-12-31"));
    }

    #[test]
    fn counted_from_the_document_date_it_lasts_five_years_to_the_day() {
        let counting = Counting::FromDocumentDate;

        assert_eq!(
            retained_until_by(counting, day("2026-03-15")),
            day("2031-03-15")
        );
        assert_eq!(
            retained_until_by(counting, day("2028-02-29")),
            day("2033-02-28")
        );
        assert_eq!(
            purgeable_through_by(counting, day("2031-03-16")),
            day("2026-03-15")
        );
        assert_eq!(
            purgeable_through_by(counting, day("2031-03-15")),
            day("2026-03-14")
        );
    }

    #[test]
    fn counted_from_the_next_january_first_it_lasts_to_the_end_of_the_fifth_year() {
        let counting = Counting::FromNextJanuaryFirst;

        assert_eq!(
            retained_until_by(counting, day("2026-03-15")),
            day("2031-12-31")
        );
        assert_eq!(
            retained_until_by(counting, day("2026-12-31")),
            day("2031-12-31")
        );
        assert_eq!(
            purgeable_through_by(counting, day("2032-01-01")),
            day("2026-12-31")
        );
        assert_eq!(
            purgeable_through_by(counting, day("2031-12-31")),
            day("2025-12-31")
        );
    }

    #[test]
    fn a_leap_day_document_and_the_day_it_becomes_purgeable() {
        let counting = Counting::FromDocumentDate;

        assert_eq!(
            purgeable_through_by(counting, day("2029-03-01")),
            day("2024-02-29")
        );
        assert_eq!(
            purgeable_through_by(counting, day("2029-02-28")),
            day("2024-02-27")
        );
    }

    #[test]
    fn retained_until_before_today_is_exactly_a_date_up_to_purgeable_through() {
        for counting in [Counting::FromDocumentDate, Counting::FromNextJanuaryFirst] {
            let mut today = day("2030-01-01");
            while today <= day("2034-12-31") {
                let through = purgeable_through_by(counting, today);
                let mut document = today.checked_sub_months(Months::new(84)).unwrap();
                while document <= today.checked_sub_months(Months::new(36)).unwrap() {
                    assert_eq!(
                        retained_until_by(counting, document) < today,
                        document <= through,
                        "{counting:?} today {today} document {document}"
                    );
                    document = document.succ_opt().unwrap();
                }
                today = today.checked_add_days(Days::new(13)).unwrap();
            }
        }
    }

    #[test]
    fn the_rule_holds_for_every_day_over_twenty_years() {
        for counting in [Counting::FromDocumentDate, Counting::FromNextJanuaryFirst] {
            let mut today = day("2026-01-01");
            while today <= day("2046-01-01") {
                let through = purgeable_through_by(counting, today);
                assert!(retained_until_by(counting, through) < today, "{today}");
                assert!(
                    retained_until_by(counting, through.succ_opt().unwrap()) >= today,
                    "{today}"
                );
                today = today.succ_opt().unwrap();
            }
        }
    }
}
