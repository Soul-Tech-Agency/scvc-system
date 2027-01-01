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
    /// The part of `title_settled_cents` deducted from a contract's advance; `None` when nothing is.
    pub title_advance_cents: Option<i64>,
    pub number: Option<String>,
    pub series: Option<String>,
    pub status: Option<String>,
}

/// Which money of a link an answer shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkAmounts {
    All,
    WithoutAdvance,
    Hidden,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketLink {
    pub kind: TicketLinkKind,
    pub reference: Option<String>,
    pub record_id: Option<Uuid>,
    pub detail: Option<TicketLinkDetail>,
    /// Some of a sale's load is in a contract, also when the `detail` names none. Only the rule of
    /// the undo reads it: no answer shows it and a review doesn't keep it.
    pub allocated: bool,
}

impl TicketLink {
    /// A nota, a contract or a bill: undoing the ticket takes a permission of its own (#173). The
    /// sale every exit creates by itself isn't one while it has none of them.
    pub fn restricts_undo(&self) -> bool {
        self.allocated
            || matches!(
                self.kind,
                TicketLinkKind::Nfe | TicketLinkKind::ServiceContract | TicketLinkKind::Title
            )
            || self.detail.as_ref().is_some_and(|detail| {
                detail.contract_id.is_some()
                    || detail.title_id.is_some()
                    || !detail.fixation_ids.is_empty()
            })
    }

    /// The number people know it by; a closing's `reference` is its harvest's name.
    pub fn number(&self) -> Option<&str> {
        match self.kind {
            TicketLinkKind::HarvestClosing | TicketLinkKind::ClosedHarvest => None,
            _ => self.reference.as_deref(),
        }
    }

    pub fn showing(&self, amounts: LinkAmounts) -> Self {
        let mut link = self.clone();
        if let Some(detail) = link.detail.as_mut() {
            if amounts == LinkAmounts::Hidden {
                detail.title_amount_cents = None;
                detail.title_settled_cents = None;
            }
            if amounts != LinkAmounts::All {
                detail.title_advance_cents = None;
            }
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
            allocated: false,
        }
    }

    fn titled(role: Option<TitleRole>) -> TicketLinkDetail {
        TicketLinkDetail {
            title_id: Some(Uuid::now_v7()),
            title_role: role,
            title_amount_cents: Some(150_000),
            title_settled_cents: Some(50_000),
            title_advance_cents: Some(20_000),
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
    fn only_a_nota_a_contract_or_a_bill_restricts_the_undo() {
        use TicketLinkKind::*;
        let with = |change: fn(&mut TicketLinkDetail)| {
            let mut detail = TicketLinkDetail::default();
            change(&mut detail);
            Some(detail)
        };
        let contract = with(|detail| detail.contract_id = Some(Uuid::now_v7()));
        let fixation = with(|detail| detail.fixation_ids = vec![Uuid::now_v7()]);
        let bill = with(|detail| detail.title_id = Some(Uuid::now_v7()));

        for (kind, detail) in [
            (Nfe, None),
            (ServiceContract, None),
            (Title, None),
            (Sale, contract),
            (Sale, fixation),
            (Sale, bill.clone()),
            (Withdrawal, bill.clone()),
            (Freight, bill),
        ] {
            assert!(link(kind, detail).restricts_undo(), "{kind:?}");
        }
        for kind in [Sale, Withdrawal, Freight, HarvestClosing, ClosedHarvest] {
            assert!(!link(kind, None).restricts_undo(), "{kind:?}");
            assert!(!link(kind, with(|_| {})).restricts_undo(), "{kind:?}");
        }
        let split = TicketLink {
            allocated: true,
            ..link(Sale, None)
        };
        assert!(split.restricts_undo());
    }

    #[test]
    fn the_name_of_a_closed_harvest_is_not_a_number() {
        for (kind, number) in [
            (TicketLinkKind::Nfe, Some("1234")),
            (TicketLinkKind::Sale, Some("1234")),
            (TicketLinkKind::HarvestClosing, None),
            (TicketLinkKind::ClosedHarvest, None),
        ] {
            let link = TicketLink {
                reference: Some("1234".to_string()),
                ..link(kind, None)
            };
            assert_eq!(link.number(), number, "{kind:?}");
        }
    }

    #[test]
    fn a_link_without_amounts_keeps_everything_else() {
        let full = link(TicketLinkKind::Title, Some(titled(Some(TitleRole::Other))));

        let bare = full.showing(LinkAmounts::Hidden);

        let detail = bare.detail.as_ref().unwrap();
        assert_eq!(detail.title_amount_cents, None);
        assert_eq!(detail.title_settled_cents, None);
        assert_eq!(detail.title_advance_cents, None);
        assert_eq!(detail.title_id, full.detail.as_ref().unwrap().title_id);
        assert_eq!(bare.kind, full.kind);
        assert_eq!(bare.record_id, full.record_id);
    }
}
