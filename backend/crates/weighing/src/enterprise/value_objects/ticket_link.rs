use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TicketLinkKind {
    Nfe,
    Sale,
    Withdrawal,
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
    Freight => "freight",
    ServiceContract => "service_contract",
    HarvestClosing => "harvest_closing",
    ClosedHarvest => "closed_harvest",
    Title => "title",
});

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TicketLinkDetail {
    pub contract_id: Option<Uuid>,
    pub contract_number: Option<String>,
    pub fixation_ids: Vec<Uuid>,
    pub title_id: Option<Uuid>,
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
    pub fn blocks(&self) -> bool {
        let detail = self.detail.as_ref();
        let titled = detail.is_some_and(|detail| detail.title_id.is_some());
        match self.kind {
            TicketLinkKind::Sale => {
                titled
                    || detail.is_some_and(|detail| {
                        detail.contract_id.is_some() || !detail.fixation_ids.is_empty()
                    })
            }
            TicketLinkKind::Withdrawal => titled,
            TicketLinkKind::Nfe
            | TicketLinkKind::Freight
            | TicketLinkKind::ServiceContract
            | TicketLinkKind::HarvestClosing
            | TicketLinkKind::ClosedHarvest
            | TicketLinkKind::Title => true,
        }
    }
}

pub fn blocking(links: Vec<TicketLink>) -> Vec<TicketLink> {
    links.into_iter().filter(TicketLink::blocks).collect()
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

    #[test]
    fn every_kind_reads_back_as_itself() {
        for kind in TicketLinkKind::ALL {
            assert_eq!(kind.as_str().parse::<TicketLinkKind>().unwrap(), *kind);
        }
    }

    #[test]
    fn a_sale_without_contract_fixation_or_title_is_not_a_link() {
        assert!(!link(TicketLinkKind::Sale, None).blocks());
        assert!(!link(TicketLinkKind::Sale, Some(TicketLinkDetail::default())).blocks());
    }

    #[test]
    fn a_sale_with_a_contract_a_fixation_or_a_title_is_a_link() {
        for detail in [
            TicketLinkDetail {
                contract_id: Some(Uuid::now_v7()),
                ..TicketLinkDetail::default()
            },
            TicketLinkDetail {
                fixation_ids: vec![Uuid::now_v7()],
                ..TicketLinkDetail::default()
            },
            TicketLinkDetail {
                title_id: Some(Uuid::now_v7()),
                ..TicketLinkDetail::default()
            },
        ] {
            assert!(link(TicketLinkKind::Sale, Some(detail)).blocks());
        }
    }

    #[test]
    fn a_withdrawal_is_a_link_only_with_its_fee_title() {
        assert!(!link(TicketLinkKind::Withdrawal, None).blocks());
        assert!(
            link(
                TicketLinkKind::Withdrawal,
                Some(TicketLinkDetail {
                    title_id: Some(Uuid::now_v7()),
                    ..TicketLinkDetail::default()
                })
            )
            .blocks()
        );
    }

    #[test]
    fn an_nfe_a_freight_a_service_contract_a_closing_a_closed_harvest_and_a_title_always_block() {
        for kind in [
            TicketLinkKind::Nfe,
            TicketLinkKind::Freight,
            TicketLinkKind::ServiceContract,
            TicketLinkKind::HarvestClosing,
            TicketLinkKind::ClosedHarvest,
            TicketLinkKind::Title,
        ] {
            assert!(link(kind, None).blocks(), "{kind}");
        }
    }

    #[test]
    fn only_the_blocking_links_are_kept() {
        let kept = blocking(vec![
            link(TicketLinkKind::Sale, None),
            link(TicketLinkKind::Freight, None),
        ]);

        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].kind, TicketLinkKind::Freight);
    }
}
