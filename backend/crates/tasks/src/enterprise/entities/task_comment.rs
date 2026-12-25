use chrono::{DateTime, Utc};
use shared_kernel::{DomainError, now};
use uuid::Uuid;

use crate::enterprise::value_objects::text::COMMENT_TEXT;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskComment {
    id: Uuid,
    company_id: Uuid,
    task_id: Uuid,
    text: String,
    author_id: Uuid,
    created_at: DateTime<Utc>,
    edited_at: Option<DateTime<Utc>>,
    version: i64,
}

pub struct TaskCommentRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub task_id: Uuid,
    pub text: String,
    pub author_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub edited_at: Option<DateTime<Utc>>,
    pub version: i64,
}

impl TaskComment {
    pub fn new(
        company_id: Uuid,
        task_id: Uuid,
        text: &str,
        author_id: Uuid,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            task_id,
            text: COMMENT_TEXT.required(text)?,
            author_id,
            created_at: now(),
            edited_at: None,
            version: 0,
        })
    }

    pub fn restore(record: TaskCommentRecord) -> Self {
        Self {
            id: record.id,
            company_id: record.company_id,
            task_id: record.task_id,
            text: record.text,
            author_id: record.author_id,
            created_at: record.created_at,
            edited_at: record.edited_at,
            version: record.version,
        }
    }

    /// Whether the text changed; the same one isn't a correction.
    pub fn correct(&mut self, text: &str) -> Result<bool, DomainError> {
        let text = COMMENT_TEXT.required(text)?;
        if text == self.text {
            return Ok(false);
        }
        self.text = text;
        self.edited_at = Some(now());
        Ok(true)
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn task_id(&self) -> Uuid {
        self.task_id
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn author_id(&self) -> Uuid {
        self.author_id
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn edited_at(&self) -> Option<DateTime<Utc>> {
        self.edited_at
    }

    pub fn version(&self) -> i64 {
        self.version
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comment_keeps_its_line_breaks_and_only_another_text_is_a_correction() {
        let mut comment = TaskComment::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            " Liguei para a loja.\nEntrega na terça. ",
            Uuid::now_v7(),
        )
        .unwrap();

        assert_eq!(comment.text(), "Liguei para a loja.\nEntrega na terça.");
        assert!(!comment.correct(&format!("{} ", comment.text())).unwrap());
        assert_eq!(comment.edited_at(), None);
        assert!(comment.correct("Entrega na quarta.").unwrap());
        assert!(comment.edited_at().is_some());
        for refused in ["", " \n ", "a\u{0}b", &"a".repeat(2_001)] {
            assert!(comment.correct(refused).is_err(), "{refused:?}");
        }
        assert_eq!(comment.text(), "Entrega na quarta.");
    }
}
