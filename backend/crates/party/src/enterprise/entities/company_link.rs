use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::CompanyKind;
use uuid::Uuid;

use super::company::Company;
use super::partner::Partner;
use super::partner_document::PartnerDocument;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyLink {
    id: Uuid,
    farm_company_id: Uuid,
    grain_merchant_company_id: Uuid,
    partner_id: Uuid,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

pub struct CompanyLinkRecord {
    pub id: Uuid,
    pub farm_company_id: Uuid,
    pub grain_merchant_company_id: Uuid,
    pub partner_id: Uuid,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
}

impl CompanyLink {
    pub fn check_kinds(farm: &Company, grain_merchant: &Company) -> Result<(), DomainError> {
        if farm.kind() != CompanyKind::Farm || grain_merchant.kind() != CompanyKind::GrainMerchant {
            return Err(DomainError::Rule {
                code: "invalid_company_kind",
                message: "O vínculo liga uma fazenda a uma cerealista.".to_string(),
            });
        }
        Ok(())
    }

    /// `documents` are the partner's active fiscal documents: any of them may be the farm's.
    pub fn new(
        farm: &Company,
        grain_merchant: &Company,
        partner: &Partner,
        documents: &[PartnerDocument],
        created_by: Uuid,
    ) -> Result<Self, DomainError> {
        Self::check_kinds(farm, grain_merchant)?;
        let is_the_farm = partner.document() == Some(farm.document())
            || documents
                .iter()
                .any(|document| document.document() == farm.document());
        if partner.company_id() != grain_merchant.id() || !is_the_farm {
            return Err(DomainError::Rule {
                code: "link_partner_not_company",
                message: "O cadastro escolhido na cerealista não tem o documento da fazenda."
                    .to_string(),
            });
        }

        Ok(Self {
            id: Uuid::now_v7(),
            farm_company_id: farm.id(),
            grain_merchant_company_id: grain_merchant.id(),
            partner_id: partner.id(),
            created_by,
            created_at: Utc::now(),
        })
    }

    pub fn restore(record: CompanyLinkRecord) -> Self {
        Self {
            id: record.id,
            farm_company_id: record.farm_company_id,
            grain_merchant_company_id: record.grain_merchant_company_id,
            partner_id: record.partner_id,
            created_by: record.created_by,
            created_at: record.created_at,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn farm_company_id(&self) -> Uuid {
        self.farm_company_id
    }

    pub fn grain_merchant_company_id(&self) -> Uuid {
        self.grain_merchant_company_id
    }

    pub fn partner_id(&self) -> Uuid {
        self.partner_id
    }

    pub fn created_by(&self) -> Uuid {
        self.created_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Document;

    use super::*;
    use crate::application::usecases::fixtures::partner;
    use crate::enterprise::entities::partner_document::DocumentFields;

    fn company(kind: CompanyKind, document: &str) -> Company {
        Company::new(
            "Empresa",
            Document::new(document).unwrap(),
            kind,
            Uuid::now_v7(),
        )
        .unwrap()
    }

    fn farm() -> Company {
        company(CompanyKind::Farm, "52998224725")
    }

    fn grain_merchant() -> Company {
        company(CompanyKind::GrainMerchant, "11222333000181")
    }

    fn code_of(result: Result<CompanyLink, DomainError>) -> &'static str {
        match result {
            Err(DomainError::Rule { code, .. }) => code,
            other => panic!("expected a rule, got {other:?}"),
        }
    }

    #[test]
    fn links_a_farm_to_its_own_record_in_the_grain_merchant() {
        let (farm, merchant) = (farm(), grain_merchant());
        let record = partner(merchant.id(), "Fazenda", "529.982.247-25");
        let user_id = Uuid::now_v7();

        let link = CompanyLink::new(&farm, &merchant, &record, &[], user_id).unwrap();

        assert_eq!(link.farm_company_id(), farm.id());
        assert_eq!(link.grain_merchant_company_id(), merchant.id());
        assert_eq!(link.partner_id(), record.id());
        assert_eq!(link.created_by(), user_id);
    }

    #[test]
    fn links_a_farm_by_any_of_the_partners_cnpjs() {
        let farm = company(CompanyKind::Farm, "11444777000242");
        let merchant = grain_merchant();
        let mut record = partner(merchant.id(), "Fazenda", "11444777000161");
        record.change_document(None, None).unwrap();
        let documents = ["11444777000161", "11444777000242"].map(|document| {
            PartnerDocument::new(
                merchant.id(),
                record.id(),
                DocumentFields {
                    unit_name: None,
                    document: Document::new(document).unwrap(),
                    state_registration: None,
                    address: None,
                },
            )
        });

        assert!(CompanyLink::new(&farm, &merchant, &record, &documents, Uuid::now_v7()).is_ok());
        assert_eq!(
            code_of(CompanyLink::new(
                &farm,
                &merchant,
                &record,
                &documents[..1],
                Uuid::now_v7()
            )),
            "link_partner_not_company"
        );
    }

    #[test]
    fn refuses_a_partner_whose_document_is_not_the_farms() {
        let (farm, merchant) = (farm(), grain_merchant());
        let record = partner(merchant.id(), "Outro", "11144477735");

        assert_eq!(
            code_of(CompanyLink::new(
                &farm,
                &merchant,
                &record,
                &[],
                Uuid::now_v7()
            )),
            "link_partner_not_company"
        );
    }

    #[test]
    fn refuses_a_partner_without_a_document() {
        let (farm, merchant) = (farm(), grain_merchant());
        let mut record = partner(merchant.id(), "Fazenda", "52998224725");
        record.change_document(None, None).unwrap();

        assert_eq!(
            code_of(CompanyLink::new(
                &farm,
                &merchant,
                &record,
                &[],
                Uuid::now_v7()
            )),
            "link_partner_not_company"
        );
    }

    #[test]
    fn refuses_a_partner_of_another_company() {
        let (farm, merchant) = (farm(), grain_merchant());
        let record = partner(Uuid::now_v7(), "Fazenda", "52998224725");

        assert_eq!(
            code_of(CompanyLink::new(
                &farm,
                &merchant,
                &record,
                &[],
                Uuid::now_v7()
            )),
            "link_partner_not_company"
        );
    }

    #[test]
    fn refuses_anything_but_a_farm_and_a_grain_merchant() {
        let merchant = grain_merchant();
        let record = partner(merchant.id(), "Fazenda", "52998224725");
        let other_merchant = company(CompanyKind::GrainMerchant, "52998224725");
        let other_farm = company(CompanyKind::Farm, "11222333000181");

        assert_eq!(
            code_of(CompanyLink::new(
                &other_merchant,
                &merchant,
                &record,
                &[],
                Uuid::now_v7()
            )),
            "invalid_company_kind"
        );
        assert_eq!(
            code_of(CompanyLink::new(
                &farm(),
                &other_farm,
                &record,
                &[],
                Uuid::now_v7()
            )),
            "invalid_company_kind"
        );
    }
}
