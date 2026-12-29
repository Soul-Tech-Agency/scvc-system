use shared_kernel::DomainError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    company_id: Uuid,
    approval_required: bool,
    approval_from: Option<i64>,
}

impl Settings {
    pub fn defaults(company_id: Uuid) -> Self {
        Self {
            company_id,
            approval_required: false,
            approval_from: None,
        }
    }

    pub fn restore(company_id: Uuid, approval_required: bool, approval_from: Option<i64>) -> Self {
        Self {
            company_id,
            approval_required,
            approval_from,
        }
    }

    pub fn set_approval_required(&mut self, approval_required: bool) {
        self.approval_required = approval_required;
    }

    pub fn set_approval_from(&mut self, approval_from: Option<i64>) -> Result<(), DomainError> {
        if approval_from.is_some_and(|from| from <= 0) {
            return Err(DomainError::Invalid {
                field: "approval_from",
                message: "Informe um valor maior que zero, ou deixe vazio.".into(),
            });
        }
        self.approval_from = approval_from;
        Ok(())
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn approval_required(&self) -> bool {
        self.approval_required
    }

    pub fn approval_from(&self) -> Option<i64> {
        self.approval_from
    }

    pub fn needs_approval(&self, amount: Option<i64>) -> bool {
        self.approval_required
            && self
                .approval_from
                .zip(amount)
                .is_none_or(|(from, amount)| amount >= from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_is_not_required_by_default() {
        assert!(!Settings::defaults(Uuid::now_v7()).approval_required());
    }

    #[test]
    fn a_purchase_needs_approval_from_the_amount_on() {
        let from = |approval_required, approval_from| {
            Settings::restore(Uuid::now_v7(), approval_required, approval_from)
        };

        assert!(!from(true, Some(50_000)).needs_approval(Some(49_999)));
        assert!(from(true, Some(50_000)).needs_approval(Some(50_000)));
        assert!(from(true, Some(50_000)).needs_approval(Some(50_001)));
        assert!(from(true, Some(50_000)).needs_approval(None));
        assert!(from(true, None).needs_approval(Some(1)));
        assert!(!from(false, Some(50_000)).needs_approval(Some(50_000)));
    }
}
