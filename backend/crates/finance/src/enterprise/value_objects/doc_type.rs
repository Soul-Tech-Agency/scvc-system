#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DocType {
    NotaFiscal,
    Boleto,
    Cupom,
    Contrato,
    Pedido,
    Comprovante,
    Recibo,
    Outro,
}

text_enum!(DocType, "type", "Tipo de documento inválido.", {
    NotaFiscal => "nota_fiscal",
    Boleto => "boleto",
    Cupom => "cupom",
    Contrato => "contrato",
    Pedido => "pedido",
    Comprovante => "comprovante",
    Recibo => "recibo",
    Outro => "outro",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TargetKind {
    Title,
    Settlement,
    CardBillPayment,
}

text_enum!(TargetKind, "target", "Destino inválido: use title, settlement ou card_bill_payment.", {
    Title => "title",
    Settlement => "settlement",
    CardBillPayment => "card_bill_payment",
});

impl DocType {
    /// The type-vs-target rule the database enforces too (`document_links_type_target_check`).
    pub fn goes_on(self, target: TargetKind) -> bool {
        match target {
            TargetKind::Title => !matches!(self, DocType::Comprovante | DocType::Recibo),
            TargetKind::Settlement | TargetKind::CardBillPayment => {
                matches!(
                    self,
                    DocType::Comprovante | DocType::Recibo | DocType::Outro
                )
            }
        }
    }

    /// Every type except `outro` is kept for the legal period after its last link (Q-1, AC-43).
    pub fn is_retained(self) -> bool {
        self != DocType::Outro
    }

    /// The free "Descrição" of AC-53.
    pub fn takes_description(self) -> bool {
        matches!(self, DocType::Contrato | DocType::Pedido | DocType::Outro)
    }

    /// A receipt that proves a payment ("comprovante"/"recibo").
    pub fn is_payment_proof(self) -> bool {
        matches!(self, DocType::Comprovante | DocType::Recibo)
    }

    /// The `<tipo>` of the standardized file name.
    pub fn file_prefix(self) -> &'static str {
        match self {
            DocType::NotaFiscal => "nota-fiscal",
            DocType::Boleto => "boleto",
            DocType::Cupom => "cupom",
            DocType::Contrato => "contrato",
            DocType::Pedido => "pedido",
            DocType::Comprovante => "comprovante",
            DocType::Recibo => "recibo",
            DocType::Outro => "documento",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(DocType);

    mod target_kind {
        use super::super::*;

        text_enum_tests!(TargetKind);
    }

    #[test]
    fn receipts_go_on_settlements_and_account_documents_on_titles() {
        for doc_type in DocType::ALL {
            let on_title = doc_type.goes_on(TargetKind::Title);
            let on_settlement = doc_type.goes_on(TargetKind::Settlement);
            assert_eq!(doc_type.goes_on(TargetKind::CardBillPayment), on_settlement);
            match doc_type {
                DocType::Outro => assert!(on_title && on_settlement),
                DocType::Comprovante | DocType::Recibo => assert!(!on_title && on_settlement),
                _ => assert!(on_title && !on_settlement),
            }
        }
    }

    #[test]
    fn only_outro_is_not_retained() {
        assert!(!DocType::Outro.is_retained());
        assert!(DocType::Pedido.is_retained());
        assert!(DocType::Contrato.is_retained());
    }
}
