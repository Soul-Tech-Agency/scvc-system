pub mod attach;
pub mod detach;
pub mod get_file;
pub(crate) mod unsaved;

use serde_json::{Value, json};

use crate::enterprise::entities::document::Document;
use crate::enterprise::entities::run_document::RunDocument;

pub fn document_json(link: &RunDocument, document: &Document) -> Value {
    json!({
        "run_id": link.run_id(),
        "document_id": document.id(),
        "purpose": document.purpose().as_str(),
        "media_type": document.media_type(),
        "size_bytes": document.size_bytes(),
        "sha256": document.sha256(),
        "document_date": document.document_date(),
        "detached": link.detached().is_some(),
    })
}
