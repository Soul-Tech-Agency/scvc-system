#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortfallOrigin {
    TicketUnlinked,
    TicketCorrected,
}

text_enum!(ShortfallOrigin, "origin", "Origem da cobrança inválida.", {
    TicketUnlinked => "ticket_unlinked",
    TicketCorrected => "ticket_corrected",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortfallChargeStatus {
    Pending,
    Approved,
    Dismissed,
    Canceled,
}

text_enum!(ShortfallChargeStatus, "status", "Situação da cobrança inválida.", {
    Pending => "pending",
    Approved => "approved",
    Dismissed => "dismissed",
    Canceled => "canceled",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelingCause {
    TicketLinked,
    TicketCorrectedUp,
    WithdrawalCanceled,
    WithdrawalReversed,
}

text_enum!(LevelingCause, "cause", "Causa inválida.", {
    TicketLinked => "ticket_linked",
    TicketCorrectedUp => "ticket_corrected_up",
    WithdrawalCanceled => "withdrawal_canceled",
    WithdrawalReversed => "withdrawal_reversed",
});

impl LevelingCause {
    pub fn reason(&self) -> &'static str {
        match self {
            LevelingCause::TicketLinked => "Novo ticket vinculado ao contrato",
            LevelingCause::TicketCorrectedUp => "Peso do ticket corrigido para cima",
            LevelingCause::WithdrawalCanceled => "Retirada isenta cancelada",
            LevelingCause::WithdrawalReversed => "Retirada isenta estornada",
        }
    }

    #[cfg(test)]
    pub fn is_ticket(&self) -> bool {
        matches!(
            self,
            LevelingCause::TicketLinked | LevelingCause::TicketCorrectedUp
        )
    }
}

#[cfg(test)]
mod tests {
    mod origin {
        use super::super::*;

        text_enum_tests!(ShortfallOrigin);
    }

    mod status {
        use super::super::*;

        text_enum_tests!(ShortfallChargeStatus);
    }

    mod cause {
        use super::super::*;

        text_enum_tests!(LevelingCause);
    }
}
