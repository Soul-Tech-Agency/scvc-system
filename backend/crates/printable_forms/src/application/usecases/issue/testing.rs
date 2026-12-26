use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::{DateTime, TimeZone, Utc};
use shared_kernel::Actor;
use shared_kernel::print_image::ImagePurpose;
use uuid::Uuid;

use super::IssueSources;
use crate::application::ports::fakes::font_coverage::FakeFontCoverage;
use crate::application::ports::fakes::print_sources::FakePrintSources;
use crate::application::repositories::fakes::issued_form_repository::FakeIssuedFormRepository;
use crate::application::repositories::fakes::template_repository::FakeTemplateRepository;
use crate::application::usecases::image::testing::Library;
use crate::application::usecases::template::testing::{company, published, seed, user};
use crate::application::usecases::template::{ISSUE, READ};
use crate::enterprise::services::fixtures;
use crate::enterprise::value_objects::document_definition::DocumentDefinition;
use crate::enterprise::value_objects::print_sources::{
    Brokerage, Commission, ContractPrint, PartnerPrint,
};

pub fn noon() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 21, 15, 0, 0).unwrap()
}

pub fn issuing(extra: &[&str]) -> Actor {
    let permissions: BTreeSet<String> = [ISSUE, READ]
        .iter()
        .chain(extra)
        .map(|permission| permission.to_string())
        .collect();
    Actor::user(Some(Uuid::now_v7()), user(), company(), false, permissions)
}

pub struct World {
    pub templates: Arc<FakeTemplateRepository>,
    pub issued: Arc<FakeIssuedFormRepository>,
    pub prints: Arc<FakePrintSources>,
    pub library: Library,
}

impl World {
    pub fn new() -> Self {
        let templates = Arc::new(FakeTemplateRepository::default());
        let maria = PartnerPrint {
            id: Uuid::from_u128(0x3A),
            name: "Maria Souza".to_string(),
            phone: None,
            ..fixtures::joao()
        };
        let broker_contract = ContractPrint {
            brokerage: Some(Brokerage {
                broker_id: Some(Uuid::from_u128(0xB0)),
                broker_name: Some("Carlos Corretor".to_string()),
                commission: Commission::PerSack { cents: 10 },
            }),
            ..fixtures::contract_004()
        };
        let prints = FakePrintSources::default()
            .with_company(company(), fixtures::company(true))
            .with_partner(company(), fixtures::joao())
            .with_partner(company(), maria)
            .with_contract(company(), broker_contract);
        World {
            issued: Arc::new(FakeIssuedFormRepository::new(templates.clone())),
            templates,
            prints: Arc::new(prints),
            library: Library::default(),
        }
    }

    pub fn sources(&self) -> IssueSources {
        IssueSources {
            templates: self.templates.clone(),
            companies: self.prints.clone(),
            partners: self.prints.clone(),
            contracts: self.prints.clone(),
            fonts: Arc::new(FakeFontCoverage::default()),
            images: self.library.document_images(),
        }
    }

    /// A designed template with an image and a logo of `owner` (`fixtures::designed`).
    pub async fn designed_template(&self, owner: Uuid) -> Uuid {
        self.library.add(owner, 11, ImagePurpose::Image).await;
        self.library.add(owner, 12, ImagePurpose::Logo).await;
        let mut version = published(1, fixtures::designed());
        version.layout_revision = Some(2);
        seed(&self.templates, company(), "Contrato", vec![version], false)
    }

    pub fn template(&self, name: &str, definition: DocumentDefinition, archived: bool) -> Uuid {
        seed(
            &self.templates,
            company(),
            name,
            vec![published(1, definition)],
            archived,
        )
    }
}
