use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::PartnerType;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParticipantAlias {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    partner_type: PartnerType,
    external_id: String,
    name: String,
    partner_id: Option<Uuid>,
    own_stock: bool,
    created_at: DateTime<Utc>,
}

pub(crate) struct ParticipantAliasParts {
    pub(crate) id: Uuid,
    pub(crate) company_id: Uuid,
    pub(crate) scale_id: Uuid,
    pub(crate) partner_type: PartnerType,
    pub(crate) external_id: String,
    pub(crate) name: String,
    pub(crate) partner_id: Option<Uuid>,
    pub(crate) own_stock: bool,
    pub(crate) created_at: DateTime<Utc>,
}

impl ParticipantAlias {
    pub(crate) fn restore(parts: ParticipantAliasParts) -> Result<Self, DomainError> {
        let mut alias = Self {
            id: parts.id,
            company_id: parts.company_id,
            scale_id: parts.scale_id,
            partner_type: parts.partner_type,
            external_id: parts.external_id,
            name: parts.name,
            partner_id: None,
            own_stock: false,
            created_at: parts.created_at,
        };
        alias.link(parts.partner_id, parts.own_stock)?;
        Ok(alias)
    }

    pub(crate) fn link(
        &mut self,
        partner_id: Option<Uuid>,
        own_stock: bool,
    ) -> Result<(), DomainError> {
        if own_stock && self.partner_type != PartnerType::Producer {
            return Err(DomainError::invalid(
                "own_stock",
                "Só um produtor pode ser vinculado ao estoque próprio.",
            ));
        }
        if own_stock && partner_id.is_some() {
            return Err(DomainError::invalid(
                "own_stock",
                "Escolha um parceiro ou o estoque próprio, não os dois.",
            ));
        }
        self.partner_id = partner_id;
        self.own_stock = own_stock;
        Ok(())
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn scale_id(&self) -> Uuid {
        self.scale_id
    }

    pub(crate) fn partner_type(&self) -> PartnerType {
        self.partner_type
    }

    pub(crate) fn external_id(&self) -> &str {
        &self.external_id
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn partner_id(&self) -> Option<Uuid> {
        self.partner_id
    }

    pub(crate) fn own_stock(&self) -> bool {
        self.own_stock
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProductAlias {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    external_id: String,
    name: String,
    product_id: Option<Uuid>,
    created_at: DateTime<Utc>,
}

impl ProductAlias {
    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        scale_id: Uuid,
        external_id: String,
        name: String,
        product_id: Option<Uuid>,
        created_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id,
            company_id,
            scale_id,
            external_id,
            name,
            product_id,
            created_at,
        }
    }

    pub(crate) fn link(&mut self, product_id: Option<Uuid>) {
        self.product_id = product_id;
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn scale_id(&self) -> Uuid {
        self.scale_id
    }

    pub(crate) fn external_id(&self) -> &str {
        &self.external_id
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn product_id(&self) -> Option<Uuid> {
        self.product_id
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiscountAlias {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    external_id: String,
    name: String,
    created_at: DateTime<Utc>,
}

impl DiscountAlias {
    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        scale_id: Uuid,
        external_id: String,
        name: String,
        created_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id,
            company_id,
            scale_id,
            external_id,
            name,
            created_at,
        }
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    #[cfg(test)]
    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn scale_id(&self) -> Uuid {
        self.scale_id
    }

    pub(crate) fn external_id(&self) -> &str {
        &self.external_id
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn participant(partner_type: PartnerType) -> ParticipantAlias {
        ParticipantAlias::restore(ParticipantAliasParts {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            scale_id: Uuid::now_v7(),
            partner_type,
            external_id: "15".into(),
            name: "MARCO".into(),
            partner_id: None,
            own_stock: false,
            created_at: Utc::now(),
        })
        .unwrap()
    }

    #[test]
    fn a_producer_links_to_a_partner_or_to_the_own_stock() {
        let mut alias = participant(PartnerType::Producer);
        let partner_id = Uuid::now_v7();

        alias.link(Some(partner_id), false).unwrap();
        assert_eq!(
            (alias.partner_id(), alias.own_stock()),
            (Some(partner_id), false)
        );
        alias.link(None, true).unwrap();
        assert_eq!((alias.partner_id(), alias.own_stock()), (None, true));
        alias.link(None, false).unwrap();
        assert_eq!((alias.partner_id(), alias.own_stock()), (None, false));
    }

    #[test]
    fn own_stock_is_only_for_producers_and_never_with_a_partner() {
        let mut customer = participant(PartnerType::Customer);
        let mut producer = participant(PartnerType::Producer);

        for result in [
            customer.link(None, true),
            producer.link(Some(Uuid::now_v7()), true),
        ] {
            assert!(matches!(
                result,
                Err(DomainError::Invalid {
                    field: "own_stock",
                    ..
                })
            ));
        }
        assert_eq!((producer.partner_id(), producer.own_stock()), (None, false));
    }
}
