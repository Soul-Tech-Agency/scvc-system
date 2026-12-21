pub mod money_words;

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;
use rust_decimal::{Decimal, RoundingStrategy};
use shared_kernel::value_objects::{Address, Document, DocumentKind, Phone};

pub use money_words::money_words;

const GRAMS_PER_SACK: i64 = 60_000;
const GRAMS_PER_KG: i64 = 1_000;
const MONTHS: [&str; 12] = [
    "janeiro",
    "fevereiro",
    "março",
    "abril",
    "maio",
    "junho",
    "julho",
    "agosto",
    "setembro",
    "outubro",
    "novembro",
    "dezembro",
];

fn group_thousands(digits: &str) -> String {
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    grouped
}

pub fn decimal(value: Decimal, max_decimals: u32, fixed: bool) -> String {
    let rounded =
        value.round_dp_with_strategy(max_decimals, RoundingStrategy::MidpointAwayFromZero);
    let rounded = if fixed {
        let mut padded = rounded;
        padded.rescale(max_decimals);
        padded
    } else {
        rounded.normalize()
    };
    let text = rounded.abs().to_string();
    let (integer, fraction) = match text.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (text.as_str(), None),
    };
    let sign = if rounded.is_sign_negative() && !rounded.is_zero() {
        "-"
    } else {
        ""
    };
    match fraction {
        Some(fraction) => format!("{sign}{},{fraction}", group_thousands(integer)),
        None => format!("{sign}{}", group_thousands(integer)),
    }
}

pub fn money(cents: i64) -> String {
    format!("R$ {}", decimal(Decimal::new(cents, 2), 2, true))
}

pub fn sacks(grams: i64) -> String {
    format!(
        "{} sc",
        decimal(
            Decimal::from(grams) / Decimal::from(GRAMS_PER_SACK),
            2,
            true
        )
    )
}

pub fn kilograms(grams: i64) -> String {
    format!(
        "{} kg",
        decimal(Decimal::from(grams) / Decimal::from(GRAMS_PER_KG), 3, false)
    )
}

pub fn percentage_hundredths(hundredths: i64) -> String {
    format!("{}%", decimal(Decimal::new(hundredths, 2), 2, false))
}

pub fn document(document: &Document) -> String {
    let value = document.as_str();
    match document.kind() {
        DocumentKind::Cpf => format!(
            "{}.{}.{}-{}",
            &value[0..3],
            &value[3..6],
            &value[6..9],
            &value[9..11]
        ),
        DocumentKind::Cnpj => format!(
            "{}.{}.{}/{}-{}",
            &value[0..2],
            &value[2..5],
            &value[5..8],
            &value[8..12],
            &value[12..14]
        ),
    }
}

pub fn zip(zip: &str) -> String {
    if zip.len() == 8 && zip.is_ascii() {
        format!("{}-{}", &zip[0..5], &zip[5..8])
    } else {
        zip.to_string()
    }
}

pub fn address(address: &Address) -> String {
    let mut parts = vec![address.street().to_string(), address.number().to_string()];
    if let Some(complement) = address
        .complement()
        .map(str::trim)
        .filter(|complement| !complement.is_empty())
    {
        parts.push(complement.to_string());
    }
    parts.push(address.district().to_string());
    parts.push(format!("{}/{}", address.city(), address.state()));
    parts.push(format!("CEP {}", zip(address.zip())));
    parts.join(", ")
}

pub fn phone(phone: &Phone) -> String {
    let stored = phone.as_str();
    let national = stored
        .strip_prefix("+55")
        .filter(|digits| digits.chars().all(|character| character.is_ascii_digit()));
    match national {
        Some(digits) if digits.len() == 11 => {
            format!("({}) {}-{}", &digits[0..2], &digits[2..7], &digits[7..11])
        }
        Some(digits) if digits.len() == 10 => {
            format!("({}) {}-{}", &digits[0..2], &digits[2..6], &digits[6..10])
        }
        _ => stored.to_string(),
    }
}

pub fn date(date: NaiveDate) -> String {
    date.format("%d/%m/%Y").to_string()
}

pub fn date_words(date: NaiveDate) -> String {
    let day = if date.day() == 1 {
        "1º".to_string()
    } else {
        date.day().to_string()
    };
    format!(
        "{day} de {} de {}",
        MONTHS[date.month0() as usize],
        date.year()
    )
}

pub fn brasilia_date(time: DateTime<Utc>) -> NaiveDate {
    time.with_timezone(&Sao_Paulo).date_naive()
}

pub fn document_number(number: Option<i64>) -> String {
    match number {
        Some(number) => format!("Nº {number:04}"),
        None => "Nº ____".to_string(),
    }
}

pub fn days(days: u32) -> String {
    if days == 1 {
        "1 dia".to_string()
    } else {
        format!("{days} dias")
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use shared_kernel::value_objects::AddressFields;

    use super::*;

    fn address_with(complement: Option<&str>) -> Address {
        Address::new(AddressFields {
            street: "Rua das Palmeiras".to_string(),
            number: "100".to_string(),
            complement: complement.map(str::to_string),
            district: "Centro".to_string(),
            city: "Rio Verde".to_string(),
            city_code: "5218805".to_string(),
            state: "GO".to_string(),
            zip: "75901000".to_string(),
        })
        .unwrap()
    }

    #[test]
    fn formats_cpf_and_cnpj_including_the_alphanumeric_cnpj() {
        assert_eq!(
            document(&Document::new("52998224725").unwrap()),
            "529.982.247-25"
        );
        assert_eq!(
            document(&Document::new("11222333000181").unwrap()),
            "11.222.333/0001-81"
        );
        assert_eq!(
            document(&Document::new("12ABC34501DE35").unwrap()),
            "12.ABC.345/01DE-35"
        );
    }

    #[test]
    fn formats_brazilian_phones_and_keeps_others_as_stored() {
        assert_eq!(
            phone(&Phone::new("64999991234").unwrap()),
            "(64) 99999-1234"
        );
        assert_eq!(phone(&Phone::new("6433332222").unwrap()), "(64) 3333-2222");
        assert_eq!(phone(&Phone::new("+14155552671").unwrap()), "+14155552671");
    }

    #[test]
    fn formats_the_zip_and_the_full_address_with_the_complement_only_when_set() {
        assert_eq!(zip("75901000"), "75901-000");
        assert_eq!(
            address(&address_with(Some("Sala 2"))),
            "Rua das Palmeiras, 100, Sala 2, Centro, Rio Verde/GO, CEP 75901-000"
        );
        assert_eq!(
            address(&address_with(None)),
            "Rua das Palmeiras, 100, Centro, Rio Verde/GO, CEP 75901-000"
        );
    }

    #[test]
    fn formats_money_with_two_decimals_and_thousands() {
        assert_eq!(money(123_456), "R$ 1.234,56");
        assert_eq!(money(12_000), "R$ 120,00");
        assert_eq!(money(0), "R$ 0,00");
        assert_eq!(money(10_000_000_000_000), "R$ 100.000.000.000,00");
    }

    #[test]
    fn formats_numbers_up_to_their_decimals_without_trailing_zeros() {
        assert_eq!(decimal(Decimal::new(3_505, 1), 2, false), "350,5");
        assert_eq!(decimal(Decimal::new(12_505, 1), 2, false), "1.250,5");
        assert_eq!(decimal(Decimal::from(1_000), 3, false), "1.000");
    }

    #[test]
    fn formats_sacks_half_up_with_two_decimals_and_kg_up_to_three() {
        assert_eq!(sacks(60_000_000), "1.000,00 sc");
        assert_eq!(sacks(30_000_000), "500,00 sc");
        assert_eq!(sacks(300), "0,01 sc");
        assert_eq!(sacks(299), "0,00 sc");
        assert_eq!(kilograms(60_000_000), "60.000 kg");
        assert_eq!(kilograms(1_234_567), "1.234,567 kg");
        assert_eq!(kilograms(1_500), "1,5 kg");
    }

    #[test]
    fn formats_commission_percentages_in_hundredths() {
        assert_eq!(percentage_hundredths(50), "0,5%");
        assert_eq!(percentage_hundredths(125), "1,25%");
        assert_eq!(percentage_hundredths(200), "2%");
    }

    #[test]
    fn formats_dates_and_dates_in_words_with_the_first_as_1o() {
        let date_of = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        assert_eq!(date(date_of(2027, 3, 15)), "15/03/2027");
        assert_eq!(date_words(date_of(2026, 12, 21)), "21 de dezembro de 2026");
        assert_eq!(date_words(date_of(2027, 1, 1)), "1º de janeiro de 2027");
        assert_eq!(date_words(date_of(2027, 3, 2)), "2 de março de 2027");
    }

    #[test]
    fn takes_the_contract_date_in_brasilia() {
        let late_evening = Utc.with_ymd_and_hms(2026, 12, 6, 1, 30, 0).unwrap();
        assert_eq!(date(brasilia_date(late_evening)), "05/12/2026");
    }

    #[test]
    fn writes_the_document_number_with_four_digits_or_the_preview_blank() {
        assert_eq!(document_number(Some(1)), "Nº 0001");
        assert_eq!(document_number(Some(12_345)), "Nº 12345");
        assert_eq!(document_number(None), "Nº ____");
    }

    #[test]
    fn writes_days_in_the_singular_for_one() {
        assert_eq!(days(1), "1 dia");
        assert_eq!(days(30), "30 dias");
    }
}
