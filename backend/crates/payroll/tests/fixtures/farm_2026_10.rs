//! The farm's October/2026 monthly run, with fictitious names and CPFs (ADR 0017 A4-5).
//!
//! The run totals and the per-employee FGTS are the accountant's (user brief, AC-25). The
//! per-employee rubric lines and bases are plausible placeholders that add up to those totals:
//! TO REPLACE FROM THE ACCOUNTANT'S PDF COPY (QA [Backend] owner of P2, R-2).

pub const COMPETENCE: (i32, u32) = (2026, 10);
pub const REPORTED_EARNINGS: i64 = 1_358_970;
pub const REPORTED_DEDUCTIONS: i64 = 172_449;
pub const REPORTED_NET: i64 = 1_186_521;
pub const INSS_BASE_TOTAL: i64 = 1_358_970;
pub const FGTS_TOTAL: i64 = 108_714;
pub const FGTS_PER_EMPLOYEE: [i64; 5] = [28_066, 28_858, 5_052, 17_880, 28_858];
pub const TERCEIROS_ESTIMATED: i64 = 36_692;
pub const TERCEIROS_REPORTED: i64 = 36_691;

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
            inss_base: 350_837,
            fgts_base: 350_837,
            fgts_amount: 28_066,
            irrf_base: 318_792,
            lines: vec![
                line("8781", Some(30_000), 290_000),
                line("150", Some(24_000), 47_455),
                line("250", None, 13_382),
                line("998", None, 32_045),
            ],
        },
        FixtureEmployee {
            name: "Fictícia Dois Souza",
            cpf: cpf(20_261_002),
            job_title: "Tratorista",
            base_salary: 290_000,
            monthly_hours: 22_000,
            inss_base: 360_737,
            fgts_base: 360_737,
            fgts_amount: 28_858,
            irrf_base: 327_372,
            lines: vec![
                line("8781", Some(30_000), 290_000),
                line("150", Some(24_000), 47_455),
                line("250", None, 13_282),
                line("512", None, 10_000),
                line("998", None, 33_365),
            ],
        },
        FixtureEmployee {
            name: "Fictício Três Lima",
            cpf: cpf(20_261_003),
            job_title: "Auxiliar de serviços gerais",
            base_salary: 163_000,
            monthly_hours: 22_000,
            inss_base: 63_162,
            fgts_base: 63_162,
            fgts_amount: 5_052,
            irrf_base: 58_425,
            lines: vec![
                line("8781", Some(11_000), 59_767),
                line("150", Some(2_000), 2_223),
                line("250", None, 1_172),
                line("998", None, 4_737),
            ],
        },
        FixtureEmployee {
            name: "Fictícia Quatro Rocha",
            cpf: cpf(20_261_004),
            job_title: "Operadora de secador",
            base_salary: 190_000,
            monthly_hours: 22_000,
            inss_base: 223_509,
            fgts_base: 223_509,
            fgts_amount: 17_880,
            irrf_base: 205_702,
            lines: vec![
                line("8781", Some(15_000), 95_000),
                line("8783", Some(15_000), 95_000),
                line("807", None, 1_382),
                line("931", None, 32_127),
                line("937", None, 46_495),
                line("812", None, 10_245),
                line("821", None, 312),
                line("998", None, 7_250),
            ],
        },
        FixtureEmployee {
            name: "Fictício Cinco Alves",
            cpf: cpf(20_261_005),
            job_title: "Encarregado",
            base_salary: 360_725,
            monthly_hours: 22_000,
            inss_base: 360_725,
            fgts_base: 360_725,
            fgts_amount: 28_858,
            irrf_base: 322_725,
            lines: vec![
                line("8781", Some(30_000), 360_725),
                line("998", None, 38_000),
            ],
        },
    ]
}
