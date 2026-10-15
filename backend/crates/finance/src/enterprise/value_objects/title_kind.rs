use shared_kernel::DomainError;

use super::cash_direction::CashDirection;
use super::category_kind::CategoryKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TitleKind {
    Payable,
    Receivable,
}

text_enum!(TitleKind, "kind", "Tipo de conta inválido.", {
    Payable => "payable",
    Receivable => "receivable",
});

impl TitleKind {
    pub fn direction(&self) -> CashDirection {
        match self {
            TitleKind::Payable => CashDirection::Out,
            TitleKind::Receivable => CashDirection::In,
        }
    }

    pub fn category_kind(&self) -> CategoryKind {
        match self {
            TitleKind::Payable => CategoryKind::Expense,
            TitleKind::Receivable => CategoryKind::Income,
        }
    }

    pub fn check_category(&self, kind: CategoryKind) -> Result<(), DomainError> {
        if self.category_kind() == kind {
            return Ok(());
        }
        Err(category_kind_mismatch())
    }
}

impl CashDirection {
    pub fn category_kind(&self) -> CategoryKind {
        match self {
            CashDirection::In => CategoryKind::Income,
            CashDirection::Out => CategoryKind::Expense,
        }
    }

    pub fn check_category(&self, kind: CategoryKind) -> Result<(), DomainError> {
        if self.category_kind() == kind {
            return Ok(());
        }
        Err(category_kind_mismatch())
    }

    #[cfg(test)]
    pub fn sign(&self) -> i64 {
        match self {
            CashDirection::In => 1,
            CashDirection::Out => -1,
        }
    }
}

fn category_kind_mismatch() -> DomainError {
    DomainError::Rule {
        code: "category_kind_mismatch",
        message: "Use uma categoria de despesa para saídas e contas a pagar, e uma de receita para entradas e contas a receber.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(TitleKind);

    #[test]
    fn a_payable_takes_an_expense_and_goes_out() {
        assert_eq!(TitleKind::Payable.direction(), CashDirection::Out);
        assert!(
            TitleKind::Payable
                .check_category(CategoryKind::Expense)
                .is_ok()
        );
        assert!(matches!(
            TitleKind::Payable.check_category(CategoryKind::Income),
            Err(DomainError::Rule {
                code: "category_kind_mismatch",
                ..
            })
        ));
    }

    #[test]
    fn a_receivable_takes_an_income_and_comes_in() {
        assert_eq!(TitleKind::Receivable.direction(), CashDirection::In);
        assert!(
            TitleKind::Receivable
                .check_category(CategoryKind::Income)
                .is_ok()
        );
        assert!(
            TitleKind::Receivable
                .check_category(CategoryKind::Expense)
                .is_err()
        );
    }

    #[test]
    fn a_direction_takes_its_category_kind_and_sign() {
        assert!(
            CashDirection::In
                .check_category(CategoryKind::Income)
                .is_ok()
        );
        assert!(
            CashDirection::Out
                .check_category(CategoryKind::Income)
                .is_err()
        );
        assert_eq!(CashDirection::In.sign(), 1);
        assert_eq!(CashDirection::Out.sign(), -1);
    }
}
