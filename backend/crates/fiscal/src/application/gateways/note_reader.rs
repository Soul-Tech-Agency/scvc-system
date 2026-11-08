use shared_kernel::DomainError;
use shared_kernel::nfe::{NfeData, SignatureVerdict};

pub trait NoteReader: Send + Sync {
    fn read(&self, bytes: &[u8]) -> Result<(NfeData, SignatureVerdict), DomainError>;
}
