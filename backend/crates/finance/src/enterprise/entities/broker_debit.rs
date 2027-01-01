use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::enterprise::entities::commission_reversal::BrokerDebitProposal;
use crate::enterprise::value_objects::broker_debit::{BrokerDebitCause, BrokerDebitEventKind};

/// A debit proposed to a broker (ADR 0037 R2 12.3), as its last change leaves it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokerDebit {
    pub proposal_id: Uuid,
    pub company_id: Uuid,
    pub commission_id: Uuid,
    pub created_at: DateTime<Utc>,
    /// What he has to give back. While it is `to_check`, its bill is above it.
    pub amount: i64,
    /// The number of its last change, 0 before the first.
    pub seq: i16,
    pub declined: bool,
    pub to_check: bool,
}

/// One change of a debit, written once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokerDebitEvent {
    pub id: Uuid,
    pub company_id: Uuid,
    pub proposal_id: Uuid,
    pub seq: i16,
    pub kind: BrokerDebitEventKind,
    /// Why the system did it by itself.
    pub cause: Option<BrokerDebitCause>,
    /// What the debit is worth after it.
    pub amount: i64,
    /// The receivable a confirmed debit became.
    pub title_id: Option<Uuid>,
    /// What a person typed with it.
    pub reason: Option<String>,
    /// `None` when the system did it.
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

impl BrokerDebit {
    /// What the broker has to give back when it is proposed.
    pub fn proposed(proposal: &BrokerDebitProposal) -> Self {
        Self {
            proposal_id: proposal.id(),
            company_id: proposal.company_id(),
            commission_id: proposal.commission_id(),
            created_at: proposal.created_at(),
            amount: proposal.amount(),
            seq: 0,
            declined: false,
            to_check: false,
        }
    }

    /// Takes `less` off the debit. One with something `settled` on its bill is left for a person to
    /// check: the bill can't follow.
    pub fn lower(&mut self, less: i64, settled: bool, cause: BrokerDebitCause) -> BrokerDebitEvent {
        self.amount -= less;
        self.to_check = settled;
        let kind = match (settled, self.amount) {
            (true, _) => BrokerDebitEventKind::ToCheck,
            (false, 0) => BrokerDebitEventKind::Canceled,
            (false, _) => BrokerDebitEventKind::Reduced,
        };
        BrokerDebitEvent {
            cause: Some(cause),
            ..self.change(kind)
        }
    }

    /// `by` confirmed it, and it became the receivable `title_id`.
    pub fn confirm(&mut self, title_id: Uuid, by: Uuid) -> BrokerDebitEvent {
        BrokerDebitEvent {
            title_id: Some(title_id),
            created_by: Some(by),
            ..self.change(BrokerDebitEventKind::Confirmed)
        }
    }

    /// `by` gave it up: nothing is charged.
    pub fn decline(&mut self, reason: String, by: Uuid) -> BrokerDebitEvent {
        self.declined = true;
        BrokerDebitEvent {
            reason: Some(reason),
            created_by: Some(by),
            ..self.change(BrokerDebitEventKind::Declined)
        }
    }

    fn change(&mut self, kind: BrokerDebitEventKind) -> BrokerDebitEvent {
        self.seq += 1;
        BrokerDebitEvent {
            id: Uuid::now_v7(),
            company_id: self.company_id,
            proposal_id: self.proposal_id,
            seq: self.seq,
            kind,
            cause: None,
            amount: self.amount,
            title_id: None,
            reason: None,
            created_by: None,
            created_at: Utc::now(),
        }
    }

    /// The debit after `event`, its last change.
    pub fn follow(&mut self, event: &BrokerDebitEvent) {
        self.amount = event.amount;
        self.seq = event.seq;
        self.to_check = event.kind == BrokerDebitEventKind::ToCheck;
        self.declined = match event.kind {
            BrokerDebitEventKind::Declined => true,
            BrokerDebitEventKind::Reopened => false,
            _ => self.declined,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn debit() -> BrokerDebit {
        BrokerDebit {
            proposal_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            commission_id: Uuid::now_v7(),
            created_at: Utc::now(),
            amount: 4_000,
            seq: 0,
            declined: false,
            to_check: false,
        }
    }

    #[test]
    fn a_debit_is_reduced_and_then_canceled_one_change_after_the_other() {
        let mut debit = debit();

        let changes = [1_000, 3_000].map(|less| {
            let change = debit.lower(less, false, BrokerDebitCause::PaymentUndone);
            (change.seq, change.kind, change.amount)
        });

        assert_eq!(
            changes,
            [
                (1, BrokerDebitEventKind::Reduced, 3_000),
                (2, BrokerDebitEventKind::Canceled, 0)
            ]
        );
        assert!(!debit.to_check);
    }

    #[test]
    fn a_debit_already_received_waits_for_a_person_even_when_nothing_is_left_of_it() {
        let mut debit = debit();

        let change = debit.lower(4_000, true, BrokerDebitCause::LoadBack);

        assert_eq!(
            (change.kind, change.amount, change.cause),
            (
                BrokerDebitEventKind::ToCheck,
                0,
                Some(BrokerDebitCause::LoadBack)
            )
        );
        let mut read_before = BrokerDebit {
            amount: 4_000,
            seq: 0,
            to_check: false,
            ..debit.clone()
        };
        read_before.follow(&change);
        assert_eq!(read_before, debit);
    }
}
