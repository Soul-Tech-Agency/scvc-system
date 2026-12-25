use chrono::{DateTime, Utc};
use shared_kernel::storage::{MediaType, OriginalName};
use shared_kernel::{DomainError, now};
use uuid::Uuid;

use super::attachment::{Removal, company_folder};
use crate::enterprise::value_objects::task_file_kind::TaskFileKind;

pub const MAX_FILES: usize = 20;

pub fn limit_reached() -> DomainError {
    DomainError::Rule {
        code: "task_file_limit",
        message: "Esta tarefa já tem 20 arquivos.".to_string(),
    }
}

/// A file of a task. Removed, only its row stays, without its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskFile {
    pub id: Uuid,
    pub company_id: Uuid,
    pub task_id: Uuid,
    pub kind: TaskFileKind,
    pub content_type: String,
    pub size_bytes: i64,
    pub sha256: String,
    pub original_name: Option<OriginalName>,
    pub uploaded_by: Uuid,
    pub uploaded_at: DateTime<Utc>,
    pub removal: Option<Removal>,
}

pub struct NewTaskFile {
    pub company_id: Uuid,
    pub task_id: Uuid,
    pub media: MediaType,
    pub size_bytes: usize,
    pub sha256: String,
    pub original_name: Option<OriginalName>,
    pub uploaded_by: Uuid,
}

impl TaskFile {
    pub fn new(new: NewTaskFile) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: new.company_id,
            task_id: new.task_id,
            kind: new.media.try_into()?,
            content_type: new.media.mime().to_string(),
            size_bytes: i64::try_from(new.size_bytes).unwrap_or(i64::MAX),
            sha256: new.sha256,
            original_name: new.original_name,
            uploaded_by: new.uploaded_by,
            uploaded_at: now(),
            removal: None,
        })
    }

    pub fn remove(&mut self, removed_by: Uuid) {
        self.original_name = None;
        self.removal = Some(Removal {
            removed_by,
            removed_at: now(),
        });
    }

    pub fn key(&self) -> String {
        format!("{}{}", company_folder(self.company_id), self.id)
    }

    pub fn preview_key(&self) -> Option<String> {
        (self.kind == TaskFileKind::Photo).then(|| format!("{}.preview", self.key()))
    }

    pub fn extension(&self) -> &'static str {
        match (self.kind, self.content_type.as_str()) {
            (TaskFileKind::Excel, _) => "xlsx",
            (TaskFileKind::Pdf, _) => "pdf",
            (TaskFileKind::Word, _) => "docx",
            (TaskFileKind::Photo, "image/png") => "png",
            (TaskFileKind::Photo, "image/webp") => "webp",
            (TaskFileKind::Photo, _) => "jpg",
        }
    }
}
