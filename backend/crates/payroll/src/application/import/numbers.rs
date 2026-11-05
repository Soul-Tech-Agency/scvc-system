pub fn is_ambiguous(value: &str) -> bool {
    let value = value.trim();
    let marks: Vec<char> = value.chars().filter(|c| *c == '.' || *c == ',').collect();
    marks.len() == 1
        && marks[0] == '.'
        && value
            .rsplit('.')
            .next()
            .is_some_and(|after| after.len() == 3 && after.chars().all(|c| c.is_ascii_digit()))
}

pub fn decimal(value: &str, scale: u32, signed: bool) -> Option<i64> {
    let cleaned: String = value
        .trim()
        .trim_start_matches("R$")
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    let (negative, body) = match cleaned.strip_prefix('-') {
        Some(rest) if signed => (true, rest.to_string()),
        Some(_) => return None,
        None => (false, cleaned),
    };
    if body.is_empty()
        || !body
            .chars()
            .all(|character| character.is_ascii_digit() || character == '.' || character == ',')
    {
        return None;
    }
    let commas = body.matches(',').count();
    let dots = body.matches('.').count();
    let decimal_mark = match (commas, dots) {
        (0, 0) => None,
        (_, 0) => Some(','),
        (0, 1) => {
            let after = body.rsplit('.').next().map_or(0, str::len);
            if after == 3 { None } else { Some('.') }
        }
        (0, _) => None,
        _ => {
            let last_comma = body.rfind(',')?;
            let last_dot = body.rfind('.')?;
            Some(if last_comma > last_dot { ',' } else { '.' })
        }
    };
    let (whole, fraction) = match decimal_mark {
        Some(mark) => {
            let position = body.rfind(mark)?;
            (&body[..position], &body[position + 1..])
        }
        None => (body.as_str(), ""),
    };
    let thousands = match decimal_mark {
        Some(',') => '.',
        None if dots > 0 => '.',
        _ => ',',
    };
    if whole.contains(decimal_mark.unwrap_or('\u{0}'))
        || fraction.contains(['.', ','])
        || fraction.len() > scale as usize
        || (decimal_mark.is_some() && fraction.is_empty())
    {
        return None;
    }
    let groups: Vec<&str> = whole.split(thousands).collect();
    if groups.len() > 1
        && (groups[0].is_empty()
            || groups[0].len() > 3
            || groups[1..].iter().any(|group| group.len() != 3))
    {
        return None;
    }
    let digits: String = groups.concat();
    if digits.is_empty() && fraction.is_empty() {
        return None;
    }
    let whole: i64 = if digits.is_empty() {
        0
    } else {
        digits.parse().ok()?
    };
    let mut fraction_value: i64 = if fraction.is_empty() {
        0
    } else {
        fraction.parse().ok()?
    };
    for _ in fraction.len()..scale as usize {
        fraction_value = fraction_value.checked_mul(10)?;
    }
    let scaled = whole
        .checked_mul(10_i64.checked_pow(scale)?)?
        .checked_add(fraction_value)?;
    Some(if negative { -scaled } else { scaled })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_brazilian_and_point_decimals_to_cents() {
        assert_eq!(decimal("1.234,56", 2, false), Some(123_456));
        assert_eq!(decimal("1234,5", 2, false), Some(123_450));
        assert_eq!(decimal("1,234.56", 2, false), Some(123_456));
        assert_eq!(decimal("1234.56", 2, false), Some(123_456));
        assert_eq!(decimal("R$ 13.589,70", 2, false), Some(1_358_970));
        assert_eq!(decimal("2900", 2, false), Some(290_000));
        assert_eq!(decimal("1.234", 2, false), Some(123_400));
        assert_eq!(decimal("1.234.567", 2, false), Some(123_456_700));
        assert_eq!(decimal("220,00", 2, false), Some(22_000));
        assert_eq!(decimal("0,5", 3, true), Some(500));
    }

    #[test]
    fn a_single_dot_before_three_digits_is_ambiguous() {
        assert!(is_ambiguous("30.000"));
        assert!(is_ambiguous(" 1.234 "));
        assert!(!is_ambiguous("30,000"));
        assert!(!is_ambiguous("1.234,56"));
        assert!(!is_ambiguous("30.00"));
        assert!(!is_ambiguous("1.234.567"));
    }

    #[test]
    fn refuses_more_decimals_than_the_scale_bad_groups_and_signs() {
        for value in [
            "1,234", "1,2345", "12.34.5", "1.2,3.4", "abc", "", "-", ",", "1,", "12.3456",
        ] {
            assert_eq!(decimal(value, 2, false), None, "{value}");
        }
        assert_eq!(decimal("-10,00", 2, false), None);
        assert_eq!(decimal("-10,00", 2, true), Some(-1_000));
        assert_eq!(decimal("99999999999999999999", 2, false), None);
    }
}
