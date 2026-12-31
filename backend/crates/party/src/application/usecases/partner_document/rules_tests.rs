use std::sync::Arc;

use shared_kernel::value_objects::{Document, PartnerType};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::DocumentInput;
use super::list::{ListPartnerDocumentsRequest, ListPartnerDocumentsUseCase};
use super::register::{RegisterPartnerDocumentRequest, RegisterPartnerDocumentUseCase};
use super::remove::{RemovePartnerDocumentRequest, RemovePartnerDocumentUseCase};
use super::testing::{Setup, address_fields, clerk, input, setup, stored};
use super::update::{UpdatePartnerDocumentRequest, UpdatePartnerDocumentUseCase};
use crate::application::ports::fakes::fiscal_note_directory::{FakeFiscalNoteDirectory, no_notes};
use crate::application::repositories::fakes::partner_document_repository::FakePartnerDocumentRepository;
use crate::application::repositories::fakes::partner_repository::FakePartnerRepository;
use crate::application::usecases::fixtures::{owner_of, partner};
use crate::enterprise::entities::partner_document::PartnerDocument;
use crate::enterprise::value_objects::partner::person_kind::PersonKind;
use crate::enterprise::value_objects::partner::unit_name::UnitName;

fn register(setup: &Setup, several_open: bool) -> RegisterPartnerDocumentUseCase {
    RegisterPartnerDocumentUseCase::new(
        setup.partners.clone(),
        setup.documents.clone(),
        several_open,
    )
}

fn update(setup: &Setup) -> UpdatePartnerDocumentUseCase {
    update_with(setup, &[])
}

fn update_with(setup: &Setup, being_sent: &[&str]) -> UpdatePartnerDocumentUseCase {
    UpdatePartnerDocumentUseCase::new(
        setup.partners.clone(),
        setup.documents.clone(),
        notes_to(setup, being_sent),
        true,
    )
}

fn remove(setup: &Setup) -> RemovePartnerDocumentUseCase {
    remove_with(setup, &[])
}

fn remove_with(setup: &Setup, being_sent: &[&str]) -> RemovePartnerDocumentUseCase {
    RemovePartnerDocumentUseCase::new(
        setup.partners.clone(),
        setup.documents.clone(),
        notes_to(setup, being_sent),
    )
}

fn notes_to(setup: &Setup, being_sent: &[&str]) -> Arc<FakeFiscalNoteDirectory> {
    Arc::new(FakeFiscalNoteDirectory(
        being_sent
            .iter()
            .map(|document| (setup.company.id(), Document::new(document).unwrap()))
            .collect(),
    ))
}

fn writer(setup: &Setup) -> Actor {
    clerk(&setup.company, &["partner:update"])
}

fn update_request(
    setup: &Setup,
    document: &PartnerDocument,
    input: DocumentInput,
) -> UpdatePartnerDocumentRequest {
    UpdatePartnerDocumentRequest {
        partner_id: setup.joao.id(),
        id: document.id(),
        version: document.version(),
        input,
    }
}

fn rule_code<T>(result: Result<T, UseCaseError>) -> &'static str {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
        Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
        Err(other) => panic!("expected a rule, got {other:?}"),
        Ok(_) => panic!("expected a refusal"),
    }
}

fn another_partner_holding(
    setup: &Setup,
    document: &str,
) -> (
    Arc<FakePartnerRepository>,
    Arc<FakePartnerDocumentRepository>,
) {
    let other = partner(setup.company.id(), "Outro", "52998224725");
    let held = stored(&other, document, None);
    (
        Arc::new(FakePartnerRepository::with(vec![setup.joao.clone(), other])),
        Arc::new(FakePartnerDocumentRepository::with(vec![held])),
    )
}

#[tokio::test]
async fn the_owner_registers_updates_and_removes_without_listing_permissions() {
    let setup = setup(|_| Vec::new());
    let owner = owner_of(&setup.company, Uuid::now_v7());

    let created = register(&setup, false)
        .handle(
            &owner,
            RegisterPartnerDocumentRequest {
                partner_id: setup.joao.id(),
                input: input("11444777000161", None),
            },
        )
        .await
        .unwrap()
        .data;
    let changed = update(&setup)
        .handle(
            &owner,
            update_request(&setup, &created, input("11444777000161", Some("123"))),
        )
        .await
        .unwrap()
        .data;
    remove(&setup)
        .handle(
            &owner,
            RemovePartnerDocumentRequest {
                partner_id: setup.joao.id(),
                id: changed.id(),
            },
        )
        .await
        .unwrap();

    assert_eq!(setup.documents.actions().len(), 3);
}

#[tokio::test]
async fn a_member_with_only_read_cannot_write_and_nothing_is_recorded() {
    let setup = setup(|joao| vec![stored(joao, "11444777000161", None)]);
    let reader = clerk(&setup.company, &["partner:read"]);
    let existing = setup.documents.all()[0].clone();

    let registered = register(&setup, true)
        .handle(
            &reader,
            RegisterPartnerDocumentRequest {
                partner_id: setup.joao.id(),
                input: input("11444777000242", None),
            },
        )
        .await;
    let updated = update(&setup)
        .handle(
            &reader,
            update_request(&setup, &existing, input("11444777000161", Some("1"))),
        )
        .await;
    let removed = remove(&setup)
        .handle(
            &reader,
            RemovePartnerDocumentRequest {
                partner_id: setup.joao.id(),
                id: existing.id(),
            },
        )
        .await;

    assert!(matches!(registered, Err(UseCaseError::Forbidden(_))));
    assert!(matches!(updated, Err(UseCaseError::Forbidden(_))));
    assert!(matches!(removed, Err(UseCaseError::Forbidden(_))));
    assert!(setup.documents.actions().is_empty());
    assert!(setup.documents.stored(existing.id()).unwrap().is_active());
}

#[tokio::test]
async fn a_member_with_only_update_cannot_list() {
    let setup = setup(|_| Vec::new());

    let result = ListPartnerDocumentsUseCase::new(setup.partners.clone(), setup.documents.clone())
        .handle(
            &writer(&setup),
            ListPartnerDocumentsRequest {
                partner_id: setup.joao.id(),
                include_removed: false,
            },
        )
        .await;

    assert!(matches!(result, Err(UseCaseError::Forbidden(_))));
}

#[tokio::test]
async fn updating_through_another_partners_path_is_not_found_and_changes_nothing() {
    let setup = setup(|_| Vec::new());
    let other = partner(setup.company.id(), "Outro", "52998224725");
    let foreign = stored(&other, "52998224725", None);
    let partners = Arc::new(FakePartnerRepository::with(vec![setup.joao.clone(), other]));
    let documents = Arc::new(FakePartnerDocumentRepository::with(vec![foreign.clone()]));

    let result = UpdatePartnerDocumentUseCase::new(partners, documents.clone(), no_notes(), true)
        .handle(
            &writer(&setup),
            UpdatePartnerDocumentRequest {
                partner_id: setup.joao.id(),
                id: foreign.id(),
                version: foreign.version(),
                input: input("52998224725", Some("123")),
            },
        )
        .await;

    assert!(matches!(
        result,
        Err(UseCaseError::NotFound("partner_document"))
    ));
    assert_eq!(documents.stored(foreign.id()), Some(foreign));
    assert!(documents.actions().is_empty());
}

#[tokio::test]
async fn removing_through_another_partners_path_is_not_found_and_changes_nothing() {
    let setup = setup(|_| Vec::new());
    let other = partner(setup.company.id(), "Outro", "52998224725");
    let foreign = stored(&other, "52998224725", None);
    let partners = Arc::new(FakePartnerRepository::with(vec![setup.joao.clone(), other]));
    let documents = Arc::new(FakePartnerDocumentRepository::with(vec![foreign.clone()]));

    let result = RemovePartnerDocumentUseCase::new(partners, documents.clone(), no_notes())
        .handle(
            &writer(&setup),
            RemovePartnerDocumentRequest {
                partner_id: setup.joao.id(),
                id: foreign.id(),
            },
        )
        .await;

    assert!(matches!(
        result,
        Err(UseCaseError::NotFound("partner_document"))
    ));
    assert!(documents.stored(foreign.id()).unwrap().is_active());
    assert!(documents.actions().is_empty());
}

#[tokio::test]
async fn removing_an_unknown_document_is_not_found() {
    let setup = setup(|_| Vec::new());

    let result = remove(&setup)
        .handle(
            &writer(&setup),
            RemovePartnerDocumentRequest {
                partner_id: setup.joao.id(),
                id: Uuid::now_v7(),
            },
        )
        .await;

    assert!(matches!(
        result,
        Err(UseCaseError::NotFound("partner_document"))
    ));
}

#[tokio::test]
async fn updating_a_partner_of_another_company_is_not_found() {
    let setup = setup(|joao| vec![stored(joao, "11444777000161", None)]);
    let existing = setup.documents.all()[0].clone();
    let outsider = clerk(
        &crate::application::usecases::fixtures::company_owned_by(Uuid::now_v7()),
        &["partner:update"],
    );

    let result = update(&setup)
        .handle(
            &outsider,
            update_request(&setup, &existing, input("11444777000161", Some("1"))),
        )
        .await;

    assert!(matches!(result, Err(UseCaseError::NotFound("partner"))));
    assert_eq!(setup.documents.stored(existing.id()), Some(existing));
}

#[tokio::test]
async fn the_update_records_before_and_after_with_the_partner_as_subject_and_personal_fields() {
    let setup = setup(|joao| vec![stored(joao, "11444777000161", Some("123"))]);
    let existing = setup.documents.all()[0].clone();
    let mut changed = input("11444777000161", Some("456"));
    changed.unit_name = Some("Filial".to_string());
    changed.address = Some(address_fields("Bauru"));

    update(&setup)
        .handle(&writer(&setup), update_request(&setup, &existing, changed))
        .await
        .unwrap();

    let action = &setup.documents.actions()[0];
    let value = serde_json::to_value(action).unwrap();
    assert_eq!(value["action"], "party.partner_document.update");
    assert_eq!(value["entity"], "partner_document");
    assert_eq!(value["entity_id"], existing.id().to_string());
    assert_eq!(value["subject_ids"], serde_json::json!([setup.joao.id()]));
    assert_eq!(value["before"]["state_registration"], "123");
    assert_eq!(value["before"]["unit_name"], serde_json::Value::Null);
    assert_eq!(value["after"]["state_registration"], "456");
    assert_eq!(value["after"]["unit_name"], "Filial");
    assert_eq!(value["after"]["partner"]["state_registration"], "456");
    assert_eq!(value["after"]["partner"]["address"]["city"], "Bauru");
    for field in ["/unit_name", "/state_registration", "/partner/name"] {
        assert!(
            value["personal_fields"]
                .as_array()
                .unwrap()
                .iter()
                .any(|listed| listed == field),
            "{field}"
        );
    }
}

#[tokio::test]
async fn the_remove_records_the_partner_as_subject_and_the_personal_fields() {
    let setup = setup(|joao| vec![stored(joao, "11444777000161", None)]);
    let existing = setup.documents.all()[0].clone();

    remove(&setup)
        .handle(
            &writer(&setup),
            RemovePartnerDocumentRequest {
                partner_id: setup.joao.id(),
                id: existing.id(),
            },
        )
        .await
        .unwrap();

    let value = serde_json::to_value(&setup.documents.actions()[0]).unwrap();
    assert_eq!(value["subject_ids"], serde_json::json!([setup.joao.id()]));
    assert_eq!(value["before"]["document"], "11444777000161");
    assert!(
        value["personal_fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|listed| listed == "/partner/document")
    );
}

#[tokio::test]
async fn a_second_cnpj_of_the_same_root_clears_the_partner_document_and_ie_keeping_kind_and_address()
 {
    let setup = setup(|_| Vec::new());
    let mut first = input("11444777000161", Some("123"));
    first.address = Some(address_fields("Bauru"));
    register(&setup, true)
        .handle(
            &writer(&setup),
            RegisterPartnerDocumentRequest {
                partner_id: setup.joao.id(),
                input: first,
            },
        )
        .await
        .unwrap();

    let partners = setup.documents.mirrored()[0].clone();
    assert_eq!(partners.document().unwrap().as_str(), "11444777000161");
    let reloaded = FakePartnerRepository::with(vec![partners]);
    let usecase =
        RegisterPartnerDocumentUseCase::new(Arc::new(reloaded), setup.documents.clone(), true);

    usecase
        .handle(
            &writer(&setup),
            RegisterPartnerDocumentRequest {
                partner_id: setup.joao.id(),
                input: input("11444777000242", None),
            },
        )
        .await
        .unwrap();

    let mirrored = setup.documents.mirrored().pop().unwrap();
    assert_eq!(mirrored.document(), None);
    assert_eq!(mirrored.state_registration(), None);
    assert_eq!(mirrored.person_kind(), PersonKind::Company);
    assert_eq!(mirrored.address().unwrap().city(), "Bauru");
}

#[tokio::test]
async fn removing_one_of_two_cnpjs_mirrors_the_remaining_one_with_its_ie_and_address() {
    let mut keep = None;
    let setup = setup(|joao| {
        let mut documents = vec![
            stored(joao, "11444777000161", Some("111")),
            stored(joao, "11444777000242", Some("222")),
        ];
        keep = Some(documents[1].clone());
        documents.truncate(2);
        documents
    });
    let keep = keep.unwrap();
    let drop_id = setup
        .documents
        .all()
        .iter()
        .find(|document| document.id() != keep.id())
        .unwrap()
        .id();

    remove(&setup)
        .handle(
            &writer(&setup),
            RemovePartnerDocumentRequest {
                partner_id: setup.joao.id(),
                id: drop_id,
            },
        )
        .await
        .unwrap();

    let mirrored = setup.documents.mirrored().pop().unwrap();
    assert_eq!(mirrored.document(), Some(keep.document()));
    assert_eq!(mirrored.state_registration().unwrap().as_str(), "222");
    assert_eq!(mirrored.person_kind(), PersonKind::Company);
}

#[tokio::test]
async fn updating_one_of_several_cpf_documents_mirrors_the_cpf_without_ie() {
    let setup = setup(|joao| {
        vec![
            stored(joao, "52998224725", Some("111")),
            stored(joao, "52998224725", Some("222")),
        ]
    });
    let second = setup
        .documents
        .all()
        .into_iter()
        .find(|document| document.state_registration().unwrap().as_str() == "222")
        .unwrap();

    update(&setup)
        .handle(
            &writer(&setup),
            update_request(&setup, &second, input("52998224725", Some("333"))),
        )
        .await
        .unwrap();

    let mirrored = setup.documents.mirrored().pop().unwrap();
    assert_eq!(mirrored.document().unwrap().as_str(), "52998224725");
    assert_eq!(mirrored.state_registration(), None);
    assert_eq!(mirrored.person_kind(), PersonKind::Individual);
}

#[tokio::test]
async fn a_document_of_another_root_is_refused_on_update_among_several_documents() {
    let setup = setup(|joao| {
        vec![
            stored(joao, "11444777000161", None),
            stored(joao, "11444777000242", None),
        ]
    });
    let first = setup.documents.all()[0].clone();

    let result = update(&setup)
        .handle(
            &writer(&setup),
            update_request(&setup, &first, input("11222333000181", None)),
        )
        .await;

    assert_eq!(rule_code(result), "document_root_mismatch");
    assert_eq!(setup.documents.stored(first.id()), Some(first));
    assert!(setup.documents.actions().is_empty());
}

#[tokio::test]
async fn updating_a_cnpj_to_the_one_already_on_the_partner_is_document_taken() {
    let setup = setup(|joao| {
        vec![
            stored(joao, "11444777000161", None),
            stored(joao, "11444777000242", None),
        ]
    });
    let first = setup.documents.all()[0].clone();
    let other = setup
        .documents
        .all()
        .into_iter()
        .find(|document| document.id() != first.id())
        .unwrap();

    let result = update(&setup)
        .handle(
            &writer(&setup),
            update_request(&setup, &first, input(other.document().as_str(), None)),
        )
        .await;

    assert_eq!(rule_code(result), "document_taken");
    assert!(setup.documents.actions().is_empty());
}

#[tokio::test]
async fn a_partner_with_a_cpf_keeps_a_single_document_when_several_are_open() {
    let setup = setup(|joao| vec![stored(joao, "52998224725", Some("111"))]);

    let result = register(&setup, true)
        .handle(
            &writer(&setup),
            RegisterPartnerDocumentRequest {
                partner_id: setup.joao.id(),
                input: input("52998224725", Some("222")),
            },
        )
        .await;

    assert_eq!(rule_code(result), "partner_documents_not_open");
    assert!(setup.documents.actions().is_empty());
}

#[tokio::test]
async fn a_carrier_takes_its_first_cnpj_and_no_second_one() {
    let setup = setup(|_| Vec::new());
    let mut carrier = setup.joao.clone();
    carrier
        .change_types(vec![PartnerType::Customer, PartnerType::Carrier])
        .unwrap();
    let partners = Arc::new(FakePartnerRepository::with(vec![carrier]));
    let register = async |document: &str, several_open: bool| {
        RegisterPartnerDocumentUseCase::new(partners.clone(), setup.documents.clone(), several_open)
            .handle(
                &writer(&setup),
                RegisterPartnerDocumentRequest {
                    partner_id: setup.joao.id(),
                    input: input(document, None),
                },
            )
            .await
    };

    register("11444777000161", true).await.unwrap();
    let second = register("11444777000242", true).await;
    let while_closed = register("11444777000242", false).await;

    match second {
        Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
            assert_eq!(code, "carrier_single_document");
            assert_eq!(
                message,
                "Uma transportadora tem um CNPJ só. Cadastre a outra unidade separada."
            );
        }
        other => panic!("expected the refusal, got {:?}", other.err()),
    }
    assert_eq!(rule_code(while_closed), "partner_documents_not_open");
    assert_eq!(setup.documents.all().len(), 1);
}

#[tokio::test]
async fn among_several_the_cnpj_of_a_note_being_sent_neither_changes_nor_leaves() {
    for unit_name in [None, Some("Filial Sul")] {
        let setup = setup(|joao| {
            let mut sent = stored(joao, "11444777000161", None);
            let mut fields = sent.fields().clone();
            fields.unit_name = unit_name.and_then(|name| UnitName::new(name).unwrap());
            sent.change(fields);
            vec![sent, stored(joao, "11444777000242", None)]
        });
        let [sent, other] = <[PartnerDocument; 2]>::try_from(setup.documents.all()).unwrap();
        let update = update_with(&setup, &["11444777000161"]);
        let remove = remove_with(&setup, &["11444777000161"]);
        let removal_of = |document: &PartnerDocument| RemovePartnerDocumentRequest {
            partner_id: setup.joao.id(),
            id: document.id(),
        };

        let changed = update
            .handle(
                &writer(&setup),
                update_request(&setup, &sent, input("11444777000323", None)),
            )
            .await;
        let removed = remove.handle(&writer(&setup), removal_of(&sent)).await;

        for refused in [changed.map(|_| ()), removed] {
            match refused {
                Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                    assert_eq!(code, "document_in_use");
                    assert_eq!(
                        message,
                        "Este CNPJ está em uma nota que ainda está sendo enviada."
                    );
                }
                other => panic!("expected the refusal, got {other:?}"),
            }
        }
        assert!(setup.documents.actions().is_empty());

        update
            .handle(
                &writer(&setup),
                update_request(&setup, &sent, input("11444777000161", Some("123"))),
            )
            .await
            .unwrap();
        remove
            .handle(&writer(&setup), removal_of(&other))
            .await
            .unwrap();
        assert_eq!(setup.documents.actions().len(), 2);
    }
}

#[tokio::test]
async fn a_corrected_cnpj_stays_among_the_removed_ones() {
    for (second, several_open) in [
        (None, true),
        (Some("11444777000242"), true),
        (Some("11444777000242"), false),
    ] {
        let setup = setup(|joao| {
            [Some("11444777000161"), second]
                .into_iter()
                .flatten()
                .map(|number| stored(joao, number, Some("123")))
                .collect()
        });
        let before = setup.documents.all();
        let change = async |document: &PartnerDocument, changed| {
            UpdatePartnerDocumentUseCase::new(
                setup.partners.clone(),
                setup.documents.clone(),
                no_notes(),
                several_open,
            )
            .handle(&writer(&setup), update_request(&setup, document, changed))
            .await
            .unwrap()
            .data
        };

        let corrected = change(&before[0], input("11444777000323", Some("456"))).await;
        change(&corrected, input("11444777000323", Some("789"))).await;

        let after = setup.documents.all();
        assert_eq!(after.len(), before.len() + 1);
        assert_eq!(corrected.id(), before[0].id());
        let kept = &after[before.len()];
        assert_ne!(kept.id(), corrected.id());
        assert!(!kept.is_active());
        assert_eq!(kept.fields(), before[0].fields());
        assert_eq!(kept.created_at(), corrected.created_at());
    }
}

#[tokio::test]
async fn nothing_stays_of_a_corrected_cpf_nor_of_the_only_cnpj_before_several_are_open() {
    for (wrong, right, several_open) in [
        ("52998224725", "11144477735", true),
        ("11444777000161", "11444777000242", false),
    ] {
        let setup = setup(|joao| vec![stored(joao, wrong, None)]);
        let only = setup.documents.all().remove(0);

        UpdatePartnerDocumentUseCase::new(
            setup.partners.clone(),
            setup.documents.clone(),
            no_notes(),
            several_open,
        )
        .handle(
            &writer(&setup),
            update_request(&setup, &only, input(right, None)),
        )
        .await
        .unwrap();

        assert_eq!(setup.documents.all().len(), 1);
    }
}

#[tokio::test]
async fn the_only_cnpj_changes_and_leaves_while_its_note_is_being_sent() {
    let setup = setup(|joao| vec![stored(joao, "11444777000161", None)]);
    let being_sent = ["11444777000161", "11444777000242"];
    let only = setup.documents.all().remove(0);

    update_with(&setup, &being_sent)
        .handle(
            &writer(&setup),
            update_request(&setup, &only, input("11444777000242", None)),
        )
        .await
        .unwrap();
    remove_with(&setup, &being_sent)
        .handle(
            &writer(&setup),
            RemovePartnerDocumentRequest {
                partner_id: setup.joao.id(),
                id: only.id(),
            },
        )
        .await
        .unwrap();

    assert_eq!(setup.documents.actions().len(), 2);
}

#[tokio::test]
async fn an_update_to_a_document_another_partner_holds_changes_nothing() {
    let setup = setup(|joao| vec![stored(joao, "11444777000161", None)]);
    let existing = setup.documents.all()[0].clone();
    let (partners, other_documents) = another_partner_holding(&setup, "11222333000181");
    let documents = Arc::new(FakePartnerDocumentRepository::with(
        [setup.documents.all(), other_documents.all()].concat(),
    ));

    let result = UpdatePartnerDocumentUseCase::new(partners, documents.clone(), no_notes(), true)
        .handle(
            &writer(&setup),
            update_request(&setup, &existing, input("11222333000181", None)),
        )
        .await;

    assert_eq!(rule_code(result), "document_taken");
    assert_eq!(documents.stored(existing.id()), Some(existing));
    assert!(documents.actions().is_empty());
}

#[tokio::test]
async fn a_cnpj_held_only_by_the_single_document_of_another_partner_is_taken() {
    let setup = setup(|_| Vec::new());
    let holder = partner(setup.company.id(), "Outro", "11222333000181");
    let documents = Arc::new(FakePartnerDocumentRepository::with(vec![stored(
        &holder,
        "11222333000181",
        None,
    )]));
    let partners = Arc::new(FakePartnerRepository::with(vec![
        setup.joao.clone(),
        holder,
    ]));

    let result = RegisterPartnerDocumentUseCase::new(partners, documents, false)
        .handle(
            &writer(&setup),
            RegisterPartnerDocumentRequest {
                partner_id: setup.joao.id(),
                input: input("11222333000181", None),
            },
        )
        .await;

    assert_eq!(rule_code(result), "document_taken");
}

#[tokio::test]
async fn the_same_document_is_free_when_the_other_partner_belongs_to_another_company() {
    let setup = setup(|_| Vec::new());
    let foreign = partner(Uuid::now_v7(), "Fora", "11222333000181");
    let partners = Arc::new(FakePartnerRepository::with(vec![
        setup.joao.clone(),
        foreign,
    ]));

    RegisterPartnerDocumentUseCase::new(partners, setup.documents.clone(), false)
        .handle(
            &writer(&setup),
            RegisterPartnerDocumentRequest {
                partner_id: setup.joao.id(),
                input: input("11222333000181", None),
            },
        )
        .await
        .unwrap();

    assert_eq!(setup.documents.all().len(), 1);
}

#[tokio::test]
async fn the_unit_name_of_201_characters_and_an_invisible_one_are_refused() {
    let setup = setup(|_| Vec::new());
    for unit_name in ["a".repeat(201), "Filial\u{200b}".to_string()] {
        let mut bad = input("11444777000161", None);
        bad.unit_name = Some(unit_name);

        let result = register(&setup, false)
            .handle(
                &writer(&setup),
                RegisterPartnerDocumentRequest {
                    partner_id: setup.joao.id(),
                    input: bad,
                },
            )
            .await;

        assert_eq!(rule_code(result), "unit_name");
    }
    assert!(setup.documents.all().is_empty());
}
