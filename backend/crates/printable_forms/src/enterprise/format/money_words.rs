const UNITS: [&str; 10] = [
    "", "um", "dois", "três", "quatro", "cinco", "seis", "sete", "oito", "nove",
];
const TEENS: [&str; 10] = [
    "dez",
    "onze",
    "doze",
    "treze",
    "quatorze",
    "quinze",
    "dezesseis",
    "dezessete",
    "dezoito",
    "dezenove",
];
const TENS: [&str; 10] = [
    "",
    "",
    "vinte",
    "trinta",
    "quarenta",
    "cinquenta",
    "sessenta",
    "setenta",
    "oitenta",
    "noventa",
];
const HUNDREDS: [&str; 10] = [
    "",
    "cento",
    "duzentos",
    "trezentos",
    "quatrocentos",
    "quinhentos",
    "seiscentos",
    "setecentos",
    "oitocentos",
    "novecentos",
];

fn below_thousand(value: u64) -> String {
    if value == 100 {
        return "cem".to_string();
    }
    let hundreds = (value / 100) as usize;
    let rest = value % 100;
    let mut parts = Vec::new();
    if hundreds > 0 {
        parts.push(HUNDREDS[hundreds]);
    }
    match rest {
        0 => {}
        1..=9 => parts.push(UNITS[rest as usize]),
        10..=19 => parts.push(TEENS[(rest - 10) as usize]),
        _ => {
            parts.push(TENS[(rest / 10) as usize]);
            if !rest.is_multiple_of(10) {
                parts.push(UNITS[(rest % 10) as usize]);
            }
        }
    }
    parts.join(" e ")
}

fn group_words(value: u64, scale: usize) -> String {
    match scale {
        0 => below_thousand(value),
        1 if value == 1 => "mil".to_string(),
        1 => format!("{} mil", below_thousand(value)),
        2 if value == 1 => "um milhão".to_string(),
        2 => format!("{} milhões", below_thousand(value)),
        _ if value == 1 => "um bilhão".to_string(),
        _ => format!("{} bilhões", below_thousand(value)),
    }
}

pub fn integer_words(value: u64) -> String {
    if value == 0 {
        return "zero".to_string();
    }
    let groups: Vec<(u64, usize)> = [
        (value / 1_000_000_000, 3),
        (value / 1_000_000 % 1_000, 2),
        (value / 1_000 % 1_000, 1),
        (value % 1_000, 0),
    ]
    .into_iter()
    .filter(|(group, _)| *group > 0)
    .collect();
    let mut words = String::new();
    for (index, (group, scale)) in groups.iter().enumerate() {
        if index > 0 {
            let last = index == groups.len() - 1;
            if last && (*group < 100 || group % 100 == 0) {
                words.push_str(" e ");
            } else {
                words.push(' ');
            }
        }
        words.push_str(&group_words(*group, *scale));
    }
    words
}

const WORDS_LIMIT_REAIS: u64 = 1_000_000_000_000;

pub fn money_words(cents: u64) -> String {
    let reais = cents / 100;
    if reais >= WORDS_LIMIT_REAIS {
        return super::money(i64::try_from(cents).unwrap_or(i64::MAX));
    }
    let centavos = cents % 100;
    let reais_text = match reais {
        0 => None,
        1 => Some("um real".to_string()),
        _ if reais.is_multiple_of(1_000_000) => Some(format!("{} de reais", integer_words(reais))),
        _ => Some(format!("{} reais", integer_words(reais))),
    };
    let centavos_text = match centavos {
        0 => None,
        1 => Some("um centavo".to_string()),
        _ => Some(format!("{} centavos", integer_words(centavos))),
    };
    match (reais_text, centavos_text) {
        (Some(reais), Some(centavos)) => format!("{reais} e {centavos}"),
        (Some(reais), None) => reais,
        (None, Some(centavos)) => centavos,
        (None, None) => "zero reais".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_ac_60_vectors() {
        for (cents, words) in [
            (100, "um real"),
            (200, "dois reais"),
            (50, "cinquenta centavos"),
            (150, "um real e cinquenta centavos"),
            (
                123_456,
                "mil duzentos e trinta e quatro reais e cinquenta e seis centavos",
            ),
            (12_000_000, "cento e vinte mil reais"),
            (100_000_000, "um milhão de reais"),
            (250_000_000, "dois milhões e quinhentos mil reais"),
            (0, "zero reais"),
            (12_000, "cento e vinte reais"),
        ] {
            assert_eq!(money_words(cents), words, "{cents}");
        }
    }

    #[test]
    fn writes_the_extra_vectors_of_the_adr() {
        for (cents, words) in [
            (1, "um centavo"),
            (10_000, "cem reais"),
            (10_100, "cento e um reais"),
            (150_000, "mil e quinhentos reais"),
            (1_400, "quatorze reais"),
            (100_100_000, "um milhão e mil reais"),
            (100_000_050, "um milhão de reais e cinquenta centavos"),
            (100_000_000_000, "um bilhão de reais"),
            (10_000_000_000_000, "cem bilhões de reais"),
        ] {
            assert_eq!(money_words(cents), words, "{cents}");
        }
    }

    #[test]
    fn falls_back_to_digits_from_one_trillion_reais() {
        assert_eq!(
            money_words(99_999_999_999_999),
            "novecentos e noventa e nove bilhões novecentos e noventa e nove milhões novecentos e noventa e nove mil novecentos e noventa e nove reais e noventa e nove centavos"
        );
        assert_eq!(money_words(100_000_000_000_000), "R$ 1.000.000.000.000,00");
        assert_eq!(money_words(u64::MAX), "R$ 92.233.720.368.547.758,07");
    }

    #[test]
    fn joins_groups_with_a_space_unless_the_last_is_small_or_a_round_hundred() {
        assert_eq!(
            integer_words(1_200_300),
            "um milhão duzentos mil e trezentos"
        );
        assert_eq!(integer_words(2_001), "dois mil e um");
        assert_eq!(integer_words(2_110), "dois mil cento e dez");
        assert_eq!(
            integer_words(999_999),
            "novecentos e noventa e nove mil novecentos e noventa e nove"
        );
    }

    #[test]
    fn writes_the_boundaries_of_each_group_join() {
        for (cents, words) in [
            (101, "um real e um centavo"),
            (2_100, "vinte e um reais"),
            (9_999, "noventa e nove reais e noventa e nove centavos"),
            (100_100, "mil e um reais"),
            (100_000, "mil reais"),
            (200_000, "dois mil reais"),
            (11_000, "cento e dez reais"),
            (200_000_000, "dois milhões de reais"),
            (100_000_001, "um milhão de reais e um centavo"),
            (100_100_000, "um milhão e mil reais"),
            (100_000_100, "um milhão e um reais"),
            (110_000_000, "um milhão e cem mil reais"),
            (100_100_100, "um milhão mil e um reais"),
            (200_000_000_000, "dois bilhões de reais"),
            (100_000_000_100, "um bilhão e um reais"),
            (10_000_000_000_001, "cem bilhões de reais e um centavo"),
        ] {
            assert_eq!(money_words(cents), words, "{cents}");
        }
    }

    #[test]
    fn writes_every_teen_and_ten_and_hundred() {
        for (reais, words) in [
            (10, "dez reais"),
            (11, "onze reais"),
            (12, "doze reais"),
            (13, "treze reais"),
            (14, "quatorze reais"),
            (15, "quinze reais"),
            (16, "dezesseis reais"),
            (17, "dezessete reais"),
            (18, "dezoito reais"),
            (19, "dezenove reais"),
            (20, "vinte reais"),
            (90, "noventa reais"),
            (101, "cento e um reais"),
            (111, "cento e onze reais"),
            (999, "novecentos e noventa e nove reais"),
        ] {
            assert_eq!(money_words(reais * 100), words, "{reais}");
        }
    }

    #[test]
    fn the_last_amount_below_one_trillion_is_still_in_words_and_the_first_is_digits() {
        assert!(money_words(99_999_999_999_999).ends_with("noventa e nove centavos"));
        assert_eq!(money_words(100_000_000_000_001), "R$ 1.000.000.000.000,01");
        assert_eq!(money_words(200_000_000_000_000), "R$ 2.000.000.000.000,00");
    }
}
