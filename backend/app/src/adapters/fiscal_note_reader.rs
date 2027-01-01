use std::sync::Arc;

use async_trait::async_trait;
use finance::{NoteForTitle, NoteMark, NoteOperationKind, NoteSale};
use shared_kernel::nfe::{AccessKey, CompanyRole, Duplicata, NoteReading};
use shared_kernel::storage::FileStorage;
use shared_kernel::value_objects::Document;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::closed_months::connections_apart;
use super::finance_operation_directory::FinanceOperationDirectory;
use super::weighing_ticket_directory::WeighingTicketDirectory;

/// `finance::FiscalNoteReader` over fiscal's public query and party's partners (ADR 0018
/// Decision 9): the note "Criar conta a partir das duplicatas" and the purchase opened from a note
/// read.
pub struct FiscalNoteReader {
    pool: PgPool,
    file_storage: Arc<dyn FileStorage>,
}

impl FiscalNoteReader {
    /// Over connections of its own: both read the note while they hold its lock.
    pub fn new(pool: &PgPool, file_storage: Arc<dyn FileStorage>) -> Self {
        Self {
            pool: connections_apart(pool),
            file_storage,
        }
    }

    async fn partner_of(
        &self,
        company_id: Uuid,
        document: Option<&str>,
    ) -> Result<Option<Uuid>, UseCaseError> {
        let Some(document) = document.and_then(|document| Document::new(document).ok()) else {
            return Ok(None);
        };
        Ok(
            party::find_partners_by_document(&self.pool, company_id, &[document])
                .await?
                .into_iter()
                .find(|partner| !partner.removed)
                .map(|partner| partner.id),
        )
    }
}

fn operation_kind(kind: &str) -> Result<NoteOperationKind, UseCaseError> {
    match kind.parse::<fiscal::OperationKind>() {
        Ok(fiscal::OperationKind::Sale) => Ok(NoteOperationKind::Sale),
        Ok(fiscal::OperationKind::Purchase) => Ok(NoteOperationKind::Purchase),
        Ok(fiscal::OperationKind::Freight) => Ok(NoteOperationKind::Freight),
        Ok(fiscal::OperationKind::InputPurchase) => Ok(NoteOperationKind::InputPurchase),
        Ok(fiscal::OperationKind::Title) => Ok(NoteOperationKind::Title),
        Err(_) => Err(UseCaseError::Repository(RepositoryError::Unexpected(
            "fiscal answered an operation finance does not know".into(),
        ))),
    }
}

fn mark(source: Option<&str>, signature: Option<&str>) -> NoteMark {
    match source {
        Some("xml") if signature.is_some_and(fiscal::is_verified) => NoteMark::Verified,
        Some("xml") => NoteMark::SignatureNotVerified,
        _ => NoteMark::WithoutXml,
    }
}

#[async_trait]
impl finance::FiscalNoteReader for FiscalNoteReader {
    async fn note_for_title(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Option<NoteForTitle>, UseCaseError> {
        let Some(note) = fiscal::find_note_for_title(&self.pool, company_id, invoice_id).await?
        else {
            return Ok(None);
        };
        let partner_id = self
            .partner_of(company_id, note.counterpart_document.as_deref())
            .await?;
        let operation = note
            .operation
            .map(|(kind, id)| operation_kind(&kind).map(|kind| (kind, id)))
            .transpose()?;

        Ok(Some(NoteForTitle {
            invoice_id: note.invoice_id,
            number: note.number,
            issued_on: note.issued_on,
            recorded_month: note.recorded_month,
            total: note.total,
            company_role: match note.company_role.as_deref() {
                Some("issuer") => CompanyRole::Issuer,
                _ => CompanyRole::Recipient,
            },
            cte: note.cte,
            partner_id,
            duplicatas: note
                .duplicatas
                .into_iter()
                .map(|duplicata| Duplicata {
                    position: duplicata.position.unsigned_abs(),
                    number: duplicata.number,
                    due_on: duplicata.due_on,
                    amount: duplicata.amount,
                })
                .collect(),
            operation,
            mark: mark(note.source.as_deref(), note.signature.as_deref()),
            xml_sha256: note.xml_sha256,
            active: note.active,
        }))
    }

    async fn reading(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Option<NoteReading>, UseCaseError> {
        fiscal::find_note_reading(
            &self.pool,
            self.file_storage.as_ref(),
            company_id,
            invoice_id,
        )
        .await
    }

    async fn refuse_supplies(
        &self,
        actor: &Actor,
        invoice_id: Uuid,
    ) -> Result<NoteSale, UseCaseError> {
        let found = fiscal::refuse_supplies(
            &self.pool,
            self.file_storage.as_ref(),
            &FinanceOperationDirectory::new(self.pool.clone()),
            &WeighingTicketDirectory::new(self.pool.clone()),
            actor,
            invoice_id,
        )
        .await?;
        Ok(NoteSale {
            keys: found.keys,
            sale: found.sale,
            trips: found.trips,
        })
    }

    async fn refuse_bought(&self, company_id: Uuid, sale: &AccessKey) -> Result<(), UseCaseError> {
        let finance = FinanceOperationDirectory::new(self.pool.clone());
        fiscal::refuse_bought_sale(&self.pool, &finance, company_id, sale.clone()).await
    }

    async fn refuse_tied(&self, actor: &Actor, invoice_id: Uuid) -> Result<(), UseCaseError> {
        let tickets = WeighingTicketDirectory::new(self.pool.clone());
        fiscal::refuse_tied_note(&self.pool, &tickets, actor, invoice_id).await
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;
    use finance::FiscalNoteReader as _;
    use shared_kernel::storage::InMemoryFileStorage;

    use super::*;
    use crate::adapters::testing::{company_of, partner_of, sign_up};

    const COMPANY: &str = "11222333000181";
    const JOAO: &str = "39053344705";

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn reader(pool: &PgPool) -> FiscalNoteReader {
        FiscalNoteReader::new(pool, Arc::new(InMemoryFileStorage::default()))
    }

    async fn seed_note(pool: &PgPool, company_id: Uuid, number: u32, role: &str) -> Uuid {
        let id = Uuid::now_v7();
        let (issuer, recipient) = if role == "issuer" {
            (COMPANY, JOAO)
        } else {
            (JOAO, COMPANY)
        };
        sqlx::query(
            "INSERT INTO fiscal.invoices
               (id, company_id, direction, kind, access_key, number, series, issuer_document,
                issuer_name, recipient_document, issued_on, total, created_at)
             VALUES ($1, $2, 'received', 'nfe', $3, $4, '1', $5, 'Emitente', $6,
                     DATE '2026-10-01', 1000000, now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(format!("{number:044}"))
        .bind(number.to_string())
        .bind(issuer)
        .bind(recipient)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.received_invoice_details
               (invoice_id, company_id, company_role, source, signature, duplicatas)
             VALUES ($1, $2, $3, 'xml', 'valid', 'read')",
        )
        .bind(id)
        .bind(company_id)
        .bind(role)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.invoice_duplicatas
               (invoice_id, position, company_id, number, due_on, amount)
             VALUES ($1, 1, $2, '001', DATE '2026-11-15', 500000),
                    ($1, 2, $2, NULL, DATE '2026-12-15', 500000)",
        )
        .bind(id)
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test]
    async fn a_note_comes_whole_with_the_live_partner_of_its_other_side(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        fiscal::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, COMPANY).await;
        let joao = partner_of(&pool, ana, company_id, "João da Silva", JOAO).await;
        let bought = seed_note(&pool, company_id, 4821, "recipient").await;
        let sold = seed_note(&pool, company_id, 4822, "issuer").await;
        let sale = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO fiscal.invoice_operations (invoice_id, operation, operation_id)
             VALUES ($1, 'sale', $2)",
        )
        .bind(sold)
        .bind(sale)
        .execute(&pool)
        .await
        .unwrap();
        let reader = reader(&pool);

        let purchase = reader.note_for_title(company_id, bought).await.unwrap();
        let issued = reader.note_for_title(company_id, sold).await.unwrap();
        let elsewhere = reader.note_for_title(Uuid::now_v7(), bought).await.unwrap();

        assert_eq!(
            purchase,
            Some(NoteForTitle {
                invoice_id: bought,
                number: "4821".to_string(),
                issued_on: date(2026, 10, 1),
                recorded_month: None,
                total: 1_000_000,
                company_role: CompanyRole::Recipient,
                cte: false,
                partner_id: Some(joao),
                duplicatas: vec![
                    Duplicata {
                        position: 1,
                        number: Some("001".to_string()),
                        due_on: date(2026, 11, 15),
                        amount: 500_000,
                    },
                    Duplicata {
                        position: 2,
                        number: None,
                        due_on: date(2026, 12, 15),
                        amount: 500_000,
                    },
                ],
                operation: None,
                mark: NoteMark::Verified,
                xml_sha256: None,
                active: true,
            })
        );
        let issued = issued.unwrap();
        assert_eq!(issued.company_role, CompanyRole::Issuer);
        assert_eq!(issued.partner_id, Some(joao));
        assert_eq!(issued.operation, Some((NoteOperationKind::Sale, sale)));
        assert_eq!(elsewhere, None);
    }

    #[sqlx::test]
    async fn a_removed_partner_is_missing_and_a_removed_note_is_not_active(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        fiscal::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, COMPANY).await;
        let joao = partner_of(&pool, ana, company_id, "João da Silva", JOAO).await;
        let id = seed_note(&pool, company_id, 4821, "recipient").await;
        sqlx::query("UPDATE party.partners SET deleted_at = now() WHERE id = $1")
            .bind(joao)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE fiscal.invoices SET deleted_at = now() WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();

        let note = reader(&pool)
            .note_for_title(company_id, id)
            .await
            .unwrap()
            .unwrap();

        assert_eq!(note.partner_id, None);
        assert!(!note.active);
    }

    #[sqlx::test]
    async fn a_note_brings_the_month_it_was_recorded_in_and_the_digest_of_its_file(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        fiscal::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let id = seed_note(&pool, company_id, 4821, "recipient").await;
        sqlx::query("UPDATE fiscal.invoices SET recorded_month = DATE '2026-11-01' WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.invoice_files
               (invoice_id, kind, content_type, size, sha256, content)
             VALUES ($1, 'received_xml', 'application/xml', 1, repeat('a', 64), 'x')",
        )
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();

        let note = reader(&pool)
            .note_for_title(company_id, id)
            .await
            .unwrap()
            .unwrap();

        assert_eq!(note.recorded_month, Some(date(2026, 11, 1)));
        assert_eq!(note.xml_sha256, Some("a".repeat(64)));
    }

    #[sqlx::test]
    async fn a_note_the_company_issued_to_itself_is_its_own(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        fiscal::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let id = seed_note(&pool, company_id, 4821, "recipient").await;
        sqlx::query(
            "UPDATE fiscal.invoices SET issuer_document = recipient_document WHERE id = $1",
        )
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();

        let note = reader(&pool)
            .note_for_title(company_id, id)
            .await
            .unwrap()
            .unwrap();

        assert_eq!(note.company_role, CompanyRole::Issuer);
    }

    #[test]
    fn every_operation_of_a_note_is_the_same_one_in_finance_and_another_is_unexpected() {
        for (kind, expected) in [
            ("sale", NoteOperationKind::Sale),
            ("purchase", NoteOperationKind::Purchase),
            ("freight", NoteOperationKind::Freight),
            ("input_purchase", NoteOperationKind::InputPurchase),
            ("title", NoteOperationKind::Title),
        ] {
            assert_eq!(operation_kind(kind).unwrap(), expected, "{kind}");
        }
        assert!(matches!(
            operation_kind("loan"),
            Err(UseCaseError::Repository(RepositoryError::Unexpected(_)))
        ));
    }

    #[test]
    fn only_an_xml_whose_signature_was_verified_is_marked_verified() {
        for (source, signature, expected) in [
            (Some("xml"), Some("valid"), NoteMark::Verified),
            (
                Some("xml"),
                Some("valid_unchained"),
                NoteMark::SignatureNotVerified,
            ),
            (Some("xml"), Some("absent"), NoteMark::SignatureNotVerified),
            (Some("pdf_typed"), Some("absent"), NoteMark::WithoutXml),
            (None, None, NoteMark::WithoutXml),
        ] {
            assert_eq!(
                mark(source, signature),
                expected,
                "{source:?} {signature:?}"
            );
        }
    }
}
