use std::collections::HashMap;

use chrono::{DateTime, Utc};
use shared_kernel::nfe::CompanyRole;
use shared_kernel::storage::FileStorage;
use shared_kernel::value_objects::PAYROLL_READ;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::purchase_draft::is_entry;
use super::ticket::{TicketView, ticket_of};
use super::today_brasilia;
use crate::application::ports::finance_directory::{
    FinanceDirectory, MatchQuery, OperationRef, PurchaseRef, TitleRef,
};
use crate::application::ports::member_directory::MemberDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::ticket_directory::TicketDirectory;
use crate::application::repositories::traits::invoice_repository::{
    InvoiceRepository, ReceivedDetails,
};
use crate::application::usecases::link_suggestion::{link_suggestions, or_nothing};
use crate::application::usecases::unique;
use crate::enterprise::entities::correction::{InvoiceCorrection, in_force};
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::value_objects::invoice::InvoiceOperation;

pub const DUPLICATAS_READ: &str = "read";
pub const NOT_CHECKED: &str = "not_checked";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TitleView {
    Visible(TitleRef),
    Hidden,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PurchaseView {
    Visible(PurchaseRef),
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
    pub purchase: Option<PurchaseView>,
    pub input_purchase: Option<PurchaseView>,
    /// Its issuer's entry (`tpNF` 0), which opens no purchase; `None` when no XML of it can be read.
    pub is_entry: Option<bool>,
    pub link_suggestion: Option<OperationRef>,
    pub ticket: Option<TicketView>,
    pub purge_on_removal: bool,
}

pub struct DetailSources<'a> {
    pub invoices: &'a dyn InvoiceRepository,
    pub finance: &'a dyn FinanceDirectory,
    pub partners: &'a dyn PartnerDirectory,
    pub members: &'a dyn MemberDirectory,
    pub tickets: &'a dyn TicketDirectory,
    pub storage: &'a dyn FileStorage,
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

/// The purchase of each kind that a note has: the one opened from it, or the one it is linked to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotePurchases {
    pub grain: Option<PurchaseRef>,
    pub supplies: Option<PurchaseRef>,
}

impl NotePurchases {
    /// The one that holds the note.
    pub fn holding(self) -> Option<InvoiceOperation> {
        let holds = PurchaseRef::holds_its_note;
        let grain = self.grain.filter(holds);
        let supplies = self.supplies.filter(holds);
        grain
            .map(|purchase| InvoiceOperation::Purchase(purchase.id))
            .or_else(|| supplies.map(|purchase| InvoiceOperation::InputPurchase(purchase.id)))
    }
}

/// `linked` is the operation the note is linked to.
pub async fn purchases_of(
    finance: &dyn FinanceDirectory,
    company_id: Uuid,
    invoice_id: Uuid,
    linked: Option<InvoiceOperation>,
) -> Result<NotePurchases, UseCaseError> {
    let (grain, supplies) = match linked {
        Some(InvoiceOperation::Purchase(id)) => (Some(id), None),
        Some(InvoiceOperation::InputPurchase(id)) => (None, Some(id)),
        _ => (None, None),
    };
    Ok(NotePurchases {
        grain: finance
            .purchase_of_note(company_id, invoice_id, grain)
            .await?,
        supplies: finance
            .input_purchase_of_note(company_id, invoice_id, supplies)
            .await?,
    })
}

/// The purchase, of grain or of supplies, that holds the note.
pub async fn holding_purchase(
    finance: &dyn FinanceDirectory,
    company_id: Uuid,
    invoice_id: Uuid,
    linked: Option<InvoiceOperation>,
) -> Result<Option<InvoiceOperation>, UseCaseError> {
    let purchases = purchases_of(finance, company_id, invoice_id, linked).await?;
    Ok(purchases.holding())
}

/// Who has no `permission` only learns that the note has a purchase, while it holds the note.
fn purchase_view(actor: &Actor, permission: &str, purchase: PurchaseRef) -> Option<PurchaseView> {
    if actor.has(permission) {
        Some(PurchaseView::Visible(purchase))
    } else {
        purchase.holds_its_note().then_some(PurchaseView::Hidden)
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
    let mut found = link_suggestions(sources.finance, sources.invoices, actor, &[query]).await?;
    Ok(found.remove(&0))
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
    let title = sources
        .finance
        .title_by_fiscal_invoice(company_id, invoice.id())
        .await?
        .map(|title| title_view(actor, title));
    let purchases = purchases_of(
        sources.finance,
        company_id,
        invoice.id(),
        invoice.operation(),
    )
    .await?;
    let suggestion = if title.is_none() && purchases.clone().holding().is_none() {
        or_nothing(
            company_id,
            link_suggestion(sources, actor, invoice, details),
        )
        .await
    } else {
        None
    };
    let ticket = if actor.has("ticket:read") {
        ticket_of(sources.invoices, sources.tickets, company_id, invoice.id()).await?
    } else {
        None
    };
    let is_entry = or_nothing(
        company_id,
        is_entry(sources.invoices, sources.storage, company_id, invoice.id()),
    )
    .await;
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
        purchase: purchases
            .grain
            .and_then(|purchase| purchase_view(actor, "purchase:read", purchase)),
        input_purchase: purchases
            .supplies
            .and_then(|purchase| purchase_view(actor, "input_purchase:read", purchase)),
        is_entry,
        link_suggestion: suggestion,
        ticket,
        purge_on_removal: retention_ended && sources.retention_purge,
    })
}
