pub mod close;
pub mod day;
pub mod get;
pub mod get_own;
pub mod notices;
pub mod reopen;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{closed_months_of, unique};
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::absence_repository::AbsenceRepository;
use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
use crate::application::repositories::traits::work_schedule_repository::WorkScheduleRepository;
use crate::enterprise::entities::absence::Absence;
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::time_sheet_closing::TimeSheetClosing;
use crate::enterprise::value_objects::calendar::{date_of, end_of, start_of};
use crate::enterprise::value_objects::expected_hours::ExpectedHours;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::time_sheet::{SheetDay, TimeSheet};

#[derive(Clone)]
pub struct SheetSources {
    pub punches: Arc<dyn TimePunchRepository>,
    pub closings: Arc<dyn TimeSheetClosingRepository>,
    pub schedules: Arc<dyn WorkScheduleRepository>,
    pub absences: Arc<dyn AbsenceRepository>,
    pub partners: Arc<dyn PartnerDirectory>,
    pub memberships: Arc<dyn MembershipDirectory>,
    pub companies: Arc<dyn CompanyDirectory>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SheetHeader {
    pub company_name: Option<String>,
    pub company_document: Option<String>,
    pub employee_name: Option<String>,
    pub employee_document: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Documents {
    Shown,
    Hidden,
}

impl Documents {
    pub fn for_actor(actor: &Actor, employee: &Employee) -> Self {
        let himself = actor.user_id().is_some() && actor.user_id() == employee.user_id();
        if himself || actor.has("employee:read") {
            Self::Shown
        } else {
            Self::Hidden
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeSheetView {
    pub employee: Employee,
    pub sheet: TimeSheet,
    /// Those with a day in the month, by first day.
    pub absences: Vec<Absence>,
    pub header: SheetHeader,
    pub closing: Option<TimeSheetClosing>,
    pub adjusted: HashSet<Uuid>,
    pub names: HashMap<Uuid, String>,
}

impl TimeSheetView {
    fn hours_only(self) -> Self {
        Self {
            sheet: self.sheet.hours_only(),
            absences: Vec::new(),
            ..self
        }
    }
}

/// An absence may hint at someone's health: a person who reads the time clock is told of it, and an
/// integration key gets the hours alone (AC-13 of #170).
pub(crate) fn told_of_absences(actor: &Actor) -> bool {
    actor.user_id().is_some()
}

pub fn punch_ids<'a>(days: impl IntoIterator<Item = &'a SheetDay>) -> Vec<Uuid> {
    unique(days.into_iter().flat_map(|day| {
        day.pairs()
            .iter()
            .flat_map(|pair| [Some(pair.entrada()), pair.saida()])
            .flatten()
            .chain(day.disregarded().iter().copied())
            .map(|mark| mark.punch_id)
            .collect::<Vec<_>>()
    }))
}

pub(crate) async fn adjusted_punches(
    punches: &dyn TimePunchRepository,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<HashSet<Uuid>, UseCaseError> {
    if ids.is_empty() {
        return Ok(HashSet::new());
    }
    Ok(punches
        .adjustments(company_id, ids)
        .await?
        .iter()
        .filter(|adjustment| adjustment.kind().marks_adjusted())
        .map(|adjustment| adjustment.punch_id())
        .collect())
}

pub(crate) async fn closing_names(
    memberships: &dyn MembershipDirectory,
    closing: Option<&TimeSheetClosing>,
) -> Result<HashMap<Uuid, String>, UseCaseError> {
    let Some(closing) = closing else {
        return Ok(HashMap::new());
    };
    let users = unique(
        [
            Some(closing.closed_by()),
            closing.reopening().map(|reopening| reopening.by),
        ]
        .into_iter()
        .flatten(),
    );
    memberships.user_names(&users).await
}

pub fn closing_json(closing: &TimeSheetClosing) -> Value {
    json!({
        "employee_id": closing.employee_id(),
        "month": closing.month().first_day(),
        "signed_on": closing.signed_on(),
        "closed_by": closing.closed_by(),
        "reopened_at": closing.reopening().map(|reopening| reopening.at),
        "reopened_by": closing.reopening().map(|reopening| reopening.by),
        "reopen_reason": closing.reopening().map(|reopening| reopening.reason.as_str()),
    })
}

pub(crate) async fn time_sheet(
    sources: &SheetSources,
    employee: Employee,
    month: Month,
    documents: Documents,
    now: DateTime<Utc>,
) -> Result<TimeSheetView, UseCaseError> {
    let company_id = employee.company_id();
    let punches = sources
        .punches
        .for_pairing(
            company_id,
            &[employee.id()],
            start_of(month.first_day()),
            Some(end_of(month.last_day()) + Duration::hours(24)),
        )
        .await?;
    let closed = closed_months_of(sources.closings.as_ref(), company_id, &[employee.id()])
        .await?
        .remove(&employee.id())
        .unwrap_or_default();
    let schedules = sources
        .schedules
        .of_employees(company_id, &[employee.id()])
        .await?;
    let mut absences = sources
        .absences
        .of_employees(company_id, &[employee.id()])
        .await?;
    absences.retain(|absence| absence.touches(month));
    let sheet = TimeSheet::compute(month, &punches, &closed, now).expecting(
        &ExpectedHours::new(&employee, schedules, &absences),
        date_of(now),
    );
    let adjusted = adjusted_punches(
        sources.punches.as_ref(),
        company_id,
        &punch_ids(sheet.days()),
    )
    .await?;
    let closing = sources
        .closings
        .find_open(company_id, employee.id(), month)
        .await?;
    let names = closing_names(sources.memberships.as_ref(), closing.as_ref()).await?;
    let partner = sources
        .partners
        .find(company_id, &[employee.partner_id()])
        .await?
        .remove(&employee.partner_id());
    let company = sources.companies.find(company_id).await?;
    let shown = documents == Documents::Shown;
    let header = SheetHeader {
        company_name: company.as_ref().map(|company| company.name.clone()),
        company_document: company.map(|company| company.document).filter(|_| shown),
        employee_name: partner.as_ref().map(|partner| partner.name.clone()),
        employee_document: partner
            .and_then(|partner| partner.document)
            .filter(|_| shown),
    };
    Ok(TimeSheetView {
        employee,
        sheet,
        absences,
        header,
        closing,
        adjusted,
        names,
    })
}
