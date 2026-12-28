use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::value_objects::{Address, Document, Phone};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiscalPrint {
    pub legal_name: String,
    pub trade_name: Option<String>,
    pub state_registration: String,
    pub address: Option<Address>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyPrint {
    pub name: String,
    pub document: Document,
    pub fiscal: Option<FiscalPrint>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerPrint {
    pub id: Uuid,
    pub name: String,
    pub document: Option<Document>,
    pub state_registration: Option<String>,
    pub address: Option<Address>,
    pub phone: Option<Phone>,
    pub removed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractKind {
    Purchase,
    Sale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pricing {
    Fixed {
        price_per_sack: i64,
    },
    ToBeFixed,
    /// A contract by value whose loads take the lousa.
    BoardPrice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentModality {
    Term,
    OnFixation,
    OnDelivery,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Commission {
    PerSack { cents: i64 },
    Percentage { hundredths: i64 },
    Fixed { cents: i64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brokerage {
    pub broker_id: Option<Uuid>,
    pub broker_name: Option<String>,
    pub commission: Commission,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractPrint {
    pub id: Uuid,
    pub kind: ContractKind,
    pub number: Option<String>,
    pub partner_id: Uuid,
    pub product_name: Option<String>,
    pub harvest_name: Option<String>,
    /// `None` in a contract by value, whose `total_value` is the agreed one.
    pub quantity_grams: Option<i64>,
    pub pricing: Pricing,
    pub premium_per_sack: Option<i64>,
    pub total_value: Option<i64>,
    pub payment_modality: PaymentModality,
    pub payment_term_days: Option<u32>,
    pub payment_due_on: Option<NaiveDate>,
    pub delivery_from: NaiveDate,
    pub delivery_until: NaiveDate,
    pub notes: Option<String>,
    pub brokerage: Option<Brokerage>,
    pub created_at: DateTime<Utc>,
    pub closed: bool,
    pub removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordPrint {
    None,
    Partner(PartnerPrint),
    Contract {
        contract: Box<ContractPrint>,
        partner: Option<PartnerPrint>,
    },
}

impl RecordPrint {
    pub fn partner(&self) -> Option<&PartnerPrint> {
        match self {
            RecordPrint::None => None,
            RecordPrint::Partner(partner) => Some(partner),
            RecordPrint::Contract { partner, .. } => partner.as_ref(),
        }
    }

    pub fn contract(&self) -> Option<&ContractPrint> {
        match self {
            RecordPrint::Contract { contract, .. } => Some(contract),
            RecordPrint::None | RecordPrint::Partner(_) => None,
        }
    }
}
