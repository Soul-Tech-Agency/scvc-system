use crate::enterprise::entities::Title;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    AccountNotFound,
    CategoryNotFound,
    BoardPriceNotFound,
    BeforeOpening,
    AccountHasBalance,
    AccountHasTransactions,
    AccountLockedByTransactions,
    AccountNameInUse,
    CategoryNameInUse,
    CategoryInUse,
    BoardPriceInUse,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome<T> {
    Done(T),
    Refused(Refusal),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TitleChange {
    Insert(Title),
    Update(Title),
    Remove(Title),
}

impl TitleChange {
    pub(crate) fn title(&self) -> &Title {
        match self {
            Self::Insert(title) | Self::Update(title) | Self::Remove(title) => title,
        }
    }
}
