//! The farm's October/2026 monthly run, with fictitious names and CPFs (ADR 0017 A4-5).
//!
//! An invented run: the rubric lines and bases of its employees add up to the run totals (AC-25).

pub const COMPETENCE: (i32, u32) = (2026, 10);
pub const REPORTED_EARNINGS: i64 = 1_514_970;
pub const REPORTED_DEDUCTIONS: i64 = 195_249;
pub const REPORTED_NET: i64 = 1_319_721;
pub const INSS_BASE_TOTAL: i64 = 1_514_970;
pub const FGTS_TOTAL: i64 = 121_194;
pub const FGTS_PER_EMPLOYEE: [i64; 5] = [29_666, 31_258, 5_852, 19_160, 35_258];
pub const TERCEIROS_ESTIMATED: i64 = 40_904;
pub const TERCEIROS_REPORTED: i64 = 40_903;

pub struct FixtureLine {
    pub code: &'static str,
    pub reference: Option<i64>,
    pub amount: i64,
}

pub struct FixtureEmployee {
    pub name: &'static str,
    pub cpf: String,
    pub job_title: &'static str,
    pub base_salary: i64,
    pub monthly_hours: i32,
    pub inss_base: i64,
    pub fgts_base: i64,
    pub fgts_amount: i64,
    pub irrf_base: i64,
    pub lines: Vec<FixtureLine>,
}

pub fn cpf(seed: u32) -> String {
    let mut digits: Vec<u32> = format!("{:09}", 100_000_000 + seed)
        .chars()
        .filter_map(|character| character.to_digit(10))
        .collect();
    for weight in [10, 11] {
        let sum: u32 = digits
            .iter()
            .enumerate()
            .map(|(index, digit)| digit * (weight - index as u32))
            .sum();
        digits.push((sum * 10) % 11 % 10);
    }
    digits.iter().map(u32::to_string).collect()
}

fn line(code: &'static str, reference: Option<i64>, amount: i64) -> FixtureLine {
    FixtureLine {
        code,
        reference,
        amount,
    }
}

pub fn employees() -> Vec<FixtureEmployee> {
    vec![
        FixtureEmployee {
            name: "Fictício Um da Silva",
            cpf: cpf(20_261_001),
            job_title: "Operador de máquinas",
            base_salary: 290_000,
            monthly_hours: 22_000,
            inss_base: 370_832,
            fgts_base: 370_832,
            fgts_amount: 29_666,
            irrf_base: 336_787,
            lines: vec![
                line("8781", Some(30_000), 290_000),
                line("150", Some(34_115), 67_450),
                line("250", None, 13_382),
                line("998", None, 34_045),
            ],
        },
        FixtureEmployee {
            name: "Fictícia Dois Souza",
            cpf: cpf(20_261_002),
            job_title: "Tratorista",
            base_salary: 290_000,
            monthly_hours: 22_000,
            inss_base: 390_737,
            fgts_base: 390_737,
            fgts_amount: 31_258,
            irrf_base: 354_372,
            lines: vec![
                line("8781", Some(30_000), 290_000),
                line("150", Some(24_000), 47_455),
                line("250", None, 13_282),
                line("512", None, 40_000),
                line("998", None, 36_365),
            ],
        },
        FixtureEmployee {
            name: "Fictício Três Lima",
            cpf: cpf(20_261_003),
            job_title: "Auxiliar de serviços gerais",
            base_salary: 163_000,
            monthly_hours: 22_000,
            inss_base: 73_162,
            fgts_base: 73_162,
            fgts_amount: 5_852,
            irrf_base: 67_625,
            lines: vec![
                line("8781", Some(11_000), 59_767),
                line("150", Some(10_998), 12_223),
                line("250", None, 1_172),
                line("998", None, 5_537),
            ],
        },
        FixtureEmployee {
            name: "Fictícia Quatro Rocha",
            cpf: cpf(20_261_004),
            job_title: "Operadora de secador",
            base_salary: 190_000,
            monthly_hours: 22_000,
            inss_base: 239_509,
            fgts_base: 239_509,
            fgts_amount: 19_160,
            irrf_base: 220_702,
            lines: vec![
                line("8781", Some(15_000), 95_000),
                line("8783", Some(15_000), 95_000),
                line("807", None, 13_382),
                line("931", None, 36_127),
                line("937", None, 54_495),
                line("812", None, 11_245),
                line("821", None, 312),
                line("998", None, 7_250),
            ],
        },
        FixtureEmployee {
            name: "Fictício Cinco Alves",
            cpf: cpf(20_261_005),
            job_title: "Encarregado",
            base_salary: 440_730,
            monthly_hours: 22_000,
            inss_base: 440_730,
            fgts_base: 440_730,
            fgts_amount: 35_258,
            irrf_base: 394_730,
            lines: vec![
                line("8781", Some(30_000), 440_730),
                line("998", None, 46_000),
            ],
        },
    ]
}
