use serde::Serialize;
use uuid::Uuid;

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
            return Err(DomainError::invalid(
                "page",
                "A página deve ser maior ou igual a 1.",
            ));
        }
        if !(1..=MAX_PER_PAGE).contains(&per_page) {
            return Err(DomainError::invalid(
                "per_page",
                "A quantidade por página deve estar entre 1 e 100.",
            ));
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

pub fn parse_ids(value: Option<&str>) -> Result<Option<Vec<Uuid>>, DomainError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let invalid = || DomainError::invalid("ids", "Requisição inválida.");
    let parts: Vec<&str> = value
        .split(',')
        .map(str::trim)
        .take(MAX_PER_PAGE as usize + 1)
        .collect();
    if parts.len() > MAX_PER_PAGE as usize {
        return Err(invalid());
    }
    parts
        .into_iter()
        .map(|part| Uuid::parse_str(part).map_err(|_| invalid()))
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invalid_ids(value: &str) -> bool {
        matches!(
            parse_ids(Some(value)),
            Err(DomainError::Invalid { field: "ids", .. })
        )
    }

    #[test]
    fn parses_a_comma_separated_list_of_ids() {
        let a = Uuid::now_v7();
        let b = Uuid::now_v7();

        assert_eq!(parse_ids(None).ok(), Some(None));
        assert_eq!(parse_ids(Some(&a.to_string())).ok(), Some(Some(vec![a])));
        assert_eq!(
            parse_ids(Some(&format!("{a}, {b}"))).ok(),
            Some(Some(vec![a, b]))
        );
    }

    #[test]
    fn rejects_more_than_100_ids_or_a_value_that_isnt_an_id() {
        let ids = |n: usize| {
            (0..n)
                .map(|_| Uuid::now_v7().to_string())
                .collect::<Vec<_>>()
                .join(",")
        };

        assert!(parse_ids(Some(&ids(100))).is_ok());
        assert!(invalid_ids(&ids(101)));
        assert!(invalid_ids("abc"));
        assert!(invalid_ids(""));
        assert!(invalid_ids(&format!("{},", Uuid::now_v7())));
    }

    #[test]
    fn ids_take_any_uuid_format_and_refuse_blanks() {
        let a = Uuid::now_v7();
        let upper = a.to_string().to_uppercase();
        let simple = a.simple().to_string();

        assert_eq!(
            parse_ids(Some(&format!(" {upper} ,{simple}"))).ok(),
            Some(Some(vec![a, a]))
        );
        assert!(invalid_ids(" "));
        assert!(invalid_ids(&format!("{a},,{a}")));
        assert!(invalid_ids(&format!("{a};{a}")));
        assert_eq!(
            parse_ids(Some("x"))
                .err()
                .map(|e| e.to_string().contains("Requisição inválida.")),
            Some(true)
        );
    }

    #[test]
    fn rejects_a_list_far_longer_than_100_ids() {
        let ids = vec![Uuid::now_v7().to_string(); 10_000].join(",");

        assert!(invalid_ids(&ids));
    }

    #[test]
    fn defaults_to_first_page_of_twenty() {
        let request = PageRequest::new(None, None).ok();

        assert_eq!(request.map(|r| (r.page(), r.per_page())), Some((1, 20)));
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
    fn accepts_per_page_limits() {
        assert!(PageRequest::new(Some(1), Some(1)).is_ok());
        assert!(PageRequest::new(Some(1), Some(100)).is_ok());
    }

    #[test]
    fn computes_limit_and_offset() {
        let request = PageRequest::new(Some(3), Some(25)).ok();

        assert_eq!(request.map(|r| (r.limit(), r.offset())), Some((25, 50)));
    }

    #[test]
    fn offset_does_not_overflow_on_the_largest_page() {
        let request = PageRequest::new(Some(u32::MAX), Some(100)).ok();

        assert_eq!(
            request.map(|r| r.offset()),
            Some(i64::from(u32::MAX - 1) * 100)
        );
    }

    #[test]
    fn page_meta_copies_the_request() {
        let request = PageRequest::new(Some(2), Some(10));

        assert_eq!(
            request.map(|r| PageMeta::new(&r, 42)).ok(),
            Some(PageMeta {
                page: 2,
                per_page: 10,
                total: 42
            })
        );
    }

    #[test]
    fn first_page_has_offset_zero() {
        let request = PageRequest::new(Some(1), Some(20)).ok();

        assert_eq!(request.map(|r| r.offset()), Some(0));
    }

    #[test]
    fn page_meta_serializes_as_snake_case() {
        let meta = PageMeta {
            page: 1,
            per_page: 20,
            total: 3,
        };

        assert_eq!(
            serde_json::to_value(meta).ok(),
            Some(serde_json::json!({ "page": 1, "per_page": 20, "total": 3 }))
        );
    }
}
