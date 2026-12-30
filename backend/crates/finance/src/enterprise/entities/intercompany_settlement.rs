use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

/// What closed the balance in both companies at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairKind {
    NotCharged,
    /// The money left an account of one company and entered an account of the other.
    Payment,
}

impl PairKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotCharged => "not_charged",
            Self::Payment => "payment",
        }
    }
}

/// One company's row of the pair: its own offset, or its own settlement in a payment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairSide {
    pub company_id: Uuid,
    pub record_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairReversal {
    pub reversed_by: Uuid,
    pub reversed_at: DateTime<Utc>,
    pub reason: String,
}

/// A "Não cobrar" between two companies of the same owner (#140 A3), or a balance paid on both
/// sides at once (SOC-22): one row ties the record of each company. Never edited: only reversed,
/// once. A side is `None` once its company is purged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntercompanySettlement {
    pub id: Uuid,
    pub kind: PairKind,
    pub link_id: Option<Uuid>,
    /// The company it was recorded from.
    pub initiator: Option<PairSide>,
    pub initiator_company_name: String,
    pub counterpart: Option<PairSide>,
    pub counterpart_company_name: String,
    pub amount: i64,
    pub settled_on: NaiveDate,
    pub reason: String,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub reversal: Option<PairReversal>,
}

impl IntercompanySettlement {
    pub fn is_reversed(&self) -> bool {
        self.reversal.is_some()
    }

    fn is_initiator(&self, company_id: Uuid) -> bool {
        self.initiator
            .as_ref()
            .is_some_and(|side| side.company_id == company_id)
    }

    pub fn record_of(&self, company_id: Uuid) -> Option<Uuid> {
        self.initiator
            .iter()
            .chain(&self.counterpart)
            .find(|side| side.company_id == company_id)
            .map(|side| side.record_id)
    }

    /// The other company's side, `None` once it is purged.
    pub fn other_side(&self, company_id: Uuid) -> Option<&PairSide> {
        if self.is_initiator(company_id) {
            self.counterpart.as_ref()
        } else {
            self.initiator.as_ref()
        }
    }

    pub fn other_company_name(&self, company_id: Uuid) -> &str {
        if self.is_initiator(company_id) {
            &self.counterpart_company_name
        } else {
            &self.initiator_company_name
        }
    }

    pub fn reverse(&mut self, reversal: PairReversal) {
        self.reversal.get_or_insert(reversal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(initiator: Uuid, counterpart: Option<Uuid>) -> IntercompanySettlement {
        let side = |company_id| PairSide {
            company_id,
            record_id: Uuid::now_v7(),
        };
        IntercompanySettlement {
            id: Uuid::now_v7(),
            kind: PairKind::NotCharged,
            link_id: None,
            initiator: Some(side(initiator)),
            initiator_company_name: "Cerealista Exemplo".to_string(),
            counterpart: counterpart.map(side),
            counterpart_company_name: "Fazenda Exemplo".to_string(),
            amount: 1_000,
            settled_on: "2026-12-14".parse().unwrap(),
            reason: "Combinado entre os donos.".to_string(),
            created_by: Uuid::now_v7(),
            created_at: Utc::now(),
            reversal: None,
        }
    }

    #[test]
    fn each_company_reads_its_own_record_and_the_other_s_name() {
        let (one, other) = (Uuid::now_v7(), Uuid::now_v7());
        let pair = pair(one, Some(other));

        assert_eq!(pair.other_company_name(one), "Fazenda Exemplo");
        assert_eq!(pair.other_company_name(other), "Cerealista Exemplo");
        assert_ne!(pair.record_of(one), pair.record_of(other));
        assert_eq!(pair.record_of(Uuid::now_v7()), None);
        assert_eq!(
            pair.other_side(one).map(|side| side.company_id),
            Some(other)
        );
        assert_eq!(
            pair.other_side(other).map(|side| side.company_id),
            Some(one)
        );
    }

    #[test]
    fn a_purged_company_leaves_only_its_name() {
        let one = Uuid::now_v7();
        let pair = pair(one, None);

        assert_eq!(pair.other_side(one), None);
        assert_eq!(pair.other_company_name(one), "Fazenda Exemplo");
    }

    #[test]
    fn a_second_reversal_keeps_the_first() {
        let mut pair = pair(Uuid::now_v7(), Some(Uuid::now_v7()));
        let reversal = |reason: &str| PairReversal {
            reversed_by: Uuid::now_v7(),
            reversed_at: Utc::now(),
            reason: reason.to_string(),
        };

        pair.reverse(reversal("Lançado por engano."));
        pair.reverse(reversal("Outro motivo qualquer."));

        assert!(pair.is_reversed());
        assert_eq!(pair.reversal.unwrap().reason, "Lançado por engano.");
    }
}
