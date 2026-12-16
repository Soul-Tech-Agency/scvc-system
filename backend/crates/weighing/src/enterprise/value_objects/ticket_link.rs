use uuid::Uuid;

use crate::enterprise::value_objects::direction::Direction;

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
    Encontro,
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
    Encontro => "encontro",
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
    fn title_role(&self) -> Option<TitleRole> {
        self.detail.as_ref().and_then(|detail| detail.title_role)
    }

    pub fn blocks(&self, direction: Direction) -> bool {
        let detail = self.detail.as_ref();
        let titled = detail.is_some_and(|detail| detail.title_id.is_some());
        let inbound = direction == Direction::Inbound;
        match self.kind {
            TicketLinkKind::Purchase => false,
            TicketLinkKind::Sale | TicketLinkKind::Withdrawal if inbound => false,
            TicketLinkKind::Sale => {
                titled
                    || detail.is_some_and(|detail| {
                        detail.contract_id.is_some() || !detail.fixation_ids.is_empty()
                    })
            }
            TicketLinkKind::Withdrawal => titled,
            TicketLinkKind::Title => self.title_role() != Some(TitleRole::PurchasePayable),
            TicketLinkKind::Nfe
            | TicketLinkKind::Freight
            | TicketLinkKind::ServiceContract
            | TicketLinkKind::HarvestClosing
            | TicketLinkKind::ClosedHarvest
            | TicketLinkKind::Encontro => true,
        }
    }

    pub fn without_amounts(&self) -> Self {
        let mut link = self.clone();
        if let Some(detail) = link.detail.as_mut() {
            detail.title_amount_cents = None;
            detail.title_settled_cents = None;
        }
        link
    }
}

pub fn blocking(links: Vec<TicketLink>, direction: Direction) -> Vec<TicketLink> {
    links
        .into_iter()
        .filter(|link| link.blocks(direction))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const IN: Direction = Direction::Inbound;
    const OUT: Direction = Direction::Outbound;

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
    fn a_sale_without_contract_fixation_or_title_is_not_a_link() {
        assert!(!link(TicketLinkKind::Sale, None).blocks(OUT));
        assert!(!link(TicketLinkKind::Sale, Some(TicketLinkDetail::default())).blocks(OUT));
    }

    #[test]
    fn a_sale_of_an_outgoing_ticket_with_a_contract_a_fixation_or_a_title_is_a_link() {
        for detail in [
            TicketLinkDetail {
                contract_id: Some(Uuid::now_v7()),
                ..TicketLinkDetail::default()
            },
            TicketLinkDetail {
                fixation_ids: vec![Uuid::now_v7()],
                ..TicketLinkDetail::default()
            },
            titled(Some(TitleRole::SaleReceivable)),
        ] {
            assert!(link(TicketLinkKind::Sale, Some(detail)).blocks(OUT));
        }
    }

    #[test]
    fn a_withdrawal_of_an_outgoing_ticket_is_a_link_only_with_its_fee_title() {
        assert!(!link(TicketLinkKind::Withdrawal, None).blocks(OUT));
        assert!(
            link(
                TicketLinkKind::Withdrawal,
                Some(titled(Some(TitleRole::WithdrawalFee)))
            )
            .blocks(OUT)
        );
    }

    #[test]
    fn purchases_their_fixations_funrural_and_payable_titles_never_block_an_incoming_ticket() {
        let fixed = TicketLinkDetail {
            contract_id: Some(Uuid::now_v7()),
            fixation_ids: vec![Uuid::now_v7()],
            ..titled(Some(TitleRole::PurchasePayable))
        };
        assert!(!link(TicketLinkKind::Purchase, Some(fixed.clone())).blocks(IN));
        assert!(!link(TicketLinkKind::Sale, Some(fixed.clone())).blocks(IN));
        assert!(!link(TicketLinkKind::Withdrawal, Some(fixed)).blocks(IN));
        assert!(
            !link(
                TicketLinkKind::Title,
                Some(titled(Some(TitleRole::PurchasePayable)))
            )
            .blocks(IN)
        );
    }

    #[test]
    fn another_title_still_blocks_an_incoming_ticket() {
        for role in [
            None,
            Some(TitleRole::Other),
            Some(TitleRole::SaleReceivable),
        ] {
            assert!(link(TicketLinkKind::Title, Some(titled(role))).blocks(IN));
        }
        assert!(link(TicketLinkKind::Title, None).blocks(IN));
    }

    #[test]
    fn an_nfe_a_freight_a_service_contract_a_closing_and_a_closed_harvest_always_block() {
        for kind in [
            TicketLinkKind::Nfe,
            TicketLinkKind::Freight,
            TicketLinkKind::ServiceContract,
            TicketLinkKind::HarvestClosing,
            TicketLinkKind::ClosedHarvest,
        ] {
            assert!(link(kind, None).blocks(IN), "{kind}");
            assert!(link(kind, None).blocks(OUT), "{kind}");
        }
    }

    #[test]
    fn only_the_blocking_links_of_the_direction_are_kept() {
        let kept = blocking(
            vec![
                link(TicketLinkKind::Sale, None),
                link(TicketLinkKind::Freight, None),
                link(TicketLinkKind::Purchase, None),
            ],
            IN,
        );

        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].kind, TicketLinkKind::Freight);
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
