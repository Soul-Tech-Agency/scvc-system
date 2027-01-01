use async_trait::async_trait;
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::fiscal_pending_ports::not_integrated;

pub struct FinanceOperationDirectory {
    pool: PgPool,
    search_pool: PgPool,
}

impl FinanceOperationDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self {
            search_pool: pool.clone(),
            pool,
        }
    }

    /// No write asks what a note matches, and that search may take long: on `search_pool` it
    /// leaves the few connections of `pool` to the writes that wait for them.
    pub fn searching_on(self, search_pool: PgPool) -> Self {
        Self {
            search_pool,
            ..self
        }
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

/// The kind and its name without the date, which the screens write next to it.
fn matched_kind(kind: finance::OperationKind) -> (fiscal::OperationKind, &'static str) {
    match kind {
        finance::OperationKind::Purchase => (fiscal::OperationKind::Purchase, "Compra"),
        finance::OperationKind::InputPurchase => {
            (fiscal::OperationKind::InputPurchase, "Compra de insumos")
        }
        finance::OperationKind::Sale => (fiscal::OperationKind::Sale, "Venda"),
        finance::OperationKind::Freight => (fiscal::OperationKind::Freight, "Frete"),
        finance::OperationKind::Title => (fiscal::OperationKind::Title, "Conta"),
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
        version: sale.version,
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

pub(super) fn purchase_ref(purchase: finance::FiscalNotePurchase) -> fiscal::PurchaseRef {
    fiscal::PurchaseRef {
        id: purchase.id,
        purchased_on: purchase.purchased_on,
        status: purchase.status,
        opened_from_note: purchase.opened_from_note,
    }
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

    async fn claim_sale(
        &self,
        company_id: Uuid,
        sale_id: Uuid,
        version: i64,
    ) -> Result<bool, UseCaseError> {
        let Some(movement_id) =
            finance::claim_sale_version(&self.pool, company_id, sale_id, version).await?
        else {
            return Ok(false);
        };
        let mut conn = self.pool.acquire().await.map_err(RepositoryError::from)?;
        let undone =
            inventory::find_reversed_movements(&mut conn, company_id, &[movement_id]).await?;
        Ok(undone.is_empty())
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
        company_id: Uuid,
        queries: &[fiscal::MatchQuery],
        visibility: fiscal::Visibility,
    ) -> Result<Vec<fiscal::OperationMatch>, UseCaseError> {
        let queries: Vec<finance::MatchQuery> = queries
            .iter()
            .map(|query| finance::MatchQuery {
                partner_id: query.partner_id,
                total: query.total,
                role: query.role,
                issued_on: query.issued_on,
            })
            .collect();
        let visibility = finance::MatchVisibility {
            titles: visibility.titles,
            payroll: visibility.payroll,
        };
        let found =
            finance::find_matching_operations(&self.search_pool, company_id, &queries, visibility)
                .await?;
        Ok(found
            .into_iter()
            .map(|found| {
                let (kind, label) = matched_kind(found.kind);
                fiscal::OperationMatch {
                    query: found.query,
                    operation: fiscal::OperationRef {
                        kind,
                        id: found.id,
                        date: found.date,
                        label: label.to_string(),
                    },
                }
            })
            .collect())
    }

    async fn title_by_fiscal_invoice(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Option<fiscal::TitleRef>, UseCaseError> {
        finance::find_title_by_fiscal_invoice(&self.pool, company_id, invoice_id)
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

    async fn purchase_of_note(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
        linked: Option<Uuid>,
    ) -> Result<Option<fiscal::PurchaseRef>, UseCaseError> {
        let found =
            finance::find_purchase_of_note(&self.pool, company_id, invoice_id, linked).await?;
        Ok(found.map(purchase_ref))
    }

    async fn input_purchase_of_note(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
        linked: Option<Uuid>,
    ) -> Result<Option<fiscal::PurchaseRef>, UseCaseError> {
        let found =
            finance::find_input_purchase_of_note(&self.pool, company_id, invoice_id, linked)
                .await?;
        Ok(found.map(purchase_ref))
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
    use std::time::Duration;

    use chrono::NaiveDate;
    use fiscal::FinanceDirectory;
    use shared_kernel::nfe::CompanyRole;
    use sqlx::postgres::PgPoolOptions;

    use super::*;
    use crate::adapters::fiscal_pending_ports::refused_by;

    fn summary(freight: Option<finance::SaleSummaryFreight>) -> finance::SaleSummary {
        finance::SaleSummary {
            id: Uuid::now_v7(),
            version: 3,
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
                version: 3,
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

    #[test]
    fn what_a_note_matches_is_named_without_its_date() {
        for (kind, named) in [
            (
                finance::OperationKind::Purchase,
                (fiscal::OperationKind::Purchase, "Compra"),
            ),
            (
                finance::OperationKind::InputPurchase,
                (fiscal::OperationKind::InputPurchase, "Compra de insumos"),
            ),
            (
                finance::OperationKind::Sale,
                (fiscal::OperationKind::Sale, "Venda"),
            ),
            (
                finance::OperationKind::Freight,
                (fiscal::OperationKind::Freight, "Frete"),
            ),
        ] {
            assert_eq!(matched_kind(kind), named);
        }
    }

    #[sqlx::test]
    async fn a_note_matches_the_companys_operations_and_no_bill_that_was_not_asked_for(
        pool: PgPool,
    ) {
        let seeded = seeded(&pool).await;
        let (supplier, buyer) = (Uuid::now_v7(), Uuid::now_v7());
        let purchase = input_purchase(&pool, &seeded, supplier).await;
        let sale = sale_row(&pool, seeded.company_id, "priced", None, Some(buyer)).await;
        priced_item(&pool, sale).await;
        let bill = manual_payable(&pool, seeded.company_id, false, None).await;
        sqlx::query("UPDATE finance.titles SET partner_id = $2 WHERE id = $1")
            .bind(bill)
            .bind(supplier)
            .execute(&pool)
            .await
            .unwrap();
        let day = NaiveDate::from_ymd_opt(2026, 10, 13).unwrap();
        let note = |partner_id, total, role| fiscal::MatchQuery {
            partner_id,
            total,
            role,
            issued_on: day,
        };
        let notes = [
            note(buyer, 6_625_000, CompanyRole::Issuer),
            note(supplier, 150_000, CompanyRole::Recipient),
        ];
        let no_bills = fiscal::Visibility {
            titles: false,
            payroll: false,
        };
        let directory = FinanceOperationDirectory::new(pool);

        let found = directory
            .matching_operations(seeded.company_id, &notes, no_bills)
            .await
            .unwrap();
        let elsewhere = directory
            .matching_operations(Uuid::now_v7(), &notes, no_bills)
            .await
            .unwrap();

        let matched = |query, kind, id, label: &str| fiscal::OperationMatch {
            query,
            operation: fiscal::OperationRef {
                kind,
                id,
                date: day,
                label: label.to_string(),
            },
        };
        assert_eq!(
            found,
            [
                matched(0, fiscal::OperationKind::Sale, sale, "Venda"),
                matched(
                    1,
                    fiscal::OperationKind::InputPurchase,
                    purchase,
                    "Compra de insumos"
                ),
            ]
        );
        assert!(elsewhere.is_empty());
    }

    #[sqlx::test]
    async fn the_search_waits_for_no_connection_of_the_writes(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let of_the_writes = PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(2))
            .connect_lazy_with(pool.connect_options().as_ref().clone());
        let _taken = of_the_writes.acquire().await.unwrap();
        let directory = FinanceOperationDirectory::new(of_the_writes.clone()).searching_on(pool);
        let note = fiscal::MatchQuery {
            partner_id: Uuid::now_v7(),
            total: 150_000,
            role: CompanyRole::Recipient,
            issued_on: NaiveDate::from_ymd_opt(2026, 10, 13).unwrap(),
        };
        let no_bills = fiscal::Visibility {
            titles: false,
            payroll: false,
        };

        let found = directory
            .matching_operations(Uuid::now_v7(), &[note], no_bills)
            .await;

        assert!(found.unwrap().is_empty());
    }

    async fn input_purchase(pool: &PgPool, seeded: &Seeded, supplier_id: Uuid) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.input_purchases
               (id, company_id, supplier_id, purchased_on, category_id, status, created_at)
             VALUES ($1, $2, $3, DATE '2026-10-13', $4, 'registered', now())",
        )
        .bind(id)
        .bind(seeded.company_id)
        .bind(supplier_id)
        .bind(seeded.category_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.input_purchase_items
               (input_purchase_id, line, product_id, quantity, cost)
             VALUES ($1, 1, $2, 10, 150000)",
        )
        .bind(id)
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        id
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

    async fn purchase_row(pool: &PgPool, company_id: Uuid) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.purchases
               (id, company_id, producer_id, product_id, quantity, purchased_on, status, created_at)
             VALUES ($1, $2, $3, $4, 1000, DATE '2026-10-13', 'pending', now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test]
    async fn the_purchase_a_note_is_linked_to_is_told_by_company(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let (company_id, note) = (Uuid::now_v7(), Uuid::now_v7());
        let purchase = purchase_row(&pool, company_id).await;
        let directory = FinanceOperationDirectory::new(pool);

        let mut found = Vec::new();
        for (company, linked) in [
            (company_id, Some(purchase)),
            (company_id, None),
            (Uuid::now_v7(), Some(purchase)),
        ] {
            found.push(
                directory
                    .purchase_of_note(company, note, linked)
                    .await
                    .unwrap(),
            );
        }

        let told = fiscal::PurchaseRef {
            id: purchase,
            purchased_on: NaiveDate::from_ymd_opt(2026, 10, 13).unwrap(),
            status: "pending".to_string(),
            opened_from_note: false,
        };
        assert_eq!(found, [Some(told), None, None]);
    }

    #[sqlx::test]
    async fn the_purchase_of_supplies_a_note_is_linked_to_is_told_by_company(pool: PgPool) {
        let Seeded {
            company_id,
            category_id,
        } = seeded(&pool).await;
        let (purchase, note) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO finance.input_purchases
               (id, company_id, supplier_id, purchased_on, category_id, status, created_at)
             VALUES ($1, $2, $3, DATE '2026-10-13', $4, 'registered', now())",
        )
        .bind(purchase)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(category_id)
        .execute(&pool)
        .await
        .unwrap();
        let directory = FinanceOperationDirectory::new(pool);

        let mut found = Vec::new();
        for (company, linked) in [
            (company_id, Some(purchase)),
            (company_id, None),
            (Uuid::now_v7(), Some(purchase)),
        ] {
            found.push(
                directory
                    .input_purchase_of_note(company, note, linked)
                    .await
                    .unwrap(),
            );
        }

        let told = fiscal::PurchaseRef {
            id: purchase,
            purchased_on: NaiveDate::from_ymd_opt(2026, 10, 13).unwrap(),
            status: "registered".to_string(),
            opened_from_note: false,
        };
        assert_eq!(found, [Some(told), None, None]);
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

    #[sqlx::test]
    async fn a_sale_whose_exit_the_stock_already_undid_is_not_claimed(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let company_id = seeded(&pool).await.company_id;
        let sold = sale_row(&pool, company_id, "priced", None, None).await;
        let undone = sale_row(&pool, company_id, "priced", None, None).await;
        sqlx::query(
            "INSERT INTO inventory.movements
               (id, company_id, kind, origin, origin_id, occurred_at, created_at)
             SELECT gen_random_uuid(), company_id, 'reversal', 'reversal', movement_id, now(), now()
             FROM finance.sales WHERE id = $1",
        )
        .bind(undone)
        .execute(&pool)
        .await
        .unwrap();
        let directory = FinanceOperationDirectory::new(pool);

        assert!(directory.claim_sale(company_id, sold, 0).await.unwrap());
        assert!(!directory.claim_sale(company_id, sold, 0).await.unwrap());
        assert!(!directory.claim_sale(company_id, undone, 0).await.unwrap());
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
        let purchase = purchase_row(&pool, company_id).await;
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
}
