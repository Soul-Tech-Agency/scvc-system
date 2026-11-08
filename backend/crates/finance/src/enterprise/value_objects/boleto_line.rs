use chrono::{Duration, NaiveDate};
use shared_kernel::DomainError;

const BANK_LENGTH: usize = 47;
const COLLECTION_LENGTH: usize = 48;
const RESET_FACTOR: i64 = 1000;

fn invalid() -> DomainError {
    DomainError::Invalid {
        field: "digitable_line",
        message: "Linha digitável inválida.".to_string(),
    }
}

fn digits(text: &str) -> Vec<u32> {
    text.bytes().map(|byte| u32::from(byte - b'0')).collect()
}

fn mod10(text: &str) -> u32 {
    let mut weight = 2;
    let mut sum = 0;
    for digit in digits(text).into_iter().rev() {
        let product = digit * weight;
        sum += product / 10 + product % 10;
        weight = if weight == 2 { 1 } else { 2 };
    }
    (10 - sum % 10) % 10
}

fn weighted_mod11(text: &str) -> u32 {
    let mut weight = 2;
    let mut sum = 0;
    for digit in digits(text).into_iter().rev() {
        sum += digit * weight;
        weight = if weight == 9 { 2 } else { weight + 1 };
    }
    sum % 11
}

/// The bank barcode's general check digit: 0, 10 and 11 become 1.
fn bank_mod11(text: &str) -> u32 {
    match 11 - weighted_mod11(text) {
        0 | 10 | 11 => 1,
        digit => digit,
    }
}

/// The arrecadação check digit: a remainder of 0 or 1 gives 0.
fn collection_mod11(text: &str) -> u32 {
    match weighted_mod11(text) {
        0 | 1 => 0,
        remainder => 11 - remainder,
    }
}

fn digit_at(text: &str, index: usize) -> u32 {
    u32::from(text.as_bytes()[index] - b'0')
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoletoKind {
    /// 47 digits: a bank boleto.
    Bank,
    /// 48 digits starting with `8`: an arrecadação/convênio slip.
    Collection,
}

/// A boleto's digitable line (Decision 2, "Boleto line"), checked and decoded. The due date
/// and the amount are always derived from it (`source = 'digitable_line'`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoletoLine {
    value: String,
    kind: BoletoKind,
}

impl BoletoLine {
    pub fn new(input: &str) -> Result<Self, DomainError> {
        let value: String = input
            .chars()
            .filter(|character| !matches!(character, ' ' | '.' | '-'))
            .collect();
        if !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(invalid());
        }
        let kind = match value.len() {
            BANK_LENGTH if Self::bank_is_valid(&value) => BoletoKind::Bank,
            COLLECTION_LENGTH if Self::collection_is_valid(&value) => BoletoKind::Collection,
            _ => return Err(invalid()),
        };
        Ok(Self { value, kind })
    }

    fn bank_is_valid(line: &str) -> bool {
        let fields = [(0..9, 9), (10..20, 20), (21..31, 31)];
        if fields
            .iter()
            .any(|(range, check)| mod10(&line[range.clone()]) != digit_at(line, *check))
        {
            return false;
        }
        let barcode_without_check = format!(
            "{}{}{}{}{}",
            &line[0..4],
            &line[33..47],
            &line[4..9],
            &line[10..20],
            &line[21..31]
        );
        bank_mod11(&barcode_without_check) == digit_at(line, 32)
    }

    fn collection_barcode(line: &str) -> String {
        (0..4)
            .map(|block| &line[block * 12..block * 12 + 11])
            .collect()
    }

    fn collection_is_valid(line: &str) -> bool {
        if !line.starts_with('8') {
            return false;
        }
        let check: fn(&str) -> u32 = match line.as_bytes()[2] {
            b'6' | b'7' => mod10,
            b'8' | b'9' => collection_mod11,
            _ => return false,
        };
        let blocks_ok = (0..4).all(|block| {
            let start = block * 12;
            check(&line[start..start + 11]) == digit_at(line, start + 11)
        });
        let barcode = Self::collection_barcode(line);
        let general = format!("{}{}", &barcode[0..3], &barcode[4..44]);
        blocks_ok && check(&general) == digit_at(&barcode, 3)
    }

    pub fn as_str(&self) -> &str {
        &self.value
    }

    #[cfg(test)]
    pub fn kind(&self) -> BoletoKind {
        self.kind
    }

    /// The amount in cents: the last 10 digits of a bank boleto; on an arrecadação slip only
    /// when the value indicator (third digit) is `6` or `8`. A zero amount ("valor livre") is
    /// `None`.
    pub fn amount(&self) -> Option<i64> {
        let text = match self.kind {
            BoletoKind::Bank => self.value[37..47].to_string(),
            BoletoKind::Collection => match self.value.as_bytes()[2] {
                b'6' | b'8' => Self::collection_barcode(&self.value)[4..15].to_string(),
                _ => return None,
            },
        };
        text.parse::<i64>().ok().filter(|cents| *cents > 0)
    }

    /// The due date of a bank boleto from its factor. Factor `0000` has none, and an
    /// arrecadação slip never has one. Since the 2025-02-22 reset a factor maps both to
    /// `1997-10-07 + N` and to `2025-02-22 + (N − 1000)`: the date closest to `reference` wins.
    pub fn due_on(&self, reference: NaiveDate) -> Option<NaiveDate> {
        if self.kind != BoletoKind::Bank {
            return None;
        }
        let factor: i64 = self.value[33..37].parse().ok()?;
        if factor == 0 {
            return None;
        }
        let old_base = NaiveDate::from_ymd_opt(1997, 10, 7)?;
        let new_base = NaiveDate::from_ymd_opt(2025, 2, 22)?;
        let old = old_base + Duration::days(factor);
        if factor < RESET_FACTOR {
            return Some(old);
        }
        let new = new_base + Duration::days(factor - RESET_FACTOR);
        let distance = |date: NaiveDate| (date - reference).num_days().abs();
        Some(if distance(new) <= distance(old) {
            new
        } else {
            old
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    const TODAY: &str = "2026-11-05";

    #[test]
    fn a_bank_line_checks_its_three_fields_and_its_general_digit() {
        let line =
            BoletoLine::new("23791.23454 67890.123457 67890.123457 1 10000000012345").unwrap();
        assert_eq!(line.kind(), BoletoKind::Bank);
        assert_eq!(line.amount(), Some(12_345));
        assert!(BoletoLine::new("23791234556789012345767890123457110000000012345").is_err());
        assert!(BoletoLine::new("23791234546789012346767890123457110000000012345").is_err());
        assert!(BoletoLine::new("23791234546789012345767890123457210000000012345").is_err());
        assert!(BoletoLine::new("00190500954014481606906809350314337370000000100").is_ok());
    }

    #[test]
    fn the_factor_reads_after_and_before_the_2025_reset_and_0000_has_no_due_date() {
        let reset = BoletoLine::new("23791234546789012345767890123457110000000012345").unwrap();
        assert_eq!(reset.due_on(date(TODAY)), Some(date("2025-02-22")));
        let later = BoletoLine::new("23791234546789012345767890123457817650000050000").unwrap();
        assert_eq!(later.due_on(date(TODAY)), Some(date("2027-03-29")));
        let last_old = BoletoLine::new("23791234546789012345767890123457799990000100000").unwrap();
        assert_eq!(last_old.due_on(date(TODAY)), Some(date("2025-02-21")));
        let none = BoletoLine::new("23791234546789012345767890123457700000000000000").unwrap();
        assert_eq!(none.due_on(date(TODAY)), None);
        assert_eq!(none.amount(), None);
    }

    #[test]
    fn a_collection_slip_uses_mod_10_or_mod_11_and_reads_the_amount_by_its_indicator() {
        let mod10 = BoletoLine::new("816200000015234500000000000000000000000000012344").unwrap();
        assert_eq!(mod10.kind(), BoletoKind::Collection);
        assert_eq!(mod10.amount(), Some(12_345));
        assert_eq!(mod10.due_on(date(TODAY)), None);
        let mod11 = BoletoLine::new("818200000059000000000000000000000000000000056782").unwrap();
        assert_eq!(mod11.amount(), Some(50_000));
        let reference =
            BoletoLine::new("817800000090999900000004000000000000000000090126").unwrap();
        assert_eq!(reference.amount(), None);
        assert!(BoletoLine::new("816200000015234500000000000000000000000000012345").is_err());
        assert!(BoletoLine::new("716200000015234500000000000000000000000000012344").is_err());
    }

    #[test]
    fn other_lengths_and_letters_are_refused() {
        assert!(BoletoLine::new("1234").is_err());
        assert!(BoletoLine::new("2379123454678901234576789012345711000000001234A").is_err());
    }
}
