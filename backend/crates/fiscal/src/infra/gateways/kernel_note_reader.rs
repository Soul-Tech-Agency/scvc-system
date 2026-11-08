use shared_kernel::DomainError;
use shared_kernel::nfe::{self, NfeData, SignatureVerdict, TrustAnchors};

use crate::application::gateways::note_reader::NoteReader;

pub struct KernelNoteReader {
    anchors: TrustAnchors,
}

impl KernelNoteReader {
    pub fn new(anchors: TrustAnchors) -> Self {
        Self { anchors }
    }
}

impl NoteReader for KernelNoteReader {
    fn read(&self, bytes: &[u8]) -> Result<(NfeData, SignatureVerdict), DomainError> {
        nfe::read_verified(bytes, &self.anchors)
    }
}
