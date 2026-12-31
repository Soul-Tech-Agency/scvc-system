use std::collections::HashSet;
use std::sync::Arc;

use chrono::{Months, NaiveDate};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::guide_repository::GuideRepository;
use crate::application::usecases::{PAYROLL_GUIDE_MANAGE, PAYROLL_READ, TITLE_READ};
use crate::enterprise::value_objects::competence::Competence;

/// A guide is due the month after its competência; the months more take the late ones.
const MONTHS_TO_PAY: u32 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuidePayable {
    pub id: Uuid,
    pub payee_name: Option<String>,
    pub due_on: NaiveDate,
    pub total: i64,
}

#[derive(Clone)]
pub struct GuidePayables {
    pub guides: Arc<dyn GuideRepository>,
    pub finance: Arc<dyn FinanceDirectory>,
    pub employees: Arc<dyn EmployeeDirectory>,
    pub partners: Arc<dyn PartnerDirectory>,
}

/// Whether the actor sees every bill of the list: a payroll bill may be a person's, so the bills
/// (`title:read`) alone don't show it, only with the payroll.
pub fn reads_bills(actor: &Actor) -> bool {
    actor.has(TITLE_READ) && actor.has(PAYROLL_READ)
}

impl GuidePayables {
    /// The bills a guide of `competence` may be linked to: of a payroll category, due from the
    /// competência on, linked to no guide, and never an employee's pay. Without
    /// `reads_bills`, only the ones of a payee with a CNPJ, so no bill shows a person.
    pub async fn offered(
        &self,
        actor: &Actor,
        competence: Competence,
    ) -> Result<Vec<GuidePayable>, UseCaseError> {
        let company_id = actor.company_id();
        let from = competence.first_day();
        let to = from
            .checked_add_months(Months::new(MONTHS_TO_PAY))
            .unwrap_or(from);
        let mut titles = self.finance.payroll_payables(company_id, from, to).await?;
        let employees: HashSet<Uuid> = self
            .employees
            .all(company_id)
            .await?
            .into_iter()
            .map(|employee| employee.partner_id)
            .collect();
        let ids: Vec<Uuid> = titles.iter().map(|title| title.id).collect();
        let linked: HashSet<Uuid> = self
            .guides
            .linked_titles(company_id, &ids)
            .await?
            .into_iter()
            .collect();
        titles.retain(|title| {
            !linked.contains(&title.id)
                && title
                    .payee_partner_id
                    .is_none_or(|payee| !employees.contains(&payee))
        });
        let payees: Vec<Uuid> = titles
            .iter()
            .filter_map(|title| title.payee_partner_id)
            .collect();
        let reads_bills = reads_bills(actor);
        let names = if reads_bills {
            self.partners.names(company_id, &payees).await?
        } else {
            self.partners.company_names(company_id, &payees).await?
        };
        let mut payables: Vec<GuidePayable> = titles
            .into_iter()
            .map(|title| GuidePayable {
                id: title.id,
                payee_name: title
                    .payee_partner_id
                    .and_then(|payee| names.get(&payee).cloned()),
                due_on: title.due_on,
                total: title.total,
            })
            .filter(|payable| reads_bills || payable.payee_name.is_some())
            .collect();
        payables.sort_by_key(|payable| (payable.due_on, payable.id));
        Ok(payables)
    }
}

pub struct ListGuidePayablesRequest {
    pub competence: NaiveDate,
}

pub struct ListGuidePayablesResponse {
    pub data: Vec<GuidePayable>,
}

pub struct ListGuidePayablesUseCase {
    payables: GuidePayables,
}

impl ListGuidePayablesUseCase {
    pub fn new(payables: GuidePayables) -> Self {
        Self { payables }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListGuidePayablesRequest,
    ) -> Result<ListGuidePayablesResponse, UseCaseError> {
        if !actor.has(PAYROLL_GUIDE_MANAGE) {
            actor.require(PAYROLL_READ)?;
            actor.require(TITLE_READ)?;
        }
        let competence = Competence::new("competence", request.competence)?;
        Ok(ListGuidePayablesResponse {
            data: self.payables.offered(actor, competence).await?,
        })
    }
}
