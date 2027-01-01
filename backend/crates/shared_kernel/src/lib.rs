mod actor;
pub mod calendar;
mod client_key;
mod clock;
mod error;
pub mod events;
#[cfg(feature = "export")]
pub mod export;
#[cfg(any(feature = "export", feature = "storage"))]
mod file_key;
#[cfg(feature = "http")]
pub mod http;
pub mod idempotency;
#[cfg(feature = "nfe")]
pub mod nfe;
mod pagination;
#[cfg(feature = "photo")]
pub mod photo;
#[cfg(feature = "postgres")]
mod postgres;
pub mod retention;
#[cfg(feature = "storage")]
pub mod storage;
pub mod text;
#[cfg(feature = "typeset")]
pub mod typeset;
pub mod value_objects;

pub use actor::{Actor, AssistantConfirmation, AssistantReach, Caller, CallerKind, Origin};
pub use client_key::client_key;
pub use clock::now;
pub use error::{
    Detailed, DetailedStatus, DomainError, ErrorDuplicateTitle, ErrorOpenAccount,
    ErrorOverContract, ErrorRegistered, PathMessage, PeriodScope, RepositoryError, RunFailures,
    StockShortfall, UseCaseError, root_cause,
};
pub use pagination::{Page, PageMeta, PageRequest};
#[cfg(feature = "postgres")]
pub use postgres::{CONTENTION, contention, inbox, outbox, period_lock};
