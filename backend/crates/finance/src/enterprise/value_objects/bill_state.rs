/// The state of a card's bill, computed when read (ADR 0053 D4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BillState {
    Open,
    Closed,
    Paid,
    PartiallyPaid,
    Overdue,
}

text_enum!(BillState, "state", "Situação da fatura inválida.", {
    Open => "open",
    Closed => "closed",
    Paid => "paid",
    PartiallyPaid => "partially_paid",
    Overdue => "overdue",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(BillState);
}
