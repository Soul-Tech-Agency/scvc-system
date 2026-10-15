use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartnerTaxProfile {
    company_id: Uuid,
    partner_id: Uuid,
    profile_id: Uuid,
}

impl PartnerTaxProfile {
    pub fn new(company_id: Uuid, partner_id: Uuid, profile_id: Uuid) -> Self {
        Self {
            company_id,
            partner_id,
            profile_id,
        }
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn partner_id(&self) -> Uuid {
        self.partner_id
    }

    pub fn profile_id(&self) -> Uuid {
        self.profile_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_partner_and_the_profile_set_for_him() {
        let (company_id, partner_id, profile_id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());

        let set = PartnerTaxProfile::new(company_id, partner_id, profile_id);

        assert_eq!(
            (set.company_id(), set.partner_id(), set.profile_id()),
            (company_id, partner_id, profile_id)
        );
    }
}
