use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, CONTENTION, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{
    IssueSources, document_too_long, fix_fields, not_found_template, template_archived,
    version_changed,
};
use crate::application::definition::values_json::document_values_json;
use crate::application::ports::clock::Clock;
use crate::application::ports::company_logo_source::ImageFile;
use crate::application::ports::document_issuer::{DocumentIssuer, IssuedPages};
use crate::application::ports::member_names::MemberNames;
use crate::application::ports::pdf_store::{PdfStore, pdf_key};
use crate::application::repositories::issued_form_repository::{
    IssuedForm, IssuedFormRepository, REQUEST_REPEATED,
};
use crate::application::usecases::image::draw::LoadedImages;
use crate::application::usecases::template::{ISSUE, guard, pages_error, render_busy};
use crate::enterprise::format::{brasilia_date, document_number};
use crate::enterprise::services::document_snapshot::search_text;
use crate::enterprise::services::render_tree_builder::{RenderValues, build_document_tree};
use crate::enterprise::value_objects::template_kind::TemplateKind;

const STORAGE_TIMEOUT: Duration = Duration::from_secs(10);
pub const REQUEST_USED: &str = "Este pedido de emissão já foi usado em outro documento.";

fn busy_on_contention(error: RepositoryError) -> UseCaseError {
    match error {
        RepositoryError::Conflict(what) if what == CONTENTION => render_busy(),
        other => other.into(),
    }
}

pub struct IssueDocumentRequest {
    pub request_id: Uuid,
    pub template_id: Uuid,
    pub template_version: i32,
    pub record_id: Option<Uuid>,
    pub free_values: Value,
}

#[derive(Debug)]
pub struct IssueDocumentResponse {
    pub data: IssuedForm,
    pub issued_by_name: Option<String>,
    pub replayed: bool,
}

pub struct IssueDocumentUseCase {
    sources: IssueSources,
    issued_forms: Arc<dyn IssuedFormRepository>,
    issuer: Arc<dyn DocumentIssuer>,
    pdfs: Arc<dyn PdfStore>,
    clock: Arc<dyn Clock>,
    members: Arc<dyn MemberNames>,
}

impl IssueDocumentUseCase {
    pub fn new(
        sources: IssueSources,
        issued_forms: Arc<dyn IssuedFormRepository>,
        issuer: Arc<dyn DocumentIssuer>,
        pdfs: Arc<dyn PdfStore>,
        clock: Arc<dyn Clock>,
        members: Arc<dyn MemberNames>,
    ) -> Self {
        Self {
            sources,
            issued_forms,
            issuer,
            pdfs,
            clock,
            members,
        }
    }

    async fn issuer_name(&self, form: &IssuedForm) -> Option<String> {
        match self.members.names(form.company_id, &[form.issued_by]).await {
            Ok(mut names) => names.remove(&form.issued_by),
            Err(_) => {
                tracing::warn!(
                    issued_form_id = %form.id,
                    company_id = %form.company_id,
                    "the issuer's name could not be read after the issue; answered without it"
                );
                None
            }
        }
    }

    async fn replay(
        &self,
        actor: &Actor,
        request: &IssueDocumentRequest,
    ) -> Result<Option<IssueDocumentResponse>, UseCaseError> {
        let Some(form) = self
            .issued_forms
            .find_by_request(actor.company_id(), request.request_id)
            .await?
        else {
            return Ok(None);
        };
        if Some(form.issued_by) != actor.user_id() || form.template_id != request.template_id {
            return Err(UseCaseError::Conflict {
                code: "conflict",
                message: REQUEST_USED.to_string(),
            });
        }
        let issued_by_name = self.issuer_name(&form).await;
        Ok(Some(IssueDocumentResponse {
            data: form,
            issued_by_name,
            replayed: true,
        }))
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: IssueDocumentRequest,
    ) -> Result<IssueDocumentResponse, UseCaseError> {
        guard(actor)?;
        actor.require(ISSUE)?;
        if let Some(replayed) = self.replay(actor, &request).await? {
            return Ok(replayed);
        }
        let prepared = self
            .sources
            .prepare(
                actor,
                request.template_id,
                request.template_version,
                request.record_id,
                &request.free_values,
            )
            .await?;
        if !prepared.free.required_missing.is_empty() {
            return Err(fix_fields(prepared.free.required_missing.clone()));
        }
        let fonts = self.sources.fonts.as_ref();
        let checked = prepared.values(brasilia_date(self.clock.now()), None, fonts)?;
        build_document_tree(
            &prepared.version.definition,
            RenderValues::Resolved(&checked),
        )
        .into_whole()
        .map_err(|_| document_too_long(None))?;

        let company_id = actor.company_id();
        let LoadedImages {
            pages: images,
            turn,
        } = self
            .sources
            .images
            .for_version(company_id, &prepared.version.definition, ImageFile::Print)
            .await?;
        let logo_sha256 = images.company_logo_sha256.clone();
        let permit = self
            .issuer
            .permit(company_id, turn)
            .await
            .map_err(|failure| pages_error(company_id, failure))?;
        let mut session = self
            .issued_forms
            .begin_issue(company_id, request.template_id)
            .await?;
        let locked = session
            .lock_template()
            .await
            .map_err(busy_on_contention)?
            .ok_or_else(not_found_template)?;
        if locked.archived {
            return Err(template_archived());
        }
        if locked.newest_published != Some(request.template_version) {
            return Err(version_changed());
        }
        let number = session.next_number().await.map_err(busy_on_contention)?;
        let issued_at = self.clock.now();
        let values = prepared.values(brasilia_date(issued_at), Some(number), fonts)?;
        let tree = build_document_tree(
            &prepared.version.definition,
            RenderValues::Resolved(&values),
        )
        .into_whole()
        .map_err(|_| document_too_long(None))?
        .with_images(images);
        let id = Uuid::now_v7();
        let number_text = document_number(Some(number));
        let rendered = self
            .issuer
            .render(permit, &tree, &number_text, id, issued_at)
            .await
            .map_err(|failure| pages_error(company_id, failure))?;
        drop(tree);
        let (pdf, page_count) = match rendered {
            IssuedPages::Pdf { pdf, page_count } => (pdf, page_count),
            IssuedPages::TooLong { page_count } => return Err(document_too_long(Some(page_count))),
        };
        let file_id = Uuid::now_v7();
        let stored = match tokio::time::timeout(
            STORAGE_TIMEOUT,
            self.pdfs.put(&pdf_key(company_id, file_id), pdf),
        )
        .await
        {
            Ok(Ok(stored)) => stored,
            _ => {
                tracing::warn!(%company_id, template_id = %request.template_id, "issued document not stored");
                return Err(render_busy());
            }
        };
        let data_source = prepared.version.definition.data_source;
        let form = IssuedForm {
            id,
            company_id,
            template_id: request.template_id,
            template_version: request.template_version,
            kind: TemplateKind::Document,
            data_source: Some(data_source),
            record_id: request.record_id,
            number,
            template_name: locked.name,
            field_values: document_values_json(&values),
            search_text: search_text(&prepared.record, &values),
            file_id,
            file_sha256: stored.sha256,
            file_size: stored.size,
            page_count: i32::try_from(page_count).unwrap_or(i32::MAX),
            logo_sha256,
            request_id: request.request_id,
            issued_by: actor.caller().require_user()?,
            issued_at,
        };
        let action = ActionPerformed::new(actor, "printable_forms.form.issue", "issued_form", id)
            .after(json!({
                "template_id": form.template_id,
                "template_version": form.template_version,
                "template_name": form.template_name,
                "number": form.number,
                "data_source": data_source.as_str(),
                "record_id": form.record_id,
            }))
            .personal_fields(["/template_name"])
            .subject_ids(prepared.subject_ids());
        match session.insert(&form, &action).await {
            Ok(()) => {
                let issued_by_name = self.issuer_name(&form).await;
                Ok(IssueDocumentResponse {
                    data: form,
                    issued_by_name,
                    replayed: false,
                })
            }
            Err(RepositoryError::Conflict(what)) if what == REQUEST_REPEATED => self
                .replay(actor, &request)
                .await?
                .ok_or_else(not_found_template),
            Err(error) => Err(busy_on_contention(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, TimeZone, Utc};
    use serde_json::json;
    use shared_kernel::Detailed;

    use super::*;
    use crate::application::ports::fakes::clock::FakeClock;
    use crate::application::ports::fakes::document_issuer::FakeDocumentIssuer;
    use crate::application::ports::fakes::member_names::FakeMemberNames;
    use crate::application::ports::fakes::pdf_store::FakePdfStore;
    use crate::application::usecases::image::draw::TEMPLATE_IMAGE_LOST;
    use crate::application::usecases::issue::testing::*;
    use crate::application::usecases::template::testing::{company, other_company};
    use crate::enterprise::services::fixtures::{ac_71, ac_72, joao, paragraph, t};
    use crate::enterprise::value_objects::designed_tree::DocumentTree;
    use crate::enterprise::value_objects::document_definition::{
        BodyBlock, DataSource, DocumentDefinition,
    };

    struct Harness {
        world: World,
        issuer: Arc<FakeDocumentIssuer>,
        pdfs: Arc<FakePdfStore>,
        usecase: IssueDocumentUseCase,
    }

    fn harness(issuer: FakeDocumentIssuer, pdfs: FakePdfStore, clock: FakeClock) -> Harness {
        harness_with_names(issuer, pdfs, clock, FakeMemberNames::default())
    }

    fn harness_with_names(
        issuer: FakeDocumentIssuer,
        pdfs: FakePdfStore,
        clock: FakeClock,
        names: FakeMemberNames,
    ) -> Harness {
        let world = World::new();
        let issuer = Arc::new(issuer);
        let pdfs = Arc::new(pdfs);
        let usecase = IssueDocumentUseCase::new(
            world.sources(),
            world.issued.clone(),
            issuer.clone(),
            pdfs.clone(),
            Arc::new(clock),
            Arc::new(names),
        );
        Harness {
            world,
            issuer,
            pdfs,
            usecase,
        }
    }

    fn default_harness() -> Harness {
        harness(
            FakeDocumentIssuer::with_pages(1),
            FakePdfStore::default(),
            FakeClock::at(noon()),
        )
    }

    fn ficha_values() -> Value {
        json!({
            "f_produtox": "Soja", "f_qtdsacas": "350.5", "f_precosca": 11850,
            "f_dataentr": "2026-12-22", "f_formapag": "À vista"
        })
    }

    fn request(
        template_id: Uuid,
        record_id: Option<Uuid>,
        free_values: Value,
    ) -> IssueDocumentRequest {
        IssueDocumentRequest {
            request_id: Uuid::now_v7(),
            template_id,
            template_version: 1,
            record_id,
            free_values,
        }
    }

    fn detailed(error: UseCaseError) -> Detailed {
        match error {
            UseCaseError::Detailed(detailed) => *detailed,
            other => panic!("expected detailed, got {other:?}"),
        }
    }

    fn maria() -> Option<Uuid> {
        Some(Uuid::from_u128(0x3A))
    }

    fn contract_004() -> Option<Uuid> {
        Some(Uuid::from_u128(4))
    }

    #[tokio::test]
    async fn answers_the_issuer_name_of_a_company_member() {
        let actor = issuing(&["partner:read"]);
        let harness = harness_with_names(
            FakeDocumentIssuer::with_pages(1),
            FakePdfStore::default(),
            FakeClock::at(noon()),
            FakeMemberNames::default().with(actor.company_id(), actor.user_id().unwrap(), "Ana"),
        );
        let id = harness.world.template("Ficha de Compra", ac_72(), false);

        let issued = harness
            .usecase
            .handle(&actor, request(id, maria(), ficha_values()))
            .await
            .unwrap();

        assert_eq!(issued.issued_by_name.as_deref(), Some("Ana"));
    }

    #[tokio::test]
    async fn a_failed_name_lookup_after_the_commit_answers_the_document_without_the_name() {
        let harness = harness_with_names(
            FakeDocumentIssuer::with_pages(1),
            FakePdfStore::default(),
            FakeClock::at(noon()),
            FakeMemberNames::failing(),
        );
        let id = harness.world.template("Ficha de Compra", ac_72(), false);

        let issued = harness
            .usecase
            .handle(
                &issuing(&["partner:read"]),
                request(id, maria(), ficha_values()),
            )
            .await
            .unwrap();

        assert_eq!(issued.issued_by_name, None);
        assert_eq!(issued.data.number, 1);
        assert_eq!(harness.world.issued.forms().len(), 1);
    }

    #[tokio::test]
    async fn issues_with_the_companys_images_and_refuses_another_companys_before_a_number() {
        for (owner, issued) in [(company(), true), (other_company(), false)] {
            let harness = default_harness();
            let id = harness.world.designed_template(owner).await;
            let answer = harness
                .usecase
                .handle(
                    &issuing(&["contract:read", "partner:read"]),
                    request(id, contract_004(), json!({})),
                )
                .await;
            if issued {
                let (tree, _) = harness.issuer.rendered().remove(0);
                let DocumentTree::Designed(tree) = tree else {
                    panic!("not designed");
                };
                assert_eq!(tree.images().files().len(), 2);
                assert_eq!(answer.unwrap().data.logo_sha256, None);
            } else {
                let refused = detailed(answer.unwrap_err());
                assert_eq!(refused.message, TEMPLATE_IMAGE_LOST);
                assert_eq!(harness.world.issued.counter(company(), id), None);
                assert!(harness.pdfs.keys().is_empty());
            }
        }
    }

    #[tokio::test]
    async fn issues_the_ac_72_ficha_de_compra_with_number_one() {
        let harness = default_harness();
        let id = harness.world.template("Ficha de Compra", ac_72(), false);
        let issued = harness
            .usecase
            .handle(
                &issuing(&["partner:read"]),
                request(id, maria(), ficha_values()),
            )
            .await
            .unwrap();
        assert!(!issued.replayed);
        let form = issued.data;
        assert_eq!(
            (form.number, form.template_name.as_str()),
            (1, "Ficha de Compra")
        );
        assert_eq!(form.data_source, Some(DataSource::Partner));
        assert_eq!(form.record_id, maria());
        assert_eq!(
            form.field_values["variables"]["document.number"]["text"],
            "Nº 0001"
        );
        assert_eq!(
            form.field_values["variables"]["partner.phone"]["text"],
            Value::Null
        );
        assert_eq!(
            form.field_values["free_fields"]["f_qtdsacas"]["text"],
            "350,5"
        );
        assert_eq!(form.file_sha256.len(), 32);
        assert_eq!(harness.pdfs.keys(), [pdf_key(company(), form.file_id)]);
        assert_eq!(harness.issuer.rendered()[0].1, "Nº 0001");
        assert_eq!(harness.world.issued.counter(company(), id), Some(1));
    }

    #[tokio::test]
    async fn the_issue_audit_names_the_printed_partner_and_the_broker_and_no_values() {
        let harness = default_harness();
        let id = harness
            .world
            .template("Contrato", ac_71(DataSource::PurchaseContract), false);
        harness
            .usecase
            .handle(
                &issuing(&["contract:read", "partner:read"]),
                request(id, contract_004(), json!({})),
            )
            .await
            .unwrap();
        let actions = harness.world.issued.actions();
        let envelope = serde_json::to_value(actions[0].envelope())
            .unwrap()
            .to_string();
        assert!(envelope.contains("printable_forms.form.issue"));
        assert!(envelope.contains(&joao().id.to_string()));
        assert!(envelope.contains(&Uuid::from_u128(0xB0).to_string()));
        assert!(!envelope.contains("529.982.247-25"));
        assert!(!envelope.contains("Rua das Palmeiras"));
    }

    #[tokio::test]
    async fn a_repeated_request_answers_the_first_document_without_a_new_number() {
        let harness = default_harness();
        let id = harness.world.template("Ficha", ac_72(), false);
        let first = request(id, maria(), ficha_values());
        let again = IssueDocumentRequest {
            request_id: first.request_id,
            ..request(id, maria(), ficha_values())
        };
        let other_template = harness.world.template("Outra", ac_72(), false);
        let elsewhere = IssueDocumentRequest {
            request_id: first.request_id,
            ..request(other_template, maria(), ficha_values())
        };
        let actor = issuing(&["partner:read"]);
        let issued = harness.usecase.handle(&actor, first).await.unwrap();
        let replayed = harness.usecase.handle(&actor, again).await.unwrap();
        assert!(replayed.replayed);
        assert_eq!(replayed.data.id, issued.data.id);
        assert_eq!(harness.world.issued.forms().len(), 1);
        let error = harness.usecase.handle(&actor, elsewhere).await.unwrap_err();
        assert!(matches!(
            error,
            UseCaseError::Conflict {
                code: "conflict",
                ..
            }
        ));
        let someone_else = IssueDocumentRequest {
            request_id: issued.data.request_id,
            ..request(id, maria(), ficha_values())
        };
        let colleague = Actor::user(
            Some(Uuid::now_v7()),
            Uuid::from_u128(0xA1),
            company(),
            true,
            Default::default(),
        );
        let error = harness
            .usecase
            .handle(&colleague, someone_else)
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            UseCaseError::Conflict {
                code: "conflict",
                ..
            }
        ));
    }

    #[tokio::test]
    async fn today_and_the_number_are_taken_after_the_counter_across_midnight() {
        let before_midnight = Utc.with_ymd_and_hms(2026, 12, 22, 2, 59, 59).unwrap();
        let after_midnight = Utc.with_ymd_and_hms(2026, 12, 22, 3, 0, 1).unwrap();
        let harness = harness(
            FakeDocumentIssuer::with_pages(1),
            FakePdfStore::default(),
            FakeClock::sequence(vec![before_midnight, after_midnight]),
        );
        let id = harness.world.template("Ficha", ac_72(), false);
        let form = harness
            .usecase
            .handle(
                &issuing(&["partner:read"]),
                request(id, maria(), ficha_values()),
            )
            .await
            .unwrap()
            .data;
        assert_eq!(form.issued_at, after_midnight);
        assert_eq!(form.field_values["today"], "2026-12-22");
        assert_eq!(
            form.field_values["variables"]["date.today"]["text"],
            "22/12/2026"
        );
        assert_eq!(
            brasilia_date(before_midnight),
            NaiveDate::from_ymd_opt(2026, 12, 21).unwrap()
        );
    }

    fn over_budget() -> DocumentDefinition {
        let mut body: Vec<BodyBlock> = vec![paragraph(vec![t("a")])];
        body.extend((0..10).map(|_| BodyBlock::PageBreak));
        DocumentDefinition {
            body,
            ..DocumentDefinition::empty()
        }
    }

    #[tokio::test]
    async fn past_the_tenth_page_break_it_is_too_long_without_a_compile_or_a_number() {
        let harness = default_harness();
        let id = harness.world.template("Longo", over_budget(), false);
        let error = detailed(
            harness
                .usecase
                .handle(&issuing(&[]), request(id, None, json!({})))
                .await
                .unwrap_err(),
        );
        assert_eq!((error.code, error.page_count), ("document_too_long", None));
        assert_eq!(
            error.message,
            crate::application::usecases::issue::DOCUMENT_TOO_LONG
        );
        assert!(harness.issuer.rendered().is_empty());
        assert_eq!(harness.world.issued.counter(company(), id), None);
    }

    #[tokio::test]
    async fn eleven_pages_are_too_long_with_the_count_and_no_number() {
        let harness = harness(
            FakeDocumentIssuer::with_pages(11),
            FakePdfStore::default(),
            FakeClock::at(noon()),
        );
        let id = harness.world.template("Ficha", ac_72(), false);
        let error = detailed(
            harness
                .usecase
                .handle(
                    &issuing(&["partner:read"]),
                    request(id, maria(), ficha_values()),
                )
                .await
                .unwrap_err(),
        );
        assert_eq!(
            (error.code, error.page_count),
            ("document_too_long", Some(11))
        );
        assert_eq!(harness.world.issued.counter(company(), id), None);
        assert!(harness.pdfs.keys().is_empty());
    }

    #[tokio::test]
    async fn without_partner_read_a_contract_printing_the_partner_is_refused_before_any_read() {
        let harness = default_harness();
        let id = harness
            .world
            .template("Contrato", ac_71(DataSource::PurchaseContract), false);
        let error = harness
            .usecase
            .handle(
                &issuing(&["contract:read"]),
                request(id, contract_004(), json!({})),
            )
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            UseCaseError::ForbiddenBecause { permission: "partner:read", ref message }
                if message == "Você não tem permissão para ver parceiros."
        ));
        assert_eq!(harness.world.prints.record_reads(), 0);
    }

    #[tokio::test]
    async fn a_removed_contract_is_unavailable_and_another_companys_is_not_found() {
        let harness = default_harness();
        let id = harness
            .world
            .template("Contrato", ac_71(DataSource::PurchaseContract), false);
        let actor = issuing(&["contract:read", "partner:read"]);
        let error = harness
            .usecase
            .handle(&actor, request(id, Some(Uuid::from_u128(99)), json!({})))
            .await
            .unwrap_err();
        assert!(matches!(error, UseCaseError::NotFound(_)));
        harness
            .world
            .prints
            .change_contract(company(), Uuid::from_u128(4), |contract| {
                contract.removed = true
            });
        let error = detailed(
            harness
                .usecase
                .handle(&actor, request(id, contract_004(), json!({})))
                .await
                .unwrap_err(),
        );
        assert_eq!(error.code, "record_unavailable");
        assert_eq!(harness.world.issued.counter(company(), id), None);
    }

    #[tokio::test]
    async fn a_required_free_field_left_empty_is_refused_with_no_number() {
        let harness = default_harness();
        let id = harness.world.template("Ficha", ac_72(), false);
        let mut values = ficha_values();
        values["f_produtox"] = Value::Null;
        let error = detailed(
            harness
                .usecase
                .handle(&issuing(&["partner:read"]), request(id, maria(), values))
                .await
                .unwrap_err(),
        );
        assert_eq!(error.message, "Corrija os campos marcados.");
        assert_eq!(error.details[0].message, "Preencha Produto.");
        assert_eq!(harness.world.issued.counter(company(), id), None);
    }

    #[tokio::test]
    async fn the_record_is_required_with_its_message() {
        let harness = default_harness();
        let id = harness.world.template("Ficha", ac_72(), false);
        let error = detailed(
            harness
                .usecase
                .handle(
                    &issuing(&["partner:read"]),
                    request(id, None, ficha_values()),
                )
                .await
                .unwrap_err(),
        );
        assert_eq!(error.details[0].message, "Escolha o produtor.");
    }

    #[tokio::test]
    async fn an_archived_template_or_a_stale_version_is_refused() {
        let harness = default_harness();
        let archived = harness.world.template("Velho", ac_72(), true);
        let error = detailed(
            harness
                .usecase
                .handle(
                    &issuing(&["partner:read"]),
                    request(archived, maria(), ficha_values()),
                )
                .await
                .unwrap_err(),
        );
        assert_eq!(error.code, "template_archived");
        let id = harness.world.template("Ficha", ac_72(), false);
        let stale = IssueDocumentRequest {
            template_version: 2,
            ..request(id, maria(), ficha_values())
        };
        let error = detailed(
            harness
                .usecase
                .handle(&issuing(&["partner:read"]), stale)
                .await
                .unwrap_err(),
        );
        assert_eq!(error.code, "template_version_changed");
    }

    #[tokio::test]
    async fn a_busy_engine_or_a_failed_store_answers_render_busy_with_no_number() {
        for harness in [
            harness(
                FakeDocumentIssuer::busy(),
                FakePdfStore::default(),
                FakeClock::at(noon()),
            ),
            harness(
                FakeDocumentIssuer::with_pages(1),
                FakePdfStore::failing(),
                FakeClock::at(noon()),
            ),
        ] {
            let id = harness.world.template("Ficha", ac_72(), false);
            let error = detailed(
                harness
                    .usecase
                    .handle(
                        &issuing(&["partner:read"]),
                        request(id, maria(), ficha_values()),
                    )
                    .await
                    .unwrap_err(),
            );
            assert_eq!(error.code, "render_busy");
            assert_eq!(harness.world.issued.counter(company(), id), None);
        }
    }

    #[tokio::test]
    async fn needs_issue_and_refuses_assistants_and_keys() {
        use crate::application::usecases::template::testing::{assistant, integration, manager};
        let harness = default_harness();
        let id = harness.world.template("Ficha", ac_72(), false);
        for actor in [manager(), assistant(), integration()] {
            let error = harness
                .usecase
                .handle(&actor, request(id, maria(), ficha_values()))
                .await
                .unwrap_err();
            assert!(matches!(error, UseCaseError::Forbidden(_)), "{error:?}");
        }
    }
}
