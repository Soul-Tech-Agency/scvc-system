pub fn digits(value: &str) -> String {
    value.chars().filter(char::is_ascii_digit).collect()
}

pub fn is_valid(value: &str) -> bool {
    let digits: Vec<u32> = value.chars().filter_map(|c| c.to_digit(10)).collect();
    if digits.len() != 11 || value.chars().count() != 11 || digits.iter().all(|d| *d == digits[0]) {
        return false;
    }
    [9usize, 10].iter().all(|&length| {
        let sum: u32 = digits[..length]
            .iter()
            .enumerate()
            .map(|(index, digit)| digit * (length as u32 + 1 - index as u32))
            .sum();
        (sum * 10) % 11 % 10 == digits[length]
    })
}

pub fn masked(value: &str) -> String {
    let digits = digits(value);
    if digits.len() != 11 {
        return "***".to_string();
    }
    format!("{}.***.***-{}", &digits[..3], &digits[9..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_the_check_digits() {
        assert!(is_valid("52998224725"));
        assert!(!is_valid("52998224724"));
        assert!(!is_valid("11111111111"));
        assert!(!is_valid("5299822472"));
        assert!(!is_valid("529.982.247-25"));
        assert_eq!(digits("529.982.247-25"), "52998224725");
    }

    #[test]
    fn masks_all_but_the_first_three_and_the_check_digits() {
        assert_eq!(masked("529.982.247-25"), "529.***.***-25");
        assert_eq!(masked("12"), "***");
    }
}
