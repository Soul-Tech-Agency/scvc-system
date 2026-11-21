use chrono::NaiveDate;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};

use crate::enterprise::entities::Movement;
use crate::enterprise::value_objects::Crop;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    InsufficientStock,
    TooLarge,
    ProductHasStock,
    ProductInUse,
    ProductNameInUse,
    ProductNotFound,
    HarvestOverlap,
    HarvestHasStock,
    HarvestInUse,
    HarvestNameInUse,
    HarvestNotFound,
    NotReversible,
    AlreadyProcessed,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome<T> {
    Done(T),
    Refused(Refusal),
}

pub(crate) type MovementAction = Box<dyn FnOnce(&[Movement]) -> Vec<ActionPerformed> + Send>;

pub(crate) fn single_action(
    build: impl FnOnce(&[Movement]) -> ActionPerformed + Send + 'static,
) -> MovementAction {
    Box::new(move |saved| vec![build(saved)])
}

pub(crate) type MovementEvents = Box<dyn FnOnce(&[Movement]) -> Vec<EventEnvelope> + Send>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HarvestChoice {
    pub(crate) crop: Crop,
    pub(crate) date: NaiveDate,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct WriteExtra {
    pub(crate) inbox: Option<InboxEntry>,
    pub(crate) harvest_choice: Option<HarvestChoice>,
}

pub(crate) fn fixed_events(events: Vec<EventEnvelope>) -> MovementEvents {
    Box::new(move |_| events)
}
