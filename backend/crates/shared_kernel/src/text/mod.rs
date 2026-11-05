//! Pure text helpers shared by the bounded contexts.
//!
//! MERGE POINT: slice S0a (`normalize_for_search` etc.) also creates this file on
//! its own branch. When both land, keep both `pub mod` lines.

pub mod business_name;
