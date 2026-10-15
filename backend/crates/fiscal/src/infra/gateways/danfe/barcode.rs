const PATTERNS: [&str; 107] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212",
    "221213", "221312", "231212", "112232", "122132", "122231", "113222", "123122", "123221",
    "223211", "221132", "221231", "213212", "223112", "312131", "311222", "321122", "321221",
    "312212", "322112", "322211", "212123", "212321", "232121", "111323", "131123", "131321",
    "112313", "132113", "132311", "211313", "231113", "231311", "112133", "112331", "132131",
    "113123", "113321", "133121", "313121", "211331", "231131", "213113", "213311", "213131",
    "311123", "311321", "331121", "312113", "312311", "332111", "314111", "221411", "431111",
    "111224", "111422", "121124", "121421", "141122", "141221", "112214", "112412", "122114",
    "122411", "142112", "142211", "241211", "221114", "413111", "241112", "134111", "111242",
    "121142", "121241", "114212", "124112", "124211", "411212", "421112", "421211", "212141",
    "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113", "411311",
    "113141", "114131", "311141", "411131", "211412", "211214", "211232", "2331112",
];

const START_C: usize = 105;
const STOP: usize = 106;
const QUIET: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bar {
    pub module: u32,
    pub width: u32,
}

pub fn code128c(digits: &str) -> Option<Vec<Bar>> {
    if digits.is_empty()
        || !digits.len().is_multiple_of(2)
        || !digits.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let values: Vec<usize> = digits
        .as_bytes()
        .chunks(2)
        .map(|pair| usize::from(pair[0] - b'0') * 10 + usize::from(pair[1] - b'0'))
        .collect();
    let checksum = values
        .iter()
        .enumerate()
        .fold(START_C, |sum, (index, value)| sum + value * (index + 1))
        % 103;
    let symbols = std::iter::once(START_C)
        .chain(values)
        .chain([checksum, STOP]);

    let mut bars = Vec::new();
    let mut module = QUIET;
    for symbol in symbols {
        for (index, width) in PATTERNS[symbol].bytes().enumerate() {
            let width = u32::from(width - b'0');
            if index % 2 == 0 {
                bars.push(Bar { module, width });
            }
            module += width;
        }
    }
    Some(bars)
}

pub fn total_modules(bars: &[Bar]) -> u32 {
    bars.last()
        .map(|bar| bar.module + bar.width + QUIET)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_symbol_is_eleven_modules_and_the_stop_thirteen() {
        for (index, pattern) in PATTERNS.iter().enumerate() {
            let modules: u32 = pattern.bytes().map(|width| u32::from(width - b'0')).sum();
            assert_eq!(modules, if index == STOP { 13 } else { 11 }, "{index}");
        }
        assert_eq!(PATTERNS.iter().collect::<HashSet<_>>().len(), 107);
    }

    #[test]
    fn an_access_key_is_start_twenty_two_pairs_checksum_and_stop() {
        let key = "35260512345678000199550010000000011123456784";

        let bars = code128c(key).unwrap();

        assert_eq!(bars.len(), 3 * 24 + 4);
        assert_eq!(total_modules(&bars), QUIET + 24 * 11 + 13 + QUIET);
        assert_eq!(
            bars[0],
            Bar {
                module: QUIET,
                width: 2
            }
        );
    }

    #[test]
    fn the_checksum_weighs_each_pair_by_its_position() {
        let bars = code128c("1234").unwrap();
        let checksum = (105 + 12 + 34 * 2) % 103;
        let start = QUIET + 3 * 11;
        let checksum_bars: Vec<u32> = bars
            .iter()
            .filter(|bar| bar.module >= start && bar.module < start + 11)
            .map(|bar| bar.width)
            .collect();
        let expected: Vec<u32> = PATTERNS[checksum]
            .bytes()
            .step_by(2)
            .map(|width| u32::from(width - b'0'))
            .collect();

        assert_eq!(checksum_bars, expected);
    }

    #[test]
    fn refuses_anything_but_pairs_of_digits() {
        assert!(code128c("").is_none());
        assert!(code128c("123").is_none());
        assert!(code128c("12A4").is_none());
    }
}
