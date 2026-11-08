use std::collections::HashMap;
use std::sync::Mutex;

use shared_kernel::DomainError;
use shared_kernel::nfe::{self, ContentDigest, NfeData, SignatureVerdict};

use crate::application::gateways::note_reader::NoteReader;

pub struct FakeNoteReader {
    default: SignatureVerdict,
    by_key: Mutex<HashMap<String, (SignatureVerdict, Option<String>)>>,
}

impl Default for FakeNoteReader {
    fn default() -> Self {
        Self {
            default: SignatureVerdict::Absent,
            by_key: Mutex::new(HashMap::new()),
        }
    }
}

impl FakeNoteReader {
    pub fn verdict(self, key: &str, verdict: SignatureVerdict, digest: Option<&str>) -> Self {
        self.by_key
            .lock()
            .unwrap()
            .insert(key.to_string(), (verdict, digest.map(str::to_string)));
        self
    }
}

impl NoteReader for FakeNoteReader {
    fn read(&self, bytes: &[u8]) -> Result<(NfeData, SignatureVerdict), DomainError> {
        let mut data = nfe::read(bytes)?;
        let configured = self
            .by_key
            .lock()
            .unwrap()
            .get(data.access_key.as_str())
            .cloned();
        let (verdict, digest) = configured.unwrap_or((self.default.clone(), None));
        data.content_digest = digest.as_deref().and_then(ContentDigest::parse);
        Ok((data, verdict))
    }
}
