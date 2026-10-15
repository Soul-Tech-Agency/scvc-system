use std::fmt;

const LENGTH: usize = 6;
const SPACE: u32 = 1_000_000;
const ACCEPTED_BELOW: u32 = u32::MAX - u32::MAX % SPACE;

#[derive(Clone, PartialEq, Eq)]
pub struct Code(String);

impl Code {
    pub fn draw<E>(mut next: impl FnMut() -> Result<u32, E>) -> Result<Self, E> {
        loop {
            let number = next()?;
            if number < ACCEPTED_BELOW {
                return Ok(Self(format!("{:06}", number % SPACE)));
            }
        }
    }

    pub fn parse(input: &str) -> Option<Self> {
        let input = input.trim();
        (input.len() == LENGTH && input.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| Self(input.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Code {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Code(..)")
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use super::*;

    fn draw_from(numbers: &[u32]) -> Code {
        let mut numbers = numbers.iter().copied();
        Code::draw(|| Ok::<_, Infallible>(numbers.next().unwrap())).unwrap()
    }

    #[test]
    fn keeps_leading_zeros() {
        assert_eq!(draw_from(&[42]).as_str(), "000042");
    }

    #[test]
    fn is_always_six_digits() {
        for number in [0, 999_999, 1_000_000, 123_456_789, ACCEPTED_BELOW - 1] {
            let code = draw_from(&[number]);
            assert_eq!(code.as_str().len(), 6, "{number}");
            assert!(code.as_str().bytes().all(|byte| byte.is_ascii_digit()));
        }
    }

    #[test]
    fn rejects_the_numbers_that_would_bias_the_draw() {
        assert_eq!(draw_from(&[u32::MAX, ACCEPTED_BELOW, 7]).as_str(), "000007");
    }

    #[test]
    fn the_accepted_range_is_a_whole_number_of_code_spaces() {
        assert_eq!(ACCEPTED_BELOW % SPACE, 0);
        assert_eq!(ACCEPTED_BELOW, 4_294_000_000);
    }

    #[test]
    fn stops_at_the_first_error_of_the_random_source() {
        let result = Code::draw(|| Err::<u32, _>("no randomness"));

        assert_eq!(result.err(), Some("no randomness"));
    }

    #[test]
    fn parses_six_digits_with_surrounding_spaces() {
        assert_eq!(Code::parse(" 012345 ").unwrap().as_str(), "012345");
    }

    #[test]
    fn does_not_parse_anything_but_six_digits() {
        for input in ["12345", "1234567", "12a456", "", "١٢٣٤٥٦", "12 456"] {
            assert!(Code::parse(input).is_none(), "{input}");
        }
    }

    #[test]
    fn debug_hides_the_code() {
        assert!(!format!("{:?}", draw_from(&[482_913])).contains("482913"));
    }
}
