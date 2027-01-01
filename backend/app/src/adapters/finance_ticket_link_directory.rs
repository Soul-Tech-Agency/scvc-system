use std::collections::HashMap;

use async_trait::async_trait;
use finance::{
    TicketCommercialLink, TicketCommercialLinkKind, TicketLinkTitleRole as FinanceTitleRole,
};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;
use weighing::{TicketLink, TicketLinkDetail, TicketLinkKind, TitleRole};

pub struct FinanceTicketLinkDirectory {
    pool: PgPool,
}

impl FinanceTicketLinkDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn kind(kind: TicketCommercialLinkKind) -> TicketLinkKind {
    match kind {
        TicketCommercialLinkKind::Sale => TicketLinkKind::Sale,
        TicketCommercialLinkKind::Withdrawal => TicketLinkKind::Withdrawal,
        TicketCommercialLinkKind::Freight => TicketLinkKind::Freight,
        TicketCommercialLinkKind::ServiceContract => TicketLinkKind::ServiceContract,
        TicketCommercialLinkKind::HarvestClosing => TicketLinkKind::HarvestClosing,
        TicketCommercialLinkKind::ClosedHarvest => TicketLinkKind::ClosedHarvest,
        TicketCommercialLinkKind::Title => TicketLinkKind::Title,
    }
}

fn title_role(role: FinanceTitleRole) -> TitleRole {
    match role {
        FinanceTitleRole::SaleReceivable => TitleRole::SaleReceivable,
        FinanceTitleRole::WithdrawalFee => TitleRole::WithdrawalFee,
        FinanceTitleRole::FreightPayable => TitleRole::Other,
    }
}

fn detail(link: &TicketCommercialLink) -> Option<TicketLinkDetail> {
    if link.contract_id.is_none() && link.fixations.is_empty() && link.title.is_none() {
        return None;
    }
    Some(TicketLinkDetail {
        contract_id: link.contract_id,
        contract_number: link.contract_number.clone(),
        fixation_ids: link.fixations.iter().map(|fixation| fixation.id).collect(),
        title_id: link.title.map(|title| title.id),
        title_role: link.title.map(|title| title_role(title.role)),
        title_amount_cents: link.title.map(|title| title.amount_cents),
        title_settled_cents: link.title.map(|title| title.settled_cents),
        title_advance_cents: link
            .title
            .map(|title| title.advance_cents)
            .filter(|amount| *amount > 0),
        ..TicketLinkDetail::default()
    })
}

#[async_trait]
impl weighing::TicketLinkDirectory for FinanceTicketLinkDirectory {
    async fn links(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
    ) -> Result<Vec<TicketLink>, UseCaseError> {
        let commercial =
            finance::ticket_commercial_links(&self.pool, company_id, ticket_id).await?;

        let sale_ids: Vec<Uuid> = commercial
            .iter()
            .filter(|link| link.kind == TicketCommercialLinkKind::Sale)
            .map(|link| link.record_id)
            .collect();
        let invoices =
            fiscal::active_issued_invoices_for_sales(&self.pool, company_id, &sale_ids).await?;

        let harvest_ids: Vec<Uuid> = commercial
            .iter()
            .filter_map(|link| link.harvest_id)
            .collect();
        let harvest_names: HashMap<Uuid, String> = if harvest_ids.is_empty() {
            HashMap::new()
        } else {
            inventory::find_harvests(&self.pool, company_id, &harvest_ids)
                .await?
                .into_iter()
                .map(|harvest| (harvest.id, harvest.name))
                .collect()
        };

        let mut links: Vec<TicketLink> = invoices
            .into_iter()
            .map(|invoice| TicketLink {
                kind: TicketLinkKind::Nfe,
                reference: Some(invoice.number.clone()),
                record_id: Some(invoice.invoice_id),
                detail: Some(TicketLinkDetail {
                    number: Some(invoice.number),
                    series: Some(invoice.series),
                    status: Some(invoice.status.as_str().to_string()),
                    ..TicketLinkDetail::default()
                }),
                allocated: false,
            })
            .collect();
        links.extend(commercial.iter().map(|link| {
            let reference = match link.harvest_id {
                Some(harvest_id) => harvest_names.get(&harvest_id).cloned(),
                None => link.reference.clone(),
            };
            TicketLink {
                kind: kind(link.kind),
                reference,
                record_id: Some(link.record_id),
                detail: detail(link),
                allocated: link.allocated,
            }
        }));
        Ok(links)
    }

    async fn received_note(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
    ) -> Result<Option<TicketLink>, UseCaseError> {
        let note = fiscal::find_note_of_ticket(&self.pool, company_id, ticket_id).await?;
        Ok(note.map(|note| TicketLink {
            kind: TicketLinkKind::Nfe,
            reference: Some(note.number),
            record_id: Some(note.id),
            detail: None,
            allocated: false,
        }))
    }
}

#[cfg(test)]
mod tests {
    use finance::{TicketLinkContractKind, TicketLinkFixation, TicketLinkTitle};
    use weighing::TicketLinkDirectory;

    use super::*;
    use crate::adapters::testing::harvest_of;

    #[test]
    fn every_finance_kind_and_title_role_has_its_weighing_twin() {
        assert_eq!(
            kind(TicketCommercialLinkKind::HarvestClosing),
            TicketLinkKind::HarvestClosing
        );
        assert_eq!(
            kind(TicketCommercialLinkKind::ClosedHarvest),
            TicketLinkKind::ClosedHarvest
        );
        assert_eq!(kind(TicketCommercialLinkKind::Title), TicketLinkKind::Title);
        assert_eq!(
            title_role(FinanceTitleRole::SaleReceivable),
            TitleRole::SaleReceivable
        );
        assert_eq!(
            title_role(FinanceTitleRole::WithdrawalFee),
            TitleRole::WithdrawalFee
        );
        assert_eq!(
            title_role(FinanceTitleRole::FreightPayable),
            TitleRole::Other
        );
    }

    #[test]
    fn a_sale_carries_its_contract_fixations_and_title_amounts() {
        let (contract_id, fixation_id, title_id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let link = TicketCommercialLink {
            contract_id: Some(contract_id),
            contract_number: Some("CV-7".to_string()),
            fixations: vec![TicketLinkFixation {
                id: fixation_id,
                contract_kind: TicketLinkContractKind::Sale,
            }],
            title: Some(TicketLinkTitle {
                id: title_id,
                role: FinanceTitleRole::SaleReceivable,
                amount_cents: 150_000,
                settled_cents: 50_000,
                advance_cents: 20_000,
            }),
            ..TicketCommercialLink::new(TicketCommercialLinkKind::Sale, Uuid::now_v7())
        };

        assert_eq!(
            detail(&link),
            Some(TicketLinkDetail {
                contract_id: Some(contract_id),
                contract_number: Some("CV-7".to_string()),
                fixation_ids: vec![fixation_id],
                title_id: Some(title_id),
                title_role: Some(TitleRole::SaleReceivable),
                title_amount_cents: Some(150_000),
                title_settled_cents: Some(50_000),
                title_advance_cents: Some(20_000),
                ..TicketLinkDetail::default()
            })
        );
    }

    #[test]
    fn a_title_with_nothing_deducted_says_nothing_of_an_advance() {
        let link = TicketCommercialLink {
            title: Some(TicketLinkTitle {
                id: Uuid::now_v7(),
                role: FinanceTitleRole::SaleReceivable,
                amount_cents: 150_000,
                settled_cents: 50_000,
                advance_cents: 0,
            }),
            ..TicketCommercialLink::new(TicketCommercialLinkKind::Sale, Uuid::now_v7())
        };

        assert_eq!(detail(&link).unwrap().title_advance_cents, None);
    }

    #[test]
    fn a_link_without_contract_fixation_or_title_has_no_detail() {
        let link =
            TicketCommercialLink::new(TicketCommercialLinkKind::ServiceContract, Uuid::now_v7());

        assert_eq!(detail(&link), None);
    }

    async fn closing_with_ticket(
        pool: &PgPool,
        company_id: Uuid,
        harvest_id: Uuid,
        ticket_id: Uuid,
    ) -> Uuid {
        let closing_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.harvest_closings (id, company_id, harvest_id, closed_at, closed_by, partial)
             VALUES ($1, $2, $3, now(), $4, false)",
        )
        .bind(closing_id)
        .bind(company_id)
        .bind(harvest_id)
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.harvest_closing_tickets
               (closing_id, ticket_id, product_id, quantity, second_weighing_at)
             VALUES ($1, $2, $3, 1000, now())",
        )
        .bind(closing_id)
        .bind(ticket_id)
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        closing_id
    }

    #[sqlx::test]
    async fn a_harvest_closing_is_named_after_its_harvest(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        finance::migrate(&pool).await.unwrap();
        fiscal::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let ticket_id = Uuid::now_v7();
        let soy = harvest_of(&pool, company_id, "Soja 2025/26", "soybean").await;
        let closing_id = closing_with_ticket(&pool, company_id, soy, ticket_id).await;

        let links = FinanceTicketLinkDirectory::new(pool)
            .links(company_id, ticket_id)
            .await
            .unwrap();

        assert_eq!(
            links,
            vec![TicketLink {
                kind: TicketLinkKind::HarvestClosing,
                reference: Some("Soja 2025/26".to_string()),
                record_id: Some(closing_id),
                detail: None,
                allocated: false,
            }]
        );
    }

    #[sqlx::test]
    async fn a_sale_split_between_contracts_restricts_the_undo_and_shows_no_contract(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        finance::migrate(&pool).await.unwrap();
        fiscal::migrate(&pool).await.unwrap();
        let (company_id, ticket_id, sale_id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let (first, second) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "INSERT INTO finance.contracts
               (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing,
                payment_modality, delivery_from, delivery_until, created_at, number)
             VALUES ('{first}', '{company_id}', 'sale', '{first}', '{first}', '{first}', 60000,
                     'to_be_fixed', 'on_delivery', '2026-01-01', '2026-12-31', now(), 'CT-7'),
                    ('{second}', '{company_id}', 'sale', '{second}', '{first}', '{first}', 60000,
                     'to_be_fixed', 'on_delivery', '2026-01-01', '2026-12-31', now(), 'CT-8');
             INSERT INTO finance.sales
               (id, company_id, movement_id, movement_kind, ticket_id, product_id, quantity,
                sold_on, occurred_at, status, created_at)
             VALUES ('{sale_id}', '{company_id}', '{sale_id}', 'exit', '{ticket_id}', '{first}',
                     60000, '2026-03-04', now(), 'pending', now());
             INSERT INTO finance.sale_allocations
               (id, company_id, sale_id, contract_id, quantity, position, created_at)
             VALUES ('{first}', '{company_id}', '{sale_id}', '{first}', 40000, 1, now()),
                    ('{second}', '{company_id}', '{sale_id}', '{second}', 20000, 2, now());"
        )))
        .execute(&pool)
        .await
        .unwrap();

        let links = FinanceTicketLinkDirectory::new(pool)
            .links(company_id, ticket_id)
            .await
            .unwrap();

        assert!(links[0].restricts_undo());
        assert_eq!(
            links,
            vec![TicketLink {
                kind: TicketLinkKind::Sale,
                reference: None,
                record_id: Some(sale_id),
                detail: None,
                allocated: true,
            }]
        );
    }

    #[sqlx::test]
    async fn a_ticket_of_another_company_has_no_links(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        finance::migrate(&pool).await.unwrap();
        fiscal::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let ticket_id = Uuid::now_v7();
        let soy = harvest_of(&pool, company_id, "Soja 2025/26", "soybean").await;
        closing_with_ticket(&pool, company_id, soy, ticket_id).await;

        let links = FinanceTicketLinkDirectory::new(pool)
            .links(Uuid::now_v7(), ticket_id)
            .await
            .unwrap();

        assert!(links.is_empty());
    }

    #[sqlx::test]
    async fn the_note_tied_to_a_ticket_is_only_its_companys(pool: PgPool) {
        fiscal::migrate(&pool).await.unwrap();
        let (company_id, note, ticket_id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "INSERT INTO fiscal.invoices
               (id, company_id, direction, kind, number, issuer_document, issuer_name, issued_on,
                total, created_at)
             VALUES ('{note}', '{company_id}', 'received', 'other', '4820', '45723174000110',
                     'João da Silva', '2026-10-28', 3000000, now());
             INSERT INTO fiscal.invoice_tickets
               (invoice_id, ticket_id, company_id, ticket_code, created_at)
             VALUES ('{note}', '{ticket_id}', '{company_id}', '48213', now());"
        )))
        .execute(&pool)
        .await
        .unwrap();
        let directory = FinanceTicketLinkDirectory::new(pool);

        let own = directory.received_note(company_id, ticket_id).await;
        let others = directory.received_note(Uuid::now_v7(), ticket_id).await;

        assert_eq!(own.unwrap().unwrap().record_id, Some(note));
        assert_eq!(others.unwrap(), None);
    }
}
