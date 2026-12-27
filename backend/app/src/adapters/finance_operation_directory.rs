use async_trait::async_trait;
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::ChecksPool;
use super::fiscal_pending_ports::not_integrated;

pub struct FinanceOperationDirectory {
    pool: PgPool,
    titles: PgPool,
}

impl FinanceOperationDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self {
            titles: pool.clone(),
            pool,
        }
    }

    /// `fiscal` asks for a note's title with a transaction open.
    pub fn checking_titles_on(mut self, checks: &ChecksPool) -> Self {
        self.titles = checks.0.clone();
        self
    }
}

fn operation_kind(kind: fiscal::OperationKind) -> Result<finance::OperationKind, UseCaseError> {
    match kind {
        fiscal::OperationKind::Sale => Ok(finance::OperationKind::Sale),
        fiscal::OperationKind::Purchase => Ok(finance::OperationKind::Purchase),
        fiscal::OperationKind::Freight => Ok(finance::OperationKind::Freight),
        fiscal::OperationKind::InputPurchase => Ok(finance::OperationKind::InputPurchase),
        fiscal::OperationKind::Title => {
            Err(not_integrated("FinanceDirectory::operation_ids(title)"))
        }
    }
}

fn title_kind(kind: &str) -> Result<fiscal::TitleKind, UseCaseError> {
    match kind {
        "payable" => Ok(fiscal::TitleKind::Payable),
        "receivable" => Ok(fiscal::TitleKind::Receivable),
        _ => Err(UseCaseError::Repository(RepositoryError::Unexpected(
            "finance answered a title kind fiscal does not know".into(),
        ))),
    }
}

fn freight_terms(terms: &str) -> Result<fiscal::FreightTerms, UseCaseError> {
    match terms {
        "cif" => Ok(fiscal::FreightTerms::Cif),
        "fob" => Ok(fiscal::FreightTerms::Fob),
        _ => Err(UseCaseError::Repository(RepositoryError::Unexpected(
            "finance answered freight terms fiscal does not know".into(),
        ))),
    }
}

fn sale_info(sale: finance::SaleSummary) -> Result<fiscal::SaleInfo, UseCaseError> {
    let freight = sale
        .freight
        .map(|freight| {
            Ok::<_, UseCaseError>(fiscal::FreightInfo {
                terms: freight_terms(&freight.terms)?,
                carrier_id: freight.carrier_id,
            })
        })
        .transpose()?;

    Ok(fiscal::SaleInfo {
        id: sale.id,
        buyer_id: sale.buyer_id,
        product_id: sale.product_id,
        quantity: sale.quantity,
        sold_on: sale.sold_on,
        ticket_id: sale.ticket_id,
        status: sale.status,
        fully_priced: sale.fully_priced,
        items: sale
            .items
            .into_iter()
            .map(|item| fiscal::SaleItemInfo {
                quantity: item.quantity,
                price_per_sack: item.price_per_sack,
                value: item.value,
            })
            .collect(),
        value: sale.value,
        installments: sale
            .installments
            .into_iter()
            .map(|installment| fiscal::InstallmentInfo {
                due_on: installment.due_on,
                amount: installment.amount,
            })
            .collect(),
        freight,
    })
}

#[async_trait]
impl fiscal::FinanceDirectory for FinanceOperationDirectory {
    async fn sales(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<fiscal::SaleInfo>, UseCaseError> {
        finance::find_sales(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(sale_info)
            .collect()
    }

    async fn operation_ids(
        &self,
        company_id: Uuid,
        kind: fiscal::OperationKind,
        ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(finance::find_operation_ids(&self.pool, company_id, operation_kind(kind)?, ids).await?)
    }

    async fn matching_operations(
        &self,
        _company_id: Uuid,
        _queries: &[fiscal::MatchQuery],
        _visibility: fiscal::Visibility,
    ) -> Result<Vec<fiscal::OperationMatch>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn title_by_fiscal_invoice(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Option<fiscal::TitleRef>, UseCaseError> {
        finance::find_title_by_fiscal_invoice(&self.titles, company_id, invoice_id)
            .await?
            .map(|title| {
                Ok(fiscal::TitleRef {
                    id: title.id,
                    kind: title_kind(&title.kind)?,
                    description: title.description,
                    payroll: title.payroll,
                })
            })
            .transpose()
    }

    async fn payroll_titles(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(finance::find_payroll_title_ids(&self.pool, company_id, title_ids).await?)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode};
    use chrono::NaiveDate;
    use fiscal::FinanceDirectory;
    use serde_json::{Value, json};
    use shared_kernel::nfe::check_digit;
    use shared_kernel::storage::InMemoryFileStorage;
    use sqlx::postgres::PgPoolOptions;
    use tower::ServiceExt;

    use super::*;
    use crate::adapters::fiscal_pending_ports::refused_by;
    use crate::adapters::fiscal_ports;
    use crate::adapters::testing::as_owner;

    fn summary(freight: Option<finance::SaleSummaryFreight>) -> finance::SaleSummary {
        finance::SaleSummary {
            id: Uuid::now_v7(),
            version: 0,
            buyer_id: Some(Uuid::now_v7()),
            product_id: Uuid::now_v7(),
            quantity: 30_000_000,
            sold_on: NaiveDate::from_ymd_opt(2026, 10, 13).unwrap(),
            ticket_id: Some(Uuid::now_v7()),
            status: "priced".to_string(),
            fully_priced: true,
            items: vec![finance::SaleSummaryItem {
                quantity: 30_000_000,
                price_per_sack: 13_250,
                value: 6_625_000,
            }],
            value: 6_625_000,
            installments: vec![finance::SaleSummaryInstallment {
                due_on: NaiveDate::from_ymd_opt(2026, 11, 13).unwrap(),
                amount: 6_625_000,
            }],
            freight,
            contract_buyer_ids: Vec::new(),
        }
    }

    #[test]
    fn a_sale_keeps_every_field_finance_answered() {
        let carrier_id = Uuid::now_v7();
        let sale = summary(Some(finance::SaleSummaryFreight {
            terms: "fob".to_string(),
            carrier_id,
        }));

        let info = sale_info(sale.clone()).unwrap();

        assert_eq!(
            info,
            fiscal::SaleInfo {
                id: sale.id,
                buyer_id: sale.buyer_id,
                product_id: sale.product_id,
                quantity: 30_000_000,
                sold_on: sale.sold_on,
                ticket_id: sale.ticket_id,
                status: "priced".to_string(),
                fully_priced: true,
                items: vec![fiscal::SaleItemInfo {
                    quantity: 30_000_000,
                    price_per_sack: 13_250,
                    value: 6_625_000,
                }],
                value: 6_625_000,
                installments: vec![fiscal::InstallmentInfo {
                    due_on: NaiveDate::from_ymd_opt(2026, 11, 13).unwrap(),
                    amount: 6_625_000,
                }],
                freight: Some(fiscal::FreightInfo {
                    terms: fiscal::FreightTerms::Fob,
                    carrier_id,
                }),
            }
        );
        assert!(sale_info(summary(None)).unwrap().freight.is_none());
    }

    #[test]
    fn freight_terms_are_cif_or_fob_and_anything_else_is_unexpected() {
        assert_eq!(freight_terms("cif").unwrap(), fiscal::FreightTerms::Cif);
        assert_eq!(freight_terms("fob").unwrap(), fiscal::FreightTerms::Fob);
        assert!(matches!(
            sale_info(summary(Some(finance::SaleSummaryFreight {
                terms: "ex_works".to_string(),
                carrier_id: Uuid::now_v7(),
            }))),
            Err(UseCaseError::Repository(RepositoryError::Unexpected(_)))
        ));
    }

    #[test]
    fn every_operation_kind_of_fiscal_maps_to_the_same_one_of_finance() {
        assert_eq!(
            [
                fiscal::OperationKind::Sale,
                fiscal::OperationKind::Purchase,
                fiscal::OperationKind::Freight,
                fiscal::OperationKind::InputPurchase,
            ]
            .map(|kind| operation_kind(kind).unwrap()),
            [
                finance::OperationKind::Sale,
                finance::OperationKind::Purchase,
                finance::OperationKind::Freight,
                finance::OperationKind::InputPurchase,
            ]
        );
    }

    #[sqlx::test]
    async fn operation_ids_of_titles_are_refused_until_integrated(pool: PgPool) {
        let directory = FinanceOperationDirectory::new(pool);

        let answer = directory
            .operation_ids(
                Uuid::now_v7(),
                fiscal::OperationKind::Title,
                &[Uuid::now_v7()],
            )
            .await;

        assert_eq!(
            refused_by(answer.unwrap_err()),
            Some("FinanceDirectory::operation_ids(title)")
        );
    }

    #[test]
    fn a_title_is_payable_or_receivable_and_anything_else_is_unexpected() {
        assert_eq!(title_kind("payable").unwrap(), fiscal::TitleKind::Payable);
        assert_eq!(
            title_kind("receivable").unwrap(),
            fiscal::TitleKind::Receivable
        );
        assert!(matches!(
            title_kind("loan"),
            Err(UseCaseError::Repository(RepositoryError::Unexpected(_)))
        ));
    }

    #[sqlx::test]
    async fn matching_operations_answer_no_suggestion(pool: PgPool) {
        let directory = FinanceOperationDirectory::new(pool);

        let answer = directory
            .matching_operations(
                Uuid::now_v7(),
                &[fiscal::MatchQuery {
                    partner_id: Uuid::now_v7(),
                    total: 6_625_000,
                    role: shared_kernel::nfe::CompanyRole::Recipient,
                    issued_on: NaiveDate::from_ymd_opt(2026, 10, 13).unwrap(),
                }],
                fiscal::Visibility {
                    titles: true,
                    payroll: true,
                },
            )
            .await;

        assert!(answer.unwrap().is_empty());
    }

    async fn manual_payable(
        pool: &PgPool,
        company_id: Uuid,
        payroll: bool,
        invoice_id: Option<Uuid>,
    ) -> Uuid {
        let category_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.categories (id, company_id, name, kind, is_payroll, created_at)
             VALUES ($1, $2, $3, 'expense', $4, now())",
        )
        .bind(category_id)
        .bind(company_id)
        .bind(format!("Despesa {category_id}"))
        .bind(payroll)
        .execute(pool)
        .await
        .unwrap();
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, created_at,
                fiscal_invoice_id)
             VALUES ($1, $2, 'payable', $3, 'Conta manual', $4, 'manual', now(), $5)",
        )
        .bind(id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(category_id)
        .bind(invoice_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
             VALUES ($1, $2, 1, DATE '2026-12-01', 150000, 0)",
        )
        .bind(id)
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test]
    async fn the_title_made_from_a_note_and_the_payroll_ones_are_told_by_company(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let invoice_id = Uuid::now_v7();
        let made = manual_payable(&pool, company_id, false, Some(invoice_id)).await;
        let payroll = manual_payable(&pool, company_id, true, None).await;
        let directory = FinanceOperationDirectory::new(pool);

        let title = directory
            .title_by_fiscal_invoice(company_id, invoice_id)
            .await
            .unwrap()
            .unwrap();
        let elsewhere = directory
            .title_by_fiscal_invoice(Uuid::now_v7(), invoice_id)
            .await
            .unwrap();
        let none = directory
            .title_by_fiscal_invoice(company_id, Uuid::now_v7())
            .await
            .unwrap();
        let payrolls = directory
            .payroll_titles(company_id, &[made, payroll])
            .await
            .unwrap();
        let other_company = directory
            .payroll_titles(Uuid::now_v7(), &[made, payroll])
            .await
            .unwrap();

        assert_eq!(
            title,
            fiscal::TitleRef {
                id: made,
                kind: fiscal::TitleKind::Payable,
                description: "Conta manual".to_string(),
                payroll: false,
            }
        );
        assert!(elsewhere.is_none() && none.is_none());
        assert_eq!(payrolls, vec![payroll]);
        assert!(other_company.is_empty());
    }

    struct Seeded {
        company_id: Uuid,
        category_id: Uuid,
    }

    async fn seeded(pool: &PgPool) -> Seeded {
        finance::migrate(pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let category_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
             VALUES ($1, $2, 'Venda de grão', 'income', now())",
        )
        .bind(category_id)
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        Seeded {
            company_id,
            category_id,
        }
    }

    async fn sale_row(
        pool: &PgPool,
        company_id: Uuid,
        status: &str,
        ticket_id: Option<Uuid>,
        buyer_id: Option<Uuid>,
    ) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.sales
               (id, company_id, movement_id, movement_kind, ticket_id, buyer_id, product_id,
                quantity, sold_on, occurred_at, status, created_at)
             VALUES ($1, $2, $3, 'exit', $4, $5, $6, 30000000, DATE '2026-10-13',
                     TIMESTAMPTZ '2026-10-13T17:55:00Z', $7, now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(ticket_id)
        .bind(buyer_id)
        .bind(Uuid::now_v7())
        .bind(status)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    async fn priced_item(pool: &PgPool, sale_id: Uuid) {
        sqlx::query(
            "INSERT INTO finance.sale_items (sale_id, line, quantity, price_per_sack, value)
             VALUES ($1, 1, 30000000, 13250, 6625000)",
        )
        .bind(sale_id)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn unpriced_item(pool: &PgPool, sale_id: Uuid) {
        sqlx::query(
            "INSERT INTO finance.sale_items (sale_id, line, quantity) VALUES ($1, 1, 30000000)",
        )
        .bind(sale_id)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn receivable(
        pool: &PgPool,
        seeded: &Seeded,
        sale_id: Uuid,
        installments: &[(i16, &str, i64)],
    ) {
        let title_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, origin_id, created_at)
             VALUES ($1, $2, 'receivable', $3, 'Venda', $4, 'sale', $5, now())",
        )
        .bind(title_id)
        .bind(seeded.company_id)
        .bind(Uuid::now_v7())
        .bind(seeded.category_id)
        .bind(sale_id)
        .execute(pool)
        .await
        .unwrap();
        for (number, due_on, amount) in installments {
            sqlx::query(
                "INSERT INTO finance.installments (title_id, number, due_on, amount, settled)
                 VALUES ($1, $2, $3::date, $4, 0)",
            )
            .bind(title_id)
            .bind(number)
            .bind(due_on)
            .bind(amount)
            .execute(pool)
            .await
            .unwrap();
        }
    }

    async fn freight_row(
        pool: &PgPool,
        company_id: Uuid,
        ticket_id: Uuid,
        carrier_id: Uuid,
        terms: &str,
        removed: bool,
    ) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.freights
               (id, company_id, ticket_id, carrier_id, terms, company_pays, created_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5, false, now(), CASE WHEN $6 THEN now() END)",
        )
        .bind(id)
        .bind(company_id)
        .bind(ticket_id)
        .bind(carrier_id)
        .bind(terms)
        .bind(removed)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test]
    async fn a_priced_sale_comes_with_its_items_installments_in_order_and_freight_terms(
        pool: PgPool,
    ) {
        let seeded = seeded(&pool).await;
        let company_id = seeded.company_id;
        let ticket_id = Uuid::now_v7();
        let buyer_id = Uuid::now_v7();
        let carrier_id = Uuid::now_v7();
        let sale_id = sale_row(&pool, company_id, "priced", Some(ticket_id), Some(buyer_id)).await;
        priced_item(&pool, sale_id).await;
        receivable(
            &pool,
            &seeded,
            sale_id,
            &[(2, "2026-12-13", 3_625_000), (1, "2026-11-13", 3_000_000)],
        )
        .await;
        freight_row(&pool, company_id, ticket_id, carrier_id, "fob", false).await;
        let directory = FinanceOperationDirectory::new(pool);

        let sales = directory
            .sales(company_id, &[sale_id, Uuid::now_v7()])
            .await
            .unwrap();

        assert_eq!(sales.len(), 1);
        let sale = &sales[0];
        assert_eq!(sale.id, sale_id);
        assert_eq!(sale.buyer_id, Some(buyer_id));
        assert_eq!(sale.ticket_id, Some(ticket_id));
        assert_eq!(sale.quantity, 30_000_000);
        assert_eq!(sale.sold_on, NaiveDate::from_ymd_opt(2026, 10, 13).unwrap());
        assert_eq!(sale.status, "priced");
        assert!(sale.fully_priced);
        assert_eq!(
            sale.items,
            [fiscal::SaleItemInfo {
                quantity: 30_000_000,
                price_per_sack: 13_250,
                value: 6_625_000,
            }]
        );
        assert_eq!(sale.value, 6_625_000);
        assert_eq!(
            sale.installments,
            [
                fiscal::InstallmentInfo {
                    due_on: NaiveDate::from_ymd_opt(2026, 11, 13).unwrap(),
                    amount: 3_000_000,
                },
                fiscal::InstallmentInfo {
                    due_on: NaiveDate::from_ymd_opt(2026, 12, 13).unwrap(),
                    amount: 3_625_000,
                },
            ]
        );
        assert_eq!(
            sale.freight,
            Some(fiscal::FreightInfo {
                terms: fiscal::FreightTerms::Fob,
                carrier_id,
            })
        );
        assert!(sale.is_priced());
    }

    #[sqlx::test]
    async fn a_pending_sale_has_no_items_no_installments_and_is_not_ready_to_invoice(pool: PgPool) {
        let seeded = seeded(&pool).await;
        let sale_id = sale_row(&pool, seeded.company_id, "pending", None, None).await;
        unpriced_item(&pool, sale_id).await;
        let directory = FinanceOperationDirectory::new(pool);

        let sales = directory
            .sales(seeded.company_id, &[sale_id])
            .await
            .unwrap();

        assert_eq!(sales.len(), 1);
        assert_eq!(sales[0].status, "pending");
        assert!(!sales[0].fully_priced);
        assert!(sales[0].buyer_id.is_none());
        assert!(sales[0].items.is_empty());
        assert!(sales[0].installments.is_empty());
        assert!(sales[0].freight.is_none());
        assert_eq!(sales[0].value, 0);
        assert!(!sales[0].is_priced());
    }

    #[sqlx::test]
    async fn a_sale_of_another_company_is_not_found_and_its_freight_never_crosses_over(
        pool: PgPool,
    ) {
        let seeded = seeded(&pool).await;
        let ticket_id = Uuid::now_v7();
        let sale_id = sale_row(&pool, seeded.company_id, "priced", Some(ticket_id), None).await;
        priced_item(&pool, sale_id).await;
        let other_company = Uuid::now_v7();
        freight_row(
            &pool,
            other_company,
            ticket_id,
            Uuid::now_v7(),
            "cif",
            false,
        )
        .await;
        freight_row(
            &pool,
            seeded.company_id,
            ticket_id,
            Uuid::now_v7(),
            "cif",
            true,
        )
        .await;
        let directory = FinanceOperationDirectory::new(pool);

        let of_other_company = directory.sales(other_company, &[sale_id]).await.unwrap();
        let own = directory
            .sales(seeded.company_id, &[sale_id])
            .await
            .unwrap();

        assert!(of_other_company.is_empty());
        assert_eq!(own.len(), 1);
        assert!(own[0].freight.is_none());
    }

    #[sqlx::test]
    async fn the_cif_freight_of_the_ticket_becomes_the_cif_terms(pool: PgPool) {
        let seeded = seeded(&pool).await;
        let ticket_id = Uuid::now_v7();
        let carrier_id = Uuid::now_v7();
        let sale_id = sale_row(&pool, seeded.company_id, "priced", Some(ticket_id), None).await;
        priced_item(&pool, sale_id).await;
        freight_row(
            &pool,
            seeded.company_id,
            ticket_id,
            carrier_id,
            "cif",
            false,
        )
        .await;
        let directory = FinanceOperationDirectory::new(pool);

        let sales = directory
            .sales(seeded.company_id, &[sale_id])
            .await
            .unwrap();

        assert_eq!(
            sales[0].freight,
            Some(fiscal::FreightInfo {
                terms: fiscal::FreightTerms::Cif,
                carrier_id,
            })
        );
    }

    #[sqlx::test]
    async fn the_operation_ids_are_those_of_the_kind_and_the_company_without_removed_freights(
        pool: PgPool,
    ) {
        let seeded = seeded(&pool).await;
        let company_id = seeded.company_id;
        let other_company = Uuid::now_v7();
        let sale = sale_row(&pool, company_id, "pending", None, None).await;
        let other_sale = sale_row(&pool, other_company, "pending", None, None).await;
        let purchase = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.purchases
               (id, company_id, producer_id, product_id, quantity, purchased_on, status, created_at)
             VALUES ($1, $2, $3, $4, 1000, DATE '2026-10-13', 'pending', now())",
        )
        .bind(purchase)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        let input_purchase = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.input_purchases
               (id, company_id, supplier_id, purchased_on, category_id, status, created_at)
             VALUES ($1, $2, $3, DATE '2026-10-13', $4, 'registered', now())",
        )
        .bind(input_purchase)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(seeded.category_id)
        .execute(&pool)
        .await
        .unwrap();
        let freight = freight_row(
            &pool,
            company_id,
            Uuid::now_v7(),
            Uuid::now_v7(),
            "cif",
            false,
        )
        .await;
        let removed_freight = freight_row(
            &pool,
            company_id,
            Uuid::now_v7(),
            Uuid::now_v7(),
            "cif",
            true,
        )
        .await;
        let everything = [
            sale,
            other_sale,
            purchase,
            input_purchase,
            freight,
            removed_freight,
        ];
        let directory = FinanceOperationDirectory::new(pool);

        let mut found = Vec::new();
        for kind in [
            fiscal::OperationKind::Sale,
            fiscal::OperationKind::Purchase,
            fiscal::OperationKind::InputPurchase,
            fiscal::OperationKind::Freight,
        ] {
            found.push(
                directory
                    .operation_ids(company_id, kind, &everything)
                    .await
                    .unwrap(),
            );
        }

        assert_eq!(
            found,
            [
                vec![sale],
                vec![purchase],
                vec![input_purchase],
                vec![freight]
            ]
        );
    }

    #[sqlx::test]
    async fn operations_not_in_the_company_are_not_found(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let directory = FinanceOperationDirectory::new(pool);
        let company_id = Uuid::now_v7();

        assert!(
            directory
                .sales(company_id, &[Uuid::now_v7()])
                .await
                .unwrap()
                .is_empty()
        );
        for kind in [
            fiscal::OperationKind::Sale,
            fiscal::OperationKind::Purchase,
            fiscal::OperationKind::Freight,
            fiscal::OperationKind::InputPurchase,
        ] {
            assert!(
                directory
                    .operation_ids(company_id, kind, &[Uuid::now_v7()])
                    .await
                    .unwrap()
                    .is_empty()
            );
        }
    }

    const BOUNDARY: &str = "checks-boundary";

    struct OneConnection {
        router: axum::Router,
        owner: Uuid,
        company_id: Uuid,
        purchase_id: Uuid,
        access_key: String,
    }

    impl OneConnection {
        /// `fiscal` over a main pool of one connection, with a purchase to link a note to.
        async fn start(pool: &PgPool) -> Self {
            party::migrate(pool).await.unwrap();
            finance::migrate(pool).await.unwrap();
            fiscal::migrate(pool).await.unwrap();
            let (company_id, purchase_id) = (Uuid::now_v7(), Uuid::now_v7());
            sqlx::query(
                "INSERT INTO finance.purchases
                   (id, company_id, producer_id, product_id, quantity, purchased_on, status, created_at)
                 VALUES ($1, $2, $3, $4, 1000, DATE '2026-10-01', 'pending', now())",
            )
            .bind(purchase_id)
            .bind(company_id)
            .bind(Uuid::now_v7())
            .bind(Uuid::now_v7())
            .execute(pool)
            .await
            .unwrap();
            let single = PgPoolOptions::new()
                .max_connections(1)
                .acquire_timeout(Duration::from_secs(5))
                .connect_lazy_with(pool.connect_options().as_ref().clone());
            let router = fiscal::router(
                single.clone(),
                fiscal_ports(&single, &ChecksPool::new(&single)),
                fiscal::FiscalGateways::new([7; 32]).unwrap(),
                Arc::new(InMemoryFileStorage::default()),
                false,
            );
            let body = "4126104572317400011055001000000078100000078";
            let digit = check_digit(body.as_bytes());
            Self {
                router,
                owner: Uuid::now_v7(),
                company_id,
                purchase_id,
                access_key: format!("{body}{digit}"),
            }
        }

        async fn send(
            &self,
            request: axum::http::request::Builder,
            body: Vec<u8>,
        ) -> (StatusCode, Value) {
            let response = self
                .router
                .clone()
                .oneshot(
                    as_owner(request, self.owner, self.company_id)
                        .body(Body::from(body))
                        .unwrap(),
                )
                .await
                .unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (
                status,
                serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            )
        }

        async fn attach(&self, link: &[(&str, &str)]) -> (StatusCode, Value) {
            let fields = [
                ("pdf", "%PDF-1.4"),
                ("kind", "nfe"),
                ("access_key", self.access_key.as_str()),
                ("number", "78"),
                ("series", "1"),
                ("issuer_name", "Agropecuária São João"),
                ("issuer_document", "45723174000110"),
                ("issued_on", "2026-10-01"),
                ("total", "150000"),
            ];
            let mut body = String::new();
            for (name, value) in fields.iter().chain(link) {
                body.push_str(&format!(
                    "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
                ));
            }
            body.push_str(&format!("--{BOUNDARY}--\r\n"));
            let request = Request::post("/invoices").header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            );
            self.send(request, body.into_bytes()).await
        }

        async fn attached(&self) -> String {
            let (status, note) = self.attach(&[]).await;
            assert_eq!(status, StatusCode::CREATED, "{note}");
            format!("/invoices/{}", note["data"]["id"].as_str().unwrap())
        }
    }

    #[sqlx::test]
    async fn linking_a_note_finishes_when_it_holds_the_only_connection_of_the_main_pool(
        pool: PgPool,
    ) {
        let fiscal = OneConnection::start(&pool).await;
        let path = fiscal.attached().await;

        let (status, note) = fiscal
            .send(
                Request::patch(&path).header("content-type", "application/json"),
                json!({ "operation": "purchase", "operation_id": fiscal.purchase_id })
                    .to_string()
                    .into_bytes(),
            )
            .await;

        assert_eq!(status, StatusCode::OK, "{note}");
        assert_eq!(
            note["data"]["operation_id"],
            fiscal.purchase_id.to_string(),
            "{note}"
        );
    }

    #[sqlx::test]
    async fn restoring_a_linked_note_finishes_when_it_holds_the_only_connection_of_the_main_pool(
        pool: PgPool,
    ) {
        let fiscal = OneConnection::start(&pool).await;
        let path = fiscal.attached().await;
        let (status, removed) = fiscal.send(Request::delete(&path), Vec::new()).await;
        assert_eq!(status, StatusCode::OK, "{removed}");
        let purchase_id = fiscal.purchase_id.to_string();

        let (status, note) = fiscal
            .attach(&[
                ("operation", "purchase"),
                ("operation_id", purchase_id.as_str()),
            ])
            .await;

        assert_eq!(status, StatusCode::OK, "{note}");
        assert_eq!(note["restored"], true, "{note}");
        assert_eq!(note["data"]["operation_id"], purchase_id, "{note}");
    }
}
