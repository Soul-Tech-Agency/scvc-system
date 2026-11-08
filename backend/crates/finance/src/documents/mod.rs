//! Document attachments (ADR 0016). The topic's code lives in the usual layers
//! (`enterprise::entities::document`, `application::usecases::document`, ...); this module
//! holds the adapter over the kernel's shared NF-e reader.
pub mod nfe;
