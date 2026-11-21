use shared_kernel::events::ActionPerformed;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    ScaleNotFound,
    ScaleNameInUse,
    ScaleHasTickets,
    TicketNotFound,
    TicketInStock,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome<T> {
    Done(T),
    Refused(Refusal),
}

pub(crate) type CountAction = Box<dyn FnOnce(u64) -> ActionPerformed + Send>;
