use bytes::Bytes;
use futures_util::StreamExt;
use image::ImageFormat;
use shared_kernel::storage::ByteStream;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::get_file::{GetPartnerAttachmentFileRequest, GetPartnerAttachmentFileUseCase};
use super::name_load::{NamePartnerAttachmentLoadRequest, NamePartnerAttachmentLoadUseCase};
use super::remove::{RemovePartnerAttachmentRequest, RemovePartnerAttachmentUseCase};
use super::send::{
    SendPartnerAttachmentRequest, SendPartnerAttachmentResponse, SendPartnerAttachmentUseCase,
};
use crate::application::ports::ticket_directory::TicketInfo;
use crate::application::usecases::contract_attachment::preview::tests::photo;
use crate::application::usecases::fixtures::Kit;
use crate::application::usecases::partner_contract::close::{
    ClosePartnerContractRequest, ClosePartnerContractUseCase,
};
use crate::application::usecases::partner_contract::fixtures::{key, link, ready, registered};
use crate::application::usecases::partner_contract::get::{
    GetPartnerContractRequest, GetPartnerContractUseCase,
};
use crate::application::usecases::partner_contract::remove::{
    RemovePartnerContractRequest, RemovePartnerContractUseCase,
};
use crate::enterprise::entities::partner_contract::PartnerContract;
use crate::enterprise::entities::partner_contract_attachment::PartnerContractAttachment;
use crate::enterprise::value_objects::ticket_direction::TicketDirection;

const PDF: &[u8] = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n1 0 obj << /Type /Catalog >> endobj\n";
const UPDATE: &str = "partner_contract:update";

fn pdf(marker: &str) -> Vec<u8> {
    let mut bytes = PDF.to_vec();
    bytes.extend_from_slice(marker.as_bytes());
    bytes
}

fn chunks(bytes: &[u8]) -> ByteStream {
    let chunks: Vec<Result<Bytes, UseCaseError>> = bytes
        .chunks(7)
        .map(|chunk| Ok(Bytes::copy_from_slice(chunk)))
        .collect();
    futures_util::stream::iter(chunks).boxed()
}

fn sender(kit: &Kit) -> SendPartnerAttachmentUseCase {
    SendPartnerAttachmentUseCase::new(
        kit.repositories.clone(),
        kit.ports.clone(),
        kit.storage.clone(),
    )
}

async fn send(
    kit: &Kit,
    actor: &Actor,
    contract_id: Uuid,
    bytes: &[u8],
) -> Result<SendPartnerAttachmentResponse, UseCaseError> {
    let usecase = sender(kit);
    let permit = usecase.authorize(actor, contract_id).await?;
    usecase
        .handle(
            actor,
            SendPartnerAttachmentRequest {
                permit,
                body: chunks(bytes),
            },
        )
        .await
}

async fn sent(kit: &Kit, contract: &PartnerContract, bytes: &[u8]) -> PartnerContractAttachment {
    send(kit, &kit.member(&[UPDATE]), contract.id(), bytes)
        .await
        .unwrap()
        .data
        .attachment
}

fn stored(kit: &Kit) -> Vec<PartnerContractAttachment> {
    kit.store.state().partner_contract_attachments.clone()
}

fn actions(kit: &Kit, name: &str) -> usize {
    kit.store
        .state()
        .actions
        .iter()
        .filter(|action| action.action == name)
        .count()
}

async fn remove(
    kit: &Kit,
    actor: &Actor,
    contract_id: Uuid,
    attachment_id: Uuid,
) -> Result<(), UseCaseError> {
    RemovePartnerAttachmentUseCase::new(kit.repositories.clone(), kit.storage.clone())
        .handle(
            actor,
            RemovePartnerAttachmentRequest {
                contract_id,
                attachment_id,
            },
        )
        .await
}

async fn name_load(
    kit: &Kit,
    actor: &Actor,
    contract_id: Uuid,
    attachment_id: Uuid,
    withdrawal_id: Option<Uuid>,
) -> Result<super::PartnerAttachmentView, UseCaseError> {
    NamePartnerAttachmentLoadUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            actor,
            NamePartnerAttachmentLoadRequest {
                contract_id,
                attachment_id,
                withdrawal_id,
            },
        )
        .await
}

#[tokio::test]
async fn a_pdf_is_stored_named_after_the_partner_contract_and_audited_for_readers_only() {
    let kit = ready();
    let contract = registered(&kit).await;
    let bytes = pdf("a");

    let response = send(&kit, &kit.member(&[UPDATE]), contract.id(), &bytes)
        .await
        .unwrap();

    assert!(response.created);
    let attachment = &response.data.attachment;
    assert_eq!(attachment.partner_contract_id(), contract.id());
    assert_eq!(attachment.withdrawal_id(), None);
    assert_eq!(
        response.data.file_name,
        format!(
            "contrato-socio-{}-1.pdf",
            contract.number().as_str().replace('/', "-")
        )
    );
    assert_eq!(kit.storage.keys(), [attachment.file().key()]);
    assert_eq!(kit.storage.object(&attachment.file().key()).unwrap(), bytes);
    let state = kit.store.state();
    let audit = state
        .actions
        .iter()
        .find(|action| action.action == "finance.partner_contract_attachment.create")
        .unwrap();
    assert_eq!(
        audit.read_permission.as_deref(),
        Some("partner_contract:read")
    );
    assert_eq!(audit.subject_ids.len(), 2);
    assert!(
        !audit
            .after
            .as_ref()
            .unwrap()
            .to_string()
            .contains("original")
    );
}

#[tokio::test]
async fn the_same_bytes_twice_answer_the_existing_attachment_and_store_nothing() {
    let kit = ready();
    let contract = registered(&kit).await;
    let first = sent(&kit, &contract, &pdf("same")).await;

    let again = send(&kit, &kit.member(&[UPDATE]), contract.id(), &pdf("same"))
        .await
        .unwrap();

    assert!(!again.created);
    assert_eq!(again.data.attachment.id(), first.id());
    assert_eq!(stored(&kit).len(), 1);
    assert_eq!(kit.storage.keys().len(), 1);
    assert_eq!(
        actions(&kit, "finance.partner_contract_attachment.create"),
        1
    );
}

#[tokio::test]
async fn a_photo_has_a_preview_and_a_pdf_has_none() {
    let kit = ready();
    let contract = registered(&kit).await;
    let jpeg = photo(1600, 1200, ImageFormat::Jpeg);
    let photo_attachment = sent(&kit, &contract, &jpeg).await;
    let pdf_attachment = sent(&kit, &contract, &pdf("p")).await;
    let get = GetPartnerAttachmentFileUseCase::new(kit.repositories.clone(), kit.storage.clone());
    let reader = kit.member(&["partner_contract:read"]);

    let preview = get
        .handle(
            &reader,
            GetPartnerAttachmentFileRequest {
                contract_id: contract.id(),
                attachment_id: photo_attachment.id(),
                preview: true,
            },
        )
        .await
        .unwrap();
    let none = get
        .handle(
            &reader,
            GetPartnerAttachmentFileRequest {
                contract_id: contract.id(),
                attachment_id: pdf_attachment.id(),
                preview: true,
            },
        )
        .await;

    assert!(preview.file_name.starts_with("contrato-socio-"));
    assert!(photo_attachment.file().preview_key().is_some());
    assert_eq!(kit.storage.keys().len(), 3);
    assert!(matches!(
        none.err().unwrap(),
        UseCaseError::NotFound("attachment")
    ));
}

#[tokio::test]
async fn the_eleventh_file_is_refused_and_a_closed_contract_still_takes_files() {
    let kit = ready();
    let contract = registered(&kit).await;
    ClosePartnerContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            ClosePartnerContractRequest {
                id: contract.id(),
                version: 0,
            },
        )
        .await
        .unwrap();
    for number in 0..10 {
        sent(&kit, &contract, &pdf(&number.to_string())).await;
    }

    let refused = send(&kit, &kit.member(&[UPDATE]), contract.id(), &pdf("11")).await;

    assert!(matches!(
        refused.err().unwrap(),
        UseCaseError::Domain(DomainError::Rule {
            code: "attachment_limit",
            ..
        })
    ));
    assert_eq!(stored(&kit).len(), 10);
}

#[tokio::test]
async fn bytes_that_are_not_a_pdf_or_a_photo_store_nothing() {
    let kit = ready();
    let contract = registered(&kit).await;

    let refused = send(
        &kit,
        &kit.member(&[UPDATE]),
        contract.id(),
        b"not a document at all, just text",
    )
    .await;

    assert!(matches!(
        refused.err().unwrap(),
        UseCaseError::Domain(DomainError::Invalid { field: "file", .. })
    ));
    assert!(kit.storage.keys().is_empty());
    assert!(stored(&kit).is_empty());
}

#[tokio::test]
async fn writes_need_a_member_with_update_and_views_need_read_never_an_assistant() {
    let kit = ready();
    let contract = registered(&kit).await;
    let attachment = sent(&kit, &contract, &pdf("w")).await;
    let reader = kit.member(&["partner_contract:read"]);
    let get = GetPartnerAttachmentFileUseCase::new(kit.repositories.clone(), kit.storage.clone());
    let request = || GetPartnerAttachmentFileRequest {
        contract_id: contract.id(),
        attachment_id: attachment.id(),
        preview: false,
    };

    let reader_send = send(&kit, &reader, contract.id(), &pdf("x")).await;
    let key_send = send(&kit, &key(&kit, &[UPDATE]), contract.id(), &pdf("y")).await;
    let assistant_send = send(
        &kit,
        &kit.owner().with_assistant_connection(Uuid::now_v7()),
        contract.id(),
        &pdf("z"),
    )
    .await;
    let updater_view = get.handle(&kit.member(&[UPDATE]), request()).await;
    let assistant_view = get
        .handle(
            &kit.owner().with_assistant_connection(Uuid::now_v7()),
            request(),
        )
        .await;
    let reader_remove = remove(&kit, &reader, contract.id(), attachment.id()).await;

    for refused in [reader_send.err(), key_send.err(), assistant_send.err()] {
        assert!(matches!(refused.unwrap(), UseCaseError::Forbidden(_)));
    }
    assert!(matches!(
        updater_view.err().unwrap(),
        UseCaseError::Forbidden(_)
    ));
    assert!(matches!(
        assistant_view.err().unwrap(),
        UseCaseError::Forbidden(_)
    ));
    assert!(matches!(
        reader_remove.err().unwrap(),
        UseCaseError::Forbidden(_)
    ));
    assert!(get.handle(&reader, request()).await.is_ok());
    assert_eq!(stored(&kit).len(), 1);
}

#[tokio::test]
async fn removing_marks_it_deletes_its_files_and_a_second_removal_is_not_found() {
    let kit = ready();
    let contract = registered(&kit).await;
    let attachment = sent(&kit, &contract, &pdf("r")).await;
    let member = kit.member(&[UPDATE]);

    remove(&kit, &member, contract.id(), attachment.id())
        .await
        .unwrap();
    let again = remove(&kit, &member, contract.id(), attachment.id()).await;

    assert!(kit.storage.keys().is_empty());
    assert!(stored(&kit)[0].is_removed());
    assert_eq!(
        actions(&kit, "finance.partner_contract_attachment.remove"),
        1
    );
    assert!(matches!(
        again.err().unwrap(),
        UseCaseError::NotFound("attachment")
    ));
    let get = GetPartnerAttachmentFileUseCase::new(kit.repositories.clone(), kit.storage.clone());
    let gone = get
        .handle(
            &kit.owner(),
            GetPartnerAttachmentFileRequest {
                contract_id: contract.id(),
                attachment_id: attachment.id(),
                preview: false,
            },
        )
        .await;
    assert!(matches!(
        gone.err().unwrap(),
        UseCaseError::NotFound("attachment")
    ));
}

#[tokio::test]
async fn an_attachment_of_another_contract_or_an_unknown_one_is_not_found() {
    let kit = ready();
    let (first, second) = (registered(&kit).await, registered(&kit).await);
    let attachment = sent(&kit, &first, &pdf("o")).await;
    let owner = kit.owner();

    let wrong_contract = remove(&kit, &owner, second.id(), attachment.id()).await;
    let unknown_contract = remove(&kit, &owner, Uuid::now_v7(), attachment.id()).await;

    assert!(matches!(
        wrong_contract.err().unwrap(),
        UseCaseError::NotFound("attachment")
    ));
    assert!(matches!(
        unknown_contract.err().unwrap(),
        UseCaseError::NotFound("attachment")
    ));
    assert!(!stored(&kit)[0].is_removed());
}

#[tokio::test]
async fn the_load_must_be_linked_to_this_contract_and_keeps_its_ticket_after_an_unlink() {
    let kit = ready();
    let (contract, other) = (registered(&kit).await, registered(&kit).await);
    let ticket_id = Uuid::now_v7();
    kit.tickets.set(
        kit.company_id,
        TicketInfo {
            id: ticket_id,
            scale_code: "T-0042".to_string(),
            direction: TicketDirection::Outbound,
            net_weight_kg: 30_000,
            carrier_id: None,
            second_weighing_at: chrono::Utc::now(),
        },
    );
    let load = crate::application::usecases::partner_contract::fixtures::withdrawal_with_ticket(
        &kit, ticket_id, 100,
    );
    let attachment = sent(&kit, &contract, &pdf("l")).await;
    let member = kit.member(&[UPDATE]);

    let unlinked = name_load(
        &kit,
        &member,
        contract.id(),
        attachment.id(),
        Some(load.id()),
    )
    .await;
    link(&kit, &load, &other);
    let linked_elsewhere = name_load(
        &kit,
        &member,
        contract.id(),
        attachment.id(),
        Some(load.id()),
    )
    .await;
    link(&kit, &load, &contract);
    let named = name_load(
        &kit,
        &member,
        contract.id(),
        attachment.id(),
        Some(load.id()),
    )
    .await
    .unwrap();
    let unknown = name_load(
        &kit,
        &member,
        contract.id(),
        attachment.id(),
        Some(Uuid::now_v7()),
    )
    .await;

    for refused in [unlinked.err().unwrap(), linked_elsewhere.err().unwrap()] {
        assert!(matches!(
            refused,
            UseCaseError::Domain(DomainError::Invalid {
                field: "withdrawal_id",
                ..
            })
        ));
    }
    assert!(matches!(
        unknown.err().unwrap(),
        UseCaseError::NotFound("withdrawal")
    ));
    assert_eq!(named.attachment.withdrawal_id(), Some(load.id()));
    assert_eq!(
        named.withdrawal_ticket_scale_code.as_deref(),
        Some("T-0042")
    );
    assert_eq!(named.withdrawal_linked, Some(true));
    assert_eq!(
        actions(&kit, "finance.partner_contract_attachment.update"),
        1
    );

    kit.store.seed(|state| {
        if let Some(slot) = state.withdrawals.iter_mut().find(|w| w.id() == load.id()) {
            slot.unlink();
        }
    });
    let contract_after =
        GetPartnerContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                GetPartnerContractRequest { id: contract.id() },
            )
            .await
            .unwrap();
    let view = &contract_after.data.attachments.as_ref().unwrap()[0];
    assert_eq!(view.withdrawal_ticket_scale_code.as_deref(), Some("T-0042"));
    assert_eq!(view.withdrawal_linked, Some(false));

    let cleared = name_load(&kit, &member, contract.id(), attachment.id(), None)
        .await
        .unwrap();
    assert_eq!(cleared.attachment.withdrawal_id(), None);
    assert_eq!(cleared.withdrawal_linked, None);
}

#[tokio::test]
async fn removing_the_contract_removes_its_attachments_and_their_files() {
    let kit = ready();
    let contract = registered(&kit).await;
    sent(&kit, &contract, &pdf("1")).await;
    sent(&kit, &contract, &photo(64, 48, ImageFormat::Png)).await;
    assert_eq!(kit.storage.keys().len(), 3);

    RemovePartnerContractUseCase::new(kit.repositories.clone())
        .with_files(kit.storage.clone())
        .handle(
            &kit.member(&[UPDATE]),
            RemovePartnerContractRequest {
                id: contract.id(),
                version: 0,
            },
        )
        .await
        .unwrap();

    assert!(
        stored(&kit)
            .iter()
            .all(PartnerContractAttachment::is_removed)
    );
    assert!(kit.storage.keys().is_empty());
    assert_eq!(
        actions(&kit, "finance.partner_contract_attachment.remove"),
        2
    );
}

#[tokio::test]
async fn a_pdf_above_20_mb_is_aborted_and_nothing_is_saved() {
    let kit = ready();
    let contract = registered(&kit).await;
    let mut big = pdf("big");
    big.resize(20 * 1024 * 1024 + 1, b' ');

    let result = send(&kit, &kit.member(&[UPDATE]), contract.id(), &big).await;

    assert!(matches!(
        result.err().unwrap(),
        UseCaseError::Domain(DomainError::Invalid { field: "file", .. })
    ));
    assert!(kit.storage.keys().is_empty());
    assert_eq!(kit.storage.aborted().len(), 1);
    assert!(stored(&kit).is_empty());
    assert_eq!(
        actions(&kit, "finance.partner_contract_attachment.create"),
        0
    );
}

#[tokio::test]
async fn the_limit_reached_meanwhile_deletes_the_stored_objects() {
    let kit = ready();
    let contract = registered(&kit).await;
    for number in 0..9 {
        sent(&kit, &contract, &pdf(&number.to_string())).await;
    }
    let usecase = sender(&kit);
    let actor = kit.member(&[UPDATE]);
    let permit = usecase.authorize(&actor, contract.id()).await.unwrap();
    sent(&kit, &contract, &pdf("tenth")).await;
    let keys = kit.storage.keys();

    let result = usecase
        .handle(
            &actor,
            SendPartnerAttachmentRequest {
                permit,
                body: chunks(&pdf("eleventh")),
            },
        )
        .await;

    assert!(matches!(
        result.err().unwrap(),
        UseCaseError::Domain(DomainError::Rule {
            code: "attachment_limit",
            ..
        })
    ));
    assert_eq!(kit.storage.keys(), keys);
    assert_eq!(stored(&kit).len(), 10);
    assert_eq!(
        actions(&kit, "finance.partner_contract_attachment.create"),
        10
    );
}

#[tokio::test]
async fn a_contract_removed_while_sending_deletes_the_stored_objects_and_answers_partner_contract_not_found()
 {
    let kit = ready();
    let contract = registered(&kit).await;
    let usecase = sender(&kit);
    let actor = kit.member(&[UPDATE]);
    let permit = usecase.authorize(&actor, contract.id()).await.unwrap();
    kit.store.seed(|state| {
        for stored in state.partner_contracts.iter_mut() {
            stored.remove(Uuid::now_v7());
        }
    });

    let result = usecase
        .handle(
            &actor,
            SendPartnerAttachmentRequest {
                permit,
                body: chunks(&pdf("late")),
            },
        )
        .await;

    assert!(matches!(
        result.err().unwrap(),
        UseCaseError::NotFound("partner_contract")
    ));
    assert!(kit.storage.keys().is_empty());
    assert!(stored(&kit).is_empty());
    assert_eq!(
        actions(&kit, "finance.partner_contract_attachment.create"),
        0
    );
}

#[tokio::test]
async fn a_failed_put_deletes_nothing_stored_and_saves_no_attachment() {
    let kit = ready();
    let contract = registered(&kit).await;
    kit.storage.fail_puts(true);

    let result = send(&kit, &kit.member(&[UPDATE]), contract.id(), &pdf("fail")).await;

    assert!(result.is_err());
    assert!(kit.storage.keys().is_empty());
    assert!(stored(&kit).is_empty());
    assert_eq!(
        actions(&kit, "finance.partner_contract_attachment.create"),
        0
    );
}
