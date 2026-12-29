pub mod check;
pub mod download;
pub mod list;
pub mod preview;
pub mod register;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::{Document, DocumentKind};
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::invoice::invoice_json;
use super::invoice::issuing::{IssuingDeps, certificate, changed_action, hash_of, ready_profile};
use super::profile::company_document;
use super::{conflict, rule};
use crate::application::gateways::nfe_gateway::{RegisteredVoiding, VoidingReply, VoidingRequest};
use crate::enterprise::entities::fiscal_profile::FiscalProfile;
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::entities::number_voiding::{
    NumberRange, NumberVoiding, PERSONAL_FIELDS, VoidingProtocol, VoidingStatus, check_numbers,
    check_reason,
};
use crate::enterprise::value_objects::invoice::IssueStatus;
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::sealed_secret::CertificateSecret;

const SEND_ACTION: &str = "fiscal.number_voiding.send";
const ACTION: &str = "fiscal.number_voiding.register";
const VOID_ACTION: &str = "fiscal.invoice.void";
const CNPJ_ONLY: &str =
    "A SEFAZ só aceita inutilizar números de companhia com CNPJ, e esta companhia tem CPF.";
const PRODUCTION_CLOSED: &str = "A inutilização de números em produção ainda não está liberada neste sistema. Use o ambiente de homologação.";
const PREVIEW_CHANGED: &str = "Os números mudaram depois da prévia. Gere uma nova prévia.";

pub struct PreviewVoidingRequest {
    pub first_number: i64,
    pub last_number: i64,
    pub reason: String,
}

pub struct VoidNumbersRequest {
    pub numbers: PreviewVoidingRequest,
    pub preview_sha256: String,
}

pub(crate) struct Issuer {
    document: Document,
    state: String,
    secret: CertificateSecret,
}

pub(crate) struct ReadyVoiding {
    pub voiding: NumberVoiding,
    pub rejected: Vec<Invoice>,
    pub next_number: i64,
    pub sha256: String,
    pub issuer: Issuer,
}

pub fn already_voided(voided: &NumberRange, asked: &NumberRange) -> UseCaseError {
    let (first, last) = (voided.first.max(asked.first), voided.last.min(asked.last));
    let message = if first == last {
        format!("O número {first} já foi inutilizado ou está sendo inutilizado.")
    } else {
        format!("Os números {first} a {last} já foram inutilizados ou estão sendo inutilizados.")
    };
    rule("numbers_already_voided", &message)
}

fn in_use(number: i64, status: IssueStatus) -> UseCaseError {
    let situation = match status {
        IssueStatus::Processing => "em processamento",
        IssueStatus::Authorized => "autorizada",
        IssueStatus::Denied => "denegada",
        IssueStatus::Canceled => "cancelada",
        IssueStatus::Rejected => "rejeitada",
        IssueStatus::Voided => "inutilizada",
    };
    rule(
        "numbers_in_use",
        &format!(
            "O número {number} já é de uma nota {situation}. Só números sem nota autorizada, denegada ou em processamento podem ser inutilizados."
        ),
    )
}

async fn check_free(
    deps: &IssuingDeps,
    company_id: Uuid,
    range: &NumberRange,
    next_number: i64,
) -> Result<(), UseCaseError> {
    if range.last >= next_number {
        return Err(rule(
            "numbers_not_skipped",
            &format!(
                "Só é possível inutilizar números que o sistema já passou. O próximo número da série é {next_number}."
            ),
        ));
    }
    if let Some(voiding) = deps.invoices.overlapping_voiding(company_id, range).await? {
        return Err(already_voided(&voiding.range, range));
    }
    match deps.invoices.number_in_use(company_id, range).await? {
        Some((number, status)) => Err(in_use(number, status)),
        None => Ok(()),
    }
}

/// SEFAZ's message holds the issuer's CNPJ and has no field for a CPF: MOC, NFeInutilizacao
/// (field DP09, rule I02a, refusal 266), and PL_010b_V1.30, leiauteInutNFe_v4.00.xsd, line 45.
async fn check_document(deps: &IssuingDeps, company_id: Uuid) -> Result<(), UseCaseError> {
    let document = company_document(deps.companies.as_ref(), company_id).await?;
    match document.kind() {
        DocumentKind::Cnpj => Ok(()),
        DocumentKind::Cpf => Err(rule("voiding_needs_cnpj", CNPJ_ONLY)),
    }
}

async fn issuer(deps: &IssuingDeps, profile: &FiscalProfile) -> Result<Issuer, UseCaseError> {
    Ok(Issuer {
        document: company_document(deps.companies.as_ref(), profile.company_id()).await?,
        state: profile.address().state().to_string(),
        secret: certificate(deps, profile).await?,
    })
}

pub(crate) async fn prepare(
    deps: &IssuingDeps,
    actor: &Actor,
    request: &PreviewVoidingRequest,
    preview_sha256: Option<&str>,
) -> Result<ReadyVoiding, UseCaseError> {
    let company_id = actor.company_id();
    let now = Utc::now();
    check_numbers(request.first_number, request.last_number)?;
    let reason = check_reason(&request.reason)?;
    check_document(deps, company_id).await?;
    let profile = ready_profile(deps, company_id, now).await?;
    let environment = profile.environment();
    if environment == NfeEnvironment::Production {
        return Err(rule("production_voiding_closed", PRODUCTION_CLOSED));
    }
    let (series, next_number) = match (profile.series(), profile.next_number_for(environment)) {
        (Some(series), Some(number)) => (series, number),
        _ => profile.numbering(environment)?,
    };
    let range = NumberRange {
        environment,
        series,
        first: request.first_number,
        last: request.last_number,
    };
    let changed = || conflict("voiding_preview_changed", PREVIEW_CHANGED);
    check_free(deps, company_id, &range, next_number)
        .await
        .map_err(|error| match error {
            UseCaseError::Domain(_) if preview_sha256.is_some() => changed(),
            error => error,
        })?;
    let rejected = deps.invoices.rejected_in_range(company_id, &range).await?;
    let sha256 = hash_of(&json!({
        "company_id": company_id,
        "environment": environment.as_str(),
        "series": series,
        "first_number": range.first,
        "last_number": range.last,
        "reason": reason,
        "rejected": rejected.iter().map(Invoice::id).collect::<Vec<_>>(),
    }));
    if preview_sha256.is_some_and(|expected| expected != sha256) {
        return Err(changed());
    }
    Ok(ReadyVoiding {
        issuer: issuer(deps, &profile).await?,
        voiding: NumberVoiding::send(company_id, range, reason, actor.user_id(), now),
        rejected,
        next_number,
        sha256,
    })
}

pub(crate) async fn send(
    deps: &IssuingDeps,
    issuer: &Issuer,
    voiding: &NumberVoiding,
) -> Result<VoidingReply, UseCaseError> {
    deps.gateway
        .void_numbers(
            &issuer.secret,
            VoidingRequest {
                issuer_document: &issuer.document,
                state: &issuer.state,
                year: voiding.year,
                range: voiding.range,
                reason: &voiding.reason,
            },
        )
        .await
}

fn voiding_action(actor: &Actor, name: &str, voiding: &NumberVoiding) -> ActionPerformed {
    let protocol = voiding.protocol.as_ref();
    ActionPerformed::new(actor, name, "number_voiding", voiding.id)
        .after(json!({
            "id": voiding.id,
            "series": voiding.range.series,
            "first_number": voiding.range.first,
            "last_number": voiding.range.last,
            "environment": voiding.range.environment.as_str(),
            "reason": voiding.reason,
            "status": voiding.status.as_str(),
            "code": voiding.code,
            "message": voiding.message,
            "protocol": protocol.map(|protocol| protocol.number.as_str()),
            "registered_at": protocol.map(|protocol| protocol.registered_at),
        }))
        .personal_fields(PERSONAL_FIELDS)
}

fn voided(actor: &Actor, mut invoice: Invoice) -> Result<(Invoice, ActionPerformed), UseCaseError> {
    let before = invoice_json(&invoice);
    invoice.void()?;
    let action = changed_action(actor, VOID_ACTION, before, &invoice);
    Ok((invoice, action))
}

pub(crate) async fn save_registered(
    deps: &IssuingDeps,
    actor: &Actor,
    mut voiding: NumberVoiding,
    registered: RegisteredVoiding,
) -> Result<NumberVoiding, UseCaseError> {
    voiding.register(
        &registered.code,
        &registered.message,
        VoidingProtocol {
            number: registered.protocol,
            registered_at: registered.registered_at,
        },
    );
    let notes = deps
        .invoices
        .rejected_in_range(voiding.company_id, &voiding.range)
        .await?
        .into_iter()
        .map(|invoice| voided(actor, invoice))
        .collect::<Result<Vec<_>, _>>()?;
    save_answer(deps, actor, voiding, Some(&registered.xml), &notes).await
}

pub(crate) async fn save_refused(
    deps: &IssuingDeps,
    actor: &Actor,
    mut voiding: NumberVoiding,
    code: &str,
    message: &str,
) -> Result<NumberVoiding, UseCaseError> {
    voiding.reject(code, message);
    save_answer(deps, actor, voiding, None, &[]).await
}

async fn save_answer(
    deps: &IssuingDeps,
    actor: &Actor,
    voiding: NumberVoiding,
    xml: Option<&str>,
    notes: &[(Invoice, ActionPerformed)],
) -> Result<NumberVoiding, UseCaseError> {
    let action = voiding_action(actor, ACTION, &voiding);
    match deps
        .invoices
        .save_voiding(&voiding, xml, Some(&action), notes)
        .await
    {
        Ok(()) => Ok(voiding),
        Err(RepositoryError::Conflict(name)) => {
            match deps
                .invoices
                .find_voiding(voiding.company_id, voiding.id)
                .await?
            {
                Some(stored) if stored.status != VoidingStatus::Sending => Ok(stored),
                _ => Err(RepositoryError::Conflict(name).into()),
            }
        }
        Err(error) => Err(error.into()),
    }
}
