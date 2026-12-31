use shared_kernel::value_objects::Document;
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

/// Whether a note the company issued to this document still waits for SEFAZ's answer.
pub async fn is_note_being_sent_to(
    pool: &PgPool,
    company_id: Uuid,
    document: &Document,
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1
           FROM fiscal.issued_invoices d
           JOIN fiscal.invoices i ON i.id = d.invoice_id
           WHERE d.status = 'processing' AND i.company_id = $1 AND i.recipient_document = $2)",
    )
    .bind(company_id)
    .bind(document.as_str())
    .fetch_one(pool)
    .await
    .map_err(RepositoryError::from)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::database::testing::{migrate, version_rules};

    async fn rule(pool: &PgPool, company_id: Uuid) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO fiscal.customer_tax_profiles (id, company_id, name, created_at)
             VALUES ($1, $2, 'Contribuinte', now())",
        )
        .bind(id)
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.tax_rules
               (id, company_id, name, operation, profile_id, destination, nature, cfop, taxes,
                created_at)
             VALUES ($1, $2, 'Venda', 'sale', $1, 'in_state', 'Venda', '5101', '{}'::jsonb, now())",
        )
        .bind(id)
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        version_rules(pool).await;
        id
    }

    async fn issued(
        pool: &PgPool,
        company_id: Uuid,
        rule_id: Uuid,
        number: &str,
        recipient: &str,
        status: &str,
    ) {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO fiscal.invoices
               (id, company_id, direction, kind, number, series, issuer_document, issuer_name,
                recipient_document, issued_on, total, created_at, environment)
             VALUES ($1, $2, 'issued', 'nfe', $3, '1', '11444777000161', 'Cerealista Exemplo', $4,
                     '2026-12-01', 100, now(), 'production')",
        )
        .bind(id)
        .bind(company_id)
        .bind(number)
        .bind(recipient)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.issued_invoices
               (invoice_id, sale_id, status, environment, tax_rule_id, processing_since,
                tax_rule_version_id)
             VALUES ($1, $1, $2, 'production', $3, now(), $3)",
        )
        .bind(id)
        .bind(status)
        .bind(rule_id)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn only_a_note_of_the_company_to_that_document_without_an_answer_is_being_sent(
        pool: PgPool,
    ) {
        const WAITING: &str = "11222333000181";
        const ANSWERED: &str = "11222333000262";
        migrate(&pool).await;
        let (company_id, other_company) = (Uuid::now_v7(), Uuid::now_v7());
        let rule_id = rule(&pool, company_id).await;
        issued(&pool, company_id, rule_id, "1", WAITING, "processing").await;
        for (number, status) in [
            ("2", "authorized"),
            ("3", "rejected"),
            ("4", "denied"),
            ("5", "canceled"),
            ("6", "voided"),
        ] {
            issued(&pool, company_id, rule_id, number, ANSWERED, status).await;
        }

        for (company, document, expected) in [
            (company_id, WAITING, true),
            (company_id, ANSWERED, false),
            (company_id, "11222333000343", false),
            (other_company, WAITING, false),
        ] {
            let document = Document::new(document).unwrap();
            let sent = is_note_being_sent_to(&pool, company, &document)
                .await
                .unwrap();
            assert_eq!(sent, expected, "{company} {document:?}");
        }
    }
}
