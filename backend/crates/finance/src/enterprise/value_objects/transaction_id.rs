use shared_kernel::DomainError;

const MAX_LENGTH: usize = 64;

/// A payment's transaction id (for a PIX, its end-to-end id: `E`, the 8-digit ISPB,
/// `yyyyMMddHHmm`, then 11 letters or digits): trimmed, letters and digits only, up to 64,
/// stored upper-cased (L4) so the duplicate check finds case variants.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TransactionId(String);

impl TransactionId {
    pub fn new(input: &str) -> Result<Self, DomainError> {
        let value = input.trim();
        if value.is_empty()
            || value.chars().count() > MAX_LENGTH
            || !value
                .chars()
                .all(|character| character.is_ascii_alphanumeric())
        {
            return Err(DomainError::Invalid {
                field: "transaction_id",
                message: "Identificador da transação inválido: use até 64 letras e números."
                    .to_string(),
            });
        }
        Ok(Self(value.to_ascii_uppercase()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The PIX end-to-end shape: 32 characters, `E`, 20 digits (ISPB and timestamp), 11
    /// letters or digits.
    #[cfg(test)]
    pub fn is_pix_end_to_end(&self) -> bool {
        let bytes = self.0.as_bytes();
        bytes.len() == 32
            && bytes[0] == b'E'
            && bytes[1..21].iter().all(u8::is_ascii_digit)
            && bytes[21..].iter().all(u8::is_ascii_alphanumeric)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pix_end_to_end_id_is_kept_upper_cased() {
        let id = TransactionId::new("  e18236120202611051432s0123456789 ").unwrap();
        assert_eq!(id.as_str(), "E18236120202611051432S0123456789");
        assert!(id.is_pix_end_to_end());
        assert!(!TransactionId::new("TED123").unwrap().is_pix_end_to_end());
    }

    #[test]
    fn separators_and_long_ids_are_refused() {
        assert!(TransactionId::new("abc-123").is_err());
        assert!(TransactionId::new("  ").is_err());
        assert!(TransactionId::new(&"A".repeat(65)).is_err());
        assert!(TransactionId::new(&"A".repeat(64)).is_ok());
    }
}
