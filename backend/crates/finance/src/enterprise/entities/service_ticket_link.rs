use chrono::{DateTime, Utc};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceTicketLink {
    id: Uuid,
    company_id: Uuid,
    service_contract_id: Uuid,
    ticket_id: Uuid,
    statement_id: Option<Uuid>,
    measured_grams: i64,
    entry_movement_id: Option<Uuid>,
    created_at: DateTime<Utc>,
}

pub struct ServiceTicketLinkRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub service_contract_id: Uuid,
    pub ticket_id: Uuid,
    pub statement_id: Option<Uuid>,
    pub measured_grams: i64,
    pub entry_movement_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

impl ServiceTicketLink {
    pub fn new(
        company_id: Uuid,
        service_contract_id: Uuid,
        ticket_id: Uuid,
        measured_grams: i64,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            service_contract_id,
            ticket_id,
            statement_id: None,
            measured_grams,
            entry_movement_id: None,
            created_at: Utc::now(),
        }
    }

    /// The ticket's stock entry when it is linked (ADR 0034 D15.2): its reversal is the revert
    /// at the scale.
    pub fn with_entry(mut self, entry_movement_id: Option<Uuid>) -> Self {
        self.entry_movement_id = entry_movement_id;
        self
    }

    pub fn restore(record: ServiceTicketLinkRecord) -> Self {
        Self {
            id: record.id,
            company_id: record.company_id,
            service_contract_id: record.service_contract_id,
            ticket_id: record.ticket_id,
            statement_id: record.statement_id,
            measured_grams: record.measured_grams,
            entry_movement_id: record.entry_movement_id,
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

    pub fn ticket_id(&self) -> Uuid {
        self.ticket_id
    }

    pub fn statement_id(&self) -> Option<Uuid> {
        self.statement_id
    }

    pub fn measured_grams(&self) -> i64 {
        self.measured_grams
    }

    pub fn entry_movement_id(&self) -> Option<Uuid> {
        self.entry_movement_id
    }

    /// ADR 0034 D15.2: a correction at the scale; a reverted ticket measures 0 and keeps its entry.
    pub fn measure(&mut self, grams: i64, entry_movement_id: Option<Uuid>) {
        self.measured_grams = grams.max(0);
        if entry_movement_id.is_some() {
            self.entry_movement_id = entry_movement_id;
        }
    }

    pub fn is_billed(&self) -> bool {
        self.statement_id.is_some()
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    #[cfg(test)]
    pub fn bill(&mut self, statement_id: Uuid) {
        self.statement_id = Some(statement_id);
    }

    #[cfg(test)]
    pub fn free(&mut self) {
        self.statement_id = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_link_is_unbilled_until_a_statement_bills_it_and_a_reverse_frees_it() {
        let mut link =
            ServiceTicketLink::new(Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7(), 1_000);
        let statement = Uuid::now_v7();

        assert!(!link.is_billed());
        link.bill(statement);
        assert_eq!(link.statement_id(), Some(statement));
        link.free();
        assert!(!link.is_billed());
    }
}
