use std::str::FromStr;

use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::choice::Choice;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalDecision {
    Approved,
    Rejected,
}

impl ApprovalDecision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Approved => "approved",
            Self::Rejected => "rejected",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Approved => "Aprovado",
            Self::Rejected => "Não aprovado",
        }
    }
}

impl FromStr for ApprovalDecision {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "approved" => Ok(Self::Approved),
            "rejected" => Ok(Self::Rejected),
            _ => Err(DomainError::Invalid {
                field: "decision",
                message: "Decisão de aprovação inválida.".to_string(),
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    decision: ApprovalDecision,
    quote_id: Option<Uuid>,
    store_name: String,
    amount: i64,
    note: Option<String>,
    decided_by: Uuid,
    decided_at: DateTime<Utc>,
}

pub struct RestoredApproval {
    pub decision: ApprovalDecision,
    pub quote_id: Option<Uuid>,
    pub store_name: String,
    pub amount: i64,
    pub note: Option<String>,
    pub decided_by: Uuid,
    pub decided_at: DateTime<Utc>,
}

impl Approval {
    pub fn of(
        decision: ApprovalDecision,
        choice: &Choice,
        note: Option<String>,
        decided_by: Uuid,
        decided_at: DateTime<Utc>,
    ) -> Self {
        Self {
            decision,
            quote_id: choice.quote_id(),
            store_name: choice.store_name().to_string(),
            amount: choice.amount(),
            note,
            decided_by,
            decided_at,
        }
    }

    pub fn restore(data: RestoredApproval) -> Self {
        Self {
            decision: data.decision,
            quote_id: data.quote_id,
            store_name: data.store_name,
            amount: data.amount,
            note: data.note,
            decided_by: data.decided_by,
            decided_at: data.decided_at,
        }
    }

    pub fn decision(&self) -> ApprovalDecision {
        self.decision
    }

    pub fn quote_id(&self) -> Option<Uuid> {
        self.quote_id
    }

    pub fn store_name(&self) -> &str {
        &self.store_name
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }

    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }

    pub fn decided_by(&self) -> Uuid {
        self.decided_by
    }

    pub fn decided_at(&self) -> DateTime<Utc> {
        self.decided_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_the_choice_at_the_decision() {
        let quote_id = Uuid::now_v7();
        let choice = Choice::new(
            Some(quote_id),
            "Loja C".to_string(),
            44_500,
            Some("Entrega no mesmo dia".to_string()),
            None,
            Utc::now(),
        )
        .unwrap();

        let approval = Approval::of(
            ApprovalDecision::Rejected,
            &choice,
            Some("Compre na Loja B".to_string()),
            Uuid::now_v7(),
            Utc::now(),
        );

        assert_eq!(approval.quote_id(), Some(quote_id));
        assert_eq!(approval.store_name(), "Loja C");
        assert_eq!(approval.amount(), 44_500);
        assert_eq!(approval.note(), Some("Compre na Loja B"));
    }

    #[test]
    fn the_decision_round_trips_through_its_stored_value() {
        for decision in [ApprovalDecision::Approved, ApprovalDecision::Rejected] {
            assert_eq!(
                decision.as_str().parse::<ApprovalDecision>().unwrap(),
                decision
            );
        }
        assert!("maybe".parse::<ApprovalDecision>().is_err());
    }
}
