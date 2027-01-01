/// What became of a debit proposed to a broker (ADR 0037 R2 12.3), one after the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrokerDebitEventKind {
    Reduced,
    Canceled,
    Confirmed,
    Declined,
    /// A payment to the broker was undone when he had already given something back.
    ToCheck,
    /// Somebody closed a `ToCheck`. Read only: nothing writes it.
    Checked,
    /// Somebody took a refusal back. Read only: nothing writes it.
    Reopened,
}

text_enum!(BrokerDebitEventKind, "kind", "Mudança inválida do débito do corretor.", {
    Reduced => "reduced",
    Canceled => "canceled",
    Confirmed => "confirmed",
    Declined => "declined",
    ToCheck => "to_check",
    Checked => "checked",
    Reopened => "reopened",
});

/// Why the system changed a debit by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrokerDebitCause {
    PaymentUndone,
    LoadBack,
}

text_enum!(BrokerDebitCause, "cause", "Causa inválida da mudança do débito do corretor.", {
    PaymentUndone => "payment_undone",
    LoadBack => "load_back",
});

/// Where a debit is (ADR 0037 R2 12.3): `Canceled` once it left by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrokerDebitStatus {
    Waiting,
    Confirmed,
    Declined,
    Canceled,
}

text_enum!(BrokerDebitStatus, "status", "Situação inválida.", {
    Waiting => "waiting",
    Confirmed => "confirmed",
    Declined => "declined",
    Canceled => "canceled",
});

#[cfg(test)]
mod tests {
    mod status {
        use super::super::*;

        text_enum_tests!(BrokerDebitStatus);
    }

    mod kind {
        use super::super::*;

        text_enum_tests!(BrokerDebitEventKind);
    }

    mod cause {
        use super::super::*;

        text_enum_tests!(BrokerDebitCause);
    }
}
