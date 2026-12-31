pub mod change_kind;
pub mod clear_purged_partner;
pub mod get;
pub mod get_own;
pub mod list;
pub mod publish_terminations;
pub mod purge;
pub mod register;
pub mod remove;
pub mod terminate;
pub mod update;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::{Value, json};
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{conflict, rule, unique};
use crate::application::ports::clock::Clock;
use crate::application::ports::cost_center_directory::CostCenterDirectory;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::membership_directory::{DirectoryMember, MembershipDirectory};
use crate::application::ports::partner_directory::{DirectoryPartner, PartnerDirectory};
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::salary_ledger_repository::SalaryLedgerRepository;
use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
use crate::application::usecases::salary::access;
use crate::enterprise::entities::employee::{Employee, PunchSpan};
use crate::enterprise::value_objects::calendar::date_of;

pub const PERSONAL_FIELDS: [&str; 2] = ["/job_title", "/notes"];

/// What the employee writes need for the salary: the ledger (written in the employee's
/// transaction), finance's categories, and the clock of "today" (Brasília).
#[derive(Clone)]
pub struct SalaryPorts {
    pub ledger: Arc<dyn SalaryLedgerRepository>,
    pub finance: Arc<dyn FinanceDirectory>,
    pub clock: Arc<dyn Clock>,
}

impl SalaryPorts {
    pub fn now(&self) -> chrono::DateTime<chrono::Utc> {
        self.clock.now()
    }
}
const EMPLOYEE_EXISTS: &str = "Esta pessoa já é funcionário ativo desta companhia.";
const ACCOUNT_IN_USE: &str = "Esta conta já está ligada a outro funcionário.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmployeeLabels {
    partners: HashMap<Uuid, DirectoryPartner>,
    members: HashMap<Uuid, DirectoryMember>,
    rehired: HashSet<Uuid>,
    today: NaiveDate,
    personal_hidden: bool,
    salary_visible: bool,
    categories: HashMap<Uuid, String>,
}

impl EmployeeLabels {
    pub async fn load(
        records: &dyn EmployeeRepository,
        partners: &dyn PartnerDirectory,
        memberships: &dyn MembershipDirectory,
        company_id: Uuid,
        employees: &[&Employee],
        today: NaiveDate,
    ) -> Result<Self, UseCaseError> {
        let partner_ids = unique(employees.iter().map(|employee| employee.partner_id()));
        let user_ids = unique(employees.iter().filter_map(|employee| employee.user_id()));
        let partners = if partner_ids.is_empty() {
            HashMap::new()
        } else {
            partners.find(company_id, &partner_ids).await?
        };
        let members = if user_ids.is_empty() {
            HashMap::new()
        } else {
            memberships.members(company_id, &user_ids).await?
        };
        let terminated: Vec<Uuid> = employees
            .iter()
            .filter(|employee| employee.terminated_on().is_some() && employee.user_id().is_some())
            .map(|employee| employee.id())
            .collect();
        let rehired = if terminated.is_empty() {
            HashSet::new()
        } else {
            records
                .keeping_access(company_id, &terminated, today)
                .await?
        };
        Ok(Self {
            partners,
            members,
            rehired,
            today,
            personal_hidden: false,
            salary_visible: false,
            categories: HashMap::new(),
        })
    }

    /// Shows the salary fields to a caller who may read them (Decision 7), with the
    /// names of the salary categories; without it they stay `null`.
    pub async fn with_salary(
        mut self,
        finance: &dyn FinanceDirectory,
        actor: &Actor,
        employees: &[&Employee],
    ) -> Result<Self, UseCaseError> {
        self.salary_visible = access::can_read(actor);
        if !self.salary_visible {
            return Ok(self);
        }
        let ids = unique(
            employees
                .iter()
                .filter_map(|employee| employee.salary().map(|terms| terms.category_id())),
        );
        if !ids.is_empty() {
            self.categories = finance
                .categories(actor.company_id(), &ids)
                .await?
                .into_iter()
                .map(|(id, category)| (id, category.name))
                .collect();
        }
        Ok(self)
    }

    pub fn salary_visible(&self) -> bool {
        self.salary_visible
    }

    pub fn category_name(&self, category_id: Uuid) -> Option<&str> {
        self.categories.get(&category_id).map(String::as_str)
    }

    pub fn for_actor(mut self, actor: &Actor) -> Self {
        self.personal_hidden = !actor.has("employee:read");
        self
    }

    pub fn partner_name(&self, partner_id: Uuid) -> Option<&str> {
        self.partners
            .get(&partner_id)
            .map(|partner| partner.name.as_str())
    }

    pub fn partner_document(&self, partner_id: Uuid) -> Option<&str> {
        self.partners
            .get(&partner_id)
            .and_then(|partner| partner.document.as_deref())
            .filter(|_| !self.personal_hidden)
    }

    pub fn user_phone(&self, user_id: Uuid) -> Option<&str> {
        self.members
            .get(&user_id)
            .map(|member| member.phone.as_str())
            .filter(|_| !self.personal_hidden)
    }

    pub fn user_is_member(&self, user_id: Uuid) -> bool {
        self.members.contains_key(&user_id)
    }

    pub fn user_is_owner(&self, user_id: Uuid) -> bool {
        self.members
            .get(&user_id)
            .is_some_and(|member| member.owner)
    }

    /// The terminated employee's account is linked to another record that keeps the access.
    pub fn user_rehired(&self, employee_id: Uuid) -> bool {
        self.rehired.contains(&employee_id)
    }

    pub fn user_member_since(&self, user_id: Uuid) -> Option<NaiveDate> {
        self.members.get(&user_id).map(|member| member.since)
    }

    pub fn today(&self) -> NaiveDate {
        self.today
    }
}

pub fn employee_json(employee: &Employee) -> Value {
    json!({
        "partner_id": employee.partner_id(),
        "kind": employee.kind().as_str(),
        "user_id": employee.user_id(),
        "job_title": employee.job_title(),
        "admitted_on": employee.admitted_on(),
        "terminated_on": employee.terminated_on(),
        "notes": employee.notes(),
        "expected_to_punch": employee.expected_to_punch(),
        "cost_center_id": employee.cost_center_id(),
        "deleted_at": employee.deleted_at(),
    })
}

pub(crate) async fn punch_span(
    punches: &dyn TimePunchRepository,
    employee: &Employee,
) -> Result<Option<PunchSpan>, UseCaseError> {
    Ok(punches
        .valid_span(employee.company_id(), employee.id())
        .await?
        .map(|span| PunchSpan {
            first: date_of(span.first),
            last: date_of(span.last),
        }))
}

pub(crate) async fn check_cost_center(
    cost_centers: Option<&dyn CostCenterDirectory>,
    company_id: Uuid,
    cost_center_id: Uuid,
) -> Result<(), UseCaseError> {
    let exists = match cost_centers {
        Some(directory) => directory.exists(company_id, cost_center_id).await?,
        None => false,
    };
    if exists {
        Ok(())
    } else {
        Err(UseCaseError::NotFound("cost_center"))
    }
}

pub(crate) fn employee_exists() -> UseCaseError {
    conflict("employee_exists", EMPLOYEE_EXISTS)
}

pub(crate) async fn check_account(
    memberships: &dyn MembershipDirectory,
    employees: &dyn EmployeeRepository,
    employee: &Employee,
    user_id: Uuid,
) -> Result<(), UseCaseError> {
    if !memberships
        .user_names(&[user_id])
        .await?
        .contains_key(&user_id)
    {
        return Err(UseCaseError::NotFound("user"));
    }
    if !memberships
        .is_member(employee.company_id(), user_id)
        .await?
    {
        return Err(rule(
            "not_a_member",
            "Esta conta não é membro da companhia.",
        ));
    }
    check_account_free(employees, employee).await
}

const ACCOUNT_KEY: &str = "employees_user_key";

/// The answer of `check_account_free` when another write linked the account after the check.
pub(crate) fn account_taken(error: UseCaseError) -> UseCaseError {
    match error {
        UseCaseError::Repository(RepositoryError::Conflict(key)) if key == ACCOUNT_KEY => {
            conflict("employee_account_in_use", ACCOUNT_IN_USE)
        }
        other => other,
    }
}

pub(crate) async fn check_account_free(
    employees: &dyn EmployeeRepository,
    employee: &Employee,
) -> Result<(), UseCaseError> {
    let Some(user_id) = employee.user_id() else {
        return Ok(());
    };
    if employee.holds_uniqueness()
        && employees
            .account_in_use(employee.company_id(), user_id, employee.id())
            .await?
    {
        return Err(conflict("employee_account_in_use", ACCOUNT_IN_USE));
    }
    Ok(())
}
