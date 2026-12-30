mod expire;
mod move_files;
mod retention;
mod zip;

pub use expire::expire_invoice_imports;
pub use move_files::{move_invoice_files, publish_fiscal_note_snapshots};
pub use retention::{RETENTION_PURGE_DEFAULT, purge_expired_fiscal_notes};
pub use zip::expand_invoice_import_zips;

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use chrono::{TimeDelta, Utc};
use shared_kernel::{Actor, Caller, RunFailures, UseCaseError};
use sqlx::PgPool;
use tokio::time::Instant;
use uuid::Uuid;

use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::usecases::certificate::alert_expiring::{
    AlertExpiringCertificatesRequest, AlertExpiringCertificatesUseCase,
};
use crate::application::usecases::invoice::check_corrections::{
    CheckCorrectionsRequest, CheckCorrectionsUseCase,
};
use crate::application::usecases::invoice::check_processing::{
    CheckProcessingInvoicesRequest, CheckProcessingInvoicesUseCase,
};
use crate::application::usecases::number_voiding::check::{
    CheckVoidingsRequest, CheckVoidingsUseCase,
};
use crate::infra::database::fiscal_profile_repository::PgFiscalProfileRepository;
use crate::infra::http::{Engines, issuing_deps};
use crate::infra::{FiscalGateways, FiscalPorts};

const PROCESSING_WAIT: TimeDelta = TimeDelta::minutes(3);
/// After this long the round begins no other note, so with SEFAZ down the .zip files and the
/// uploads of the same lane wait little.
const ROUND_AT_MOST: Duration = Duration::from_secs(60);

pub async fn companies_with_processing_notes(pool: &PgPool) -> Result<Vec<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT i.company_id
         FROM fiscal.invoices i
         JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
         WHERE (s.status = 'processing' AND s.processing_since < $1)
            OR (s.status = 'authorized' AND s.unanswered_cancel_sent_at < $1
                AND s.unanswered_cancel_reason IS NOT NULL)
         UNION
         SELECT company_id FROM fiscal.invoice_corrections
         WHERE status = 'sending' AND sent_at < $1
         UNION
         SELECT company_id FROM fiscal.number_voidings
         WHERE status = 'sending' AND sent_at < $1
         ORDER BY company_id",
    )
    .bind(Utc::now() - PROCESSING_WAIT)
    .fetch_all(pool)
    .await
    .map_err(shared_kernel::RepositoryError::from)?)
}

/// Where the last round of checks stopped for lack of time: the company, and its last note tried.
/// It lives as long as the job, so notes that always fail don't hold the others.
#[derive(Debug, Default)]
pub struct ChecksCursor(Mutex<Option<(Uuid, Option<Uuid>)>>);

pub async fn check_processing_invoices(
    pool: PgPool,
    ports: FiscalPorts,
    gateways: FiscalGateways,
    request_id: Option<Uuid>,
    cursor: Arc<ChecksCursor>,
) -> Result<usize, UseCaseError> {
    let until = Instant::now() + ROUND_AT_MOST;
    check_with(pool, ports, gateways.engines(), request_id, until, &cursor).await
}

async fn check_with(
    pool: PgPool,
    ports: FiscalPorts,
    engines: Engines,
    request_id: Option<Uuid>,
    until: Instant,
    cursor: &ChecksCursor,
) -> Result<usize, UseCaseError> {
    let deps = Arc::new(issuing_deps(&pool, &ports, &engines));
    let usecase = CheckProcessingInvoicesUseCase::new(deps.clone());
    let corrections = CheckCorrectionsUseCase::new(deps.clone());
    let voidings = CheckVoidingsUseCase::new(deps);
    let mut companies = companies_with_processing_notes(&pool).await?;
    let resumed = cursor
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some((company, _)) = resumed {
        let first = companies.partition_point(|id| *id < company);
        companies.rotate_left(first);
    }
    let mut resolved = 0;
    for company_id in companies {
        let after = resumed
            .filter(|(company, _)| *company == company_id)
            .and_then(|(_, note)| note);
        if Instant::now() >= until {
            tracing::warn!("the time to check the processing notes ran out; the next run goes on");
            *cursor.0.lock().unwrap_or_else(PoisonError::into_inner) = Some((company_id, after));
            break;
        }
        let actor = Actor::system(request_id, company_id);
        match usecase
            .handle(
                &actor,
                CheckProcessingInvoicesRequest {
                    now: Utc::now(),
                    until: Some(until),
                    after,
                },
            )
            .await
        {
            Ok(response) => {
                resolved += response.data.len();
                if response.failed > 0 {
                    tracing::warn!(
                        company_id = %company_id,
                        failed = response.failed,
                        "some processing notes were not resolved"
                    );
                }
                if let Some(note) = response.stopped_after {
                    tracing::warn!(
                        "the time to check the processing notes ran out; the next run goes on"
                    );
                    *cursor.0.lock().unwrap_or_else(PoisonError::into_inner) =
                        Some((company_id, note));
                    break;
                }
            }
            Err(error) => {
                tracing::error!(company_id = %company_id, error = %error, "processing notes were not checked")
            }
        }
        match corrections
            .handle(
                &actor,
                CheckCorrectionsRequest {
                    now: Utc::now(),
                    until: Some(until),
                },
            )
            .await
        {
            Ok(response) => {
                resolved += response.data.len();
                if response.failed > 0 {
                    tracing::warn!(
                        company_id = %company_id,
                        failed = response.failed,
                        "some correction letters were not settled"
                    );
                }
            }
            Err(error) => {
                tracing::error!(company_id = %company_id, error = %error, "correction letters were not checked")
            }
        }
        match voidings
            .handle(
                &actor,
                CheckVoidingsRequest {
                    now: Utc::now(),
                    until: Some(until),
                },
            )
            .await
        {
            Ok(response) => {
                resolved += response.data.len();
                if response.failed > 0 {
                    tracing::warn!(
                        company_id = %company_id,
                        failed = response.failed,
                        "some voidings were not settled"
                    );
                }
            }
            Err(error) => {
                tracing::error!(company_id = %company_id, error = %error, "voidings were not checked")
            }
        }
    }
    Ok(resolved)
}

pub async fn alert_expiring_certificates(
    pool: PgPool,
    companies: Arc<dyn CompanyDirectory>,
    request_id: Option<Uuid>,
) -> Result<usize, UseCaseError> {
    let usecase = AlertExpiringCertificatesUseCase::new(
        Arc::new(PgFiscalProfileRepository::new(pool)),
        companies,
    );
    let response = usecase
        .handle(
            &Caller::system(request_id),
            AlertExpiringCertificatesRequest { now: Utc::now() },
        )
        .await?;
    if !response.failures.is_empty() {
        tracing::warn!(
            failed = response.failures.len(),
            "some certificate expiry warnings were not saved"
        );
    }
    RunFailures::check(response.failures)?;
    Ok(response.data.len())
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use chrono_tz::America::Sao_Paulo;

    use super::*;
    use crate::application::gateways::certificate_reader::CertificateFacts;
    use crate::application::gateways::fakes::certificate_cipher::FakeCertificateCipher;
    use crate::application::gateways::fakes::certificate_reader::FakeCertificateReader;
    use crate::application::gateways::fakes::nfe_gateway::FakeNfeGateway;
    use crate::application::gateways::fakes::note_reader::FakeNoteReader;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::document_directory::FakeDocumentDirectory;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::ports::fakes::integration_key_directory::FakeIntegrationKeyDirectory;
    use crate::application::ports::fakes::member_directory::FakeMemberDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
    use crate::application::ports::fakes::ticket_directory::FakeTicketDirectory;
    use crate::application::repositories::traits::fiscal_profile_repository::FiscalProfileRepository;
    use crate::application::usecases::fixtures::{COMPANY_CNPJ, profile, sealed};
    use crate::enterprise::entities::certificate::{Certificate, CertificateRecord};
    use crate::infra::database::testing::{action, migrate, outbox_types};

    #[sqlx::test(migrations = false)]
    async fn the_daily_job_warns_each_certificate_due_once(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let mut stored = profile(company_id);
        let today = Utc::now().with_timezone(&Sao_Paulo).date_naive();
        let expires_on = today + TimeDelta::days(7);
        stored.set_certificate(Certificate::restore(CertificateRecord {
            pfx: sealed(b"pfx"),
            password: sealed(b"senha"),
            owner: "BOA SAFRA".to_string(),
            expires_at: Sao_Paulo
                .from_local_datetime(&expires_on.and_hms_opt(12, 0, 0).unwrap())
                .unwrap()
                .with_timezone(&Utc),
            last_warned_days: None,
        }));
        PgFiscalProfileRepository::new(pool.clone())
            .save(&stored, &action(company_id))
            .await
            .unwrap();
        let companies = Arc::new(FakeCompanyDirectory::default().with(company_id, COMPANY_CNPJ));

        let first = alert_expiring_certificates(pool.clone(), companies.clone(), None)
            .await
            .unwrap();
        let again = alert_expiring_certificates(pool.clone(), companies, None)
            .await
            .unwrap();

        assert_eq!((first, again), (1, 0));
        let types = outbox_types(&pool).await;
        assert_eq!(
            types
                .iter()
                .filter(|kind| *kind == "CertificateExpiryDetected")
                .count(),
            1
        );
    }

    fn empty_ports_and_engines() -> (FiscalPorts, Engines) {
        let ports = FiscalPorts {
            finance: Arc::new(FakeFinanceDirectory::default()),
            partners: Arc::new(FakePartnerDirectory::default()),
            companies: Arc::new(FakeCompanyDirectory::default()),
            products: Arc::new(FakeProductCatalog::default()),
            tickets: Arc::new(FakeTicketDirectory::default()),
            documents: Arc::new(FakeDocumentDirectory::default()),
            members: Arc::new(FakeMemberDirectory::default()),
            keys: Arc::new(FakeIntegrationKeyDirectory::default()),
            closed_months: Arc::new(
                crate::application::ports::fakes::closed_months::FakeClosedMonths::default(),
            ),
        };
        let engines = Engines {
            nfe: Arc::new(FakeNfeGateway::default()),
            cipher: Arc::new(FakeCertificateCipher),
            reader: Arc::new(FakeCertificateReader::new(
                CertificateFacts {
                    owner: String::new(),
                    expires_at: Utc::now(),
                    cnpj: None,
                    cpf: None,
                },
                "",
            )),
            notes: Arc::new(FakeNoteReader::default()),
        };
        (ports, engines)
    }

    #[sqlx::test(migrations = false)]
    async fn the_processing_check_runs_only_for_companies_with_notes_waiting(pool: PgPool) {
        migrate(&pool).await;
        let (ports, engines) = empty_ports_and_engines();

        assert!(
            companies_with_processing_notes(&pool)
                .await
                .unwrap()
                .is_empty()
        );
        let cursor = ChecksCursor::default();
        let until = Instant::now() + ROUND_AT_MOST;
        let company_id = Uuid::now_v7();
        sqlx::query(
            "WITH note AS (
               INSERT INTO fiscal.invoices
                 (id, company_id, direction, kind, number, issuer_document, issuer_name,
                  issued_on, total, created_at)
               VALUES (gen_random_uuid(), $1, 'received', 'other', '1', '11222333000181',
                       'Emitente', '2026-10-15', 100, now())
               RETURNING id
             )
             INSERT INTO fiscal.invoice_corrections
               (id, invoice_id, company_id, sequence, text, status, sent_at)
             SELECT gen_random_uuid(), id, $1, 1, 'A placa correta é ABC1D23', 'sending', now() - interval '4 minutes'
             FROM note",
        )
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(
            companies_with_processing_notes(&pool).await.unwrap(),
            [company_id]
        );
        sqlx::query("DELETE FROM fiscal.invoices")
            .execute(&pool)
            .await
            .unwrap();
        let company_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO fiscal.number_voidings
               (id, company_id, environment, series, first_number, last_number, year, reason,
                status, sent_at)
             VALUES (gen_random_uuid(), $1, 'homologation', 1, 3, 4, 2026,
                     'Números pulados no sistema', 'sending', now() - interval '4 minutes')",
        )
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(
            companies_with_processing_notes(&pool).await.unwrap(),
            [company_id]
        );
        let (late_ports, late_engines) = empty_ports_and_engines();
        check_with(
            pool.clone(),
            late_ports,
            late_engines,
            None,
            Instant::now(),
            &cursor,
        )
        .await
        .unwrap();
        assert_eq!(*cursor.0.lock().unwrap(), Some((company_id, None)));
        assert_eq!(
            check_with(pool, ports, engines, None, until, &cursor)
                .await
                .unwrap(),
            0
        );
    }

    /// The company of a note SEFAZ hasn't answered, without its profile nor its tax rule.
    async fn waiting_note(pool: &PgPool) -> Uuid {
        let (note, company_id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "SET LOCAL session_replication_role = replica;
             INSERT INTO fiscal.invoices
               (id, company_id, direction, kind, number, series, issuer_document, issuer_name,
                issued_on, total, created_at, environment)
             VALUES ('{note}', '{company_id}', 'issued', 'nfe', '1', '1', '11222333000181', 'X',
                     CURRENT_DATE, 0, now(), 'homologation');
             INSERT INTO fiscal.issued_invoices
               (invoice_id, sale_id, status, environment, tax_rule_id, processing_since,
                tax_rule_version_id)
             VALUES ('{note}', '{note}', 'processing', 'homologation', '{note}',
                     now() - interval '10 minutes', '{note}');"
        )))
        .execute(pool)
        .await
        .unwrap();
        company_id
    }

    #[sqlx::test(migrations = false)]
    async fn a_round_out_of_time_leaves_the_next_to_begin_with_the_company_it_did_not_reach(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let mut companies = Vec::new();
        for _ in 0..3 {
            companies.push(waiting_note(&pool).await);
        }
        companies.sort();
        let cursor = ChecksCursor::default();
        let round = async |until| {
            let (ports, engines) = empty_ports_and_engines();
            check_with(pool.clone(), ports, engines, None, until, &cursor)
                .await
                .unwrap();
            *cursor.0.lock().unwrap()
        };

        assert_eq!(round(Instant::now()).await, Some((companies[0], None)));
        *cursor.0.lock().unwrap() = Some((companies[1], None));
        assert_eq!(round(Instant::now()).await, Some((companies[1], None)));
        let time_left = Instant::now() + ROUND_AT_MOST;
        assert_eq!(round(time_left).await, None);
    }
}
