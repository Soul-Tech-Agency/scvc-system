pub mod company_data_repository;
pub mod discount_alias_repository;
pub mod manual_discount_kind_repository;
pub mod participant_alias_repository;
pub mod product_alias_repository;
pub mod scale_repository;
pub mod store;
pub mod ticket_repository;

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
