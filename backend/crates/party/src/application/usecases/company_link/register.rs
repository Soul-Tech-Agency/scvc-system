use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{audit_both_sides, link_json};
use crate::application::repositories::traits::company_link_repository::{
    CompanyLinkRepository, CompanyLinkView,
};
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::application::repositories::traits::partner_document_repository::PartnerDocumentRepository;
use crate::application::repositories::traits::partner_repository::PartnerRepository;
use crate::application::usecases::conflict;
use crate::enterprise::entities::company_link::CompanyLink;

const LINK_EXISTS: &str = "Esta fazenda já está vinculada a esta cerealista.";

pub struct RegisterCompanyLinkRequest {
    pub farm_company_id: Uuid,
    pub partner_id: Uuid,
}

pub struct RegisterCompanyLinkResponse {
    pub data: CompanyLinkView,
}

pub struct RegisterCompanyLinkUseCase {
    company_link_repository: Arc<dyn CompanyLinkRepository>,
    company_repository: Arc<dyn CompanyRepository>,
    partner_repository: Arc<dyn PartnerRepository>,
    document_repository: Arc<dyn PartnerDocumentRepository>,
}

impl RegisterCompanyLinkUseCase {
    pub fn new(
        company_link_repository: Arc<dyn CompanyLinkRepository>,
        company_repository: Arc<dyn CompanyRepository>,
        partner_repository: Arc<dyn PartnerRepository>,
        document_repository: Arc<dyn PartnerDocumentRepository>,
    ) -> Self {
        Self {
            company_link_repository,
            company_repository,
            partner_repository,
            document_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterCompanyLinkRequest,
    ) -> Result<RegisterCompanyLinkResponse, UseCaseError> {
        let user_id = actor.caller().require_user()?;
        actor.require_owner()?;

        let farm = self
            .company_repository
            .find_by_id(request.farm_company_id)
            .await?
            .filter(|farm| farm.active_member_of(user_id).is_some())
            .ok_or(UseCaseError::Forbidden("member"))?;
        let merchant = self
            .company_repository
            .find_by_id(actor.company_id())
            .await?
            .ok_or(UseCaseError::NotFound("company"))?;
        CompanyLink::check_kinds(&farm, &merchant)?;
        let partner = self
            .partner_repository
            .find_by_id(actor.company_id(), request.partner_id)
            .await?
            .ok_or(UseCaseError::NotFound("partner"))?;
        let documents = self
            .document_repository
            .list_by_partner(actor.company_id(), partner.id(), false)
            .await?;
        let link = CompanyLink::new(&farm, &merchant, &partner, &documents, user_id)?;

        if self
            .company_link_repository
            .exists(farm.id(), merchant.id())
            .await?
        {
            return Err(conflict("company_link_exists", LINK_EXISTS));
        }

        let action = ActionPerformed::new(
            actor,
            "party.company_link.create",
            "company_link",
            link.id(),
        )
        .after(link_json(&link));
        match self
            .company_link_repository
            .register(&link, &audit_both_sides(actor, action, &link))
            .await
        {
            Err(RepositoryError::Conflict(constraint))
                if constraint == "company_links_pair_key" =>
            {
                return Err(conflict("company_link_exists", LINK_EXISTS));
            }
            result => result?,
        }

        Ok(RegisterCompanyLinkResponse {
            data: CompanyLinkView {
                link,
                farm_name: farm.name().to_string(),
                grain_merchant_name: merchant.name().to_string(),
                partner_name: partner.name().to_string(),
                partner_removed: false,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use shared_kernel::value_objects::{CompanyKind, Document};

    use super::*;
    use crate::application::repositories::fakes::company_link_repository::FakeCompanyLinkRepository;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::repositories::fakes::partner_document_repository::FakePartnerDocumentRepository;
    use crate::application::repositories::fakes::partner_repository::FakePartnerRepository;
    use crate::application::usecases::company_link::{Sides, sides as new_sides};
    use crate::application::usecases::fixtures::{no_documents, owner_of, partner, restricted_in};
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::entities::partner::Partner;
    use crate::enterprise::entities::partner_document::{DocumentFields, PartnerDocument};
    use crate::enterprise::value_objects::member::role::Role;

    struct Setup {
        sides: Sides,
        record: Partner,
        links: Arc<FakeCompanyLinkRepository>,
        usecase: RegisterCompanyLinkUseCase,
    }

    fn setup_with(sides: Sides, record: Partner, links: FakeCompanyLinkRepository) -> Setup {
        let links = Arc::new(links);
        let companies = Arc::new(FakeCompanyRepository::with(vec![
            sides.farm.clone(),
            sides.merchant.clone(),
        ]));
        let partners = Arc::new(FakePartnerRepository::with(vec![record.clone()]));
        Setup {
            usecase: RegisterCompanyLinkUseCase::new(
                links.clone(),
                companies,
                partners,
                no_documents(),
            ),
            sides,
            record,
            links,
        }
    }

    fn setup() -> Setup {
        let sides = new_sides();
        let record = partner(sides.merchant.id(), "Fazenda Boa Vista", "529.982.247-25");
        setup_with(sides, record, FakeCompanyLinkRepository::default())
    }

    fn request(setup: &Setup) -> RegisterCompanyLinkRequest {
        RegisterCompanyLinkRequest {
            farm_company_id: setup.sides.farm.id(),
            partner_id: setup.record.id(),
        }
    }

    fn owner(setup: &Setup) -> Actor {
        owner_of(&setup.sides.merchant, setup.sides.user_id)
    }

    fn rule_code(result: Result<RegisterCompanyLinkResponse, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
            Err(UseCaseError::Conflict { code, .. }) => code,
            Err(other) => panic!("expected a rule, got {other:?}"),
            Ok(_) => panic!("expected a rule, got a link"),
        }
    }

    #[tokio::test]
    async fn ac1_the_grain_merchants_owner_who_is_a_farm_member_links_the_farm_and_audits_both() {
        let setup = setup();

        let created = setup
            .usecase
            .handle(&owner(&setup), request(&setup))
            .await
            .unwrap()
            .data;

        assert_eq!(created.link.farm_company_id(), setup.sides.farm.id());
        assert_eq!(
            created.link.grain_merchant_company_id(),
            setup.sides.merchant.id()
        );
        assert_eq!(created.link.partner_id(), setup.record.id());
        assert_eq!(created.link.created_by(), setup.sides.user_id);
        assert_eq!(created.farm_name, "Fazenda Boa Vista");
        assert_eq!(created.grain_merchant_name, "Cerealista Central");
        assert_eq!(setup.links.stored(), std::slice::from_ref(&created.link));
        let actions = setup.links.actions();
        assert_eq!(actions.len(), 2);
        assert!(
            actions
                .iter()
                .all(|a| a.action == "party.company_link.create")
        );
        assert_eq!(actions[0].company_id, Some(setup.sides.merchant.id()));
        assert_eq!(actions[0].subject_ids, [setup.record.id()]);
        assert_eq!(actions[1].company_id, Some(setup.sides.farm.id()));
        assert!(actions[1].subject_ids.is_empty());
        assert!(actions[1].personal_fields.is_empty());
    }

    #[tokio::test]
    async fn a_restricted_member_of_the_farm_who_owns_the_grain_merchant_links_it() {
        let mut sides = new_sides();
        let user_id = Uuid::now_v7();
        sides
            .farm
            .add_member(user_id, Role::Restricted, Default::default())
            .unwrap();
        sides.user_id = user_id;
        let record = partner(sides.merchant.id(), "Fazenda", "52998224725");
        let setup = setup_with(sides, record, FakeCompanyLinkRepository::default());

        assert!(
            setup
                .usecase
                .handle(&owner(&setup), request(&setup))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_partner_is_the_farm_by_any_of_his_active_cnpjs() {
        let mut sides = new_sides();
        sides.farm = Company::new(
            "Fazenda Boa Vista",
            Document::new("11444777000242").unwrap(),
            CompanyKind::Farm,
            sides.user_id,
        )
        .unwrap();
        let mut record = partner(sides.merchant.id(), "Fazenda", "11444777000161");
        record.change_document(None, None).unwrap();
        let branch = |document: &str| {
            PartnerDocument::new(
                sides.merchant.id(),
                record.id(),
                DocumentFields {
                    unit_name: None,
                    document: Document::new(document).unwrap(),
                    state_registration: None,
                    address: None,
                },
            )
        };
        let first = branch("11444777000161");
        let mut second = branch("11444777000242");
        let mut setup = setup_with(sides, record.clone(), FakeCompanyLinkRepository::default());
        setup.usecase.document_repository = Arc::new(FakePartnerDocumentRepository::with(vec![
            first.clone(),
            second.clone(),
        ]));

        let created = setup
            .usecase
            .handle(&owner(&setup), request(&setup))
            .await
            .unwrap()
            .data;
        assert_eq!(created.link.partner_id(), record.id());

        second.remove();
        setup.usecase.document_repository =
            Arc::new(FakePartnerDocumentRepository::with(vec![first, second]));
        assert_eq!(
            rule_code(setup.usecase.handle(&owner(&setup), request(&setup)).await),
            "link_partner_not_company"
        );
    }

    #[tokio::test]
    async fn ac2_a_partner_without_the_farms_document_is_refused() {
        let sides = new_sides();
        let record = partner(sides.merchant.id(), "Outro", "11144477735");
        let setup = setup_with(sides, record, FakeCompanyLinkRepository::default());

        assert_eq!(
            rule_code(setup.usecase.handle(&owner(&setup), request(&setup)).await),
            "link_partner_not_company"
        );
        assert!(setup.links.stored().is_empty());
        assert!(setup.links.actions().is_empty());
    }

    #[tokio::test]
    async fn a_partner_without_a_document_is_refused_with_the_existing_message() {
        let sides = new_sides();
        let mut record = partner(sides.merchant.id(), "Fazenda", "52998224725");
        record.change_document(None, None).unwrap();
        let setup = setup_with(sides, record, FakeCompanyLinkRepository::default());

        match setup.usecase.handle(&owner(&setup), request(&setup)).await {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "link_partner_not_company");
                assert_eq!(
                    message,
                    "O cadastro escolhido na cerealista não tem o documento da fazenda."
                );
            }
            other => panic!("{:?}", other.err()),
        }
        assert!(setup.links.stored().is_empty());
    }

    #[tokio::test]
    async fn ac3_a_restricted_member_of_the_grain_merchant_is_forbidden() {
        let setup = setup();
        let actor = restricted_in(
            &setup.sides.merchant,
            setup.sides.user_id,
            &["partner:read", "partner:update"],
        );

        assert!(matches!(
            setup.usecase.handle(&actor, request(&setup)).await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(setup.links.stored().is_empty());
    }

    #[tokio::test]
    async fn ac3_an_owner_who_is_not_a_farm_member_is_forbidden() {
        let setup = setup();
        let stranger = Uuid::now_v7();

        assert!(matches!(
            setup
                .usecase
                .handle(&owner_of(&setup.sides.merchant, stranger), request(&setup))
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(setup.links.stored().is_empty());
    }

    #[tokio::test]
    async fn ac3_a_farm_that_does_not_exist_is_forbidden_like_one_the_user_is_not_in() {
        let setup = setup();
        let request = RegisterCompanyLinkRequest {
            farm_company_id: Uuid::now_v7(),
            partner_id: setup.record.id(),
        };

        assert!(matches!(
            setup.usecase.handle(&owner(&setup), request).await,
            Err(UseCaseError::Forbidden(_))
        ));
    }

    #[tokio::test]
    async fn ac3_a_member_removed_from_the_farm_is_forbidden() {
        let mut sides = new_sides();
        let user_id = Uuid::now_v7();
        let member_id = sides
            .farm
            .add_member(user_id, Role::Restricted, Default::default())
            .unwrap()
            .id();
        sides.farm.remove_member(member_id).unwrap();
        sides.user_id = user_id;
        let record = partner(sides.merchant.id(), "Fazenda", "52998224725");
        let setup = setup_with(sides, record, FakeCompanyLinkRepository::default());

        assert!(matches!(
            setup.usecase.handle(&owner(&setup), request(&setup)).await,
            Err(UseCaseError::Forbidden(_))
        ));
    }

    #[tokio::test]
    async fn ac3_an_integration_key_or_the_system_is_forbidden() {
        let setup = setup();
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            setup.sides.merchant.id(),
            Default::default(),
        );
        let system = Actor::system(None, setup.sides.merchant.id());

        for actor in [key, system] {
            assert!(matches!(
                setup.usecase.handle(&actor, request(&setup)).await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
        assert!(setup.links.stored().is_empty());
    }

    #[tokio::test]
    async fn ac4_the_farm_side_must_be_a_farm() {
        let mut sides = new_sides();
        sides.farm = Company::new(
            "Outra Cerealista",
            Document::new("52998224725").unwrap(),
            CompanyKind::GrainMerchant,
            sides.user_id,
        )
        .unwrap();
        let record = partner(sides.merchant.id(), "Fazenda", "52998224725");
        let setup = setup_with(sides, record, FakeCompanyLinkRepository::default());

        assert_eq!(
            rule_code(setup.usecase.handle(&owner(&setup), request(&setup)).await),
            "invalid_company_kind"
        );
        assert!(setup.links.stored().is_empty());
    }

    #[tokio::test]
    async fn ac4_the_active_company_must_be_a_grain_merchant() {
        let mut sides = new_sides();
        sides.merchant = Company::new(
            "Fazenda Dois",
            Document::new("11222333000181").unwrap(),
            CompanyKind::Farm,
            sides.user_id,
        )
        .unwrap();
        let record = partner(sides.merchant.id(), "Fazenda", "52998224725");
        let setup = setup_with(sides, record, FakeCompanyLinkRepository::default());

        assert_eq!(
            rule_code(setup.usecase.handle(&owner(&setup), request(&setup)).await),
            "invalid_company_kind"
        );
    }

    #[tokio::test]
    async fn a_partner_not_in_the_grain_merchant_or_removed_is_not_found() {
        let sides = new_sides();
        let mut removed = partner(sides.merchant.id(), "Fazenda", "52998224725");
        removed.remove();
        let setup = setup_with(sides, removed, FakeCompanyLinkRepository::default());

        assert!(matches!(
            setup.usecase.handle(&owner(&setup), request(&setup)).await,
            Err(UseCaseError::NotFound("partner"))
        ));

        let sides = new_sides();
        let elsewhere = partner(sides.farm.id(), "Fazenda", "52998224725");
        let setup = setup_with(sides, elsewhere, FakeCompanyLinkRepository::default());

        assert!(matches!(
            setup.usecase.handle(&owner(&setup), request(&setup)).await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn ac5_a_second_link_between_the_same_farm_and_grain_merchant_is_a_conflict() {
        let setup = setup();
        setup
            .usecase
            .handle(&owner(&setup), request(&setup))
            .await
            .unwrap();

        assert_eq!(
            rule_code(setup.usecase.handle(&owner(&setup), request(&setup)).await),
            "company_link_exists"
        );
        assert_eq!(setup.links.stored().len(), 1);
    }

    #[tokio::test]
    async fn ac5_the_farm_links_to_another_grain_merchant_too() {
        let first = setup();
        first
            .usecase
            .handle(&owner(&first), request(&first))
            .await
            .unwrap();
        let existing = first.links.views();
        let mut sides = new_sides();
        sides.farm = first.sides.farm.clone();
        sides.user_id = first.sides.user_id;
        sides.merchant = Company::new(
            "Armazém D",
            Document::new("11444777000161").unwrap(),
            CompanyKind::GrainMerchant,
            sides.user_id,
        )
        .unwrap();
        let record = partner(sides.merchant.id(), "Fazenda", "52998224725");
        let second = setup_with(sides, record, FakeCompanyLinkRepository::with(existing));

        assert!(
            second
                .usecase
                .handle(&owner(&second), request(&second))
                .await
                .is_ok()
        );
        assert_eq!(second.links.stored().len(), 2);
    }
}
