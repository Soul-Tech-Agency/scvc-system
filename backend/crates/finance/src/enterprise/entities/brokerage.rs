use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::commission_rate::CommissionRate;
use crate::enterprise::value_objects::contract_kind::ContractKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrokerageTerms {
    pub broker_id: Uuid,
    pub rate: CommissionRate,
    pub due_on: Option<NaiveDate>,
    /// COR K10: a percentage on the net value (gross less the taxes withheld) instead of the gross.
    pub on_net: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brokerage {
    id: Uuid,
    company_id: Uuid,
    contract_id: Uuid,
    terms: BrokerageTerms,
    ended_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

pub struct BrokerageRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub contract_id: Uuid,
    pub broker_id: Uuid,
    pub rate: CommissionRate,
    pub due_on: Option<NaiveDate>,
    pub ended_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub on_net: bool,
}

pub fn describe(
    kind: ContractKind,
    product_name: Option<&str>,
    harvest_name: Option<&str>,
) -> String {
    let kind = match kind {
        ContractKind::Purchase => "compra",
        ContractKind::Sale => "venda",
    };
    let product = product_name.unwrap_or("grão");
    match harvest_name {
        Some(harvest) => {
            format!("Comissão de corretagem: contrato de {kind} de {product} ({harvest})")
        }
        None => format!("Comissão de corretagem: contrato de {kind} de {product}"),
    }
}

impl Brokerage {
    pub fn new(company_id: Uuid, contract_id: Uuid, terms: BrokerageTerms) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            contract_id,
            terms,
            ended_at: None,
            created_at: Utc::now(),
        }
    }

    pub fn restore(record: BrokerageRecord) -> Self {
        Self {
            id: record.id,
            company_id: record.company_id,
            contract_id: record.contract_id,
            terms: BrokerageTerms {
                broker_id: record.broker_id,
                rate: record.rate,
                due_on: record.due_on,
                on_net: record.on_net,
            },
            ended_at: record.ended_at,
            created_at: record.created_at,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn contract_id(&self) -> Uuid {
        self.contract_id
    }

    pub fn terms(&self) -> BrokerageTerms {
        self.terms
    }

    pub fn broker_id(&self) -> Uuid {
        self.terms.broker_id
    }

    pub fn rate(&self) -> CommissionRate {
        self.terms.rate
    }

    pub fn due_on(&self) -> Option<NaiveDate> {
        self.terms.due_on
    }

    pub fn on_net(&self) -> bool {
        self.terms.on_net
    }

    pub fn ended_at(&self) -> Option<DateTime<Utc>> {
        self.ended_at
    }

    pub fn is_current(&self) -> bool {
        self.ended_at.is_none()
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn started_on(&self) -> NaiveDate {
        date_of(self.created_at)
    }

    pub fn set_terms(&mut self, terms: BrokerageTerms) {
        self.terms = terms;
    }

    pub fn end(&mut self) {
        if self.ended_at.is_none() {
            self.ended_at = Some(Utc::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms() -> BrokerageTerms {
        BrokerageTerms {
            broker_id: Uuid::now_v7(),
            rate: CommissionRate::PerSack(10),
            due_on: Some("2026-06-30".parse().unwrap()),
            on_net: false,
        }
    }

    #[test]
    fn a_new_brokerage_is_current_until_it_ends() {
        let mut brokerage = Brokerage::new(Uuid::now_v7(), Uuid::now_v7(), terms());
        assert!(brokerage.is_current());

        brokerage.end();
        let ended_at = brokerage.ended_at();
        brokerage.end();

        assert!(!brokerage.is_current());
        assert_eq!(brokerage.ended_at(), ended_at);
    }

    #[test]
    fn the_terms_change_together() {
        let mut brokerage = Brokerage::new(Uuid::now_v7(), Uuid::now_v7(), terms());
        let changed = BrokerageTerms {
            rate: CommissionRate::PerSack(12),
            due_on: None,
            ..brokerage.terms()
        };

        brokerage.set_terms(changed);

        assert_eq!(brokerage.rate(), CommissionRate::PerSack(12));
        assert_eq!(brokerage.due_on(), None);
    }

    #[test]
    fn the_payable_is_described_with_the_contract_kind_product_and_harvest() {
        assert_eq!(
            describe(ContractKind::Sale, Some("Soja"), Some("Soja 2025/26")),
            "Comissão de corretagem: contrato de venda de Soja (Soja 2025/26)"
        );
        assert_eq!(
            describe(ContractKind::Purchase, Some("Milho"), None),
            "Comissão de corretagem: contrato de compra de Milho"
        );
    }

    #[test]
    fn a_missing_product_is_called_grao_in_the_description() {
        assert_eq!(
            describe(ContractKind::Sale, None, Some("Soja 2025/26")),
            "Comissão de corretagem: contrato de venda de grão (Soja 2025/26)"
        );
    }

    #[test]
    fn a_brokerage_started_after_nine_at_night_in_brasilia_starts_on_that_day() {
        let record = |created_at: &str| BrokerageRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            contract_id: Uuid::now_v7(),
            broker_id: Uuid::now_v7(),
            rate: CommissionRate::Fixed(50_000),
            due_on: None,
            ended_at: None,
            created_at: created_at.parse().unwrap(),
            on_net: false,
        };

        let late = Brokerage::restore(record("2026-03-11T01:30:00Z"));
        let early = Brokerage::restore(record("2026-03-11T04:00:00Z"));

        assert_eq!(late.started_on(), "2026-03-10".parse().unwrap());
        assert_eq!(early.started_on(), "2026-03-11".parse().unwrap());
    }
}
