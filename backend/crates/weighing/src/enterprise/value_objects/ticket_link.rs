use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TicketLinkKind {
    Nfe,
    Sale,
    Withdrawal,
    Purchase,
    Freight,
    ServiceContract,
    HarvestClosing,
    ClosedHarvest,
    Title,
}

text_enum!(TicketLinkKind, "kind", "Tipo de lançamento ligado inválido.", {
    Nfe => "nfe",
    Sale => "sale",
    Withdrawal => "withdrawal",
    Purchase => "purchase",
    Freight => "freight",
    ServiceContract => "service_contract",
    HarvestClosing => "harvest_closing",
    ClosedHarvest => "closed_harvest",
    Title => "title",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TitleRole {
    PurchasePayable,
    SaleReceivable,
    WithdrawalFee,
    Other,
}

text_enum!(TitleRole, "title_role", "Papel do título inválido.", {
    PurchasePayable => "purchase_payable",
    SaleReceivable => "sale_receivable",
    WithdrawalFee => "withdrawal_fee",
    Other => "other",
});

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TicketLinkDetail {
    pub contract_id: Option<Uuid>,
    pub contract_number: Option<String>,
    pub fixation_ids: Vec<Uuid>,
    pub title_id: Option<Uuid>,
    pub title_role: Option<TitleRole>,
    pub title_amount_cents: Option<i64>,
    pub title_settled_cents: Option<i64>,
    pub number: Option<String>,
    pub series: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketLink {
    pub kind: TicketLinkKind,
    pub reference: Option<String>,
    pub record_id: Option<Uuid>,
    pub detail: Option<TicketLinkDetail>,
}

impl TicketLink {
    pub fn without_amounts(&self) -> Self {
        let mut link = self.clone();
        if let Some(detail) = link.detail.as_mut() {
            detail.title_amount_cents = None;
            detail.title_settled_cents = None;
        }
        link
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(kind: TicketLinkKind, detail: Option<TicketLinkDetail>) -> TicketLink {
        TicketLink {
            kind,
            reference: None,
            record_id: Some(Uuid::now_v7()),
            detail,
        }
    }

    fn titled(role: Option<TitleRole>) -> TicketLinkDetail {
        TicketLinkDetail {
            title_id: Some(Uuid::now_v7()),
            title_role: role,
            title_amount_cents: Some(150_000),
            title_settled_cents: Some(50_000),
            ..TicketLinkDetail::default()
        }
    }

    #[test]
    fn every_kind_and_title_role_reads_back_as_itself() {
        for kind in TicketLinkKind::ALL {
            assert_eq!(kind.as_str().parse::<TicketLinkKind>().unwrap(), *kind);
        }
        for role in TitleRole::ALL {
            assert_eq!(role.as_str().parse::<TitleRole>().unwrap(), *role);
        }
    }

    #[test]
    fn a_link_without_amounts_keeps_everything_else() {
        let full = link(TicketLinkKind::Title, Some(titled(Some(TitleRole::Other))));

        let bare = full.without_amounts();

        let detail = bare.detail.as_ref().unwrap();
        assert_eq!(detail.title_amount_cents, None);
        assert_eq!(detail.title_settled_cents, None);
        assert_eq!(detail.title_id, full.detail.as_ref().unwrap().title_id);
        assert_eq!(bare.kind, full.kind);
        assert_eq!(bare.record_id, full.record_id);
    }
}
