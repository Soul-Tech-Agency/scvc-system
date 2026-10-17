use std::fmt;

use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RequestNumber {
    year: i32,
    sequence: i32,
}

impl RequestNumber {
    pub fn new(year: i32, sequence: i32) -> Result<Self, DomainError> {
        if sequence < 1 {
            return Err(DomainError::Invalid {
                field: "number",
                message: "O número do pedido é inválido.".to_string(),
            });
        }
        Ok(Self { year, sequence })
    }

    pub fn following(highest: i32, year: i32) -> Self {
        Self {
            year,
            sequence: highest.max(0).saturating_add(1),
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        let (sequence, year) = text.trim().split_once('/')?;
        if sequence.is_empty()
            || year.len() != 4
            || !sequence.chars().all(|character| character.is_ascii_digit())
            || !year.chars().all(|character| character.is_ascii_digit())
        {
            return None;
        }
        Self::new(year.parse().ok()?, sequence.parse().ok()?).ok()
    }

    pub fn year(&self) -> i32 {
        self.year
    }

    pub fn sequence(&self) -> i32 {
        self.sequence
    }
}

impl fmt::Display for RequestNumber {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:03}/{}", self.sequence, self.year)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_the_sequence_with_at_least_three_digits() {
        assert_eq!(
            RequestNumber::new(2026, 12).unwrap().to_string(),
            "012/2026"
        );
        assert_eq!(
            RequestNumber::new(2026, 1000).unwrap().to_string(),
            "1000/2026"
        );
    }

    #[test]
    fn the_next_number_follows_the_highest_of_the_year() {
        assert_eq!(
            RequestNumber::following(11, 2026),
            RequestNumber::new(2026, 12).unwrap()
        );
        assert_eq!(RequestNumber::following(0, 2027).sequence(), 1);
    }

    #[test]
    fn parses_a_number_with_or_without_leading_zeros() {
        let number = RequestNumber::new(2026, 12).unwrap();

        assert_eq!(RequestNumber::parse("12/2026"), Some(number));
        assert_eq!(RequestNumber::parse("012/2026"), Some(number));
        assert_eq!(RequestNumber::parse("cimento"), None);
        assert_eq!(RequestNumber::parse("0/2026"), None);
        assert_eq!(RequestNumber::parse("12/26"), None);
    }

    #[test]
    fn a_sequence_below_one_is_invalid() {
        assert!(RequestNumber::new(2026, 0).is_err());
    }
}
