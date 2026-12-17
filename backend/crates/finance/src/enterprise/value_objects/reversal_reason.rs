use chrono::NaiveDate;

/// ADR 0042 D2.R 3: the codes `offsets_reason_code_check` accepts as built by 1-0a; each later code
/// arrives with its owner's widening.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReversalReason {
    TicketReversed,
    AllocationEnded,
    SaleCanceled,
    BuyerChanged,
    RemainderRepriced,
    FixationReleased,
}

text_enum!(ReversalReason, "reason_code", "Motivo do estorno inválido.", {
    TicketReversed => "ticket_reversed",
    AllocationEnded => "allocation_ended",
    SaleCanceled => "sale_canceled",
    BuyerChanged => "buyer_changed",
    RemainderRepriced => "remainder_repriced",
    FixationReleased => "fixation_released",
});

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "R2 1-0c2 writes the first reversal")
)]
impl ReversalReason {
    pub fn text(self) -> &'static str {
        match self {
            Self::TicketReversed => "Ticket estornado",
            Self::AllocationEnded => "Parte encerrada na divisão",
            Self::SaleCanceled => "Venda cancelada",
            Self::BuyerChanged => "Comprador alterado",
            Self::RemainderRepriced => "Preço da sobra alterado",
            Self::FixationReleased => "Fixação liberada",
        }
    }

    /// The stored `reason`: the code's text, and, when the cause's month was closed, the date the
    /// reversal was posted on instead (D2.R 2).
    pub fn reason(self, moved_to: Option<NaiveDate>) -> String {
        match moved_to {
            Some(date) => format!(
                "{} (mês fechado: lançado em {})",
                self.text(),
                date.format("%d/%m/%Y")
            ),
            None => self.text().to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(ReversalReason);

    #[test]
    fn the_reason_names_the_date_a_closed_month_moved_it_to() {
        assert_eq!(ReversalReason::SaleCanceled.reason(None), "Venda cancelada");
        assert_eq!(
            ReversalReason::TicketReversed.reason(NaiveDate::from_ymd_opt(2027, 1, 1)),
            "Ticket estornado (mês fechado: lançado em 01/01/2027)"
        );
    }

    #[test]
    fn the_codes_are_the_base_set_of_the_database_check() {
        let codes: Vec<&str> = ReversalReason::ALL
            .iter()
            .map(|code| code.as_str())
            .collect();
        assert_eq!(
            codes,
            [
                "ticket_reversed",
                "allocation_ended",
                "sale_canceled",
                "buyer_changed",
                "remainder_repriced",
                "fixation_released"
            ]
        );
    }
}
