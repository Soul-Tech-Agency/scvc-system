use chrono::{Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::value_objects::MONEY_CAP_CENTS;
use unicode_normalization::UnicodeNormalization;

pub const TEXT_MAX_CHARS: usize = 255;

const MIN_OFFSET_MINUTES: i64 = -12 * 60;
const MAX_OFFSET_MINUTES: i64 = 14 * 60;

pub(super) fn amount(raw: &str) -> Option<i64> {
    let text = raw.trim();
    let (negative, unsigned) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let (integer, fraction) = match unsigned.find(['.', ',']) {
        Some(at) => {
            let fraction = &unsigned[at + 1..];
            if !(1..=2).contains(&fraction.len()) {
                return None;
            }
            (&unsigned[..at], fraction)
        }
        None => (unsigned, ""),
    };
    if integer.is_empty() || !all_digits(integer) || !all_digits(fraction) {
        return None;
    }
    let cap = i128::from(MONEY_CAP_CENTS);
    let mut cents: i128 = 0;
    for digit in integer.bytes() {
        cents = cents * 10 + i128::from(digit - b'0');
        if cents > cap {
            return None;
        }
    }
    let mut fraction_cents: i128 = 0;
    for position in 0..2 {
        let digit = fraction.as_bytes().get(position).map_or(0, |d| d - b'0');
        fraction_cents = fraction_cents * 10 + i128::from(digit);
    }
    let total = cents * 100 + fraction_cents;
    if total > cap {
        return None;
    }
    let total = i64::try_from(total).ok()?;
    Some(if negative { -total } else { total })
}

fn all_digits(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_digit())
}

fn number(text: &str) -> Option<u32> {
    if text.is_empty() || !all_digits(text) {
        return None;
    }
    text.parse().ok()
}

pub(super) fn date(raw: &str) -> Option<NaiveDate> {
    let text = raw.trim();
    if text.len() < 8 || !text.as_bytes()[..8].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let year = i32::try_from(number(&text[0..4])?).ok()?;
    let day = NaiveDate::from_ymd_opt(year, number(&text[4..6])?, number(&text[6..8])?)?;
    let mut rest = &text[8..];
    let mut time = NaiveTime::MIN;
    if rest.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        if rest.len() < 6 || !rest.as_bytes()[..6].iter().all(u8::is_ascii_digit) {
            return None;
        }
        let second = number(&rest[4..6])?;
        time = NaiveTime::from_hms_opt(number(&rest[0..2])?, number(&rest[2..4])?, second.min(59))?;
        rest = &rest[6..];
        if let Some(fraction) = rest.strip_prefix('.') {
            let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
            if !(1..=3).contains(&digits) {
                return None;
            }
            rest = &fraction[digits..];
        }
    }
    let rest = rest.trim_start();
    if rest.is_empty() {
        return Some(day);
    }
    let inner = rest.strip_prefix('[')?.strip_suffix(']')?;
    let offset = offset_minutes(inner.split(':').next().unwrap_or(""))?;
    let local = day.and_time(time) - Duration::minutes(offset);
    Some(
        Utc.from_utc_datetime(&local)
            .with_timezone(&Sao_Paulo)
            .date_naive(),
    )
}

fn offset_minutes(raw: &str) -> Option<i64> {
    let text = raw.trim();
    let (negative, unsigned) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let (hours, minutes) = match unsigned.split_once('.') {
        Some((hours, minutes)) if minutes.len() == 2 => (hours, number(minutes)?),
        Some(_) => return None,
        None => (unsigned, 0),
    };
    if hours.len() > 2 || minutes >= 60 {
        return None;
    }
    let total = i64::from(number(hours)?) * 60 + i64::from(minutes);
    let signed = if negative { -total } else { total };
    (MIN_OFFSET_MINUTES..=MAX_OFFSET_MINUTES)
        .contains(&signed)
        .then_some(signed)
}

pub(crate) fn is_hidden(character: char) -> bool {
    character.is_control()
        || matches!(
            u32::from(character),
            0x00AD
                | 0x0600..=0x0605
                | 0x061C
                | 0x06DD
                | 0x070F
                | 0x0890..=0x0891
                | 0x08E2
                | 0x180E
                | 0x200B..=0x200F
                | 0x2028..=0x202E
                | 0x2060..=0x2064
                | 0x2066..=0x206F
                | 0xFEFF
                | 0xFFF9..=0xFFFB
                | 0x110BD
                | 0x110CD
                | 0x13430..=0x1343F
                | 0x1BCA0..=0x1BCA3
                | 0x1D173..=0x1D17A
                | 0xE0001
                | 0xE0020..=0xE007F
        )
}

pub fn without_hidden(raw: &str) -> String {
    raw.chars()
        .filter(|character| !is_hidden(*character))
        .nfc()
        .collect()
}

pub fn clean_text(raw: &str) -> String {
    without_hidden(raw).chars().take(TEXT_MAX_CHARS).collect()
}

pub fn memo_display(memo: &str) -> &str {
    memo.trim_end_matches(|character: char| character.is_whitespace() || character == '-')
        .trim_start()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn reads_amounts_with_one_grammar() {
        assert_eq!(amount("395"), Some(39_500));
        assert_eq!(amount("395.5"), Some(39_550));
        assert_eq!(amount("395,50"), Some(39_550));
        assert_eq!(amount("-12"), Some(-1_200));
        assert_eq!(amount("-52.00"), Some(-5_200));
        assert_eq!(amount("+7.1"), Some(710));
        assert_eq!(amount(" 0.00 "), Some(0));
    }

    #[test]
    fn refuses_thousands_separators_three_decimals_and_no_digits() {
        for raw in [
            "1.234,56", "395.505", "", "-", ".50", "12.", "1e3", "12 3", "--1", "R$1",
        ] {
            assert_eq!(amount(raw), None, "{raw}");
        }
    }

    #[test]
    fn refuses_an_amount_above_the_cap() {
        assert_eq!(amount("99999999999999"), None);
        assert_eq!(amount("100000000000.01"), None);
        assert_eq!(amount("100000000000"), Some(MONEY_CAP_CENTS));
        assert_eq!(amount("-100000000000"), Some(-MONEY_CAP_CENTS));
        assert_eq!(amount(&"9".repeat(1000)), None);
    }

    #[test]
    fn reads_the_date_in_brasilia() {
        assert_eq!(date("20260727"), Some(day("2026-07-27")));
        assert_eq!(date("20260727000000"), Some(day("2026-07-27")));
        assert_eq!(date("20260727000000.000[-3:GMT]"), Some(day("2026-07-27")));
        assert_eq!(date("20260727020000[0:GMT]"), Some(day("2026-07-26")));
        assert_eq!(date("20260728020000[0:GMT]"), Some(day("2026-07-27")));
        assert_eq!(date("20260731000000"), Some(day("2026-07-31")));
        assert_eq!(date("20260727120000[+5.30:IST]"), Some(day("2026-07-27")));
    }

    #[test]
    fn refuses_an_impossible_date_or_offset() {
        for raw in [
            "20260230000000",
            "20260727000000[-15:GMT]",
            "20260727000000[+15]",
            "2026072",
            "20260727000",
            "20260727250000",
            "20260727000000[-3:GMT",
            "20260727000000junk",
            "2026-07-27",
            "2026072é",
            "20é607270",
            "2026072712é0",
        ] {
            assert_eq!(date(raw), None, "{raw}");
        }
    }

    #[test]
    fn cleans_hidden_characters_and_cuts_at_255() {
        assert_eq!(clean_text("A\u{202E}B\u{0007}C\u{2028}D"), "ABCD");
        assert_eq!(clean_text(&"x".repeat(300)).chars().count(), 255);
        assert_eq!(clean_text("  keeps spaces  "), "  keeps spaces  ");
    }

    #[test]
    fn normalizes_the_text_to_nfc() {
        assert_eq!(clean_text("JOA\u{0303}O"), "JO\u{00C3}O");
    }

    #[test]
    fn strips_hidden_characters_before_composing_to_nfc() {
        assert_eq!(clean_text("A\u{200B}\u{0303}"), "\u{00C3}");
    }

    #[test]
    fn displays_the_memo_without_trailing_hyphens_and_spaces() {
        assert_eq!(
            memo_display("CESTA DE RELACIONAMENTO-          "),
            "CESTA DE RELACIONAMENTO"
        );
        assert_eq!(memo_display("  PIX - JOAO -  "), "PIX - JOAO");
        assert_eq!(memo_display("- -"), "");
    }
}
