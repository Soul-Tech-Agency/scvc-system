use shared_kernel::events::ActionPerformed;

use crate::enterprise::entities::Movement;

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
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome<T> {
    Done(T),
    Refused(Refusal),
}

pub(crate) type MovementAction = Box<dyn FnOnce(&[Movement]) -> ActionPerformed + Send>;
