use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::kinds::{ManagementCategory, RubricNature};

const MAX_DESCRIPTION: usize = 120;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RubricTerms {
    pub description: String,
    pub nature: RubricNature,
    pub in_inss_base: bool,
    pub in_fgts_base: bool,
    pub in_irrf_base: bool,
    pub category: ManagementCategory,
    pub in_provision_average: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rubric {
    id: Uuid,
    company_id: Uuid,
    code: String,
    description: String,
    nature: RubricNature,
    in_inss_base: bool,
    in_fgts_base: bool,
    in_irrf_base: bool,
    category: ManagementCategory,
    in_provision_average: bool,
    active: bool,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn valid_code(code: &str) -> Result<String, DomainError> {
    let code = code.trim();
    let valid = (1..=12).contains(&code.len())
        && code.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '.' || character == '-'
        });
    if valid {
        Ok(code.to_string())
    } else {
        Err(invalid(
            "code",
            "O código tem de 1 a 12 letras, dígitos, pontos ou hífens.",
        ))
    }
}

fn valid_description(description: &str) -> Result<String, DomainError> {
    let description = description.trim();
    if description.is_empty() || description.chars().count() > MAX_DESCRIPTION {
        Err(invalid(
            "description",
            "Informe a descrição da rubrica, com até 120 caracteres.",
        ))
    } else {
        Ok(description.to_string())
    }
}

impl Rubric {
    pub fn new(
        company_id: Uuid,
        code: &str,
        terms: RubricTerms,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let mut rubric = Self {
            id: Uuid::now_v7(),
            company_id,
            code: valid_code(code)?,
            description: String::new(),
            nature: terms.nature,
            in_inss_base: false,
            in_fgts_base: false,
            in_irrf_base: false,
            category: terms.category,
            in_provision_average: false,
            active: true,
            version: 1,
            created_at: now,
            deleted_at: None,
        };
        rubric.change(terms)?;
        Ok(rubric)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn restore(
        id: Uuid,
        company_id: Uuid,
        code: String,
        terms: RubricTerms,
        active: bool,
        version: i64,
        created_at: DateTime<Utc>,
        deleted_at: Option<DateTime<Utc>>,
    ) -> Self {
        Self {
            id,
            company_id,
            code,
            in_provision_average: terms
                .in_provision_average
                .unwrap_or_else(|| terms.category.in_provision_average_by_default()),
            description: terms.description,
            nature: terms.nature,
            in_inss_base: terms.in_inss_base,
            in_fgts_base: terms.in_fgts_base,
            in_irrf_base: terms.in_irrf_base,
            category: terms.category,
            active,
            version,
            created_at,
            deleted_at,
        }
    }

    pub fn change(&mut self, terms: RubricTerms) -> Result<(), DomainError> {
        self.description = valid_description(&terms.description)?;
        self.nature = terms.nature;
        self.in_inss_base = terms.in_inss_base;
        self.in_fgts_base = terms.in_fgts_base;
        self.in_irrf_base = terms.in_irrf_base;
        self.category = terms.category;
        self.in_provision_average = terms
            .in_provision_average
            .unwrap_or_else(|| terms.category.in_provision_average_by_default());
        Ok(())
    }

    pub fn set_active(&mut self, active: bool) -> Result<(), DomainError> {
        if self.active == active {
            return Err(DomainError::Rule {
                code: if active {
                    "rubric_active"
                } else {
                    "rubric_inactive"
                },
                message: if active {
                    "A rubrica já está ativa.".to_string()
                } else {
                    "A rubrica já está inativa.".to_string()
                },
            });
        }
        self.active = active;
        Ok(())
    }

    pub fn mark_saved(&mut self) {
        self.version += 1;
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn nature(&self) -> RubricNature {
        self.nature
    }

    pub fn in_inss_base(&self) -> bool {
        self.in_inss_base
    }

    pub fn in_fgts_base(&self) -> bool {
        self.in_fgts_base
    }

    pub fn in_irrf_base(&self) -> bool {
        self.in_irrf_base
    }

    pub fn category(&self) -> ManagementCategory {
        self.category
    }

    pub fn in_provision_average(&self) -> bool {
        self.in_provision_average
    }

    pub fn active(&self) -> bool {
        self.active
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub fn usable(&self) -> bool {
        self.active && self.deleted_at.is_none()
    }
}

pub fn farm_october_2026(company_id: Uuid, now: DateTime<Utc>) -> Vec<Rubric> {
    use ManagementCategory as C;
    use RubricNature as N;

    let seeds: [(&str, &str, N, bool, C, bool); 11] = [
        ("8781", "Dias normais", N::Earning, true, C::Salary, false),
        ("8783", "Dias férias", N::Earning, true, C::Vacation, false),
        (
            "150",
            "Horas extras 50%",
            N::Earning,
            true,
            C::Overtime,
            true,
        ),
        ("250", "Reflexo extras DSR", N::Earning, true, C::Dsr, true),
        (
            "512",
            "Gratificação de função",
            N::Earning,
            true,
            C::Bonus,
            true,
        ),
        (
            "807",
            "Vantagens férias",
            N::Earning,
            true,
            C::Vacation,
            false,
        ),
        (
            "931",
            "1/3 das férias",
            N::Earning,
            true,
            C::VacationThird,
            false,
        ),
        (
            "937",
            "Adiantamento de férias",
            N::Deduction,
            false,
            C::Advance,
            false,
        ),
        (
            "812",
            "INSS férias",
            N::Deduction,
            false,
            C::EmployeeInss,
            false,
        ),
        (
            "821",
            "INSS diferença férias",
            N::Deduction,
            false,
            C::EmployeeInss,
            false,
        ),
        ("998", "INSS", N::Deduction, false, C::EmployeeInss, false),
    ];
    seeds
        .into_iter()
        .map(
            |(code, description, nature, incident, category, averaged)| {
                Rubric::restore(
                    Uuid::now_v7(),
                    company_id,
                    code.to_string(),
                    RubricTerms {
                        description: description.to_string(),
                        nature,
                        in_inss_base: incident,
                        in_fgts_base: incident,
                        in_irrf_base: incident,
                        category,
                        in_provision_average: Some(averaged),
                    },
                    true,
                    1,
                    now,
                    None,
                )
            },
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(category: ManagementCategory) -> RubricTerms {
        RubricTerms {
            description: " Horas extras 100% ".to_string(),
            nature: RubricNature::Earning,
            in_inss_base: true,
            in_fgts_base: true,
            in_irrf_base: true,
            category,
            in_provision_average: None,
        }
    }

    #[test]
    fn a_new_rubric_takes_the_provision_average_default_of_its_category() {
        let overtime = Rubric::new(
            Uuid::nil(),
            " 151 ",
            terms(ManagementCategory::Overtime),
            Utc::now(),
        )
        .unwrap();
        let salary = Rubric::new(
            Uuid::nil(),
            "8780",
            terms(ManagementCategory::Salary),
            Utc::now(),
        )
        .unwrap();

        assert_eq!(overtime.code(), "151");
        assert_eq!(overtime.description(), "Horas extras 100%");
        assert!(overtime.in_provision_average());
        assert!(!salary.in_provision_average());
        assert_eq!(overtime.version(), 1);
        assert!(overtime.usable());
    }

    #[test]
    fn the_member_may_override_the_provision_average_flag() {
        let mut overridden = terms(ManagementCategory::Overtime);
        overridden.in_provision_average = Some(false);

        let rubric = Rubric::new(Uuid::nil(), "151", overridden, Utc::now()).unwrap();

        assert!(!rubric.in_provision_average());
    }

    #[test]
    fn refuses_a_bad_code_or_description() {
        for code in ["", "1234567890123", "15 0", "15/0"] {
            assert!(
                Rubric::new(
                    Uuid::nil(),
                    code,
                    terms(ManagementCategory::Other),
                    Utc::now()
                )
                .is_err(),
                "{code}"
            );
        }
        let mut blank = terms(ManagementCategory::Other);
        blank.description = "  ".to_string();
        assert!(Rubric::new(Uuid::nil(), "1", blank, Utc::now()).is_err());
        assert!(
            Rubric::new(
                Uuid::nil(),
                "A.1-b",
                terms(ManagementCategory::Other),
                Utc::now()
            )
            .is_ok()
        );
    }

    #[test]
    fn deactivating_twice_is_refused() {
        let mut rubric = Rubric::new(
            Uuid::nil(),
            "151",
            terms(ManagementCategory::Overtime),
            Utc::now(),
        )
        .unwrap();

        rubric.set_active(false).unwrap();

        assert!(!rubric.usable());
        assert!(matches!(
            rubric.set_active(false),
            Err(DomainError::Rule {
                code: "rubric_inactive",
                ..
            })
        ));
        rubric.set_active(true).unwrap();
        assert!(rubric.usable());
    }

    #[test]
    fn the_farm_catalog_holds_the_october_2026_codes() {
        let catalog = farm_october_2026(Uuid::nil(), Utc::now());
        let codes: Vec<&str> = catalog.iter().map(Rubric::code).collect();

        assert_eq!(
            codes,
            [
                "8781", "8783", "150", "250", "512", "807", "931", "937", "812", "821", "998"
            ]
        );
        let averaged: Vec<&str> = catalog
            .iter()
            .filter(|rubric| rubric.in_provision_average())
            .map(Rubric::code)
            .collect();
        assert_eq!(averaged, ["150", "250", "512"]);
        let deductions: Vec<&str> = catalog
            .iter()
            .filter(|rubric| rubric.nature() == RubricNature::Deduction)
            .map(Rubric::code)
            .collect();
        assert_eq!(deductions, ["937", "812", "821", "998"]);
        assert!(
            catalog
                .iter()
                .all(|rubric| rubric.usable() && rubric.version() == 1)
        );
    }
}
