pub mod company_fiscal_repository;
pub mod customer_tax_profile_repository;
pub mod fiscal_profile_repository;
pub mod invoice_repository;
pub mod partner_tax_profile_repository;
pub mod product_tax_repository;
pub mod tax_rule_repository;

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
