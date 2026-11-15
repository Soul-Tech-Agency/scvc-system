use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::kinds::GuideComponent;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevenueCode {
    id: Uuid,
    company_id: Uuid,
    code: String,
    description: String,
    component: GuideComponent,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

fn valid_code(code: &str) -> Result<String, DomainError> {
    let code = code.trim();
    let bytes = code.as_bytes();
    let digits = |range: std::ops::Range<usize>| bytes[range].iter().all(u8::is_ascii_digit);
    let valid = match bytes.len() {
        4 => digits(0..4),
        7 => digits(0..4) && bytes[4] == b'-' && digits(5..7),
        _ => false,
    };
    if valid {
        Ok(code.to_string())
    } else {
        Err(DomainError::Invalid {
            field: "code",
            message: "O código de receita tem 4 dígitos, com ou sem a variação (1082-01)."
                .to_string(),
        })
    }
}

fn valid_description(description: &str) -> Result<String, DomainError> {
    let description = description.trim();
    if description.is_empty() || description.chars().count() > 120 {
        Err(DomainError::Invalid {
            field: "description",
            message: "Informe a descrição do código, com até 120 caracteres.".to_string(),
        })
    } else {
        Ok(description.to_string())
    }
}

impl RevenueCode {
    pub fn new(
        company_id: Uuid,
        code: &str,
        description: &str,
        component: GuideComponent,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            code: valid_code(code)?,
            description: valid_description(description)?,
            component,
            version: 1,
            created_at: now,
            deleted_at: None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn restore(
        id: Uuid,
        company_id: Uuid,
        code: String,
        description: String,
        component: GuideComponent,
        version: i64,
        created_at: DateTime<Utc>,
        deleted_at: Option<DateTime<Utc>>,
    ) -> Self {
        Self {
            id,
            company_id,
            code,
            description,
            component,
            version,
            created_at,
            deleted_at,
        }
    }

    pub fn change(
        &mut self,
        description: &str,
        component: GuideComponent,
    ) -> Result<(), DomainError> {
        self.description = valid_description(description)?;
        self.component = component;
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

    pub fn component(&self) -> GuideComponent {
        self.component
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_revenue_code_has_four_digits_and_an_optional_variation() {
        for code in ["1082", " 1138-01 "] {
            assert!(
                RevenueCode::new(
                    Uuid::nil(),
                    code,
                    "Fictício",
                    GuideComponent::ThirdParties,
                    Utc::now()
                )
                .is_ok(),
                "{code}"
            );
        }
        for code in ["108", "10821", "1082-1", "1082/01", "abcd"] {
            assert!(
                RevenueCode::new(
                    Uuid::nil(),
                    code,
                    "Fictício",
                    GuideComponent::ThirdParties,
                    Utc::now()
                )
                .is_err(),
                "{code}"
            );
        }
        assert!(
            RevenueCode::new(Uuid::nil(), "1082", " ", GuideComponent::Rat, Utc::now()).is_err()
        );
    }
}
