//! The reference months whose salary a member stopped launching (FOL F7).

use super::month::Month;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalaryStop {
    pub first: Month,
    /// `None`: until the launches are resumed.
    pub last: Option<Month>,
    pub reason: String,
}

impl SalaryStop {
    pub fn covers(&self, reference: Month) -> bool {
        reference >= self.first && self.last.is_none_or(|last| reference <= last)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SalaryStops {
    /// Ascending by `first`; no two cover the same month.
    rows: Vec<SalaryStop>,
}

impl SalaryStops {
    pub fn new(mut rows: Vec<SalaryStop>) -> Self {
        rows.sort_by_key(|stop| stop.first);
        Self { rows }
    }

    pub fn rows(&self) -> &[SalaryStop] {
        &self.rows
    }

    pub fn covers(&self, reference: Month) -> bool {
        self.rows.iter().any(|stop| stop.covers(reference))
    }

    /// The stops with `stop` too; `None` when they already cover it. A stop from a month on
    /// takes the place of the later ones.
    pub fn with(&self, stop: SalaryStop) -> Option<Self> {
        let already = self
            .rows
            .iter()
            .any(|row| row.covers(stop.first) && (stop.last.is_some() || row.last.is_none()));
        if already {
            return None;
        }
        let mut rows: Vec<SalaryStop> = self
            .rows
            .iter()
            .filter(|row| stop.last.is_some() || row.first < stop.first)
            .cloned()
            .map(|row| match row.last {
                Some(last) if row.covers(stop.first) => SalaryStop {
                    last: Some(last.min(stop.first.previous())),
                    ..row
                },
                _ => row,
            })
            .collect();
        rows.push(stop);
        Some(Self::new(rows))
    }

    /// The stops once the launches are back from `first` on: the months before it stay
    /// stopped. `None` when no month from it on was stopped.
    pub fn resumed(&self, first: Month) -> Option<Self> {
        if self
            .rows
            .iter()
            .all(|stop| stop.last.is_some_and(|last| last < first))
        {
            return None;
        }
        let rows = self
            .rows
            .iter()
            .filter(|stop| stop.first < first)
            .cloned()
            .map(|stop| match stop.last {
                Some(last) if last < first => stop,
                _ => SalaryStop {
                    last: Some(first.previous()),
                    ..stop
                },
            })
            .collect();
        Some(Self { rows })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn month(text: &str) -> Month {
        Month::parse(text).unwrap()
    }

    fn stop(first: &str, last: Option<&str>) -> SalaryStop {
        SalaryStop {
            first: month(first),
            last: last.map(month),
            reason: "Afastado".to_string(),
        }
    }

    fn ranges(stops: &SalaryStops) -> Vec<(String, Option<String>)> {
        stops
            .rows()
            .iter()
            .map(|stop| (stop.first.label(), stop.last.map(Month::label)))
            .collect()
    }

    fn range(first: &str, last: Option<&str>) -> (String, Option<String>) {
        (first.to_string(), last.map(str::to_string))
    }

    #[test]
    fn one_month_stops_only_itself() {
        let stops = SalaryStops::default()
            .with(stop("2026-11", Some("2026-11")))
            .unwrap();

        assert!(!stops.covers(month("2026-10")));
        assert!(stops.covers(month("2026-11")));
        assert!(!stops.covers(month("2026-12")));
    }

    #[test]
    fn a_month_already_stopped_is_not_stopped_again() {
        let open = SalaryStops::default().with(stop("2026-11", None)).unwrap();

        assert_eq!(open.with(stop("2026-11", None)), None);
        assert_eq!(open.with(stop("2027-02", None)), None);
        assert_eq!(open.with(stop("2027-02", Some("2027-02"))), None);
    }

    #[test]
    fn a_stop_from_a_month_on_takes_the_place_of_the_later_ones() {
        let stops = SalaryStops::default()
            .with(stop("2026-09", Some("2026-09")))
            .and_then(|stops| stops.with(stop("2027-01", Some("2027-01"))))
            .and_then(|stops| stops.with(stop("2026-11", None)))
            .unwrap();

        assert_eq!(
            ranges(&stops),
            [range("2026-09", Some("2026-09")), range("2026-11", None)]
        );
    }

    #[test]
    fn a_resume_keeps_the_months_before_it_stopped() {
        let stops = SalaryStops::default().with(stop("2026-11", None)).unwrap();

        let resumed = stops.resumed(month("2027-02")).unwrap();

        assert_eq!(ranges(&resumed), [range("2026-11", Some("2027-01"))]);
        assert!(!resumed.covers(month("2027-02")));
        assert_eq!(resumed.resumed(month("2027-02")), None);
        assert_eq!(
            ranges(&stops.resumed(month("2026-11")).unwrap()),
            Vec::<(String, Option<String>)>::new()
        );
    }

    #[test]
    fn a_stop_that_starts_inside_a_closed_one_continues_it() {
        let stops = SalaryStops::new(vec![stop("2026-09", Some("2026-11"))])
            .with(stop("2026-10", None))
            .unwrap();

        assert_eq!(
            ranges(&stops),
            [range("2026-09", Some("2026-09")), range("2026-10", None)]
        );
    }
}
