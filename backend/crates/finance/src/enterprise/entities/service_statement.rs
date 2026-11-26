use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::service_pricing::ServicePricing;
use crate::enterprise::value_objects::service_statement_status::ServiceStatementStatus;
use crate::enterprise::value_objects::service_type::ServiceType;

pub const REVERSED: &str = "Esta medição já foi estornada.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceStatementItem {
    pub ticket_id: Uuid,
    pub scale_code: String,
    pub second_weighing_at: DateTime<Utc>,
    pub service_type: ServiceType,
    pub pricing: ServicePricing,
    pub basis_weight_grams: i64,
    pub measured_moisture: Option<Decimal>,
    pub moisture_points: Option<Decimal>,
    pub value: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceStatement {
    id: Uuid,
    company_id: Uuid,
    service_contract_id: Uuid,
    issued_on: NaiveDate,
    category_id: Uuid,
    items: Vec<ServiceStatementItem>,
    total: i64,
    status: ServiceStatementStatus,
    reversed_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

pub struct ServiceStatementDraft {
    pub company_id: Uuid,
    pub service_contract_id: Uuid,
    pub issued_on: NaiveDate,
    pub category_id: Uuid,
    pub items: Vec<ServiceStatementItem>,
}

pub struct ServiceStatementRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub service_contract_id: Uuid,
    pub issued_on: NaiveDate,
    pub category_id: Uuid,
    pub items: Vec<ServiceStatementItem>,
    pub total: i64,
    pub status: ServiceStatementStatus,
    pub reversed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

pub fn total_of(items: &[ServiceStatementItem]) -> Result<i64, DomainError> {
    items.iter().try_fold(0_i64, |total, item| {
        total
            .checked_add(item.value)
            .ok_or_else(|| invalid("total", "O valor da medição é grande demais."))
    })
}

impl ServiceStatement {
    pub fn new(draft: ServiceStatementDraft) -> Result<Self, DomainError> {
        if draft.items.is_empty() {
            return Err(invalid(
                "ticket_ids",
                "Escolha ao menos um ticket cobrável.",
            ));
        }
        let total = total_of(&draft.items)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            service_contract_id: draft.service_contract_id,
            issued_on: draft.issued_on,
            category_id: draft.category_id,
            items: draft.items,
            total,
            status: ServiceStatementStatus::Confirmed,
            reversed_at: None,
            created_at: Utc::now(),
        })
    }

    pub fn restore(record: ServiceStatementRecord) -> Self {
        Self {
            id: record.id,
            company_id: record.company_id,
            service_contract_id: record.service_contract_id,
            issued_on: record.issued_on,
            category_id: record.category_id,
            items: record.items,
            total: record.total,
            status: record.status,
            reversed_at: record.reversed_at,
            created_at: record.created_at,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn service_contract_id(&self) -> Uuid {
        self.service_contract_id
    }

    pub fn issued_on(&self) -> NaiveDate {
        self.issued_on
    }

    pub fn category_id(&self) -> Uuid {
        self.category_id
    }

    pub fn items(&self) -> &[ServiceStatementItem] {
        &self.items
    }

    pub fn ticket_ids(&self) -> Vec<Uuid> {
        let mut ids: Vec<Uuid> = Vec::new();
        for item in &self.items {
            if !ids.contains(&item.ticket_id) {
                ids.push(item.ticket_id);
            }
        }
        ids
    }

    pub fn billed_grams(&self) -> i64 {
        let mut seen: Vec<Uuid> = Vec::new();
        let mut grams = 0_i64;
        for item in &self.items {
            if !seen.contains(&item.ticket_id) {
                seen.push(item.ticket_id);
                grams = grams.saturating_add(item.basis_weight_grams);
            }
        }
        grams
    }

    pub fn total(&self) -> i64 {
        self.total
    }

    pub fn status(&self) -> ServiceStatementStatus {
        self.status
    }

    pub fn is_confirmed(&self) -> bool {
        self.status == ServiceStatementStatus::Confirmed
    }

    pub fn reversed_at(&self) -> Option<DateTime<Utc>> {
        self.reversed_at
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn reverse(&mut self) -> Result<(), DomainError> {
        if !self.is_confirmed() {
            return Err(DomainError::Rule {
                code: "statement_reversed",
                message: REVERSED.to_string(),
            });
        }
        self.status = ServiceStatementStatus::Reversed;
        self.reversed_at = Some(Utc::now());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(
        ticket_id: Uuid,
        service_type: ServiceType,
        grams: i64,
        value: i64,
    ) -> ServiceStatementItem {
        ServiceStatementItem {
            ticket_id,
            scale_code: "T-1".to_string(),
            second_weighing_at: Utc::now(),
            service_type,
            pricing: ServicePricing::PerSack(100),
            basis_weight_grams: grams,
            measured_moisture: None,
            moisture_points: None,
            value,
        }
    }

    fn draft(items: Vec<ServiceStatementItem>) -> ServiceStatementDraft {
        ServiceStatementDraft {
            company_id: Uuid::now_v7(),
            service_contract_id: Uuid::now_v7(),
            issued_on: "2026-11-25".parse().unwrap(),
            category_id: Uuid::now_v7(),
            items,
        }
    }

    #[test]
    fn the_total_sums_the_items_and_a_ticket_on_two_lines_weighs_once() {
        let ticket = Uuid::now_v7();
        let statement = ServiceStatement::new(draft(vec![
            item(ticket, ServiceType::Cleaning, 30_000_000, 75_000),
            item(ticket, ServiceType::Drying, 30_000_000, 20_000),
        ]))
        .unwrap();

        assert_eq!(statement.total(), 95_000);
        assert_eq!(statement.billed_grams(), 30_000_000);
        assert_eq!(statement.ticket_ids(), [ticket]);
        assert!(statement.is_confirmed());
    }

    #[test]
    fn a_statement_needs_an_item_and_a_total_that_fits() {
        assert!(ServiceStatement::new(draft(Vec::new())).is_err());
        assert!(matches!(
            ServiceStatement::new(draft(vec![
                item(Uuid::now_v7(), ServiceType::Cleaning, 1, i64::MAX),
                item(Uuid::now_v7(), ServiceType::Cleaning, 1, 1),
            ])),
            Err(DomainError::Invalid { field: "total", .. })
        ));
    }

    #[test]
    fn a_statement_is_reversed_once() {
        let mut statement = ServiceStatement::new(draft(vec![item(
            Uuid::now_v7(),
            ServiceType::Cleaning,
            1,
            0,
        )]))
        .unwrap();

        statement.reverse().unwrap();
        assert!(statement.reversed_at().is_some());
        assert!(matches!(
            statement.reverse(),
            Err(DomainError::Rule {
                code: "statement_reversed",
                ..
            })
        ));
    }
}
