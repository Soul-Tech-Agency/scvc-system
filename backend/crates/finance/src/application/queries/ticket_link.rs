use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TicketCommercialLinkKind {
    Sale,
    Withdrawal,
    Freight,
    ServiceContract,
    HarvestClosing,
    ClosedHarvest,
    Title,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TicketLinkTitleRole {
    SaleReceivable,
    WithdrawalFee,
    FreightPayable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TicketLinkContractKind {
    Purchase,
    Sale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TicketLinkFixation {
    pub id: Uuid,
    pub contract_kind: TicketLinkContractKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TicketLinkTitle {
    pub id: Uuid,
    pub role: TicketLinkTitleRole,
    pub amount_cents: i64,
    pub settled_cents: i64,
    /// The part of `settled_cents` deducted from a contract's advance, which undoing gives back.
    pub advance_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketCommercialLink {
    pub kind: TicketCommercialLinkKind,
    pub record_id: Uuid,
    pub reference: Option<String>,
    pub contract_id: Option<Uuid>,
    pub contract_number: Option<String>,
    /// Some of a sale's load is in a contract, also when none is the whole sale's (`contract_id`).
    pub allocated: bool,
    pub fixations: Vec<TicketLinkFixation>,
    pub title: Option<TicketLinkTitle>,
    pub harvest_id: Option<Uuid>,
}

impl TicketCommercialLink {
    pub fn new(kind: TicketCommercialLinkKind, record_id: Uuid) -> Self {
        Self {
            kind,
            record_id,
            reference: None,
            contract_id: None,
            contract_number: None,
            allocated: false,
            fixations: Vec::new(),
            title: None,
            harvest_id: None,
        }
    }
}
