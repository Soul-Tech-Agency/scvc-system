pub mod get;
pub mod register;
pub mod timeline;
pub mod update;

use serde_json::{Value, json};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::task_timeline_repository::{
    TimelineEntry, TimelineItem,
};
use crate::application::usecases::labels::{Labels, Lookups, Needs};
use crate::enterprise::entities::task_comment::TaskComment;
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::person_ref::PersonRef;

const PERSONAL_FIELDS: [&str; 1] = ["/text"];
const PERMISSION: &str = "task:update";

fn comment_state(comment: &TaskComment) -> Value {
    json!({
        "task_id": comment.task_id(),
        "text": comment.text(),
        "author_id": comment.author_id(),
    })
}

/// Only its author corrects a comment, and through the assistant only with the scope to write.
fn may_correct(actor: &Actor, comment: &TaskComment) -> bool {
    actor.user_id() == Some(comment.author_id()) && actor.scope_allows(PERMISSION)
}

pub struct TimelineView {
    pub entry: TimelineEntry,
    /// Whether the caller may correct it; only a comment ever is.
    pub editable: bool,
}

pub struct TimelineResponse {
    pub data: Vec<TimelineView>,
    pub labels: Labels,
    pub more: bool,
}

async fn respond(
    lookups: &Lookups,
    actor: &Actor,
    entries: Vec<TimelineEntry>,
    more: bool,
) -> Result<TimelineResponse, UseCaseError> {
    let mut needs = Needs::default();
    let author = |needs: &mut Needs, user_id: Uuid| {
        needs.responsible(PersonRef::Member(user_id));
    };
    for entry in &entries {
        match &entry.item {
            TimelineItem::Comment(comment) => author(&mut needs, comment.author_id()),
            TimelineItem::Observation(observation) => {
                needs.observation(observation);
                author(&mut needs, observation.author_id());
            }
            TimelineItem::Created { by: Some(by), .. }
            | TimelineItem::Status { by: Some(by), .. } => author(&mut needs, *by),
            TimelineItem::FileAdded { by, .. } | TimelineItem::FileRemoved { by, .. } => {
                author(&mut needs, *by);
            }
            _ => {}
        }
    }
    let labels = lookups.labels(actor.company_id(), &needs, today()).await?;
    let data = entries
        .into_iter()
        .map(|entry| TimelineView {
            editable: matches!(&entry.item, TimelineItem::Comment(comment) if may_correct(actor, comment)),
            entry,
        })
        .collect();
    Ok(TimelineResponse { data, labels, more })
}

fn entry_of(comment: TaskComment) -> TimelineEntry {
    TimelineEntry {
        id: comment.id(),
        at: comment.created_at(),
        item: TimelineItem::Comment(comment),
    }
}
