use std::str::FromStr;

use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentMethod {
    Pix,
    BankAccount,
    Boleto,
    Check,
    Cash,
}

impl PaymentMethod {
    pub const ALL: &'static [PaymentMethod] = &[
        PaymentMethod::Pix,
        PaymentMethod::BankAccount,
        PaymentMethod::Boleto,
        PaymentMethod::Check,
        PaymentMethod::Cash,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            PaymentMethod::Pix => "pix",
            PaymentMethod::BankAccount => "bank_account",
            PaymentMethod::Boleto => "boleto",
            PaymentMethod::Check => "check",
            PaymentMethod::Cash => "cash",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            PaymentMethod::Pix => "PIX",
            PaymentMethod::BankAccount => "conta bancária",
            PaymentMethod::Boleto => "boleto",
            PaymentMethod::Check => "cheque",
            PaymentMethod::Cash => "dinheiro",
        }
    }
}

impl FromStr for PaymentMethod {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        PaymentMethod::ALL
            .iter()
            .find(|method| method.as_str() == value)
            .copied()
            .ok_or_else(|| DomainError::Invalid {
                field: "method",
                message: "Forma de pagamento inválida.".to_string(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_method_the_event_carries() {
        let methods: Vec<PaymentMethod> = ["pix", "bank_account", "boleto", "check", "cash"]
            .into_iter()
            .map(|value| value.parse().unwrap())
            .collect();

        assert_eq!(methods, PaymentMethod::ALL);
    }

    #[test]
    fn each_method_has_its_label_in_portuguese() {
        let labels: Vec<&str> = PaymentMethod::ALL
            .iter()
            .map(PaymentMethod::label)
            .collect();

        assert_eq!(
            labels,
            ["PIX", "conta bancária", "boleto", "cheque", "dinheiro"]
        );
    }

    #[test]
    fn rejects_an_unknown_method() {
        for value in ["", "Pix", "ted", "pix "] {
            assert!(matches!(
                value.parse::<PaymentMethod>(),
                Err(DomainError::Invalid {
                    field: "method",
                    ..
                })
            ));
        }
    }
}
