pub mod change_record_repository;
pub mod partition_repository;
pub mod purged_subject_repository;
pub mod request_record_repository;

use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest};
use uuid::Uuid;

use crate::enterprise::value_objects::period::Period;

fn within(period: &Period, at: DateTime<Utc>) -> bool {
    period.from().is_none_or(|from| at >= from) && period.to().is_none_or(|to| at <= to)
}

fn paginate<T>(
    mut items: Vec<T>,
    key: impl Fn(&T) -> (DateTime<Utc>, Uuid),
    page: &PageRequest,
) -> Page<T> {
    items.sort_by_key(|item| std::cmp::Reverse(key(item)));
    let total = i64::try_from(items.len()).unwrap();
    let items = items
        .into_iter()
        .skip(usize::try_from(page.offset()).unwrap())
        .take(usize::try_from(page.limit()).unwrap())
        .collect();
    Page { items, total }
}
