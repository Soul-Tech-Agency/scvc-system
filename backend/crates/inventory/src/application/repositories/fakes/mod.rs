pub mod company_stock_repository;
pub mod grain_debt_repository;
pub mod harvest_repository;
pub mod movement_repository;
pub mod old_exit_repository;
pub mod owner_exit_repository;
pub mod product_repository;
pub mod residue_setting_repository;
pub mod stock_balance_repository;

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
