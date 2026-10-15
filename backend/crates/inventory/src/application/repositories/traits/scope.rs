use shared_kernel::DomainError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OwnerScope {
    #[default]
    Any,
    Company,
    Partner(Uuid),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HarvestScope {
    #[default]
    Any,
    Without,
    Harvest(Uuid),
}

impl OwnerScope {
    pub fn new(owner_id: Option<Uuid>, company_stock: bool) -> Result<Self, DomainError> {
        match (owner_id, company_stock) {
            (Some(_), true) => Err(DomainError::Invalid {
                field: "company_stock",
                message: "Escolha um dono ou o estoque da companhia, não os dois.".to_string(),
            }),
            (Some(owner_id), false) => Ok(OwnerScope::Partner(owner_id)),
            (None, true) => Ok(OwnerScope::Company),
            (None, false) => Ok(OwnerScope::Any),
        }
    }

    #[cfg(test)]
    pub fn matches(&self, owner_id: Option<Uuid>) -> bool {
        match self {
            OwnerScope::Any => true,
            OwnerScope::Company => owner_id.is_none(),
            OwnerScope::Partner(id) => owner_id == Some(*id),
        }
    }

    pub fn mode(&self) -> &'static str {
        match self {
            OwnerScope::Any => "any",
            OwnerScope::Company => "none",
            OwnerScope::Partner(_) => "one",
        }
    }

    pub fn id(&self) -> Option<Uuid> {
        match self {
            OwnerScope::Partner(id) => Some(*id),
            _ => None,
        }
    }
}

impl HarvestScope {
    pub fn new(harvest_id: Option<Uuid>, without_harvest: bool) -> Result<Self, DomainError> {
        match (harvest_id, without_harvest) {
            (Some(_), true) => Err(DomainError::Invalid {
                field: "without_harvest",
                message: "Escolha uma safra ou sem safra, não os dois.".to_string(),
            }),
            (Some(harvest_id), false) => Ok(HarvestScope::Harvest(harvest_id)),
            (None, true) => Ok(HarvestScope::Without),
            (None, false) => Ok(HarvestScope::Any),
        }
    }

    #[cfg(test)]
    pub fn matches(&self, harvest_id: Option<Uuid>) -> bool {
        match self {
            HarvestScope::Any => true,
            HarvestScope::Without => harvest_id.is_none(),
            HarvestScope::Harvest(id) => harvest_id == Some(*id),
        }
    }

    pub fn mode(&self) -> &'static str {
        match self {
            HarvestScope::Any => "any",
            HarvestScope::Without => "none",
            HarvestScope::Harvest(_) => "one",
        }
    }

    pub fn id(&self) -> Option<Uuid> {
        match self {
            HarvestScope::Harvest(id) => Some(*id),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_owner_and_the_company_stock_together_are_refused() {
        assert!(matches!(
            OwnerScope::new(Some(Uuid::now_v7()), true),
            Err(DomainError::Invalid {
                field: "company_stock",
                ..
            })
        ));
    }

    #[test]
    fn the_company_stock_matches_only_lines_without_owner() {
        let partner = Uuid::now_v7();

        assert!(OwnerScope::new(None, true).unwrap().matches(None));
        assert!(!OwnerScope::Company.matches(Some(partner)));
        assert!(OwnerScope::Partner(partner).matches(Some(partner)));
        assert!(OwnerScope::Any.matches(Some(partner)));
    }

    #[test]
    fn a_harvest_and_without_harvest_together_are_refused() {
        assert!(matches!(
            HarvestScope::new(Some(Uuid::now_v7()), true),
            Err(DomainError::Invalid {
                field: "without_harvest",
                ..
            })
        ));
    }

    #[test]
    fn without_harvest_matches_only_lines_without_harvest() {
        let harvest = Uuid::now_v7();

        assert!(HarvestScope::new(None, true).unwrap().matches(None));
        assert!(!HarvestScope::Without.matches(Some(harvest)));
        assert!(HarvestScope::Harvest(harvest).matches(Some(harvest)));
        assert_eq!(HarvestScope::Harvest(harvest).id(), Some(harvest));
    }
}
