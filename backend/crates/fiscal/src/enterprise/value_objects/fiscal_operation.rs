#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FiscalOperation {
    Sale,
}

text_enum!(FiscalOperation, "operation", "Operação inválida: use sale.", {
    Sale => "sale",
});

impl FiscalOperation {
    pub fn label(&self) -> &'static str {
        match self {
            FiscalOperation::Sale => "venda",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sale_is_stored_as_sale() {
        assert_eq!(FiscalOperation::Sale.as_str(), "sale");
        assert_eq!(
            "sale".parse::<FiscalOperation>().unwrap(),
            FiscalOperation::Sale
        );
        assert!("venda".parse::<FiscalOperation>().is_err());
        assert_eq!(FiscalOperation::ALL, [FiscalOperation::Sale]);
    }
}
