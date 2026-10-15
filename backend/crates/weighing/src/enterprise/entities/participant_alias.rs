use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::PartnerType;
use uuid::Uuid;

use crate::enterprise::value_objects::normalized_name::NormalizedName;
use crate::enterprise::value_objects::participant_link::ParticipantLink;
use crate::enterprise::value_objects::text::{PARTICIPANT_CODE, PARTICIPANT_NAME};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParticipantAlias {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    partner_type: PartnerType,
    external_id: String,
    name: Option<String>,
    normalized_name: NormalizedName,
    link: ParticipantLink,
    created_at: DateTime<Utc>,
}

pub struct ParticipantAliasRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub partner_type: PartnerType,
    pub external_id: String,
    pub name: Option<String>,
    pub partner_id: Option<Uuid>,
    pub own_stock: bool,
    pub created_at: DateTime<Utc>,
}

fn check_link(partner_type: PartnerType, link: ParticipantLink) -> Result<(), DomainError> {
    if link.own_stock() && partner_type != PartnerType::Producer {
        return Err(DomainError::Rule {
            code: "own_stock_not_producer",
            message: "Só um produtor pode ser vinculado ao estoque da companhia.".to_string(),
        });
    }
    Ok(())
}

impl ParticipantAlias {
    pub fn new(
        company_id: Uuid,
        scale_id: Uuid,
        partner_type: PartnerType,
        external_id: &str,
        name: Option<&str>,
    ) -> Result<Self, DomainError> {
        let name = PARTICIPANT_NAME.optional(name)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            scale_id,
            partner_type,
            external_id: PARTICIPANT_CODE.required(external_id)?,
            normalized_name: NormalizedName::new(name.as_deref().unwrap_or_default()),
            name,
            link: ParticipantLink::Unlinked,
            created_at: Utc::now(),
        })
    }

    pub fn restore(record: ParticipantAliasRecord) -> Result<Self, DomainError> {
        let link = match (record.partner_id, record.own_stock) {
            (Some(_), true) => {
                return Err(DomainError::Invalid {
                    field: "own_stock",
                    message: "Um código não pode ter parceiro e estoque da companhia.".to_string(),
                });
            }
            (Some(partner_id), false) => ParticipantLink::Partner(partner_id),
            (None, true) => ParticipantLink::OwnStock,
            (None, false) => ParticipantLink::Unlinked,
        };
        check_link(record.partner_type, link)?;
        let name = PARTICIPANT_NAME.optional(record.name.as_deref())?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            scale_id: record.scale_id,
            partner_type: record.partner_type,
            external_id: PARTICIPANT_CODE.required(&record.external_id)?,
            normalized_name: NormalizedName::new(name.as_deref().unwrap_or_default()),
            name,
            link,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn scale_id(&self) -> Uuid {
        self.scale_id
    }

    pub fn partner_type(&self) -> PartnerType {
        self.partner_type
    }

    pub fn external_id(&self) -> &str {
        &self.external_id
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn normalized_name(&self) -> &NormalizedName {
        &self.normalized_name
    }

    pub fn link(&self) -> ParticipantLink {
        self.link
    }

    pub fn partner_id(&self) -> Option<Uuid> {
        self.link.partner_id()
    }

    pub fn own_stock(&self) -> bool {
        self.link.own_stock()
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn relink(&mut self, link: ParticipantLink) -> Result<(), DomainError> {
        check_link(self.partner_type, link)?;
        self.link = link;
        Ok(())
    }

    #[cfg(test)]
    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        let name = PARTICIPANT_NAME.required(name)?;
        self.normalized_name = NormalizedName::new(&name);
        self.name = Some(name);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alias(partner_type: PartnerType) -> ParticipantAlias {
        ParticipantAlias::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            partner_type,
            " 15 ",
            Some("MARCO ANTÔNIO"),
        )
        .unwrap()
    }

    #[test]
    fn a_new_alias_is_unlinked_with_a_searchable_name() {
        let alias = alias(PartnerType::Producer);

        assert_eq!(alias.external_id(), "15");
        assert_eq!(alias.normalized_name().as_str(), "marco antonio");
        assert_eq!(alias.link(), ParticipantLink::Unlinked);
    }

    #[test]
    fn a_code_may_come_without_a_name() {
        let alias = ParticipantAlias::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            PartnerType::Producer,
            "15",
            Some("  "),
        )
        .unwrap();

        assert_eq!(alias.name(), None);
        assert!(alias.normalized_name().is_empty());
    }

    #[test]
    fn only_a_producer_links_to_the_company_own_stock() {
        let mut producer = alias(PartnerType::Producer);
        let mut driver = alias(PartnerType::Driver);

        producer.relink(ParticipantLink::OwnStock).unwrap();

        assert!(producer.own_stock());
        assert!(matches!(
            driver.relink(ParticipantLink::OwnStock),
            Err(DomainError::Rule {
                code: "own_stock_not_producer",
                ..
            })
        ));
        assert_eq!(driver.link(), ParticipantLink::Unlinked);
    }

    #[test]
    fn a_partner_and_the_own_stock_never_come_together() {
        let stored = alias(PartnerType::Producer);

        assert!(
            ParticipantAlias::restore(ParticipantAliasRecord {
                id: stored.id(),
                company_id: stored.company_id(),
                scale_id: stored.scale_id(),
                partner_type: PartnerType::Producer,
                external_id: "15".to_string(),
                name: Some("Marco".to_string()),
                partner_id: Some(Uuid::now_v7()),
                own_stock: true,
                created_at: stored.created_at(),
            })
            .is_err()
        );
    }
}
