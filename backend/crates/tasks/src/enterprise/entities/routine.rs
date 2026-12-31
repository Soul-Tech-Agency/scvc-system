use std::collections::HashSet;
use std::sync::LazyLock;

use chrono::{DateTime, Days, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::people::RESPONSIBLES;
use crate::enterprise::value_objects::person_ref::PersonRef;
use crate::enterprise::value_objects::recurrence::Recurrence;
use crate::enterprise::value_objects::text::{CHECKLIST_ITEM, ROUTINE_TITLE, TextRules};

pub const ITEM_NOT_FOUND: &str = "Item da lista não encontrado.";
const TOO_MANY_ITEMS: &str = "A lista pode ter no máximo 30 itens.";
const MAX_ITEMS: usize = 30;
/// How far back a run not made yet is still made, for a server that was down.
const DAYS_BACK: u64 = 6;
/// How many routines not removed a company may have.
pub const MAX_ACTIVE_ROUTINES: i64 = 200;

pub fn routine_limit() -> DomainError {
    DomainError::Rule {
        code: "routine_limit",
        message: format!(
            "Esta companhia já tem {MAX_ACTIVE_ROUTINES} rotinas ativas. Remova uma que não usa mais para cadastrar outra."
        ),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChecklistItem {
    pub id: Uuid,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemInput {
    /// An item the routine already has; `None` for a new one.
    pub id: Option<Uuid>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Routine {
    id: Uuid,
    company_id: Uuid,
    title: String,
    area_id: Uuid,
    sector_id: Option<Uuid>,
    responsibles: Vec<PersonRef>,
    recurrence: Recurrence,
    start_date: NaiveDate,
    items: Vec<ChecklistItem>,
    applies_from: NaiveDate,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct NewRoutine<'a> {
    pub company_id: Uuid,
    pub title: &'a str,
    pub area_id: Uuid,
    pub sector_id: Option<Uuid>,
    pub responsibles: &'a [PersonRef],
    pub recurrence: Recurrence,
    pub start_date: Option<NaiveDate>,
    pub items: &'a [ItemInput],
}

pub struct RoutineRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub title: String,
    pub area_id: Uuid,
    pub sector_id: Option<Uuid>,
    pub responsibles: Vec<PersonRef>,
    pub recurrence: Recurrence,
    pub start_date: NaiveDate,
    pub items: Vec<ChecklistItem>,
    pub applies_from: NaiveDate,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn text_field(index: usize) -> &'static str {
    static FIELDS: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
        (0..MAX_ITEMS)
            .map(|index| -> &'static str { format!("items.{index}.text").leak() })
            .collect()
    });
    FIELDS.get(index).copied().unwrap_or("items")
}

fn checklist(
    stored: &[ChecklistItem],
    items: &[ItemInput],
) -> Result<Vec<ChecklistItem>, DomainError> {
    if items.len() > MAX_ITEMS {
        return Err(invalid("items", TOO_MANY_ITEMS));
    }
    let mut known: HashSet<Uuid> = stored.iter().map(|item| item.id).collect();
    items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let id = match item.id {
                Some(id) if known.remove(&id) => id,
                Some(_) => return Err(invalid("items", ITEM_NOT_FOUND)),
                None => Uuid::now_v7(),
            };
            let rules = TextRules {
                field: text_field(index),
                ..CHECKLIST_ITEM
            };
            Ok(ChecklistItem {
                id,
                text: rules.required(&item.text)?,
            })
        })
        .collect()
}

impl Routine {
    pub fn new(new: NewRoutine<'_>, today: NaiveDate) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: new.company_id,
            title: ROUTINE_TITLE.required(new.title)?,
            area_id: new.area_id,
            sector_id: new.sector_id,
            responsibles: RESPONSIBLES.check(new.responsibles)?,
            recurrence: new.recurrence,
            start_date: new.start_date.unwrap_or(today),
            items: checklist(&[], new.items)?,
            applies_from: today,
            version: 0,
            created_at: shared_kernel::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: RoutineRecord) -> Result<Self, DomainError> {
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            title: ROUTINE_TITLE.required(&record.title)?,
            area_id: record.area_id,
            sector_id: record.sector_id,
            responsibles: RESPONSIBLES.check(&record.responsibles)?,
            recurrence: record.recurrence,
            start_date: record.start_date,
            items: record.items,
            applies_from: record.applies_from,
            version: record.version,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn area_id(&self) -> Uuid {
        self.area_id
    }

    pub fn sector_id(&self) -> Option<Uuid> {
        self.sector_id
    }

    /// The stored references, in order; read normalization is the caller's (`Labels`).
    pub fn responsibles(&self) -> &[PersonRef] {
        &self.responsibles
    }

    pub fn recurrence(&self) -> &Recurrence {
        &self.recurrence
    }

    pub fn start_date(&self) -> NaiveDate {
        self.start_date
    }

    pub fn items(&self) -> &[ChecklistItem] {
        &self.items
    }

    /// The first day whose run is made from the routine as it is now.
    pub fn applies_from(&self) -> NaiveDate {
        self.applies_from
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    #[cfg(test)]
    pub fn bump_version(&mut self) {
        self.version += 1;
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn rename(&mut self, title: &str) -> Result<(), DomainError> {
        self.title = ROUTINE_TITLE.required(title)?;
        Ok(())
    }

    pub fn place(&mut self, area_id: Uuid, sector_id: Option<Uuid>) {
        self.area_id = area_id;
        self.sector_id = sector_id;
    }

    pub fn set_responsibles(&mut self, responsibles: &[PersonRef]) -> Result<(), DomainError> {
        self.responsibles = RESPONSIBLES.check(responsibles)?;
        Ok(())
    }

    pub fn set_recurrence(&mut self, recurrence: Recurrence) {
        self.recurrence = recurrence;
    }

    pub fn set_start_date(&mut self, start_date: NaiveDate) {
        self.start_date = start_date;
    }

    /// The whole list, in order: a stored item keeps its `id`, one left out is removed.
    pub fn set_items(&mut self, items: &[ItemInput]) -> Result<(), DomainError> {
        self.items = checklist(&self.items, items)?;
        Ok(())
    }

    /// A change applies from the next day.
    pub fn changed_on(&mut self, today: NaiveDate) {
        self.applies_from = today.checked_add_days(Days::new(1)).unwrap_or(today);
    }

    pub fn remove(&mut self, at: DateTime<Utc>) {
        self.deleted_at.get_or_insert(at);
    }

    /// The days up to `today` whose runs come from the routine as it is now.
    pub fn due_days(&self, today: NaiveDate) -> Vec<NaiveDate> {
        if self.is_removed() {
            return Vec::new();
        }
        first_day(today)
            .max(self.applies_from)
            .iter_days()
            .take_while(|day| *day <= today)
            .filter(|day| self.recurrence.is_due(self.start_date, *day))
            .collect()
    }
}

/// The oldest day whose run is still made on `today`.
pub fn first_day(today: NaiveDate) -> NaiveDate {
    today
        .checked_sub_days(Days::new(DAYS_BACK))
        .unwrap_or(today)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::recurrence::RecurrenceKind;

    fn october(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, day).unwrap()
    }

    fn item(text: &str) -> ItemInput {
        ItemInput {
            id: None,
            text: text.to_string(),
        }
    }

    fn new_routine<'a>(people: &'a [PersonRef], items: &'a [ItemInput]) -> NewRoutine<'a> {
        NewRoutine {
            company_id: Uuid::now_v7(),
            title: " Tratar as galinhas ",
            area_id: Uuid::now_v7(),
            sector_id: None,
            responsibles: people,
            recurrence: Recurrence::new(RecurrenceKind::Daily, None, &[]).unwrap(),
            start_date: None,
            items,
        }
    }

    fn routine(items: &[&str]) -> Routine {
        let items: Vec<ItemInput> = items.iter().map(|text| item(text)).collect();
        Routine::new(
            new_routine(&[PersonRef::Member(Uuid::now_v7())], &items),
            october(17),
        )
        .unwrap()
    }

    fn refusal<T: std::fmt::Debug>(result: Result<T, DomainError>) -> (&'static str, String) {
        match result {
            Err(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn new_trims_its_texts_keeps_the_order_and_starts_today() {
        let (joao, luiz) = (
            PersonRef::Member(Uuid::now_v7()),
            PersonRef::Employee(Uuid::now_v7()),
        );

        let routine = Routine::new(
            new_routine(&[joao, luiz, joao], &[item(" Ração "), item("Água")]),
            october(17),
        )
        .unwrap();

        assert_eq!(routine.title(), "Tratar as galinhas");
        assert_eq!(routine.responsibles(), [joao, luiz]);
        assert_eq!(routine.start_date(), october(17));
        let texts: Vec<&str> = routine.items().iter().map(|i| i.text.as_str()).collect();
        assert_eq!(texts, ["Ração", "Água"]);
    }

    #[test]
    fn a_routine_needs_a_title_and_one_to_ten_responsibles() {
        let joao = [PersonRef::Member(Uuid::now_v7())];
        let eleven: Vec<PersonRef> = (0..11)
            .map(|_| PersonRef::Employee(Uuid::now_v7()))
            .collect();

        assert_eq!(
            refusal(Routine::new(
                NewRoutine {
                    title: "  ",
                    ..new_routine(&joao, &[])
                },
                october(17)
            )),
            ("title", "Informe a rotina.".to_string())
        );
        assert_eq!(
            refusal(Routine::new(new_routine(&[], &[]), october(17))),
            (
                "responsibles",
                "Escolha pelo menos um responsável.".to_string()
            )
        );
        assert_eq!(
            refusal(Routine::new(new_routine(&eleven, &[]), october(17))),
            (
                "responsibles",
                "Escolha no máximo 10 responsáveis.".to_string()
            )
        );
    }

    #[test]
    fn the_list_takes_up_to_30_items_each_with_a_text() {
        let joao = [PersonRef::Member(Uuid::now_v7())];
        let thirty: Vec<ItemInput> = (0..30).map(|n| item(&format!("Item {n}"))).collect();
        let mut thirty_one = thirty.clone();
        thirty_one.push(item("Mais um"));

        assert!(Routine::new(new_routine(&joao, &thirty), october(17)).is_ok());
        assert_eq!(
            refusal(Routine::new(new_routine(&joao, &thirty_one), october(17))),
            ("items", TOO_MANY_ITEMS.to_string())
        );
        assert_eq!(
            refusal(Routine::new(
                new_routine(&joao, &[item("Ração"), item(" ")]),
                october(17)
            )),
            ("items.1.text", "Informe o item.".to_string())
        );
    }

    #[test]
    fn a_changed_list_keeps_the_ids_of_the_items_it_sends_back() {
        let mut routine = routine(&["Ração", "Água", "Ovos"]);
        let before = routine.items().to_vec();

        routine
            .set_items(&[
                ItemInput {
                    id: Some(before[2].id),
                    text: "Ovos e ninhos".to_string(),
                },
                item("Cama"),
                ItemInput {
                    id: Some(before[0].id),
                    text: "Ração".to_string(),
                },
            ])
            .unwrap();

        let after = routine.items();
        assert_eq!(after.len(), 3);
        assert_eq!(
            (after[0].id, after[0].text.as_str()),
            (before[2].id, "Ovos e ninhos")
        );
        assert!(before.iter().all(|item| item.id != after[1].id));
        assert_eq!(after[2], before[0]);
    }

    #[test]
    fn an_item_of_another_routine_or_sent_twice_is_not_found() {
        let mut routine = routine(&["Ração"]);
        let known = ItemInput {
            id: Some(routine.items()[0].id),
            text: "Ração".to_string(),
        };
        let unknown = ItemInput {
            id: Some(Uuid::now_v7()),
            text: "Ração".to_string(),
        };
        let expected = ("items", ITEM_NOT_FOUND.to_string());

        assert_eq!(refusal(routine.set_items(&[unknown])), expected);
        assert_eq!(
            refusal(routine.set_items(&[known.clone(), known])),
            expected
        );
        assert_eq!(routine.items().len(), 1);
    }

    #[test]
    fn a_new_routine_is_due_from_its_first_day_and_never_before_it() {
        let mut routine = routine(&[]);
        routine.set_start_date(october(1));

        assert_eq!(routine.due_days(october(17)), [october(17)]);
        assert_eq!(
            routine.due_days(october(19)),
            [october(17), october(18), october(19)]
        );
    }

    #[test]
    fn a_routine_that_starts_later_is_not_due_yet() {
        let mut routine = routine(&[]);
        routine.set_start_date(october(19));

        assert!(routine.due_days(october(18)).is_empty());
        assert_eq!(routine.due_days(october(19)), [october(19)]);
    }

    #[test]
    fn only_the_last_seven_days_are_made_after_a_server_that_was_down() {
        assert_eq!(
            routine(&[]).due_days(october(31)),
            (25..=31).map(october).collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_monday_routine_changed_on_a_thursday_to_every_day_starts_on_the_friday() {
        let (monday, thursday, friday) = (october(12), october(15), october(16));
        let mut routine = routine(&[]);
        routine.applies_from = monday;
        routine.set_start_date(monday);
        routine.set_recurrence(Recurrence::new(RecurrenceKind::Weekly, None, &[1]).unwrap());
        assert_eq!(routine.due_days(thursday), [monday]);

        routine.set_recurrence(Recurrence::new(RecurrenceKind::Daily, None, &[]).unwrap());
        routine.changed_on(thursday);

        assert!(routine.due_days(thursday).is_empty());
        assert_eq!(routine.due_days(friday), [friday]);
    }

    #[test]
    fn a_removed_routine_is_never_due() {
        let mut routine = routine(&[]);
        routine.remove(Utc::now());

        assert!(routine.due_days(october(18)).is_empty());
    }
}
