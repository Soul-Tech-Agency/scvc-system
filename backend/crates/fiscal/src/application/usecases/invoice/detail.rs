use std::collections::HashMap;

use chrono::{DateTime, Utc};
use shared_kernel::nfe::CompanyRole;
use shared_kernel::value_objects::PAYROLL_READ;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::today_brasilia;
use crate::application::ports::finance_directory::{
    FinanceDirectory, MatchQuery, OperationRef, TitleRef,
};
use crate::application::ports::member_directory::MemberDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::invoice_repository::{
    InvoiceRepository, ReceivedDetails,
};
use crate::application::usecases::import::view::visibility;
use crate::application::usecases::unique;
use crate::enterprise::entities::correction::{InvoiceCorrection, in_force};
use crate::enterprise::entities::invoice::Invoice;

pub const DUPLICATAS_READ: &str = "read";
pub const NOT_CHECKED: &str = "not_checked";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TitleView {
    Visible(TitleRef),
    Hidden,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Duplicatas {
    pub state: String,
    pub count: Option<i64>,
    pub total: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Protocol {
    pub status: i16,
    pub number: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrectionView {
    pub letter: InvoiceCorrection,
    pub in_force: bool,
    pub sent_by_name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InvoiceDetail {
    pub corrections: Vec<CorrectionView>,
    pub signature_problem: Option<String>,
    pub signature_kept_by: Option<Uuid>,
    pub signature_kept_by_name: Option<String>,
    pub signature_kept_at: Option<DateTime<Utc>>,
    pub protocol: Option<Protocol>,
    pub duplicatas: Option<Duplicatas>,
    pub title: Option<TitleView>,
    pub link_suggestion: Option<OperationRef>,
    pub purge_on_removal: bool,
}

pub struct DetailSources<'a> {
    pub invoices: &'a dyn InvoiceRepository,
    pub finance: &'a dyn FinanceDirectory,
    pub partners: &'a dyn PartnerDirectory,
    pub members: &'a dyn MemberDirectory,
    pub retention_purge: bool,
}

fn duplicatas_of(details: Option<&ReceivedDetails>) -> Duplicatas {
    match details {
        Some(details) if details.duplicatas == DUPLICATAS_READ => Duplicatas {
            state: details.duplicatas.clone(),
            count: Some(details.duplicatas_count),
            total: Some(details.duplicatas_total),
        },
        Some(details) => Duplicatas {
            state: details.duplicatas.clone(),
            count: None,
            total: None,
        },
        None => Duplicatas {
            state: NOT_CHECKED.to_string(),
            count: None,
            total: None,
        },
    }
}

fn title_view(actor: &Actor, title: TitleRef) -> TitleView {
    let visible = actor.has("title:read") && (!title.payroll || actor.has(PAYROLL_READ));
    if visible {
        TitleView::Visible(title)
    } else {
        TitleView::Hidden
    }
}

async fn link_suggestion(
    sources: &DetailSources<'_>,
    actor: &Actor,
    invoice: &Invoice,
    details: Option<&ReceivedDetails>,
) -> Result<Option<OperationRef>, UseCaseError> {
    if invoice.operation().is_some() || !actor.has("invoice:update") {
        return Ok(None);
    }
    let role = match details.map(|details| details.company_role.as_str()) {
        Some("issuer") => CompanyRole::Issuer,
        _ => CompanyRole::Recipient,
    };
    let counterpart = match role {
        CompanyRole::Issuer => invoice.recipient_document(),
        CompanyRole::Recipient => Some(invoice.issuer_document()),
    };
    let Some(document) = counterpart else {
        return Ok(None);
    };
    let company_id = actor.company_id();
    let partners = sources
        .partners
        .by_documents(company_id, std::slice::from_ref(document))
        .await?;
    let Some(partner) = partners
        .iter()
        .find(|partner| !partner.removed && partner.document == *document)
    else {
        return Ok(None);
    };
    let query = MatchQuery {
        partner_id: partner.id,
        total: invoice.total(),
        role,
        issued_on: invoice.issued_on(),
    };
    let found: Vec<OperationRef> = sources
        .finance
        .matching_operations(company_id, std::slice::from_ref(&query), visibility(actor))
        .await?
        .into_iter()
        .filter(|matched| matched.query == 0)
        .map(|matched| matched.operation)
        .collect();
    if found.is_empty() {
        return Ok(None);
    }
    let pairs: Vec<_> = found
        .iter()
        .map(|operation| (operation.kind, operation.id))
        .collect();
    let linked = sources
        .invoices
        .linked_operations(company_id, &pairs)
        .await?;
    let open: Vec<OperationRef> = found
        .into_iter()
        .filter(|operation| !linked.contains(&(operation.kind, operation.id)))
        .collect();
    Ok(match <[OperationRef; 1]>::try_from(open) {
        Ok([only]) => Some(only),
        Err(_) => None,
    })
}

async fn corrections(
    sources: &DetailSources<'_>,
    company_id: Uuid,
    invoice: &Invoice,
) -> Result<Vec<CorrectionView>, UseCaseError> {
    let letters = sources
        .invoices
        .corrections(company_id, invoice.id())
        .await?;
    let senders = unique(letters.iter().filter_map(|letter| letter.sent_by).collect());
    let names = if senders.is_empty() {
        HashMap::new()
    } else {
        sources.members.names(company_id, &senders).await?
    };
    let current = in_force(&letters).map(|letter| letter.id);
    Ok(letters
        .into_iter()
        .map(|letter| CorrectionView {
            in_force: current == Some(letter.id),
            sent_by_name: letter.sent_by.and_then(|id| names.get(&id).cloned()),
            letter,
        })
        .collect())
}

pub async fn load_detail(
    sources: &DetailSources<'_>,
    actor: &Actor,
    invoice: &Invoice,
    details: Option<&ReceivedDetails>,
) -> Result<InvoiceDetail, UseCaseError> {
    if !invoice.is_received() {
        return Ok(InvoiceDetail {
            corrections: corrections(sources, actor.company_id(), invoice).await?,
            ..InvoiceDetail::default()
        });
    }
    let company_id = actor.company_id();
    let kept_by = details.and_then(|details| details.signature_kept_by);
    let signature_kept_by_name = match kept_by {
        Some(user_id) => sources
            .members
            .names(company_id, &[user_id])
            .await?
            .remove(&user_id),
        None => None,
    };
    let duplicatas = duplicatas_of(details);
    let title = if duplicatas.state == DUPLICATAS_READ {
        sources
            .finance
            .title_by_fiscal_invoice(company_id, invoice.id())
            .await?
            .map(|title| title_view(actor, title))
    } else {
        None
    };
    let retention_ended =
        shared_kernel::retention::retained_until(invoice.issued_on()) < today_brasilia();
    Ok(InvoiceDetail {
        corrections: Vec::new(),
        signature_problem: details.and_then(|details| details.signature_problem.clone()),
        signature_kept_by: kept_by,
        signature_kept_by_name,
        signature_kept_at: details.and_then(|details| details.signature_kept_at),
        protocol: details.and_then(|details| {
            Some(Protocol {
                status: details.protocol_status?,
                number: details.protocol_number.clone()?,
            })
        }),
        duplicatas: Some(duplicatas),
        title,
        link_suggestion: link_suggestion(sources, actor, invoice, details).await?,
        purge_on_removal: retention_ended && sources.retention_purge,
    })
}
