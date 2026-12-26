pub mod company_link_repository;
pub mod company_logo_repository;
pub mod company_repository;
pub mod contact_change_repository;
pub mod member_repository;
pub mod partner_document_repository;
pub mod partner_repository;
pub mod payment_account_repository;
pub mod user_repository;

use shared_kernel::{Page, PageRequest};

fn paginate<T>(items: Vec<T>, page: &PageRequest) -> Page<T> {
    let total = items.len() as i64;
    let offset = usize::try_from(page.offset()).unwrap();
    let limit = usize::try_from(page.limit()).unwrap();

    Page {
        items: items.into_iter().skip(offset).take(limit).collect(),
        total,
    }
}
