use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    company_id: Uuid,
    approval_required: bool,
}

impl Settings {
    pub fn defaults(company_id: Uuid) -> Self {
        Self {
            company_id,
            approval_required: false,
        }
    }

    pub fn restore(company_id: Uuid, approval_required: bool) -> Self {
        Self {
            company_id,
            approval_required,
        }
    }

    pub fn set_approval_required(&mut self, approval_required: bool) {
        self.approval_required = approval_required;
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn approval_required(&self) -> bool {
        self.approval_required
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_is_not_required_by_default() {
        assert!(!Settings::defaults(Uuid::now_v7()).approval_required());
    }
}
