use std::collections::HashSet;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::routine::{ITEM_NOT_FOUND, Routine};
use crate::enterprise::value_objects::brasilia::brasilia_date;
use crate::enterprise::value_objects::person_ref::{Me, PersonRef};
use crate::enterprise::value_objects::run_situation::RunSituation;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunItem {
    pub item_id: Uuid,
    pub text: String,
    pub checked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Conclusion {
    pub by: Uuid,
    pub at: DateTime<Utc>,
}

/// One day of one routine, with a copy of what the routine was when it was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutineRun {
    pub id: Uuid,
    pub company_id: Uuid,
    pub routine_id: Uuid,
    pub day: NaiveDate,
    pub title: String,
    pub area_id: Uuid,
    pub sector_id: Option<Uuid>,
    pub responsibles: Vec<PersonRef>,
    pub items: Vec<RunItem>,
    pub conclusion: Option<Conclusion>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
}

impl RoutineRun {
    pub fn of(routine: &Routine, day: NaiveDate) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id: routine.company_id(),
            routine_id: routine.id(),
            day,
            title: routine.title().to_string(),
            area_id: routine.area_id(),
            sector_id: routine.sector_id(),
            responsibles: routine.responsibles().to_vec(),
            items: routine
                .items()
                .iter()
                .map(|item| RunItem {
                    item_id: item.id,
                    text: item.text.clone(),
                    checked: false,
                })
                .collect(),
            conclusion: None,
            version: 0,
            created_at: shared_kernel::now(),
        }
    }

    pub fn is_responsible(&self, me: &Me) -> bool {
        self.responsibles.iter().any(|person| me.is(*person))
    }

    pub fn situation(&self, today: NaiveDate) -> RunSituation {
        match self.conclusion {
            Some(_) => RunSituation::Done,
            None if self.day < today => RunSituation::NotDone,
            None => RunSituation::Pending,
        }
    }

    /// Concluded after its day.
    pub fn is_late(&self) -> bool {
        self.conclusion
            .is_some_and(|conclusion| brasilia_date(conclusion.at) > self.day)
    }

    pub fn conclude(
        &mut self,
        checked_item_ids: &[Uuid],
        conclusion: Conclusion,
    ) -> Result<(), DomainError> {
        if self.conclusion.is_some() {
            return Err(DomainError::Rule {
                code: "run_concluded",
                message: "Esta rotina já foi concluída.".to_string(),
            });
        }
        let checked: HashSet<Uuid> = checked_item_ids.iter().copied().collect();
        let known: HashSet<Uuid> = self.items.iter().map(|item| item.item_id).collect();
        if !checked.is_subset(&known) {
            return Err(DomainError::Invalid {
                field: "checked_item_ids",
                message: ITEM_NOT_FOUND.to_string(),
            });
        }
        for item in &mut self.items {
            item.checked = checked.contains(&item.item_id);
        }
        self.conclusion = Some(conclusion);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::routine::{ItemInput, NewRoutine};
    use crate::enterprise::value_objects::recurrence::{Recurrence, RecurrenceKind};

    fn october(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, day).unwrap()
    }

    fn at(text: &str) -> Conclusion {
        Conclusion {
            by: Uuid::now_v7(),
            at: DateTime::parse_from_rfc3339(text).unwrap().to_utc(),
        }
    }

    fn run(responsible: PersonRef) -> RoutineRun {
        let items: Vec<ItemInput> = ["Ração", "Água", "Ovos"]
            .into_iter()
            .map(|text| ItemInput {
                id: None,
                text: text.to_string(),
            })
            .collect();
        let routine = Routine::new(
            NewRoutine {
                company_id: Uuid::now_v7(),
                title: "Tratar as galinhas",
                area_id: Uuid::now_v7(),
                sector_id: None,
                responsibles: &[responsible],
                recurrence: Recurrence::new(RecurrenceKind::Daily, None, &[]).unwrap(),
                start_date: None,
                items: &items,
            },
            october(17),
        )
        .unwrap();
        RoutineRun::of(&routine, october(17))
    }

    fn joao() -> PersonRef {
        PersonRef::Member(Uuid::now_v7())
    }

    #[test]
    fn two_of_three_items_checked_leave_the_third_unchecked() {
        let mut run = run(joao());
        let checked = [run.items[0].item_id, run.items[1].item_id];

        run.conclude(&checked, at("2026-10-17T18:00:00-03:00"))
            .unwrap();

        let read: Vec<(&str, bool)> = run
            .items
            .iter()
            .map(|item| (item.text.as_str(), item.checked))
            .collect();
        assert_eq!(read, [("Ração", true), ("Água", true), ("Ovos", false)]);
        assert_eq!(run.situation(october(17)), RunSituation::Done);
        assert!(!run.is_late());
    }

    #[test]
    fn a_run_not_concluded_is_pending_on_its_day_and_not_done_after_it() {
        let run = run(joao());

        assert_eq!(run.situation(october(17)), RunSituation::Pending);
        assert_eq!(run.situation(october(18)), RunSituation::NotDone);
        assert!(!run.is_late());
    }

    #[test]
    fn concluded_on_the_next_brasilia_day_it_is_done_late() {
        let mut same_night = run(joao());
        let mut next_day = same_night.clone();

        same_night
            .conclude(&[], at("2026-10-17T23:30:00-03:00"))
            .unwrap();
        next_day
            .conclude(&[], at("2026-10-18T00:10:00-03:00"))
            .unwrap();

        assert!(!same_night.is_late());
        assert!(next_day.is_late());
        assert_eq!(next_day.situation(october(18)), RunSituation::Done);
    }

    #[test]
    fn a_concluded_run_does_not_change() {
        let mut run = run(joao());
        run.conclude(&[], at("2026-10-17T18:00:00-03:00")).unwrap();
        let before = run.clone();

        let again = run.conclude(&[run.items[0].item_id], at("2026-10-17T19:00:00-03:00"));

        assert!(matches!(
            again,
            Err(DomainError::Rule { code: "run_concluded", message })
                if message == "Esta rotina já foi concluída."
        ));
        assert_eq!(run, before);
    }

    #[test]
    fn an_item_that_is_not_of_the_run_is_not_found_and_nothing_is_concluded() {
        let mut run = run(joao());
        let before = run.clone();

        let refused = run.conclude(
            &[run.items[0].item_id, Uuid::now_v7()],
            at("2026-10-17T18:00:00-03:00"),
        );

        assert!(matches!(
            refused,
            Err(DomainError::Invalid { field: "checked_item_ids", message })
                if message == ITEM_NOT_FOUND
        ));
        assert_eq!(run, before);
    }

    #[test]
    fn its_responsible_is_the_member_or_the_employee_linked_to_him() {
        let (user_id, partner_id) = (Uuid::now_v7(), Uuid::now_v7());
        let linked = Me {
            user_id,
            partner_id: Some(partner_id),
        };
        let unlinked = Me {
            user_id,
            partner_id: None,
        };

        assert!(run(PersonRef::Member(user_id)).is_responsible(&unlinked));
        assert!(run(PersonRef::Employee(partner_id)).is_responsible(&linked));
        assert!(!run(PersonRef::Employee(partner_id)).is_responsible(&unlinked));
    }
}
