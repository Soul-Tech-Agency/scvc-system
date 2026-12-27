use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::people::PeopleRules;
use crate::enterprise::value_objects::person_ref::{Me, PersonRef};
use crate::enterprise::value_objects::priority::Priority;
use crate::enterprise::value_objects::task_origin::TaskOrigin;
use crate::enterprise::value_objects::task_situation::{Reading, TaskSituation};
use crate::enterprise::value_objects::task_status::TaskStatus;
use crate::enterprise::value_objects::text::{
    CANCEL_REASON, DESCRIPTION, NOTES, TASK_TITLE, TextRules,
};

pub const FUTURE_CONCLUSION: &str = "A data de conclusão não pode ser no futuro.";
pub const TASK_CONCLUDED: &str =
    "Uma tarefa concluída não pode ser cancelada. Reabra a tarefa antes.";
pub const SECTOR_OUTSIDE_AREA: &str = "Escolha um setor ativo desta área.";
const CANCELED_NOT_CONCLUDED: &str =
    "Uma tarefa cancelada não pode ser concluída. Reabra a tarefa antes.";
const CONCLUDED_ON_ONLY_WHEN_DONE: &str = "Informe a data de conclusão só ao concluir a tarefa.";
const REASON_ONLY_WHEN_CANCELED: &str = "Informe o motivo só ao cancelar a tarefa.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    id: Uuid,
    company_id: Uuid,
    number: i64,
    title: String,
    description: Option<String>,
    notes: Option<String>,
    area_id: Option<Uuid>,
    sector_id: Option<Uuid>,
    requester_id: Uuid,
    responsibles: Vec<PersonRef>,
    priority: Priority,
    deadline: Option<NaiveDate>,
    status: TaskStatus,
    concluded_on: Option<NaiveDate>,
    cancel_reason: Option<String>,
    origin: TaskOrigin,
    version: i64,
    created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnnumberedTask(Task);

impl UnnumberedTask {
    pub fn id(&self) -> Uuid {
        self.0.id
    }

    pub fn company_id(&self) -> Uuid {
        self.0.company_id
    }

    #[cfg(test)]
    pub fn origin(&self) -> TaskOrigin {
        self.0.origin
    }

    pub fn responsibles(&self) -> &[PersonRef] {
        &self.0.responsibles
    }

    pub fn numbered(self, number: i64) -> Task {
        Task { number, ..self.0 }
    }
}

pub struct NewTask<'a> {
    pub company_id: Uuid,
    pub title: &'a TextRules,
    pub title_text: &'a str,
    pub description: Option<&'a str>,
    pub notes: Option<&'a str>,
    pub area_id: Option<Uuid>,
    pub sector_id: Option<Uuid>,
    pub requester_id: Uuid,
    pub rules: &'a PeopleRules,
    pub responsibles: &'a [PersonRef],
    pub priority: Priority,
    pub deadline: Option<NaiveDate>,
    pub origin: TaskOrigin,
}

pub struct TaskRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub number: i64,
    pub title: String,
    pub description: Option<String>,
    pub notes: Option<String>,
    pub area_id: Option<Uuid>,
    pub sector_id: Option<Uuid>,
    pub requester_id: Uuid,
    pub responsibles: Vec<PersonRef>,
    pub priority: Priority,
    pub deadline: Option<NaiveDate>,
    pub status: TaskStatus,
    pub concluded_on: Option<NaiveDate>,
    pub cancel_reason: Option<String>,
    pub origin: TaskOrigin,
    pub version: i64,
    pub created_at: DateTime<Utc>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn check_place(area_id: Option<Uuid>, sector_id: Option<Uuid>) -> Result<(), DomainError> {
    if area_id.is_none() && sector_id.is_some() {
        return Err(invalid("sector_id", SECTOR_OUTSIDE_AREA));
    }
    Ok(())
}

fn corrupt(message: &str) -> DomainError {
    invalid("status", message)
}

impl UnnumberedTask {
    pub fn new(new: NewTask<'_>) -> Result<Self, DomainError> {
        check_place(new.area_id, new.sector_id)?;
        Ok(Self(Task {
            id: Uuid::now_v7(),
            company_id: new.company_id,
            number: 0,
            title: new.title.required(new.title_text)?,
            description: DESCRIPTION.optional(new.description)?,
            notes: NOTES.optional(new.notes)?,
            area_id: new.area_id,
            sector_id: new.sector_id,
            requester_id: new.requester_id,
            responsibles: new.rules.check(new.responsibles)?,
            priority: new.priority,
            deadline: new.deadline,
            status: TaskStatus::ToDo,
            concluded_on: None,
            cancel_reason: None,
            origin: new.origin,
            version: 0,
            created_at: Utc::now(),
        }))
    }
}

impl Task {
    pub fn restore(record: TaskRecord) -> Result<Self, DomainError> {
        if (record.status == TaskStatus::Done) != record.concluded_on.is_some() {
            return Err(corrupt("Data de conclusão incoerente com o status."));
        }
        if (record.status == TaskStatus::Canceled) != record.cancel_reason.is_some() {
            return Err(corrupt("Motivo do cancelamento incoerente com o status."));
        }
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            number: record.number,
            title: record.title,
            description: record.description,
            notes: record.notes,
            area_id: record.area_id,
            sector_id: record.sector_id,
            requester_id: record.requester_id,
            responsibles: record.responsibles,
            priority: record.priority,
            deadline: record.deadline,
            status: record.status,
            concluded_on: record.concluded_on,
            cancel_reason: record.cancel_reason,
            origin: record.origin,
            version: record.version,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn number(&self) -> i64 {
        self.number
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    pub fn notes(&self) -> Option<&str> {
        self.notes.as_deref()
    }

    pub fn area_id(&self) -> Option<Uuid> {
        self.area_id
    }

    pub fn sector_id(&self) -> Option<Uuid> {
        self.sector_id
    }

    pub fn requester_id(&self) -> Uuid {
        self.requester_id
    }

    pub fn responsibles(&self) -> &[PersonRef] {
        &self.responsibles
    }

    pub fn priority(&self) -> Priority {
        self.priority
    }

    pub fn deadline(&self) -> Option<NaiveDate> {
        self.deadline
    }

    pub fn status(&self) -> TaskStatus {
        self.status
    }

    pub fn concluded_on(&self) -> Option<NaiveDate> {
        self.concluded_on
    }

    pub fn cancel_reason(&self) -> Option<&str> {
        self.cancel_reason.as_deref()
    }

    pub fn origin(&self) -> TaskOrigin {
        self.origin
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    #[cfg(test)]
    pub fn bump_version(&mut self) {
        self.version += 1;
    }

    #[cfg(test)]
    pub fn responsible_ids(&self) -> Vec<Uuid> {
        self.responsibles
            .iter()
            .filter_map(|person| person.user_id())
            .collect()
    }

    pub fn is_responsible(&self, me: &Me) -> bool {
        self.responsibles.iter().any(|person| me.is(*person))
    }

    pub fn reading(&self, today: NaiveDate) -> Option<Reading> {
        TaskSituation::read(self.status, self.deadline, self.concluded_on, today)
    }

    pub fn set_title(&mut self, title: &str) -> Result<(), DomainError> {
        self.title = TASK_TITLE.required(title)?;
        Ok(())
    }

    pub fn set_description(&mut self, description: Option<&str>) -> Result<(), DomainError> {
        self.description = DESCRIPTION.optional(description)?;
        Ok(())
    }

    pub fn set_notes(&mut self, notes: Option<&str>) -> Result<(), DomainError> {
        self.notes = NOTES.optional(notes)?;
        Ok(())
    }

    pub fn place(
        &mut self,
        area_id: Option<Uuid>,
        sector_id: Option<Uuid>,
    ) -> Result<(), DomainError> {
        check_place(area_id, sector_id)?;
        self.area_id = area_id;
        self.sector_id = sector_id;
        Ok(())
    }

    pub fn set_requester(&mut self, requester_id: Uuid) {
        self.requester_id = requester_id;
    }

    pub fn set_responsibles(
        &mut self,
        rules: &PeopleRules,
        responsibles: &[PersonRef],
    ) -> Result<(), DomainError> {
        self.responsibles = rules.check(responsibles)?;
        Ok(())
    }

    pub fn set_priority(&mut self, priority: Priority) {
        self.priority = priority;
    }

    pub fn set_deadline(&mut self, deadline: Option<NaiveDate>) {
        self.deadline = deadline;
    }

    pub fn needs_manager_for(&self, target: TaskStatus) -> bool {
        target != self.status && (!self.status.is_open() || target == TaskStatus::Canceled)
    }

    pub fn change_status(
        &mut self,
        target: TaskStatus,
        concluded_on: Option<NaiveDate>,
        reason: Option<&str>,
        today: NaiveDate,
    ) -> Result<bool, DomainError> {
        if concluded_on.is_some() && target != TaskStatus::Done {
            return Err(invalid("concluded_on", CONCLUDED_ON_ONLY_WHEN_DONE));
        }
        if reason.is_some() && target != TaskStatus::Canceled {
            return Err(invalid("reason", REASON_ONLY_WHEN_CANCELED));
        }
        if target == self.status {
            return Ok(false);
        }
        match (self.status, target) {
            (TaskStatus::Done, TaskStatus::Canceled) => {
                return Err(DomainError::Rule {
                    code: "task_concluded",
                    message: TASK_CONCLUDED.to_string(),
                });
            }
            (TaskStatus::Canceled, TaskStatus::Done) => {
                return Err(invalid("status", CANCELED_NOT_CONCLUDED));
            }
            (_, TaskStatus::Done) => {
                let date = concluded_on.unwrap_or(today);
                if date > today {
                    return Err(invalid("concluded_on", FUTURE_CONCLUSION));
                }
                self.concluded_on = Some(date);
                self.cancel_reason = None;
            }
            (_, TaskStatus::Canceled) => {
                self.cancel_reason = Some(CANCEL_REASON.required(reason.unwrap_or_default())?);
                self.concluded_on = None;
            }
            (_, TaskStatus::ToDo | TaskStatus::InProgress) => {
                self.concluded_on = None;
                self.cancel_reason = None;
            }
        }
        self.status = target;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::people::RESPONSIBLES;

    fn day(value: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, value).unwrap()
    }

    fn members(ids: &[Uuid]) -> Vec<PersonRef> {
        ids.iter().copied().map(PersonRef::Member).collect()
    }

    fn me(user_id: Uuid) -> Me {
        Me {
            user_id,
            partner_id: None,
        }
    }

    fn task(responsibles: &[Uuid]) -> Task {
        UnnumberedTask::new(NewTask {
            company_id: Uuid::now_v7(),
            title: &TASK_TITLE,
            title_text: " Trocar lâmpada da moega ",
            description: Some("  "),
            notes: Some("Ligar antes"),
            area_id: Some(Uuid::now_v7()),
            sector_id: None,
            requester_id: Uuid::now_v7(),
            rules: &RESPONSIBLES,
            responsibles: &members(responsibles),
            priority: Priority::High,
            deadline: Some(day(20)),
            origin: TaskOrigin::Manual,
        })
        .unwrap()
        .numbered(1)
    }

    #[test]
    fn a_new_task_gets_its_number_only_when_numbered() {
        let unnumbered = UnnumberedTask::new(NewTask {
            company_id: Uuid::now_v7(),
            title: &TASK_TITLE,
            title_text: "Varrer",
            description: None,
            notes: None,
            area_id: Some(Uuid::now_v7()),
            sector_id: None,
            requester_id: Uuid::now_v7(),
            rules: &RESPONSIBLES,
            responsibles: &[PersonRef::Member(Uuid::now_v7())],
            priority: Priority::Low,
            deadline: None,
            origin: TaskOrigin::Manual,
        })
        .unwrap();
        let id = unnumbered.id();

        let task = unnumbered.numbered(7);

        assert_eq!((task.id(), task.number(), task.version()), (id, 7, 0));
    }

    fn invalid_field(result: Result<bool, DomainError>) -> (&'static str, String) {
        match result {
            Err(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn a_new_task_is_to_do_with_its_texts_trimmed() {
        let joao = Uuid::now_v7();

        let task = task(&[joao]);

        assert_eq!(task.status(), TaskStatus::ToDo);
        assert_eq!(task.title(), "Trocar lâmpada da moega");
        assert_eq!(task.description(), None);
        assert_eq!(task.notes(), Some("Ligar antes"));
        assert!(task.is_responsible(&me(joao)));
        assert!(!task.is_responsible(&me(Uuid::now_v7())));
    }

    #[test]
    fn a_task_may_have_no_area_but_then_no_sector_either() {
        let mut task = task(&[Uuid::now_v7()]);
        let (area, sector) = (Uuid::now_v7(), Uuid::now_v7());

        task.place(Some(area), Some(sector)).unwrap();
        let refused = task.place(None, Some(sector));

        assert_eq!(
            refused,
            Err(DomainError::Invalid {
                field: "sector_id",
                message: "Escolha um setor ativo desta área.".to_string(),
            })
        );
        assert_eq!(
            (task.area_id(), task.sector_id()),
            (Some(area), Some(sector))
        );
        task.place(None, None).unwrap();
        assert_eq!((task.area_id(), task.sector_id()), (None, None));
    }

    #[test]
    fn a_new_task_needs_a_title_and_a_responsible() {
        let mut new = NewTask {
            company_id: Uuid::now_v7(),
            title: &TASK_TITLE,
            title_text: "",
            description: None,
            notes: None,
            area_id: Some(Uuid::now_v7()),
            sector_id: None,
            requester_id: Uuid::now_v7(),
            rules: &RESPONSIBLES,
            responsibles: &[],
            priority: Priority::Medium,
            deadline: None,
            origin: TaskOrigin::Manual,
        };
        assert!(matches!(
            UnnumberedTask::new(NewTask { ..new }),
            Err(DomainError::Invalid { field: "title", message }) if message == "Informe a tarefa."
        ));
        new = NewTask {
            title_text: "Varrer",
            ..new
        };
        assert!(matches!(
            UnnumberedTask::new(new),
            Err(DomainError::Invalid {
                field: "responsibles",
                ..
            })
        ));
    }

    fn new_with<'a>(
        title_text: &'a str,
        description: Option<&'a str>,
        notes: Option<&'a str>,
        responsible_ids: &'a [Uuid],
    ) -> Result<Task, DomainError> {
        let responsibles = members(responsible_ids);
        UnnumberedTask::new(NewTask {
            company_id: Uuid::now_v7(),
            title: &TASK_TITLE,
            title_text,
            description,
            notes,
            area_id: Some(Uuid::now_v7()),
            sector_id: None,
            requester_id: Uuid::now_v7(),
            rules: &RESPONSIBLES,
            responsibles: &responsibles,
            priority: Priority::Medium,
            deadline: None,
            origin: TaskOrigin::Manual,
        })
        .map(|task| task.numbered(1))
    }

    #[test]
    fn the_texts_obey_the_technical_limits_and_name_their_field() {
        let joao = [Uuid::now_v7()];
        let long_title = "t".repeat(201);
        let long_free = "d".repeat(2_001);

        assert!(matches!(
            new_with(&long_title, None, None, &joao),
            Err(DomainError::Invalid { field: "title", .. })
        ));
        assert!(matches!(
            new_with("Varrer", Some(&long_free), None, &joao),
            Err(DomainError::Invalid {
                field: "description",
                ..
            })
        ));
        assert!(matches!(
            new_with("Varrer", None, Some(&long_free), &joao),
            Err(DomainError::Invalid { field: "notes", .. })
        ));
        assert!(matches!(
            new_with("Var\nrer", None, None, &joao),
            Err(DomainError::Invalid { field: "title", .. })
        ));
        assert!(new_with("Varrer", Some("Linha 1\nLinha 2"), None, &joao).is_ok());
    }

    #[test]
    fn eleven_responsibles_are_refused_and_repeats_collapse_before_the_count() {
        let eleven: Vec<Uuid> = (0..11).map(|_| Uuid::now_v7()).collect();
        let mut ten_with_a_repeat = eleven[..10].to_vec();
        ten_with_a_repeat.push(eleven[0]);

        assert!(matches!(
            new_with("Varrer", None, None, &eleven),
            Err(DomainError::Invalid {
                field: "responsibles",
                message
            }) if message == "Escolha no máximo 10 responsáveis."
        ));
        assert_eq!(
            new_with("Varrer", None, None, &ten_with_a_repeat)
                .unwrap()
                .responsibles()
                .len(),
            10
        );
    }

    #[test]
    fn an_employee_reference_makes_responsible_the_user_linked_to_his_current_record() {
        let (luiz, partner) = (Uuid::now_v7(), Uuid::now_v7());
        let mut task = task(&[Uuid::now_v7()]);
        task.set_responsibles(&RESPONSIBLES, &[PersonRef::Employee(partner)])
            .unwrap();

        assert!(task.is_responsible(&Me {
            user_id: luiz,
            partner_id: Some(partner),
        }));
        assert!(!task.is_responsible(&me(luiz)));
    }

    #[test]
    fn the_same_person_named_twice_collapses_keeping_the_first_position() {
        let (joao, partner) = (Uuid::now_v7(), Uuid::now_v7());
        let mut task = task(&[joao]);

        task.set_responsibles(
            &RESPONSIBLES,
            &[
                PersonRef::Employee(partner),
                PersonRef::Member(joao),
                PersonRef::Employee(partner),
            ],
        )
        .unwrap();

        assert_eq!(
            task.responsibles(),
            [PersonRef::Employee(partner), PersonRef::Member(joao)]
        );
    }

    #[test]
    fn concluding_without_a_date_takes_today_and_an_earlier_one_is_kept() {
        let mut today = task(&[Uuid::now_v7()]);
        let mut earlier = task(&[Uuid::now_v7()]);

        assert!(
            today
                .change_status(TaskStatus::Done, None, None, day(17))
                .unwrap()
        );
        earlier
            .change_status(TaskStatus::Done, Some(day(16)), None, day(17))
            .unwrap();

        assert_eq!(today.concluded_on(), Some(day(17)));
        assert_eq!(earlier.concluded_on(), Some(day(16)));
    }

    #[test]
    fn a_future_conclusion_date_is_invalid() {
        let mut task = task(&[Uuid::now_v7()]);

        assert_eq!(
            invalid_field(task.change_status(TaskStatus::Done, Some(day(18)), None, day(17))),
            ("concluded_on", FUTURE_CONCLUSION.to_string())
        );
        assert_eq!(task.status(), TaskStatus::ToDo);
    }

    #[test]
    fn at_22_30_in_brasilia_the_utc_day_is_a_future_conclusion_and_the_local_one_is_not() {
        use crate::enterprise::value_objects::brasilia::brasilia_date;

        let today = brasilia_date(
            chrono::DateTime::parse_from_rfc3339("2026-10-18T01:30:00Z")
                .unwrap()
                .to_utc(),
        );
        let mut utc_day = task(&[Uuid::now_v7()]);
        let mut local_day = task(&[Uuid::now_v7()]);
        let mut default_day = task(&[Uuid::now_v7()]);

        let refused = utc_day.change_status(TaskStatus::Done, Some(day(18)), None, today);
        local_day
            .change_status(TaskStatus::Done, Some(day(17)), None, today)
            .unwrap();
        default_day
            .change_status(TaskStatus::Done, None, None, today)
            .unwrap();

        assert_eq!(
            invalid_field(refused),
            ("concluded_on", FUTURE_CONCLUSION.to_string())
        );
        assert_eq!(local_day.concluded_on(), Some(day(17)));
        assert_eq!(default_day.concluded_on(), Some(day(17)));
    }

    #[test]
    fn canceling_needs_a_reason() {
        let mut task = task(&[Uuid::now_v7()]);

        assert_eq!(
            invalid_field(task.change_status(TaskStatus::Canceled, None, Some("  "), day(17))),
            ("reason", "Informe o motivo do cancelamento.".to_string())
        );
        task.change_status(
            TaskStatus::Canceled,
            None,
            Some(" Pedido em duplicidade "),
            day(17),
        )
        .unwrap();
        assert_eq!(task.cancel_reason(), Some("Pedido em duplicidade"));
        assert_eq!(task.reading(day(17)), None);
    }

    #[test]
    fn a_concluded_task_is_not_canceled_until_reopened() {
        let mut task = task(&[Uuid::now_v7()]);
        task.change_status(TaskStatus::Done, None, None, day(17))
            .unwrap();

        assert!(matches!(
            task.change_status(TaskStatus::Canceled, None, Some("Errado"), day(17)),
            Err(DomainError::Rule {
                code: "task_concluded",
                ..
            })
        ));
        task.change_status(TaskStatus::InProgress, None, None, day(17))
            .unwrap();
        assert_eq!(task.concluded_on(), None);
        assert!(
            task.change_status(TaskStatus::Canceled, None, Some("Errado"), day(17))
                .unwrap()
        );
    }

    #[test]
    fn reopening_a_canceled_task_clears_its_reason() {
        let mut task = task(&[Uuid::now_v7()]);
        task.change_status(TaskStatus::Canceled, None, Some("Não precisa"), day(17))
            .unwrap();

        assert_eq!(
            invalid_field(task.change_status(TaskStatus::Done, None, None, day(17))).0,
            "status"
        );
        task.change_status(TaskStatus::ToDo, None, None, day(17))
            .unwrap();
        assert_eq!(task.cancel_reason(), None);
        assert_eq!(task.status(), TaskStatus::ToDo);
    }

    #[test]
    fn the_same_status_changes_nothing() {
        let mut task = task(&[Uuid::now_v7()]);

        assert!(
            !task
                .change_status(TaskStatus::ToDo, None, None, day(17))
                .unwrap()
        );
    }

    #[test]
    fn a_date_or_reason_for_another_status_is_invalid_on_its_field() {
        let mut task = task(&[Uuid::now_v7()]);

        assert_eq!(
            invalid_field(task.change_status(TaskStatus::InProgress, Some(day(16)), None, day(17)))
                .0,
            "concluded_on"
        );
        assert_eq!(
            invalid_field(task.change_status(TaskStatus::Done, None, Some("Pronto"), day(17))).0,
            "reason"
        );
    }

    #[test]
    fn only_canceling_and_reopening_need_a_manager() {
        let mut task = task(&[Uuid::now_v7()]);

        assert!(!task.needs_manager_for(TaskStatus::InProgress));
        assert!(!task.needs_manager_for(TaskStatus::Done));
        assert!(task.needs_manager_for(TaskStatus::Canceled));
        task.change_status(TaskStatus::Done, None, None, day(17))
            .unwrap();
        assert!(!task.needs_manager_for(TaskStatus::Done));
        assert!(task.needs_manager_for(TaskStatus::ToDo));
        assert!(task.needs_manager_for(TaskStatus::InProgress));
    }

    #[test]
    fn restore_refuses_a_conclusion_date_without_the_done_status() {
        let task = task(&[Uuid::now_v7()]);

        assert!(
            Task::restore(TaskRecord {
                id: task.id(),
                company_id: task.company_id(),
                number: 1,
                title: task.title().to_string(),
                description: None,
                notes: None,
                area_id: task.area_id(),
                sector_id: None,
                requester_id: task.requester_id(),
                responsibles: task.responsibles().to_vec(),
                priority: Priority::Low,
                deadline: None,
                status: TaskStatus::ToDo,
                concluded_on: Some(day(16)),
                cancel_reason: None,
                origin: TaskOrigin::Manual,
                version: 0,
                created_at: task.created_at(),
            })
            .is_err()
        );
    }
}
