use std::str::FromStr;

use shared_kernel::DomainError;

use super::bank_account::BankAccount;
use super::invalid;
use super::pix_key::PixKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PaymentMethod {
    Pix,
    BankAccount,
    Boleto,
    Check,
    Cash,
}

impl PaymentMethod {
    pub fn as_str(&self) -> &'static str {
        match self {
            PaymentMethod::Pix => "pix",
            PaymentMethod::BankAccount => "bank_account",
            PaymentMethod::Boleto => "boleto",
            PaymentMethod::Check => "check",
            PaymentMethod::Cash => "cash",
        }
    }
}

impl FromStr for PaymentMethod {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "pix" => Ok(PaymentMethod::Pix),
            "bank_account" => Ok(PaymentMethod::BankAccount),
            "boleto" => Ok(PaymentMethod::Boleto),
            "check" => Ok(PaymentMethod::Check),
            "cash" => Ok(PaymentMethod::Cash),
            _ => Err(invalid("method", "Forma de pagamento inválida.")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaymentDetails {
    Pix(PixKey),
    BankAccount(BankAccount),
    Boleto,
    Check,
    Cash,
}

impl PaymentDetails {
    pub fn method(&self) -> PaymentMethod {
        match self {
            PaymentDetails::Pix(_) => PaymentMethod::Pix,
            PaymentDetails::BankAccount(_) => PaymentMethod::BankAccount,
            PaymentDetails::Boleto => PaymentMethod::Boleto,
            PaymentDetails::Check => PaymentMethod::Check,
            PaymentDetails::Cash => PaymentMethod::Cash,
        }
    }

    pub fn pix_key(&self) -> Option<&PixKey> {
        match self {
            PaymentDetails::Pix(key) => Some(key),
            _ => None,
        }
    }

    pub fn bank_account(&self) -> Option<&BankAccount> {
        match self {
            PaymentDetails::BankAccount(account) => Some(account),
            _ => None,
        }
    }

    pub fn same_destination(&self, other: &PaymentDetails) -> bool {
        match (self, other) {
            (PaymentDetails::Pix(key), PaymentDetails::Pix(other)) => {
                key.as_str() == other.as_str()
            }
            (PaymentDetails::BankAccount(account), PaymentDetails::BankAccount(other)) => {
                account.same_account(other)
            }
            (PaymentDetails::Pix(_), _) | (PaymentDetails::BankAccount(_), _) => false,
            _ => self.method() == other.method(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::payment_account::bank_account::BankAccountKind;
    use crate::enterprise::value_objects::payment_account::pix_key::PixKeyType;

    const METHODS: [PaymentMethod; 5] = [
        PaymentMethod::Pix,
        PaymentMethod::BankAccount,
        PaymentMethod::Boleto,
        PaymentMethod::Check,
        PaymentMethod::Cash,
    ];

    fn pix(key: &str) -> PaymentDetails {
        PaymentDetails::Pix(PixKey::new(PixKeyType::Email, key).unwrap())
    }

    fn bank(number: &str) -> PaymentDetails {
        PaymentDetails::BankAccount(
            BankAccount::new("001", "1234", number, BankAccountKind::Checking).unwrap(),
        )
    }

    #[test]
    fn is_stored_as_snake_case_text_and_round_trips() {
        assert_eq!(
            METHODS.map(|method| method.as_str()),
            ["pix", "bank_account", "boleto", "check", "cash"]
        );
        for method in METHODS {
            assert_eq!(method.as_str().parse::<PaymentMethod>().unwrap(), method);
        }
        assert!(matches!(
            "ted".parse::<PaymentMethod>(),
            Err(DomainError::Invalid {
                field: "method",
                ..
            })
        ));
    }

    #[test]
    fn the_details_name_their_method() {
        assert_eq!(pix("a@b.com").method(), PaymentMethod::Pix);
        assert_eq!(bank("1").method(), PaymentMethod::BankAccount);
        assert_eq!(PaymentDetails::Boleto.method(), PaymentMethod::Boleto);
        assert_eq!(PaymentDetails::Check.method(), PaymentMethod::Check);
        assert_eq!(PaymentDetails::Cash.method(), PaymentMethod::Cash);
    }

    #[test]
    fn the_same_key_the_same_bank_account_or_the_same_plain_method_is_the_same_destination() {
        assert!(pix("a@b.com").same_destination(&pix("A@B.com")));
        assert!(!pix("a@b.com").same_destination(&pix("c@b.com")));
        assert!(bank("1").same_destination(&bank("1")));
        assert!(!bank("1").same_destination(&bank("2")));
        assert!(PaymentDetails::Boleto.same_destination(&PaymentDetails::Boleto));
        assert!(PaymentDetails::Check.same_destination(&PaymentDetails::Check));
        assert!(PaymentDetails::Cash.same_destination(&PaymentDetails::Cash));
        assert!(!PaymentDetails::Cash.same_destination(&PaymentDetails::Check));
        assert!(!PaymentDetails::Cash.same_destination(&pix("a@b.com")));
        assert!(!pix("a@b.com").same_destination(&bank("1")));
    }
}
