use shared_kernel::DomainError;

pub const RATE_SCALE: i128 = 10_000;
pub const FAP_SCALE: i128 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rate(i32);

impl Rate {
    pub fn new(field: &'static str, hundredths_of_percent: i32) -> Result<Self, DomainError> {
        if (0..=10_000).contains(&hundredths_of_percent) {
            Ok(Self(hundredths_of_percent))
        } else {
            Err(DomainError::Invalid {
                field,
                message: "A alíquota vai de 0,00% a 100,00%.".to_string(),
            })
        }
    }

    pub fn value(&self) -> i32 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FapFactor(i32);

impl FapFactor {
    pub fn new(ten_thousandths: i32) -> Result<Self, DomainError> {
        if (5_000..=20_000).contains(&ten_thousandths) {
            Ok(Self(ten_thousandths))
        } else {
            Err(DomainError::Invalid {
                field: "fap_factor",
                message: "O FAP vai de 0,5000 a 2,0000.".to_string(),
            })
        }
    }

    pub fn value(&self) -> i32 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rate_is_between_zero_and_one_hundred_percent() {
        assert_eq!(Rate::new("fgts_rate", 800).unwrap().value(), 800);
        assert!(Rate::new("fgts_rate", 0).is_ok());
        assert!(Rate::new("fgts_rate", 10_000).is_ok());
        assert!(matches!(
            Rate::new("fgts_rate", 10_001),
            Err(DomainError::Invalid {
                field: "fgts_rate",
                ..
            })
        ));
        assert!(Rate::new("fgts_rate", -1).is_err());
    }

    #[test]
    fn the_fap_factor_follows_its_legal_range() {
        assert_eq!(FapFactor::new(10_000).unwrap().value(), 10_000);
        assert!(FapFactor::new(5_000).is_ok());
        assert!(FapFactor::new(20_000).is_ok());
        assert!(FapFactor::new(4_999).is_err());
        assert!(FapFactor::new(20_001).is_err());
    }
}
