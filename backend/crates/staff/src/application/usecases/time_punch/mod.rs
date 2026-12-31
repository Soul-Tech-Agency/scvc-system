pub mod add;
pub mod change;
pub mod check_role;
pub mod disregard;
pub mod list;
pub mod list_own;
pub mod register_own;

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{Value, json};
use shared_kernel::{Actor, DomainError, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{closed_months_of, rule, unique};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::time_punch_repository::{
    PunchFilter, TimePunchRepository,
};
use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::time_punch::TimePunch;
use crate::enterprise::entities::time_punch_adjustment::TimePunchAdjustment;
use crate::enterprise::value_objects::calendar::{date_of, end_of, start_of};
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::pairing::{Pair, pair_punches};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PunchLabels {
    adjustments: HashMap<Uuid, Vec<TimePunchAdjustment>>,
    adjusted: HashSet<Uuid>,
    names: HashMap<Uuid, String>,
    hides_role_reason: bool,
}

impl PunchLabels {
    pub async fn load(
        punches: &dyn TimePunchRepository,
        memberships: &dyn MembershipDirectory,
        company_id: Uuid,
        punch_ids: &[Uuid],
    ) -> Result<Self, UseCaseError> {
        if punch_ids.is_empty() {
            return Ok(Self::default());
        }
        let found = punches.adjustments(company_id, punch_ids).await?;
        let users = unique(found.iter().map(TimePunchAdjustment::adjusted_by));
        let names = if users.is_empty() {
            HashMap::new()
        } else {
            memberships.user_names(&users).await?
        };
        let adjusted = found
            .iter()
            .filter(|adjustment| adjustment.kind().marks_adjusted())
            .map(TimePunchAdjustment::punch_id)
            .collect();
        let mut adjustments: HashMap<Uuid, Vec<TimePunchAdjustment>> = HashMap::new();
        for adjustment in found {
            adjustments
                .entry(adjustment.punch_id())
                .or_default()
                .push(adjustment);
        }
        Ok(Self {
            adjustments,
            adjusted,
            names,
            hides_role_reason: false,
        })
    }

    /// Earlier reasons are read only with `time_punch:read`: without it the answer of an
    /// adjustment carries that adjustment alone (`None`: the check of a role).
    pub(crate) fn of_the_change(
        mut self,
        actor: &Actor,
        made: Option<&TimePunchAdjustment>,
    ) -> Self {
        if !actor.has("time_punch:read") {
            self.adjustments.values_mut().for_each(|all| {
                all.retain(|adjustment| made.is_some_and(|made| made.id() == adjustment.id()));
            });
            self.hides_role_reason = made.is_some();
        }
        self
    }

    pub fn adjustments_of(&self, punch_id: Uuid) -> &[TimePunchAdjustment] {
        self.adjustments.get(&punch_id).map_or(&[], Vec::as_slice)
    }

    pub fn adjusted(&self, punch_id: Uuid) -> bool {
        self.adjusted.contains(&punch_id)
    }

    pub fn hides_role_reason(&self) -> bool {
        self.hides_role_reason
    }

    pub fn user_name(&self, user_id: Uuid) -> Option<&str> {
        self.names.get(&user_id).map(String::as_str)
    }
}

pub fn punch_json(punch: &TimePunch, reason: Option<&str>) -> Value {
    let mut state = json!({
        "employee_id": punch.employee_id(),
        "punched_at": punch.punched_at(),
        "origin": punch.origin().as_str(),
        "disregarded": punch.disregarded(),
    });
    if let Some(choice) = punch.choice() {
        state["chosen_role"] = json!(choice.role.as_str());
        state["role_accepted"] = json!(choice.check.as_ref().map(|check| check.accepted));
    }
    if let Some(reason) = reason {
        state["reason"] = json!(reason);
    }
    state
}

pub(crate) fn month_closed() -> UseCaseError {
    rule(
        "month_closed",
        "Este mês já foi fechado. Para ajustar, o dono precisa reabrir o mês.",
    )
}

fn in_months(pairs: Vec<Pair>, months: &[Month]) -> Vec<Pair> {
    pairs
        .into_iter()
        .filter(|pair| months.contains(&Month::of(pair.day())))
        .collect()
}

pub(crate) async fn closed_months_untouched(
    punches: &dyn TimePunchRepository,
    closings: &dyn TimeSheetClosingRepository,
    employee: &Employee,
    stored: Option<&TimePunch>,
    changed: &TimePunch,
    now: DateTime<Utc>,
) -> Result<Vec<Month>, UseCaseError> {
    let closed = closed_months_of(closings, employee.company_id(), &[employee.id()])
        .await?
        .remove(&employee.id())
        .unwrap_or_default();
    let months = closed.months();
    if months.is_empty() {
        return Ok(months);
    }
    let touched: Vec<DateTime<Utc>> = stored
        .map(TimePunch::punched_at)
        .into_iter()
        .chain([changed.punched_at()])
        .collect();
    if touched
        .iter()
        .any(|at| months.contains(&Month::of(date_of(*at))))
    {
        return Err(month_closed());
    }
    let from = touched
        .iter()
        .min()
        .copied()
        .unwrap_or(changed.punched_at());
    let before = punches
        .for_pairing(employee.company_id(), &[employee.id()], from, None)
        .await?;
    let after: Vec<TimePunch> = before
        .iter()
        .filter(|punch| punch.id() != changed.id())
        .cloned()
        .chain([changed.clone()])
        .collect();
    let exempt = closed.clone().exempting(changed.id());
    if in_months(pair_punches(&before, &closed, now), &months)
        != in_months(pair_punches(&after, &exempt, now), &months)
    {
        return Err(month_closed());
    }
    Ok(months)
}

pub struct PunchPage {
    pub data: Vec<TimePunch>,
    pub meta: PageMeta,
    pub labels: PunchLabels,
    pub server_time: DateTime<Utc>,
}

pub struct PunchQuery {
    pub employee_id: Option<Uuid>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub adjusted: Option<bool>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub(crate) async fn list_punches(
    punches: &dyn TimePunchRepository,
    memberships: &dyn MembershipDirectory,
    company_id: Uuid,
    query: PunchQuery,
    now: DateTime<Utc>,
) -> Result<PunchPage, UseCaseError> {
    let page = PageRequest::new(query.page, query.per_page)?;
    if let (Some(from), Some(to)) = (query.from, query.to)
        && to < from
    {
        return Err(DomainError::Invalid {
            field: "to",
            message: "O fim do período deve ser igual ou posterior ao início.".to_string(),
        }
        .into());
    }
    let filter = PunchFilter {
        employee_id: query.employee_id,
        from: query.from.map(start_of),
        to: query.to.map(end_of),
        adjusted: query.adjusted,
    };
    let found = punches.list(company_id, &filter, &page).await?;
    let ids: Vec<Uuid> = found.items.iter().map(TimePunch::id).collect();
    let labels = PunchLabels::load(punches, memberships, company_id, &ids).await?;
    Ok(PunchPage {
        meta: PageMeta::new(&page, found.total),
        data: found.items,
        labels,
        server_time: now,
    })
}
