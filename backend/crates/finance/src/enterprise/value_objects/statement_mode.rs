use crate::enterprise::value_objects::account_kind::AccountKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatementMode {
    WithStatement,
    WithoutStatement,
}

text_enum!(StatementMode, "statement_mode", "Modo de extrato inválido.", {
    WithStatement => "with_statement",
    WithoutStatement => "without_statement",
});

impl StatementMode {
    pub fn of(kind: AccountKind, setting: Option<StatementMode>) -> Self {
        match kind {
            AccountKind::Bank => setting.unwrap_or(StatementMode::WithStatement),
            AccountKind::Cash | AccountKind::Card => StatementMode::WithoutStatement,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(StatementMode);

    #[test]
    fn a_bank_account_has_a_statement_unless_set_otherwise() {
        assert_eq!(
            StatementMode::of(AccountKind::Bank, None),
            StatementMode::WithStatement
        );
        assert_eq!(
            StatementMode::of(AccountKind::Bank, Some(StatementMode::WithoutStatement)),
            StatementMode::WithoutStatement
        );
    }

    #[test]
    fn cash_and_card_never_have_a_statement() {
        for kind in [AccountKind::Cash, AccountKind::Card] {
            assert_eq!(
                StatementMode::of(kind, Some(StatementMode::WithStatement)),
                StatementMode::WithoutStatement
            );
            assert_eq!(
                StatementMode::of(kind, None),
                StatementMode::WithoutStatement
            );
        }
    }
}
