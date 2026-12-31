use chrono::NaiveDate;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReversalReason {
    TicketReversed,
    AllocationEnded,
    SaleCanceled,
    BuyerChanged,
    RemainderRepriced,
    FixationReleased,
    PurchaseUndone,
    PurchaseRejected,
    InputPurchaseUndone,
    WithdrawalUndone,
    WithdrawalCanceled,
    FreightUndone,
    StatementReversed,
    ContractReopened,
    WithholdingLeftMonth,
    NotCharged,
}

text_enum!(ReversalReason, "reason_code", "Motivo do estorno inválido.", {
    TicketReversed => "ticket_reversed",
    AllocationEnded => "allocation_ended",
    SaleCanceled => "sale_canceled",
    BuyerChanged => "buyer_changed",
    RemainderRepriced => "remainder_repriced",
    FixationReleased => "fixation_released",
    PurchaseUndone => "purchase_undone",
    PurchaseRejected => "purchase_rejected",
    InputPurchaseUndone => "input_purchase_undone",
    WithdrawalUndone => "withdrawal_undone",
    WithdrawalCanceled => "withdrawal_canceled",
    FreightUndone => "freight_undone",
    StatementReversed => "statement_reversed",
    ContractReopened => "contract_reopened",
    WithholdingLeftMonth => "withholding_left_month",
    NotCharged => "not_charged",
});

impl ReversalReason {
    pub fn text(self) -> &'static str {
        match self {
            Self::TicketReversed => "Ticket estornado",
            Self::AllocationEnded => "Parte encerrada na divisão",
            Self::SaleCanceled => "Venda cancelada",
            Self::BuyerChanged => "Comprador alterado",
            Self::RemainderRepriced => "Preço da sobra alterado",
            Self::FixationReleased => "Fixação liberada",
            Self::PurchaseUndone => "Compra desfeita",
            Self::PurchaseRejected => "Compra recusada pelo estoque",
            Self::InputPurchaseUndone => "Compra de insumos desfeita",
            Self::WithdrawalUndone => "Retirada desfeita",
            Self::WithdrawalCanceled => "Retirada não cobrada",
            Self::FreightUndone => "Frete desfeito",
            Self::StatementReversed => "Medição de serviço estornada",
            Self::ContractReopened => "Contrato reaberto",
            Self::WithholdingLeftMonth => "Retenção saiu do mês",
            Self::NotCharged => "Não cobrado",
        }
    }

    pub fn reason(self, moved_to: Option<NaiveDate>) -> String {
        moved(self.text().to_string(), moved_to)
    }

    /// The reason with what caused it, "Retenção saiu do mês: compra desfeita".
    pub fn because(self, cause: &str, moved_to: Option<NaiveDate>) -> String {
        moved(format!("{}: {cause}", self.text()), moved_to)
    }
}

fn moved(text: String, moved_to: Option<NaiveDate>) -> String {
    match moved_to {
        Some(date) => format!(
            "{text} (mês fechado: lançado em {})",
            date.format("%d/%m/%Y")
        ),
        None => text,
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
    fn the_codes_are_the_ones_of_the_database_checks() {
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
                "fixation_released",
                "purchase_undone",
                "purchase_rejected",
                "input_purchase_undone",
                "withdrawal_undone",
                "withdrawal_canceled",
                "freight_undone",
                "statement_reversed",
                "contract_reopened",
                "withholding_left_month",
                "not_charged"
            ]
        );
    }
}
