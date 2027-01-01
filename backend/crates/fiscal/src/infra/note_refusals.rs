use shared_kernel::nfe::AccessKey;
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::database::invoice_repository::PgInvoiceRepository;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::ticket_directory::TicketDirectory;
use crate::application::usecases::invoice::input_purchase_draft::{self, SaleOfNote};

/// What a received note refuses when `finance` registers the purchase of supplies it opens, with the
/// codes and the texts of its draft: a scale ticket (`invoice_has_ticket`), and the purchase of the
/// sale it is a trip of (`invoice_sale_has_purchase`); and what it says of that sale. It reads the
/// file storage, so never under a lock.
pub async fn refuse_supplies(
    pool: &PgPool,
    file_storage: &dyn FileStorage,
    finance: &dyn FinanceDirectory,
    tickets: &dyn TicketDirectory,
    actor: &Actor,
    invoice_id: Uuid,
) -> Result<SaleOfNote, UseCaseError> {
    let invoices = PgInvoiceRepository::new(pool.clone());
    input_purchase_draft::refuse_supplies(
        &invoices,
        file_storage,
        finance,
        tickets,
        actor,
        invoice_id,
    )
    .await
}

/// The purchase of the sale alone, without the file storage: for a write that holds the lock of the
/// sale's note.
pub async fn refuse_bought_sale(
    pool: &PgPool,
    finance: &dyn FinanceDirectory,
    company_id: Uuid,
    sale: AccessKey,
) -> Result<(), UseCaseError> {
    let invoices = PgInvoiceRepository::new(pool.clone());
    input_purchase_draft::refuse_bought_sale(&invoices, finance, company_id, sale).await
}

/// The scale ticket alone, without the file storage: for a write that holds the note's lock.
pub async fn refuse_tied_note(
    pool: &PgPool,
    tickets: &dyn TicketDirectory,
    actor: &Actor,
    invoice_id: Uuid,
) -> Result<(), UseCaseError> {
    let invoices = PgInvoiceRepository::new(pool.clone());
    input_purchase_draft::refuse_tied_note(&invoices, tickets, actor, invoice_id).await
}
