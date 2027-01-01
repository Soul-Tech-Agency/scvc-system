use chrono::NaiveDate;
use shared_kernel::nfe::NoteReading;
use shared_kernel::storage::FileStorage;
use shared_kernel::value_objects::{Address, AddressFields};
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use super::invoice_repository::PgInvoiceRepository;
use super::note_maintenance::PgNoteMaintenance;
use crate::application::repositories::traits::note_maintenance::{NoteMaintenance, NoteSnapshot};
use crate::application::usecases::invoice::future_delivery::{kept_note, sale_note_kind};
use crate::enterprise::value_objects::invoice::IssueStatus;
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;

pub type FiscalNoteRef = NoteSnapshot;

pub async fn find_fiscal_notes_by_access_key(
    pool: &PgPool,
    company_id: Uuid,
    keys: &[String],
) -> Result<Vec<FiscalNoteRef>, UseCaseError> {
    Ok(PgNoteMaintenance::new(pool.clone())
        .by_access_keys(company_id, keys)
        .await?)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicataRef {
    pub position: i16,
    pub number: Option<String>,
    pub due_on: NaiveDate,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteForTitle {
    pub invoice_id: Uuid,
    pub number: String,
    pub issued_on: NaiveDate,
    /// The month it was recorded in when it came after its own month closed.
    pub recorded_month: Option<NaiveDate>,
    pub total: i64,
    /// `issuer` also for a note the company issued to itself.
    pub company_role: Option<String>,
    pub cte: bool,
    pub counterpart_document: Option<String>,
    pub signature: Option<String>,
    pub source: Option<String>,
    pub duplicatas: Vec<DuplicataRef>,
    pub operation: Option<(String, Uuid)>,
    /// The digest of the kept XML.
    pub xml_sha256: Option<String>,
    pub active: bool,
}

#[derive(sqlx::FromRow)]
struct NoteRow {
    id: Uuid,
    number: String,
    issued_on: NaiveDate,
    recorded_month: Option<NaiveDate>,
    total: i64,
    company_role: Option<String>,
    cte: bool,
    issuer_document: String,
    recipient_document: Option<String>,
    signature: Option<String>,
    source: Option<String>,
    operation: Option<String>,
    operation_id: Option<Uuid>,
    xml_sha256: Option<String>,
    active: bool,
}

pub async fn find_note_for_title(
    pool: &PgPool,
    company_id: Uuid,
    invoice_id: Uuid,
) -> Result<Option<NoteForTitle>, UseCaseError> {
    let row = sqlx::query_as::<_, NoteRow>(
        "SELECT i.id, i.number, i.issued_on, i.recorded_month, i.total,
                CASE WHEN i.recipient_document = i.issuer_document THEN 'issuer'
                     ELSE d.company_role END AS company_role,
                i.kind = 'cte' AS cte,
                i.issuer_document, i.recipient_document, d.signature, d.source, o.operation, o.operation_id,
                f.sha256 AS xml_sha256, i.deleted_at IS NULL AS active
         FROM fiscal.invoices i
         LEFT JOIN fiscal.received_invoice_details d ON d.invoice_id = i.id
         LEFT JOIN fiscal.invoice_operations o ON o.invoice_id = i.id
         LEFT JOIN fiscal.invoice_files f ON f.invoice_id = i.id AND f.kind = 'received_xml'
         WHERE i.company_id = $1 AND i.id = $2 AND i.direction = 'received'",
    )
    .bind(company_id)
    .bind(invoice_id)
    .fetch_optional(pool)
    .await
    .map_err(RepositoryError::from)?;
    let Some(row) = row else {
        return Ok(None);
    };
    let duplicatas: Vec<(i16, Option<String>, NaiveDate, i64)> = sqlx::query_as(
        "SELECT position, number, due_on, amount FROM fiscal.invoice_duplicatas
         WHERE invoice_id = $1 AND company_id = $2 ORDER BY position",
    )
    .bind(invoice_id)
    .bind(company_id)
    .fetch_all(pool)
    .await
    .map_err(RepositoryError::from)?;
    let counterpart_document = match row.company_role.as_deref() {
        Some("issuer") => row.recipient_document,
        _ => Some(row.issuer_document),
    };
    Ok(Some(NoteForTitle {
        invoice_id: row.id,
        number: row.number,
        issued_on: row.issued_on,
        recorded_month: row.recorded_month,
        total: row.total,
        company_role: row.company_role,
        cte: row.cte,
        counterpart_document,
        signature: row.signature,
        source: row.source,
        duplicatas: duplicatas
            .into_iter()
            .map(|(position, number, due_on, amount)| DuplicataRef {
                position,
                number,
                due_on,
                amount,
            })
            .collect(),
        operation: row.operation.zip(row.operation_id),
        xml_sha256: row.xml_sha256,
        active: row.active,
    }))
}

/// Whether a received note is an entry (`tpNF` 0) or an exit, and one of a sale for future delivery
/// or not, from its kept XML and, when its own codes don't tell, those of the notes it names; `None`
/// when the file is gone, altered or unreadable. A storage outage is an error.
pub async fn find_note_reading(
    pool: &PgPool,
    storage: &dyn FileStorage,
    company_id: Uuid,
    invoice_id: Uuid,
) -> Result<Option<NoteReading>, UseCaseError> {
    let invoices = PgInvoiceRepository::new(pool.clone());
    let Some((note, xml)) = kept_note(&invoices, storage, company_id, invoice_id).await? else {
        return Ok(None);
    };
    Ok(Some(NoteReading {
        direction: note.direction,
        future_delivery: sale_note_kind(&invoices, storage, company_id, &note, xml).await?,
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct NoteOfTicket {
    pub id: Uuid,
    pub number: String,
    /// The purchase of supplies the note is linked to.
    pub input_purchase_id: Option<Uuid>,
}

/// The received note tied to the ticket.
pub async fn find_note_of_ticket(
    pool: &PgPool,
    company_id: Uuid,
    ticket_id: Uuid,
) -> Result<Option<NoteOfTicket>, RepositoryError> {
    Ok(sqlx::query_as(
        "SELECT i.id, i.number, o.operation_id AS input_purchase_id
         FROM fiscal.invoice_tickets t
         JOIN fiscal.invoices i ON i.id = t.invoice_id
         LEFT JOIN fiscal.invoice_operations o
           ON o.invoice_id = i.id AND o.operation = 'input_purchase'
         WHERE t.company_id = $1 AND t.ticket_id = $2 AND i.deleted_at IS NULL",
    )
    .bind(company_id)
    .bind(ticket_id)
    .fetch_optional(pool)
    .await?)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveIssuedInvoice {
    pub invoice_id: Uuid,
    pub sale_id: Uuid,
    pub number: String,
    pub series: String,
    pub status: IssueStatus,
    pub environment: NfeEnvironment,
}

pub async fn active_issued_invoices_for_sales(
    pool: &PgPool,
    company_id: Uuid,
    sale_ids: &[Uuid],
) -> Result<Vec<ActiveIssuedInvoice>, UseCaseError> {
    if sale_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<(Uuid, Uuid, String, String, String, String)> = sqlx::query_as(
        "SELECT i.id, d.sale_id, i.number, i.series, d.status, d.environment
         FROM fiscal.issued_invoices d
         JOIN fiscal.invoices i ON i.id = d.invoice_id
         WHERE i.company_id = $1 AND i.direction = 'issued' AND i.deleted_at IS NULL
           AND d.sale_id = ANY($2) AND d.status IN ('processing', 'authorized')
         ORDER BY i.created_at, i.id",
    )
    .bind(company_id)
    .bind(sale_ids)
    .fetch_all(pool)
    .await
    .map_err(RepositoryError::from)?;
    rows.into_iter()
        .map(
            |(invoice_id, sale_id, number, series, status, environment)| {
                Ok(ActiveIssuedInvoice {
                    invoice_id,
                    sale_id,
                    number,
                    series,
                    status: status
                        .parse::<IssueStatus>()
                        .map_err(|error| UseCaseError::from(corrupt(error)))?,
                    environment: environment
                        .parse::<NfeEnvironment>()
                        .map_err(|error| UseCaseError::from(corrupt(error)))?,
                })
            },
        )
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfilePrint {
    pub legal_name: String,
    pub trade_name: Option<String>,
    pub state_registration: String,
    pub address: Option<Address>,
}

type ProfilePrintRow = (
    String,
    Option<String>,
    String,
    String,
    String,
    Option<String>,
    String,
    String,
    String,
    String,
    String,
);

pub async fn find_profile_for_print(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Option<ProfilePrint>, UseCaseError> {
    let row: Option<ProfilePrintRow> = sqlx::query_as(
        "SELECT legal_name, trade_name, state_registration, street, number, complement,
                district, city, city_code, state, zip
         FROM fiscal.profiles
         WHERE company_id = $1",
    )
    .bind(company_id)
    .fetch_optional(pool)
    .await
    .map_err(RepositoryError::from)?;
    let Some((
        legal_name,
        trade_name,
        state_registration,
        street,
        number,
        complement,
        district,
        city,
        city_code,
        state,
        zip,
    )) = row
    else {
        return Ok(None);
    };
    let address = Address::new(AddressFields {
        street,
        number,
        complement,
        district,
        city,
        city_code,
        state,
        zip,
    })
    .ok();
    Ok(Some(ProfilePrint {
        legal_name,
        trade_name,
        state_registration,
        address,
    }))
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::nfe::{FutureDelivery, NoteDirection};
    use shared_kernel::storage::InMemoryFileStorage;

    use super::*;
    use crate::application::usecases::import::tests::{SUPPLIER_CNPJ, nfe_key, received_xml};
    use crate::infra::database::testing::migrate;

    /// A received note keeping `xml` in its row, or in the bucket under `storage_key`.
    async fn received(
        pool: &PgPool,
        company_id: Uuid,
        number: u32,
        xml: &[u8],
        storage_key: Option<&str>,
    ) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO fiscal.invoices
               (id, company_id, direction, kind, access_key, number, series, issuer_document,
                issuer_name, issued_on, total, created_at)
             VALUES ($1, $2, 'received', 'nfe', $3, $4, '1', '45723174000110', 'Fornecedor',
                     '2026-10-01', 150000, now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(nfe_key(SUPPLIER_CNPJ, number).as_str())
        .bind(number.to_string())
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.invoice_files
               (invoice_id, kind, content_type, size, sha256, content, storage_key)
             VALUES ($1, 'received_xml', 'application/xml', octet_length($2::bytea),
                     encode(sha256($2::bytea), 'hex'),
                     CASE WHEN $3::text IS NULL THEN $2::bytea END, $3)",
        )
        .bind(id)
        .bind(xml)
        .bind(storage_key)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test(migrations = false)]
    async fn what_a_note_says_comes_from_its_kept_xml(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let (_, exit) = received_xml(1234);
        let entry = String::from_utf8(exit.clone())
            .unwrap()
            .replace("<tpNF>1</tpNF>", "<tpNF>0</tpNF>");
        let trip = String::from_utf8(exit.clone()).unwrap().replace(
            "<total>",
            "<det><prod><CFOP>5117</CFOP></prod></det><total>",
        );
        let key = format!("fiscal/{company_id}/{}", Uuid::now_v7());
        let storage = InMemoryFileStorage::with(&key, entry.as_bytes());
        let sold = received(&pool, company_id, 1, &exit, None).await;
        let bought = received(&pool, company_id, 2, entry.as_bytes(), Some(&key)).await;
        let delivered = received(&pool, company_id, 3, trip.as_bytes(), None).await;
        let says = |direction, future_delivery| {
            Some(NoteReading {
                direction,
                future_delivery,
            })
        };

        for (company_id, id, expected) in [
            (company_id, sold, says(NoteDirection::Outbound, None)),
            (company_id, bought, says(NoteDirection::Inbound, None)),
            (
                company_id,
                delivered,
                says(NoteDirection::Outbound, Some(FutureDelivery::Trip)),
            ),
            (Uuid::now_v7(), bought, None),
            (company_id, Uuid::now_v7(), None),
        ] {
            let found = find_note_reading(&pool, &storage, company_id, id).await;
            assert_eq!(found.unwrap(), expected);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_note_with_another_code_is_a_trip_by_the_invoice_note_that_the_company_has(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let storage = InMemoryFileStorage::default();
        let sold = |number: u32, cfop: &str, named: Option<u32>| {
            let named = named.map_or_else(String::new, |number| {
                let key = nfe_key(SUPPLIER_CNPJ, number);
                format!("<NFref><refNFe>{}</refNFe></NFref>", key.as_str())
            });
            String::from_utf8(received_xml(number).1)
                .unwrap()
                .replace("</ide>", &format!("<finNFe>1</finNFe>{named}</ide>"))
                .replace(
                    "<total>",
                    &format!("<det><prod><CFOP>{cfop}</CFOP></prod></det><total>"),
                )
        };
        let trip = received(
            &pool,
            company_id,
            2,
            sold(2, "6107", Some(1)).as_bytes(),
            None,
        )
        .await;
        let reading = || async {
            let found = find_note_reading(&pool, &storage, company_id, trip).await;
            found.unwrap().unwrap().future_delivery
        };

        let before = reading().await;
        let invoice_note = sold(1, "6922", None);
        received(&pool, Uuid::now_v7(), 1, invoice_note.as_bytes(), None).await;
        let of_another_company = reading().await;
        let id = received(&pool, company_id, 1, invoice_note.as_bytes(), None).await;
        let named = reading().await;
        sqlx::query("UPDATE fiscal.invoices SET deleted_at = now() WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        let removed = reading().await;

        assert_eq!((before, of_another_company), (None, None));
        assert_eq!(named, Some(FutureDelivery::Trip));
        assert_eq!(removed, None);
    }

    #[sqlx::test(migrations = false)]
    async fn a_kept_xml_gone_altered_or_unreadable_says_nothing_and_an_outage_is_an_error(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let (_, xml) = received_xml(1234);
        let key = format!("fiscal/{company_id}/{}", Uuid::now_v7());
        let storage = InMemoryFileStorage::default();
        let kept = received(&pool, company_id, 1, &xml, Some(&key)).await;
        let unreadable = received(&pool, company_id, 2, b"another file", None).await;
        let reading = |id| find_note_reading(&pool, &storage, company_id, id);

        assert_eq!(reading(unreadable).await.unwrap(), None);
        assert_eq!(reading(kept).await.unwrap(), None);
        storage.insert(&key, &xml.to_ascii_uppercase());
        assert_eq!(reading(kept).await.unwrap(), None);
        storage.insert(&key, &xml);
        assert_eq!(
            reading(kept).await.unwrap().map(|note| note.direction),
            Some(NoteDirection::Outbound)
        );
        storage.fail_gets(true);
        assert!(matches!(
            reading(kept).await,
            Err(UseCaseError::Gateway { .. })
        ));
    }

    async fn rule(pool: &PgPool, company_id: Uuid) -> Uuid {
        let profile_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO fiscal.customer_tax_profiles (id, company_id, name, created_at)
             VALUES ($1, $2, 'Contribuinte', $3)",
        )
        .bind(profile_id)
        .bind(company_id)
        .bind(Utc::now())
        .execute(pool)
        .await
        .unwrap();
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO fiscal.tax_rules
               (id, company_id, name, operation, profile_id, destination, nature, cfop, taxes,
                created_at)
             VALUES ($1, $2, 'Venda', 'sale', $3, 'in_state', 'Venda', '5101', '{}'::jsonb, $4)",
        )
        .bind(id)
        .bind(company_id)
        .bind(profile_id)
        .bind(Utc::now())
        .execute(pool)
        .await
        .unwrap();
        crate::infra::database::testing::version_rules(pool).await;
        id
    }

    async fn issued(
        pool: &PgPool,
        company_id: Uuid,
        rule_id: Uuid,
        sale_id: Uuid,
        number: &str,
        status: &str,
    ) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO fiscal.invoices
               (id, company_id, direction, kind, number, series, issuer_document, issuer_name,
                issued_on, total, created_at, environment)
             VALUES ($1, $2, 'issued', 'nfe', $3, '1', '11222333000181', 'Cerealista',
                     '2026-12-01', 100, $4, 'production')",
        )
        .bind(id)
        .bind(company_id)
        .bind(number)
        .bind(Utc::now())
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.issued_invoices
               (invoice_id, sale_id, status, environment, tax_rule_id, processing_since,
                tax_rule_version_id)
             VALUES ($1, $2, $3, 'production', $4, $5, $4)",
        )
        .bind(id)
        .bind(sale_id)
        .bind(status)
        .bind(rule_id)
        .bind(Utc::now())
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test(migrations = false)]
    async fn returns_the_processing_and_authorized_notes_of_the_sales(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let rule_id = rule(&pool, company_id).await;
        let (first, second, other) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let processing = issued(&pool, company_id, rule_id, first, "10", "processing").await;
        let authorized = issued(&pool, company_id, rule_id, second, "11", "authorized").await;
        issued(&pool, company_id, rule_id, other, "12", "authorized").await;

        let notes = active_issued_invoices_for_sales(&pool, company_id, &[first, second])
            .await
            .unwrap();

        assert_eq!(
            notes,
            vec![
                ActiveIssuedInvoice {
                    invoice_id: processing,
                    sale_id: first,
                    number: "10".to_string(),
                    series: "1".to_string(),
                    status: IssueStatus::Processing,
                    environment: NfeEnvironment::Production,
                },
                ActiveIssuedInvoice {
                    invoice_id: authorized,
                    sale_id: second,
                    number: "11".to_string(),
                    series: "1".to_string(),
                    status: IssueStatus::Authorized,
                    environment: NfeEnvironment::Production,
                },
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn leaves_out_canceled_rejected_and_denied_notes(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let rule_id = rule(&pool, company_id).await;
        let sale_id = Uuid::now_v7();
        for (number, status) in [("1", "canceled"), ("2", "rejected"), ("3", "denied")] {
            issued(&pool, company_id, rule_id, sale_id, number, status).await;
        }

        let notes = active_issued_invoices_for_sales(&pool, company_id, &[sale_id])
            .await
            .unwrap();

        assert!(notes.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn never_returns_another_companys_notes(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, other_company) = (Uuid::now_v7(), Uuid::now_v7());
        let rule_id = rule(&pool, other_company).await;
        let sale_id = Uuid::now_v7();
        issued(&pool, other_company, rule_id, sale_id, "1", "authorized").await;

        let notes = active_issued_invoices_for_sales(&pool, company_id, &[sale_id])
            .await
            .unwrap();

        assert!(notes.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn answers_empty_without_sales(pool: PgPool) {
        migrate(&pool).await;

        let notes = active_issued_invoices_for_sales(&pool, Uuid::now_v7(), &[])
            .await
            .unwrap();

        assert!(notes.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_sale_keeps_its_active_note_beside_its_canceled_ones(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let rule_id = rule(&pool, company_id).await;
        let sale_id = Uuid::now_v7();
        issued(&pool, company_id, rule_id, sale_id, "1", "canceled").await;
        let active = issued(&pool, company_id, rule_id, sale_id, "2", "authorized").await;

        let notes = active_issued_invoices_for_sales(&pool, company_id, &[sale_id])
            .await
            .unwrap();

        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].invoice_id, active);
    }

    #[sqlx::test(migrations = false)]
    async fn answers_an_error_when_the_database_fails(pool: PgPool) {
        let result =
            active_issued_invoices_for_sales(&pool, Uuid::now_v7(), &[Uuid::now_v7()]).await;

        assert!(result.is_err());
    }

    async fn profile(pool: &PgPool, company_id: Uuid) {
        sqlx::query(
            "INSERT INTO fiscal.profiles
               (company_id, legal_name, trade_name, state_registration, tax_regime, street,
                number, complement, district, city, city_code, state, zip, environment, series,
                next_number, updated_at)
             VALUES ($1, 'Cerealista Boa Safra Ltda', 'Boa Safra', '9012345678', 'normal',
                     'Rua das Flores', '100', NULL, 'Centro', 'Curitiba', '4106902', 'PR',
                     '80010000', 'homologation', 1, 2, $2)",
        )
        .bind(company_id)
        .bind(Utc::now())
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn the_print_profile_carries_the_four_print_fields_of_the_company(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        profile(&pool, company_id).await;
        profile(&pool, Uuid::now_v7()).await;

        let found = find_profile_for_print(&pool, company_id)
            .await
            .unwrap()
            .unwrap();

        assert_eq!(found.legal_name, "Cerealista Boa Safra Ltda");
        assert_eq!(found.trade_name.as_deref(), Some("Boa Safra"));
        assert_eq!(found.state_registration, "9012345678");
        assert_eq!(
            found.address.unwrap(),
            Address::new(AddressFields {
                street: "Rua das Flores".to_string(),
                number: "100".to_string(),
                complement: None,
                district: "Centro".to_string(),
                city: "Curitiba".to_string(),
                city_code: "4106902".to_string(),
                state: "PR".to_string(),
                zip: "80010000".to_string(),
            })
            .unwrap()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_company_without_a_profile_has_no_print_profile(pool: PgPool) {
        migrate(&pool).await;
        profile(&pool, Uuid::now_v7()).await;

        assert_eq!(
            find_profile_for_print(&pool, Uuid::now_v7()).await.unwrap(),
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_corrupt_stored_address_prints_as_none(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        profile(&pool, company_id).await;
        sqlx::query("UPDATE fiscal.profiles SET state = 'XX' WHERE company_id = $1")
            .bind(company_id)
            .execute(&pool)
            .await
            .unwrap();

        let found = find_profile_for_print(&pool, company_id)
            .await
            .unwrap()
            .unwrap();

        assert_eq!(found.address, None);
        assert_eq!(found.legal_name, "Cerealista Boa Safra Ltda");
    }

    #[sqlx::test(migrations = false)]
    async fn the_print_profile_has_exactly_the_four_fields_and_none_of_the_fiscal_secrets(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO fiscal.profiles
               (company_id, legal_name, trade_name, state_registration, tax_regime, street,
                number, complement, district, city, city_code, state, zip, environment, series,
                next_number, updated_at)
             VALUES ($1, 'Razão Ltda', NULL, '123456789', 'simples', 'Av. Brasil', '1500',
                     'Bloco B', 'Centro', 'Goiânia', '5208707', 'GO', '74000000', 'production',
                     7, 4321, now())",
        )
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();

        let found = find_profile_for_print(&pool, company_id)
            .await
            .unwrap()
            .unwrap();

        assert_eq!(found.legal_name, "Razão Ltda");
        assert_eq!(found.trade_name, None);
        assert_eq!(found.state_registration, "123456789");
        let address = found.address.as_ref().unwrap();
        assert_eq!(address.complement(), Some("Bloco B"));
        assert_eq!(address.zip(), "74000000");
        let debug = format!("{found:?}");
        for secret in ["production", "simples", "4321"] {
            assert!(!debug.contains(secret), "{secret} leaked into {debug}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn two_companies_each_see_only_their_own_print_profile(pool: PgPool) {
        migrate(&pool).await;
        let (first, second) = (Uuid::now_v7(), Uuid::now_v7());
        for (company, name) in [(first, "Primeira Ltda"), (second, "Segunda Ltda")] {
            sqlx::query(
                "INSERT INTO fiscal.profiles
                   (company_id, legal_name, trade_name, state_registration, tax_regime, street,
                    number, complement, district, city, city_code, state, zip, environment,
                    series, next_number, updated_at)
                 VALUES ($1, $2, NULL, '123', 'normal', 'Rua', '1', NULL, 'Centro', 'Curitiba',
                         '4106902', 'PR', '80010000', 'homologation', 1, 2, now())",
            )
            .bind(company)
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
        }
        let first_found = find_profile_for_print(&pool, first).await.unwrap().unwrap();
        let second_found = find_profile_for_print(&pool, second)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(first_found.legal_name, "Primeira Ltda");
        assert_eq!(second_found.legal_name, "Segunda Ltda");
    }

    #[sqlx::test(migrations = false)]
    async fn a_corrupt_address_leaves_the_rest_of_the_profile_printing_and_other_companies_alone(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (broken, healthy) = (Uuid::now_v7(), Uuid::now_v7());
        for company in [broken, healthy] {
            profile(&pool, company).await;
        }
        sqlx::query("UPDATE fiscal.profiles SET state = 'XX' WHERE company_id = $1")
            .bind(broken)
            .execute(&pool)
            .await
            .unwrap();

        let found = find_profile_for_print(&pool, broken)
            .await
            .expect("a corrupt address is never an error")
            .unwrap();

        assert_eq!(found.address, None);
        assert_eq!(found.legal_name, "Cerealista Boa Safra Ltda");
        assert_eq!(found.trade_name.as_deref(), Some("Boa Safra"));
        assert_eq!(found.state_registration, "9012345678");
        let intact = find_profile_for_print(&pool, healthy)
            .await
            .unwrap()
            .unwrap();
        assert!(intact.address.is_some());
    }
}
