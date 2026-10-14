use serde::Serialize;

use crate::error::DomainError;

const DEFAULT_PAGE: u32 = 1;
const DEFAULT_PER_PAGE: u32 = 20;
const MAX_PER_PAGE: u32 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    page: u32,
    per_page: u32,
}

impl PageRequest {
    pub fn new(page: Option<u32>, per_page: Option<u32>) -> Result<Self, DomainError> {
        let page = page.unwrap_or(DEFAULT_PAGE);
        let per_page = per_page.unwrap_or(DEFAULT_PER_PAGE);

        if page < 1 {
            return Err(DomainError::Invalid {
                field: "page",
                message: "A página deve ser maior ou igual a 1.".to_string(),
            });
        }

        if !(1..=MAX_PER_PAGE).contains(&per_page) {
            return Err(DomainError::Invalid {
                field: "per_page",
                message: "A quantidade por página deve estar entre 1 e 100.".to_string(),
            });
        }

        Ok(Self { page, per_page })
    }

    pub fn page(&self) -> u32 {
        self.page
    }

    pub fn per_page(&self) -> u32 {
        self.per_page
    }

    pub fn limit(&self) -> i64 {
        i64::from(self.per_page)
    }

    pub fn offset(&self) -> i64 {
        i64::from(self.page - 1) * i64::from(self.per_page)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "http", derive(utoipa::ToSchema))]
pub struct PageMeta {
    pub page: u32,
    pub per_page: u32,
    pub total: i64,
}

impl PageMeta {
    pub fn new(request: &PageRequest, total: i64) -> Self {
        Self {
            page: request.page,
            per_page: request.per_page,
            total,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_first_page_of_twenty() {
        let request = PageRequest::new(None, None).unwrap();

        assert_eq!(request.page(), 1);
        assert_eq!(request.per_page(), 20);
    }

    #[test]
    fn accepts_the_limits_of_per_page() {
        assert_eq!(PageRequest::new(Some(1), Some(1)).unwrap().per_page(), 1);
        assert_eq!(
            PageRequest::new(Some(1), Some(100)).unwrap().per_page(),
            100
        );
    }

    #[test]
    fn rejects_page_zero() {
        assert!(matches!(
            PageRequest::new(Some(0), None),
            Err(DomainError::Invalid { field: "page", .. })
        ));
    }

    #[test]
    fn rejects_per_page_zero() {
        assert!(matches!(
            PageRequest::new(None, Some(0)),
            Err(DomainError::Invalid {
                field: "per_page",
                ..
            })
        ));
    }

    #[test]
    fn rejects_per_page_above_one_hundred() {
        assert!(matches!(
            PageRequest::new(None, Some(101)),
            Err(DomainError::Invalid {
                field: "per_page",
                ..
            })
        ));
    }

    #[test]
    fn computes_limit_and_offset() {
        let request = PageRequest::new(Some(3), Some(25)).unwrap();

        assert_eq!(request.limit(), 25);
        assert_eq!(request.offset(), 50);
    }

    #[test]
    fn offset_of_the_largest_page_does_not_overflow() {
        let request = PageRequest::new(Some(u32::MAX), Some(100)).unwrap();

        assert_eq!(request.offset(), (i64::from(u32::MAX) - 1) * 100);
    }

    #[test]
    fn the_first_page_starts_at_offset_zero() {
        let request = PageRequest::new(Some(1), Some(100)).unwrap();

        assert_eq!(request.offset(), 0);
        assert_eq!(request.limit(), 100);
    }

    #[test]
    fn rejects_page_zero_with_a_pt_br_message() {
        match PageRequest::new(Some(0), Some(20)) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "page");
                assert_eq!(message, "A página deve ser maior ou igual a 1.");
            }
            other => panic!("expected invalid page, got {other:?}"),
        }
    }

    #[test]
    fn rejects_per_page_out_of_range_with_a_pt_br_message() {
        match PageRequest::new(Some(1), Some(101)) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "per_page");
                assert_eq!(message, "A quantidade por página deve estar entre 1 e 100.");
            }
            other => panic!("expected invalid per_page, got {other:?}"),
        }
    }

    #[test]
    fn meta_serializes_with_snake_case_keys() {
        let request = PageRequest::new(Some(2), Some(10)).unwrap();

        assert_eq!(
            serde_json::to_value(PageMeta::new(&request, 42)).unwrap(),
            serde_json::json!({ "page": 2, "per_page": 10, "total": 42 })
        );
    }

    #[test]
    fn meta_copies_the_request_and_total() {
        let request = PageRequest::new(Some(2), Some(10)).unwrap();

        assert_eq!(
            PageMeta::new(&request, 42),
            PageMeta {
                page: 2,
                per_page: 10,
                total: 42
            }
        );
    }
}
