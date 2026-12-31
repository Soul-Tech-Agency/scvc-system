use std::collections::{HashMap, HashSet};

use axum::Json;
use axum::extract::State;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::StaffState;
use super::absence::AbsenceData;
use super::employee::EmploymentKindData;
use super::time_punch::AdjustmentKindData;
use crate::application::usecases::time_sheet::TimeSheetView;
use crate::application::usecases::time_sheet::close::{
    CloseTimeSheetRequest, LongNight, ROLES_TO_CHECK_REFUSE,
};
use crate::application::usecases::time_sheet::day::{
    DayEmployee, DayToCheck, GetTimeSheetDayRequest, TimeSheetDay,
};
use crate::application::usecases::time_sheet::get::GetTimeSheetRequest;
use crate::application::usecases::time_sheet::get_own::GetOwnTimeSheetRequest;
use crate::application::usecases::time_sheet::notices::TimeSheetNotices;
use crate::application::usecases::time_sheet::reopen::ReopenTimeSheetRequest;
use crate::enterprise::entities::time_sheet_closing::TimeSheetClosing;
use crate::enterprise::value_objects::pairing::{Pair, PunchMark};
use crate::enterprise::value_objects::time_sheet::{DaySituation, SheetDay, SheetTotals};

#[derive(Debug, Serialize, ToSchema)]
pub struct PunchMarkData {
    punch_id: Uuid,
    at: DateTime<Utc>,
    adjusted: bool,
    /// Its role was picked by the employee against the suggestion, and nobody checked it yet
    to_check: bool,
}

impl PunchMarkData {
    fn new(mark: PunchMark, adjusted: &HashSet<Uuid>) -> Self {
        Self {
            punch_id: mark.punch_id,
            at: mark.at,
            adjusted: adjusted.contains(&mark.punch_id),
            to_check: mark.to_check,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PairData {
    entrada: PunchMarkData,
    #[schema(required = true)]
    saida: Option<PunchMarkData>,
    minutes: i64,
    long: bool,
    in_progress: bool,
    incomplete: bool,
    /// A Saída the employee picked with no Entrada to close: it is in `entrada`, and counts nothing
    without_entrada: bool,
}

impl PairData {
    fn new(pair: &Pair, adjusted: &HashSet<Uuid>) -> Self {
        Self {
            entrada: PunchMarkData::new(pair.entrada(), adjusted),
            saida: pair
                .saida()
                .map(|saida| PunchMarkData::new(saida, adjusted)),
            minutes: pair.minutes(),
            long: pair.long(),
            in_progress: pair.in_progress(),
            incomplete: pair.incomplete(),
            without_entrada: pair.without_entrada(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DisregardedPunchData {
    punch_id: Uuid,
    at: DateTime<Utc>,
}

fn pairs(day: &SheetDay, adjusted: &HashSet<Uuid>) -> Vec<PairData> {
    day.pairs()
        .iter()
        .map(|pair| PairData::new(pair, adjusted))
        .collect()
}

fn disregarded(day: &SheetDay) -> Vec<DisregardedPunchData> {
    day.disregarded()
        .iter()
        .map(|mark| DisregardedPunchData {
            punch_id: mark.punch_id,
            at: mark.at,
        })
        .collect()
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SheetDayData {
    date: NaiveDate,
    pairs: Vec<PairData>,
    disregarded: Vec<DisregardedPunchData>,
    minutes: i64,
    incomplete: bool,
    /// `null` when nothing is compared: not registered, no schedule in force, or out of his employment
    #[schema(required = true)]
    expected_minutes: Option<i64>,
    /// `minutes` less `expected_minutes`; `null` too while the day isn't over: today, a coming day, or an Entrada in progress
    #[schema(required = true)]
    difference_minutes: Option<i64>,
    /// `missing`: hours expected and no punch, on a day already over; an absence comes before a holiday, but `justified_absence` and `absence` skip a day that expects 0
    #[schema(required = true)]
    situation: Option<DaySituationData>,
    /// The absence that covers the day, one of `absences`
    #[schema(required = true)]
    absence_id: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DaySituationData {
    Holiday,
    DayOff,
    Vacation,
    JustifiedAbsence,
    Absence,
    Missing,
}

impl From<DaySituation> for DaySituationData {
    fn from(situation: DaySituation) -> Self {
        match situation {
            DaySituation::Holiday => Self::Holiday,
            DaySituation::DayOff => Self::DayOff,
            DaySituation::Vacation => Self::Vacation,
            DaySituation::JustifiedAbsence => Self::JustifiedAbsence,
            DaySituation::Absence => Self::Absence,
            DaySituation::Missing => Self::Missing,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SheetHoursData {
    /// The first day with expected hours
    from: NaiveDate,
    expected_minutes: i64,
    /// Of the days with expected hours only
    worked_minutes: i64,
    difference_minutes: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SituationDaysData {
    situation: DaySituationData,
    days: usize,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SheetTotalsData {
    /// The last day counted: the month's last, or the last one already over
    until: NaiveDate,
    /// `null` when no day until then has expected hours
    #[schema(required = true)]
    hours: Option<SheetHoursData>,
    /// How many days of each situation until then, without the ones with none
    situations: Vec<SituationDaysData>,
}

impl SheetTotalsData {
    fn new(totals: SheetTotals) -> Self {
        Self {
            until: totals.until,
            hours: totals.hours.map(|hours| SheetHoursData {
                from: hours.from,
                expected_minutes: hours.expected_minutes,
                worked_minutes: hours.worked_minutes,
                difference_minutes: hours.worked_minutes - hours.expected_minutes,
            }),
            situations: totals
                .situations
                .into_iter()
                .map(|(situation, days)| SituationDaysData {
                    situation: situation.into(),
                    days,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ClosingData {
    id: Uuid,
    employee_id: Uuid,
    #[schema(example = "2026-10")]
    month: String,
    signed_on: NaiveDate,
    closed_by: Uuid,
    #[schema(required = true, example = "Ana Souza")]
    closed_by_name: Option<String>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    reopened_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    reopened_by: Option<Uuid>,
    #[schema(required = true)]
    reopened_by_name: Option<String>,
    #[schema(required = true)]
    reopen_reason: Option<String>,
}

impl ClosingData {
    fn new(closing: &TimeSheetClosing, names: &HashMap<Uuid, String>) -> Self {
        let reopening = closing.reopening();
        Self {
            id: closing.id(),
            employee_id: closing.employee_id(),
            month: closing.month().label(),
            signed_on: closing.signed_on(),
            closed_by: closing.closed_by(),
            closed_by_name: names.get(&closing.closed_by()).cloned(),
            created_at: closing.created_at(),
            reopened_at: reopening.map(|reopening| reopening.at),
            reopened_by: reopening.map(|reopening| reopening.by),
            reopened_by_name: reopening.and_then(|reopening| names.get(&reopening.by).cloned()),
            reopen_reason: reopening.map(|reopening| reopening.reason.clone()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ClosingBody {
    data: ClosingData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ServerMeta {
    server_time: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OwnSheetMeta {
    server_time: DateTime<Utc>,
    /// The employee's latest punch not disregarded, whatever its day; sent back as `last_punch_id` when he punches
    #[schema(required = true)]
    last_punch_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OwnTimeSheetBody {
    data: TimeSheetData,
    meta: OwnSheetMeta,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimeSheetData {
    employee_id: Uuid,
    #[schema(example = "2026-10")]
    month: String,
    #[schema(required = true)]
    company_name: Option<String>,
    #[schema(required = true)]
    company_document: Option<String>,
    #[schema(required = true, example = "José da Silva")]
    employee_name: Option<String>,
    #[schema(required = true)]
    employee_document: Option<String>,
    employee_kind: EmploymentKindData,
    job_title: String,
    admitted_on: NaiveDate,
    days: Vec<SheetDayData>,
    total_minutes: i64,
    days_with_punches: usize,
    /// Whether a picked role nobody checked refuses the closing; `false`: it only asks for `confirm_roles_to_check`.
    roles_to_check_refuse: bool,
    #[schema(required = true)]
    closing: Option<ClosingData>,
    /// Those with a day in the month, by first day
    absences: Vec<AbsenceData>,
    /// Up to the last day already over; `null` without expected hours and absences, and before the month's first day is over
    #[schema(required = true)]
    totals: Option<SheetTotalsData>,
}

impl TimeSheetData {
    fn new(view: &TimeSheetView) -> Self {
        Self {
            employee_id: view.employee.id(),
            month: view.sheet.month().label(),
            company_name: view.header.company_name.clone(),
            company_document: view.header.company_document.clone(),
            employee_name: view.header.employee_name.clone(),
            employee_document: view.header.employee_document.clone(),
            employee_kind: view.employee.kind().into(),
            job_title: view.employee.job_title().to_string(),
            admitted_on: view.employee.admitted_on(),
            days: view
                .sheet
                .days()
                .iter()
                .map(|day| SheetDayData {
                    date: day.date(),
                    pairs: pairs(day, &view.adjusted),
                    disregarded: disregarded(day),
                    minutes: day.minutes(),
                    incomplete: day.incomplete(),
                    expected_minutes: day.expected_minutes(),
                    difference_minutes: day.difference_minutes(),
                    situation: day.situation().map(Into::into),
                    absence_id: day.absence_id(),
                })
                .collect(),
            total_minutes: view.sheet.total_minutes(),
            days_with_punches: view.sheet.days_worked(),
            roles_to_check_refuse: ROLES_TO_CHECK_REFUSE,
            closing: view
                .closing
                .as_ref()
                .map(|closing| ClosingData::new(closing, &view.names)),
            absences: view.absences.iter().map(AbsenceData::new).collect(),
            totals: view.sheet.totals().map(SheetTotalsData::new),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimeSheetBody {
    data: TimeSheetData,
    meta: ServerMeta,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CheckReasonData {
    LongPair,
    Incomplete,
    ChosenRole,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DayEmployeeData {
    employee_id: Uuid,
    #[schema(required = true, example = "José da Silva")]
    employee_name: Option<String>,
    kind: EmploymentKindData,
    pairs: Vec<PairData>,
    disregarded: Vec<DisregardedPunchData>,
    minutes: i64,
    /// As in his sheet
    #[schema(required = true)]
    situation: Option<DaySituationData>,
}

impl DayEmployeeData {
    fn new(listed: &DayEmployee, adjusted: &HashSet<Uuid>) -> Self {
        Self {
            employee_id: listed.employee.id(),
            employee_name: listed.name.clone(),
            kind: listed.employee.kind().into(),
            pairs: pairs(&listed.day, adjusted),
            disregarded: disregarded(&listed.day),
            minutes: listed.day.minutes(),
            situation: listed.day.situation().map(Into::into),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DayToCheckData {
    employee_id: Uuid,
    #[schema(required = true)]
    employee_name: Option<String>,
    date: NaiveDate,
    reasons: Vec<CheckReasonData>,
}

impl DayToCheckData {
    fn new(check: &DayToCheck) -> Self {
        let reasons = [
            check.long_pair.then_some(CheckReasonData::LongPair),
            check.incomplete.then_some(CheckReasonData::Incomplete),
            check.chosen_role.then_some(CheckReasonData::ChosenRole),
        ];
        Self {
            employee_id: check.employee_id,
            employee_name: check.employee_name.clone(),
            date: check.date,
            reasons: reasons.into_iter().flatten().collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimeSheetDayData {
    date: NaiveDate,
    employees: Vec<DayEmployeeData>,
    days_to_check: Vec<DayToCheckData>,
}

impl TimeSheetDayData {
    fn new(view: &TimeSheetDay) -> Self {
        Self {
            date: view.date,
            employees: view
                .employees
                .iter()
                .map(|listed| DayEmployeeData::new(listed, &view.adjusted))
                .collect(),
            days_to_check: view.to_check.iter().map(DayToCheckData::new).collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimeSheetDayBody {
    data: TimeSheetDayData,
    meta: ServerMeta,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IncompleteDayData {
    employee_id: Uuid,
    #[schema(required = true, example = "José da Silva")]
    employee_name: Option<String>,
    date: NaiveDate,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OwnAdjustmentData {
    id: Uuid,
    #[schema(required = true, example = "José da Silva")]
    user_name: Option<String>,
    kind: AdjustmentKindData,
    /// The time before; the time disregarded; `null` when the punch was added
    #[schema(required = true)]
    before: Option<DateTime<Utc>>,
    /// The time after; `null` when the punch was disregarded
    #[schema(required = true)]
    after: Option<DateTime<Utc>>,
    reason: String,
    adjusted_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OwnClosingData {
    id: Uuid,
    #[schema(required = true, example = "José da Silva")]
    user_name: Option<String>,
    #[schema(example = "2026-10")]
    month: String,
    closed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExpectedChangeSubjectData {
    Schedule,
    Absence,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OwnExpectedChangeData {
    #[schema(required = true, example = "José da Silva")]
    user_name: Option<String>,
    subject: ExpectedChangeSubjectData,
    /// `false`: registered, or corrected
    removed: bool,
    starts_on: NaiveDate,
    /// `null` for a schedule
    #[schema(required = true)]
    ends_on: Option<NaiveDate>,
    changed_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimeSheetNoticesData {
    incomplete: Vec<IncompleteDayData>,
    own_adjustments: Vec<OwnAdjustmentData>,
    own_closings: Vec<OwnClosingData>,
    /// Without the kind of an absence
    own_expected_changes: Vec<OwnExpectedChangeData>,
}

impl TimeSheetNoticesData {
    fn new(notices: &TimeSheetNotices) -> Self {
        let name = |user: Uuid| notices.names.get(&user).cloned();
        Self {
            incomplete: notices
                .incomplete
                .iter()
                .map(|day| IncompleteDayData {
                    employee_id: day.employee_id,
                    employee_name: day.employee_name.clone(),
                    date: day.date,
                })
                .collect(),
            own_adjustments: notices
                .own_adjustments
                .iter()
                .map(|own| {
                    let adjustment = &own.adjustment;
                    let disregarded = adjustment.after().is_none();
                    OwnAdjustmentData {
                        id: adjustment.id(),
                        user_name: name(adjustment.adjusted_by()),
                        kind: adjustment.kind().into(),
                        before: adjustment
                            .before()
                            .or_else(|| disregarded.then_some(own.punched_at)),
                        after: adjustment.after(),
                        reason: adjustment.reason().to_string(),
                        adjusted_at: adjustment.created_at(),
                    }
                })
                .collect(),
            own_closings: notices
                .own_closings
                .iter()
                .map(|closing| OwnClosingData {
                    id: closing.id(),
                    user_name: name(closing.closed_by()),
                    month: closing.month().label(),
                    closed_at: closing.created_at(),
                })
                .collect(),
            own_expected_changes: notices
                .own_expected_changes
                .iter()
                .map(|change| OwnExpectedChangeData {
                    user_name: name(change.changed_by),
                    subject: if change.ends_on.is_some() {
                        ExpectedChangeSubjectData::Absence
                    } else {
                        ExpectedChangeSubjectData::Schedule
                    },
                    removed: change.removed,
                    starts_on: change.starts_on,
                    ends_on: change.ends_on,
                    changed_at: change.changed_at,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimeSheetNoticesBody {
    data: TimeSheetNoticesData,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TimeSheetDayQuery {
    #[param(example = "2026-10-16")]
    date: Option<NaiveDate>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CloseTimeSheetBody {
    #[schema(example = "2026-11-03")]
    signed_on: Option<NaiveDate>,
    /// `true` once the caller checked the pairs over 12 hours that end on their own day
    confirm_long_days: Option<bool>,
    /// `true` to close with roles the employee picked still to check
    confirm_roles_to_check: Option<bool>,
    /// One reason for each pair over 12 hours that crosses midnight
    long_nights: Option<Vec<LongNightBody>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LongNightBody {
    /// The pair's Entrada
    punch_id: Uuid,
    #[schema(example = "Colheita até de manhã")]
    reason: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReopenTimeSheetBody {
    #[schema(example = "Faltou a saída do dia 16")]
    reason: Option<String>,
}

#[utoipa::path(
    get,
    path = "/employees/{id}/time-sheets/{month}",
    operation_id = "staff_time_sheet_get",
    tag = "staff",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The employee's id"),
        ("month" = String, Path, description = "The month, `yyyy-mm`", example = "2026-10"),
    ),
    responses(
        (status = 200, description = "The employee's monthly sheet: the header, one line per day with its pairs (each on the Brasília day of its Entrada) and disregarded punches, the totals, and the closing; with a schedule or an absence, also the hours expected of a registered employee, their difference, and the situation of each day (an integration key gets the hours alone: `absences` and `situations` empty, `situation` and `absence_id` `null`); a punch recorded after the closing of its open Entrada's month starts a new pair; `employee_document` and `company_document` are `null` unless the caller is the employee himself, an owner, or a member with `employee:read`; `meta.server_time` tells whether the month has ended", body = TimeSheetBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `time_punch:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company, or removed; also to an employee without `time_punch:read` (`not_found`)", body = ErrorBody),
        (status = 422, description = "A month not in `yyyy-mm` (`invalid`, with `field` `month`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath((employee_id, month)): ApiPath<(Uuid, String)>,
) -> Result<Json<TimeSheetBody>, UseCaseError> {
    let response = usecases
        .get_time_sheet
        .handle(&actor, GetTimeSheetRequest { employee_id, month })
        .await?;
    Ok(Json(TimeSheetBody {
        data: TimeSheetData::new(&response.data),
        meta: ServerMeta {
            server_time: response.server_time,
        },
    }))
}

#[utoipa::path(
    get,
    path = "/employees/me/time-sheets/{month}",
    operation_id = "staff_time_sheet_get_own",
    tag = "staff",
    security(("session" = [])),
    params(("month" = String, Path, description = "The month, `yyyy-mm`", example = "2026-10")),
    responses(
        (status = 200, description = "The caller's own monthly sheet, as `GET /employees/{id}/time-sheets/{month}`; no permission needed; `meta.last_punch_id` is his latest punch not disregarded, whatever its day, or `null`", body = OwnTimeSheetBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 422, description = "The caller isn't a current employee of the company (`not_an_employee`), or a month not in `yyyy-mm` (`invalid`, with `field` `month`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get_own(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(month): ApiPath<String>,
) -> Result<Json<OwnTimeSheetBody>, UseCaseError> {
    let response = usecases
        .get_own_time_sheet
        .handle(&actor, GetOwnTimeSheetRequest { month })
        .await?;
    Ok(Json(OwnTimeSheetBody {
        data: TimeSheetData::new(&response.data),
        meta: OwnSheetMeta {
            server_time: response.server_time,
            last_punch_id: response.last_punch_id,
        },
    }))
}

#[utoipa::path(
    get,
    path = "/time-sheets/day",
    operation_id = "staff_time_sheet_day",
    tag = "staff",
    security(("session" = []), ("integration_key" = [])),
    params(TimeSheetDayQuery),
    responses(
        (status = 200, description = "The manager's day (Brasília's today when `date` is absent): each employee current on it, by name, with the day's pairs, minutes and situation (`null` to an integration key; who punched always; without a punch, by `expected_to_punch`, or only registered employees when it is `null`), and the days to check, newest first: of the last 30 days, in months not closed, with a pair over 12 hours or incomplete, and of any date with a picked role not checked; not paginated", body = TimeSheetDayBody),
        (status = 400, description = "Malformed date (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `time_punch:read` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn day(
    State(usecases): StaffState,
    actor: Actor,
    ApiQuery(query): ApiQuery<TimeSheetDayQuery>,
) -> Result<Json<TimeSheetDayBody>, UseCaseError> {
    let response = usecases
        .get_time_sheet_day
        .handle(&actor, GetTimeSheetDayRequest { date: query.date })
        .await?;
    Ok(Json(TimeSheetDayBody {
        data: TimeSheetDayData::new(&response.data),
        meta: ServerMeta {
            server_time: response.server_time,
        },
    }))
}

#[utoipa::path(
    get,
    path = "/time-sheets/notices",
    operation_id = "staff_time_sheet_notices",
    tag = "staff",
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 200, description = "What the bell tells who edits the Ponto: the incomplete days of the last 30 days in months not closed (an Entrada open for more than 24 hours), one per employee and day; and the adjustments, the month closings, and the changes of schedule and absences that someone made for himself in the last 7 days, newest first, at most 100 of each, without the caller's own, and none of schedule or absences to an integration key; not paginated", body = TimeSheetNoticesBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `time_punch:update` or `time_punch:read` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn notices(
    State(usecases): StaffState,
    actor: Actor,
) -> Result<Json<TimeSheetNoticesBody>, UseCaseError> {
    let response = usecases.list_time_sheet_notices.handle(&actor).await?;
    Ok(Json(TimeSheetNoticesBody {
        data: TimeSheetNoticesData::new(&response.data),
    }))
}

#[utoipa::path(
    post,
    path = "/employees/{id}/time-sheets/{month}/close",
    operation_id = "staff_time_sheet_close",
    tag = "staff",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The employee's id"),
        ("month" = String, Path, description = "The month, `yyyy-mm`", example = "2026-10"),
    ),
    request_body = CloseTimeSheetBody,
    responses(
        (status = 200, description = "The closing: the month's punches no longer change until it is reopened", body = ClosingBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `time_punch:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company, or removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The month is already closed (`month_already_closed`), or it was closed, or his record, a punch, a schedule or an absence changed, at the same time (`conflict`); close again", body = ErrorBody),
        (status = 422, description = "The month hasn't ended (`month_not_ended`), an Entrada has no Saída (`month_incomplete`, its message lists the days), a pair over 12 hours is not confirmed (`long_nights_unconfirmed`, `long_days_unconfirmed`), a role the employee picked is still to check, confirmed or not (`roles_to_check_unconfirmed`, its message has the count), or invalid data (`invalid`, with `field`: `month`, `signed_on`, `reason`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn close(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath((employee_id, month)): ApiPath<(Uuid, String)>,
    ApiJson(body): ApiJson<CloseTimeSheetBody>,
) -> Result<Json<ClosingBody>, UseCaseError> {
    let response = usecases
        .close_time_sheet
        .handle(
            &actor,
            CloseTimeSheetRequest {
                employee_id,
                month,
                signed_on: body.signed_on,
                confirm_long_days: body.confirm_long_days.unwrap_or(false),
                confirm_roles_to_check: body.confirm_roles_to_check.unwrap_or(false),
                long_nights: body
                    .long_nights
                    .unwrap_or_default()
                    .into_iter()
                    .map(|night| LongNight {
                        punch_id: night.punch_id,
                        reason: night.reason,
                    })
                    .collect(),
            },
        )
        .await?;
    Ok(Json(ClosingBody {
        data: ClosingData::new(&response.data, &response.names),
    }))
}

#[utoipa::path(
    post,
    path = "/employees/{id}/time-sheets/{month}/reopen",
    operation_id = "staff_time_sheet_reopen",
    tag = "staff",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The employee's id"),
        ("month" = String, Path, description = "The month, `yyyy-mm`", example = "2026-10"),
    ),
    request_body = ReopenTimeSheetBody,
    responses(
        (status = 200, description = "The closing, reopened with who, when, and why; the month can be adjusted and closed again", body = ClosingBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company, or the month isn't closed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The month was reopened at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`: `month`, `reason`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reopen(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath((employee_id, month)): ApiPath<(Uuid, String)>,
    ApiJson(body): ApiJson<ReopenTimeSheetBody>,
) -> Result<Json<ClosingBody>, UseCaseError> {
    let response = usecases
        .reopen_time_sheet
        .handle(
            &actor,
            ReopenTimeSheetRequest {
                employee_id,
                month,
                reason: body.reason,
            },
        )
        .await?;
    Ok(Json(ClosingBody {
        data: ClosingData::new(&response.data, &response.names),
    }))
}
