use bytes::Bytes;
use futures_util::StreamExt;
use image::ImageFormat;
use shared_kernel::storage::ByteStream;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::get_file::{GetContractAttachmentFileRequest, GetContractAttachmentFileUseCase};
use super::remove::{RemoveContractAttachmentRequest, RemoveContractAttachmentUseCase};
use super::send::{
    FileNameCell, SendContractAttachmentRequest, SendContractAttachmentResponse,
    SendContractAttachmentUseCase,
};
use super::test_photo::photo;
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::contract::get::{GetContractRequest, GetContractUseCase};
use crate::application::usecases::contract::list::{ListContractsRequest, ListContractsUseCase};
use crate::application::usecases::contract::remove::{
    RemoveContractRequest, RemoveContractUseCase,
};
use crate::application::usecases::fixtures::{Kit, inbox};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::contract_attachment::ContractAttachment;
use crate::enterprise::value_objects::contract_attachment_kind::ContractAttachmentKind;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;

const PDF: &[u8] = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n1 0 obj << /Type /Catalog >> endobj\n";

fn pdf(marker: &str) -> Vec<u8> {
    let mut bytes = PDF.to_vec();
    bytes.extend_from_slice(marker.as_bytes());
    bytes
}

fn contract(kit: &Kit) -> Contract {
    kit.contract(
        ContractKind::Purchase,
        500,
        Pricing::Fixed(6_000),
        PaymentModality::OnDelivery,
        None,
        None,
    )
}

fn chunks(bytes: &[u8]) -> ByteStream {
    let chunks: Vec<Result<Bytes, UseCaseError>> = bytes
        .chunks(7)
        .map(|chunk| Ok(Bytes::copy_from_slice(chunk)))
        .collect();
    futures_util::stream::iter(chunks).boxed()
}

fn sender(kit: &Kit) -> SendContractAttachmentUseCase {
    SendContractAttachmentUseCase::new(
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
) -> Result<SendContractAttachmentResponse, UseCaseError> {
    let usecase = sender(kit);
    let permit = usecase.authorize(actor, contract_id).await?;
    usecase
        .handle(
            actor,
            SendContractAttachmentRequest {
                permit,
                original_name: Default::default(),
                body: chunks(bytes),
            },
        )
        .await
}

async fn sent(kit: &Kit, actor: &Actor, contract_id: Uuid, bytes: &[u8]) -> ContractAttachment {
    send(kit, actor, contract_id, bytes)
        .await
        .unwrap()
        .data
        .attachment
}

fn stored(kit: &Kit) -> Vec<ContractAttachment> {
    kit.store.state().contract_attachments.clone()
}

fn invalid_file(result: Result<SendContractAttachmentResponse, UseCaseError>) -> String {
    match result {
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "file",
            message,
        })) => message,
        Err(other) => panic!("expected an invalid file, got {other:?}"),
        Ok(_) => panic!("expected an invalid file, got the attachment"),
    }
}

async fn remove(
    kit: &Kit,
    actor: &Actor,
    contract_id: Uuid,
    attachment_id: Uuid,
) -> Result<(), UseCaseError> {
    RemoveContractAttachmentUseCase::new(kit.repositories.clone(), kit.storage.clone())
        .handle(
            actor,
            RemoveContractAttachmentRequest {
                contract_id,
                attachment_id,
            },
        )
        .await
}

fn change(kit: &Kit, contract_id: Uuid, change: fn(&mut Contract)) {
    kit.store.seed(|state| {
        let stored = state
            .contracts
            .iter_mut()
            .find(|stored| stored.id() == contract_id);
        change(stored.unwrap());
    });
}

fn is_for_the_owner(result: &Result<(), UseCaseError>) -> bool {
    matches!(
        result,
        Err(UseCaseError::ForbiddenBecause { permission: "owner", message })
            if message == "Este contrato está encerrado. Só o dono pode remover a via assinada, pela tela do contrato."
    )
}

async fn file(
    kit: &Kit,
    actor: &Actor,
    contract_id: Uuid,
    attachment_id: Uuid,
    preview: bool,
) -> Result<(ContractAttachment, String, Vec<u8>), UseCaseError> {
    let response =
        GetContractAttachmentFileUseCase::new(kit.repositories.clone(), kit.storage.clone())
            .handle(
                actor,
                GetContractAttachmentFileRequest {
                    contract_id,
                    attachment_id,
                    preview,
                },
            )
            .await?;
    let bytes: Vec<Bytes> = response
        .file
        .body
        .collect::<Vec<_>>()
        .await
        .into_iter()
        .collect::<Result<_, _>>()
        .unwrap();
    Ok((response.data, response.file_name, bytes.concat()))
}

#[tokio::test]
async fn a_member_with_contract_update_attaches_a_pdf_streamed_without_a_preview() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let actor = kit.member(&["contract:update"]);
    let bytes = pdf("one");
    kit.members
        .set(kit.company_id, actor.user_id().unwrap(), "Ana");

    let response = send(&kit, &actor, contract.id(), &bytes).await.unwrap();

    assert!(response.created);
    let attachment = response.data.attachment;
    assert_eq!(attachment.kind(), ContractAttachmentKind::Document);
    assert_eq!(attachment.content_type(), "application/pdf");
    assert_eq!(attachment.size_bytes(), bytes.len() as i64);
    use sha2::Digest;
    assert_eq!(
        attachment.sha256(),
        hex::encode(sha2::Sha256::digest(&bytes))
    );
    assert_eq!(
        attachment.key(),
        format!("finance/{}/{}", kit.company_id, attachment.id())
    );
    assert_eq!(kit.storage.keys(), [attachment.key()]);
    assert_eq!(kit.storage.object(&attachment.key()).unwrap(), bytes);
    assert!(response.data.file_name.ends_with("-1.pdf"));
    assert_eq!(
        response
            .data
            .names
            .get(&attachment.uploaded_by())
            .map(String::as_str),
        Some("Ana")
    );
    let actions = kit.store.actions();
    let action = actions.last().unwrap();
    assert_eq!(action.action, "finance.contract_attachment.create");
    let after = action.after.as_ref().unwrap();
    assert_eq!(after["sha256"], attachment.sha256());
    assert_eq!(after["kind"], "document");
    assert_eq!(after["contract_id"], contract.id().to_string());
    assert_eq!(after["file_name"], response.data.file_name.as_str());
    assert!(!after.to_string().contains(&attachment.key()));
    assert_eq!(action.personal_fields, ["/original_name"]);
    assert_eq!(action.subject_ids, [contract.partner_id()]);
}

#[tokio::test]
async fn a_photo_is_stored_with_its_preview() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let jpeg = photo(1600, 1200, ImageFormat::Jpeg);

    let attachment = sent(&kit, &kit.owner(), contract.id(), &jpeg).await;

    assert_eq!(attachment.kind(), ContractAttachmentKind::Photo);
    let preview = kit
        .storage
        .object(&attachment.preview_key().unwrap())
        .unwrap();
    assert_eq!(image::load_from_memory(&preview).unwrap().width(), 320);
}

#[tokio::test]
async fn the_same_bytes_twice_answer_the_existing_attachment_and_store_nothing_new() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let owner = kit.owner();
    let first = sent(&kit, &owner, contract.id(), &pdf("same")).await;
    let actions = kit.store.actions().len();

    let again = send(&kit, &owner, contract.id(), &pdf("same"))
        .await
        .unwrap();

    assert!(!again.created);
    assert_eq!(again.data.attachment, first);
    assert_eq!(stored(&kit), std::slice::from_ref(&first));
    assert_eq!(kit.storage.keys(), [first.key()]);
    assert_eq!(kit.store.actions().len(), actions);
}

#[tokio::test]
async fn the_same_bytes_after_a_removal_make_a_new_attachment() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let owner = kit.owner();
    let first = sent(&kit, &owner, contract.id(), &pdf("same")).await;
    remove(&kit, &owner, contract.id(), first.id())
        .await
        .unwrap();

    let again = send(&kit, &owner, contract.id(), &pdf("same"))
        .await
        .unwrap();

    assert!(again.created);
    assert_ne!(again.data.attachment.id(), first.id());
    assert!(again.data.file_name.ends_with("-2.pdf"));
}

#[tokio::test]
async fn a_video_or_another_type_is_refused_and_nothing_is_stored() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let owner = kit.owner();

    let video = send(
        &kit,
        &owner,
        contract.id(),
        b"\0\0\0\x18ftypisom\0\0\0\0isomavc1 the rest of the video",
    )
    .await;
    let zip = send(
        &kit,
        &owner,
        contract.id(),
        b"PK\x03\x04 a zip file pretending",
    )
    .await;
    let empty = send(&kit, &owner, contract.id(), b"").await;

    let refused = "Envie o contrato assinado em PDF ou foto (JPG, PNG ou WEBP).";
    assert_eq!(invalid_file(video), refused);
    assert_eq!(invalid_file(zip), refused);
    assert_eq!(invalid_file(empty), "O arquivo está vazio.");
    assert!(kit.storage.keys().is_empty());
    assert!(stored(&kit).is_empty());
}

#[tokio::test]
async fn a_pdf_above_20_mb_is_aborted() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let mut big = pdf("big");
    big.resize(20 * 1024 * 1024 + 1, b' ');

    let result = send(&kit, &kit.owner(), contract.id(), &big).await;

    assert_eq!(invalid_file(result), "O arquivo passa de 20 MB.");
    assert!(kit.storage.keys().is_empty());
    assert_eq!(kit.storage.aborted().len(), 1);
}

#[tokio::test]
async fn an_eleventh_attachment_is_refused_before_reading_the_body() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let owner = kit.owner();
    for index in 0..10 {
        sent(&kit, &owner, contract.id(), &pdf(&index.to_string())).await;
    }

    let refused = sender(&kit).authorize(&owner, contract.id()).await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Domain(DomainError::Rule { code: "attachment_limit", message }))
            if message == "Este contrato já tem 10 arquivos. Remova um antes de enviar outro."
    ));
}

#[tokio::test]
async fn the_limit_reached_meanwhile_deletes_the_stored_objects() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let owner = kit.owner();
    for index in 0..9 {
        sent(&kit, &owner, contract.id(), &pdf(&index.to_string())).await;
    }
    let usecase = sender(&kit);
    let permit = usecase.authorize(&owner, contract.id()).await.unwrap();
    sent(&kit, &owner, contract.id(), &pdf("tenth")).await;
    let keys = kit.storage.keys();

    let result = usecase
        .handle(
            &owner,
            SendContractAttachmentRequest {
                permit,
                original_name: Default::default(),
                body: chunks(&pdf("eleventh")),
            },
        )
        .await;

    assert!(matches!(
        result,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "attachment_limit",
            ..
        }))
    ));
    assert_eq!(kit.storage.keys(), keys);
    assert_eq!(stored(&kit).len(), 10);
}

#[tokio::test]
async fn a_contract_removed_while_sending_deletes_the_stored_objects_and_answers_404() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let owner = kit.owner();
    let usecase = sender(&kit);
    let permit = usecase.authorize(&owner, contract.id()).await.unwrap();
    kit.store.seed(|state| {
        for stored in state.contracts.iter_mut() {
            stored.remove();
        }
    });

    let result = usecase
        .handle(
            &owner,
            SendContractAttachmentRequest {
                permit,
                original_name: Default::default(),
                body: chunks(&pdf("late")),
            },
        )
        .await;

    assert!(matches!(result, Err(UseCaseError::NotFound("contract"))));
    assert!(kit.storage.keys().is_empty());
}

#[tokio::test]
async fn only_the_owner_or_contract_update_may_send_and_a_closed_contract_takes_files() {
    let kit = Kit::new();
    let contract = contract(&kit);
    kit.store.seed(|state| {
        for stored in state.contracts.iter_mut() {
            stored.close();
        }
    });
    let reader = kit.member(&["contract:read", "contract:create"]);
    let other_company = Kit::new();

    let forbidden = sender(&kit).authorize(&reader, contract.id()).await;
    let elsewhere = sender(&other_company)
        .authorize(&other_company.member(&["contract:update"]), contract.id())
        .await;
    let missing = sender(&kit)
        .authorize(&kit.member(&["contract:update"]), Uuid::now_v7())
        .await;
    let key = sender(&kit)
        .authorize(
            &Actor::integration(
                None,
                Uuid::now_v7(),
                kit.company_id,
                ["contract:update".to_string()].into(),
            ),
            contract.id(),
        )
        .await;

    assert!(matches!(
        forbidden,
        Err(UseCaseError::Forbidden("contract:update"))
    ));
    assert!(matches!(elsewhere, Err(UseCaseError::NotFound("contract"))));
    assert!(matches!(missing, Err(UseCaseError::NotFound("contract"))));
    assert!(matches!(key, Err(UseCaseError::Forbidden(_))));
    sent(
        &kit,
        &kit.member(&["contract:update"]),
        contract.id(),
        &pdf("closed"),
    )
    .await;
}

#[tokio::test]
async fn contract_read_gets_the_file_with_its_name_and_a_pdf_has_no_preview() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let bytes = pdf("read");
    let attachment = sent(&kit, &kit.owner(), contract.id(), &bytes).await;
    let reader = kit.member(&["contract:read"]);

    let (data, file_name, read) = file(&kit, &reader, contract.id(), attachment.id(), false)
        .await
        .unwrap();
    let preview = file(&kit, &reader, contract.id(), attachment.id(), true).await;
    let forbidden = file(
        &kit,
        &kit.member(&[]),
        contract.id(),
        attachment.id(),
        false,
    )
    .await;

    assert_eq!(data, attachment);
    assert_eq!(read, bytes);
    assert_eq!(
        file_name,
        format!("contrato-{}-1.pdf", &contract.id().to_string()[..8])
    );
    assert!(matches!(preview, Err(UseCaseError::NotFound("attachment"))));
    assert!(matches!(
        forbidden,
        Err(UseCaseError::Forbidden("contract:read"))
    ));
}

#[tokio::test]
async fn a_removed_attachment_another_contracts_or_another_companys_answers_404() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let other = self::contract(&kit);
    let owner = kit.owner();
    let kept = sent(&kit, &owner, contract.id(), &pdf("kept")).await;
    let removed = sent(&kit, &owner, contract.id(), &pdf("removed")).await;
    remove(&kit, &owner, contract.id(), removed.id())
        .await
        .unwrap();
    let elsewhere = Kit::new();

    for (contract_id, attachment_id) in [
        (contract.id(), removed.id()),
        (other.id(), kept.id()),
        (contract.id(), Uuid::now_v7()),
    ] {
        assert!(matches!(
            file(&kit, &owner, contract_id, attachment_id, false).await,
            Err(UseCaseError::NotFound(_))
        ));
    }
    assert!(matches!(
        file(
            &elsewhere,
            &elsewhere.owner(),
            contract.id(),
            kept.id(),
            false
        )
        .await,
        Err(UseCaseError::NotFound("contract"))
    ));
}

#[tokio::test]
async fn a_member_with_contract_update_removes_a_file_and_its_objects_are_deleted() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let jpeg = photo(64, 48, ImageFormat::Png);
    let attachment = sent(&kit, &kit.owner(), contract.id(), &jpeg).await;
    let updater = kit.member(&["contract:update"]);

    remove(&kit, &updater, contract.id(), attachment.id())
        .await
        .unwrap();

    let removed = &stored(&kit)[0];
    assert!(removed.is_removed());
    assert_ne!(
        removed.removal().map(|removal| removal.removed_by),
        Some(attachment.uploaded_by())
    );
    assert!(kit.storage.keys().is_empty());
    let actions = kit.store.actions();
    let action = actions.last().unwrap();
    assert_eq!(action.action, "finance.contract_attachment.remove");
    let (before, after) = (
        action.before.as_ref().unwrap(),
        action.after.as_ref().unwrap(),
    );
    assert!(before["removed_at"].is_null());
    assert!(!after["removed_at"].is_null());
    assert_eq!(
        after["file_name"],
        removed.file_name(contract.number(), 1).as_str()
    );
    assert_eq!(before["file_name"], after["file_name"]);
    assert!(matches!(
        remove(&kit, &kit.owner(), contract.id(), attachment.id()).await,
        Err(UseCaseError::NotFound("attachment"))
    ));
}

#[tokio::test]
async fn whoever_sent_a_file_needs_contract_update_to_remove_it() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let author = kit.member(&["contract:update"]);
    let attachment = sent(&kit, &author, contract.id(), &pdf("x")).await;
    let sender_without_update = Actor::user(
        None,
        attachment.uploaded_by(),
        kit.company_id,
        false,
        ["contract:read".to_string()].into(),
    );

    let by_the_sender = remove(&kit, &sender_without_update, contract.id(), attachment.id()).await;
    let reader = remove(
        &kit,
        &kit.member(&["contract:read"]),
        contract.id(),
        attachment.id(),
    )
    .await;
    let missing_for_reader = remove(
        &kit,
        &kit.member(&["contract:read"]),
        contract.id(),
        Uuid::now_v7(),
    )
    .await;

    assert!(matches!(
        by_the_sender,
        Err(UseCaseError::Forbidden("contract:update"))
    ));
    assert!(matches!(
        reader,
        Err(UseCaseError::Forbidden("contract:update"))
    ));
    assert!(matches!(
        missing_for_reader,
        Err(UseCaseError::Forbidden("contract:update"))
    ));
    assert!(!stored(&kit)[0].is_removed());
    assert_eq!(kit.storage.keys(), [attachment.key()]);
}

#[tokio::test]
async fn only_the_owner_removes_a_copy_of_a_closed_contract() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let copy = sent(&kit, &kit.owner(), contract.id(), &pdf("a")).await;
    change(&kit, contract.id(), Contract::close);
    let editor = kit.member(&["contract:read", "contract:update", "contract:delete"]);
    let elsewhere = Kit::new().owner();

    let refused = remove(&kit, &editor, contract.id(), copy.id()).await;
    let missing = remove(&kit, &editor, contract.id(), Uuid::now_v7()).await;
    let foreign = remove(&kit, &elsewhere, contract.id(), copy.id()).await;
    let (_, _, kept) = file(&kit, &editor, contract.id(), copy.id(), false)
        .await
        .unwrap();
    remove(&kit, &kit.owner(), contract.id(), copy.id())
        .await
        .unwrap();

    assert!(is_for_the_owner(&refused), "{refused:?}");
    assert!(matches!(missing, Err(UseCaseError::NotFound("attachment"))));
    assert!(matches!(foreign, Err(UseCaseError::NotFound("contract"))));
    assert_eq!(kept, pdf("a"));
    assert!(stored(&kit)[0].is_removed());
    assert!(kit.storage.keys().is_empty());
}

#[tokio::test]
async fn a_member_removes_a_copy_once_the_contract_is_reopened() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let copy = sent(&kit, &kit.owner(), contract.id(), &pdf("a")).await;
    let editor = kit.member(&["contract:update"]);
    change(&kit, contract.id(), Contract::close);
    let closed = remove(&kit, &editor, contract.id(), copy.id()).await;
    change(&kit, contract.id(), Contract::reopen);

    remove(&kit, &editor, contract.id(), copy.id())
        .await
        .unwrap();

    assert!(is_for_the_owner(&closed), "{closed:?}");
    assert!(stored(&kit)[0].is_removed());
}

#[tokio::test]
async fn a_contract_removed_while_closed_still_gives_its_copy_only_to_the_owner() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let copy = sent(&kit, &kit.owner(), contract.id(), &pdf("a")).await;
    change(&kit, contract.id(), Contract::close);
    change(&kit, contract.id(), Contract::remove);
    let editor = kit.member(&["contract:update", "contract:delete"]);

    let refused = remove(&kit, &editor, contract.id(), copy.id()).await;
    let kept = kit.storage.keys();
    remove(&kit, &kit.owner(), contract.id(), copy.id())
        .await
        .unwrap();

    assert!(is_for_the_owner(&refused), "{refused:?}");
    assert_eq!(kept, [copy.key()]);
    assert!(stored(&kit)[0].is_removed());
}

#[tokio::test]
async fn the_assistant_of_an_owner_removes_a_copy_only_from_an_open_contract() {
    let kit = Kit::new();
    let (open, closed) = (contract(&kit), contract(&kit));
    let of_open = sent(&kit, &kit.owner(), open.id(), &pdf("a")).await;
    let of_closed = sent(&kit, &kit.owner(), closed.id(), &pdf("b")).await;
    change(&kit, closed.id(), Contract::close);
    let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());

    let refused = remove(&kit, &assistant, closed.id(), of_closed.id()).await;
    remove(&kit, &assistant, open.id(), of_open.id())
        .await
        .unwrap();

    assert!(is_for_the_owner(&refused), "{refused:?}");
    assert_eq!(kit.storage.keys(), [of_closed.key()]);
}

#[tokio::test]
async fn a_failed_object_delete_still_removes_the_attachment() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let attachment = sent(&kit, &kit.owner(), contract.id(), &pdf("x")).await;
    kit.storage.fail_deletes(true);

    remove(&kit, &kit.owner(), contract.id(), attachment.id())
        .await
        .unwrap();

    assert!(stored(&kit)[0].is_removed());
    assert_eq!(kit.storage.keys(), [attachment.key()]);
}

#[tokio::test]
async fn the_contract_shows_its_attachments_and_the_list_filters_by_signed() {
    let kit = Kit::new();
    let signed = contract(&kit);
    let unsigned = contract(&kit);
    let removed_only = contract(&kit);
    let owner = kit.owner();
    sent(&kit, &owner, signed.id(), &pdf("a")).await;
    let gone = sent(&kit, &owner, removed_only.id(), &pdf("b")).await;
    remove(&kit, &owner, removed_only.id(), gone.id())
        .await
        .unwrap();
    let list = |signed: Option<&str>| ListContractsRequest {
        page: None,
        per_page: Some(1),
        kind: None,
        partner_id: None,
        product_id: None,
        harvest_id: None,
        payment_modality: None,
        status: None,
        number: None,
        broker_id: None,
        signed: signed.map(str::to_string),
        complete: None,
        advance_balance: None,
    };
    let usecase = ListContractsUseCase::new(kit.repositories.clone(), kit.ports.clone());
    let reader = kit.member(&["contract:read"]);

    let without = usecase.handle(&reader, list(Some("false"))).await.unwrap();
    let with = usecase.handle(&reader, list(Some("true"))).await.unwrap();
    let all = usecase.handle(&reader, list(None)).await.unwrap();
    let invalid = usecase.handle(&reader, list(Some("yes"))).await;
    let view = GetContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &reader,
            GetContractRequest {
                id: removed_only.id(),
            },
        )
        .await
        .unwrap()
        .data;

    assert_eq!(without.meta.total, 2);
    assert_eq!(with.meta.total, 1);
    assert_eq!(with.data[0].contract.id(), signed.id());
    assert!(with.data[0].signed());
    assert_eq!(all.meta.total, 3);
    assert!(matches!(
        invalid,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "signed",
            ..
        }))
    ));
    assert!(!view.signed());
    assert_eq!(view.attachments, [stored(&kit)[1].clone()]);
    let _ = unsigned;
}

#[tokio::test]
async fn a_removed_contract_keeps_its_copies_which_open_and_can_be_erased_but_takes_no_other() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let owner = kit.owner();
    let copy = sent(&kit, &owner, contract.id(), &pdf("a")).await;
    let kept = stored(&kit);

    let removed = RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.member(&["contract:delete"]),
            RemoveContractRequest {
                id: contract.id(),
                reason: Some("Digitado duas vezes".to_string()),
            },
        )
        .await
        .unwrap();
    let reader = kit.member(&["contract:read"]);
    let (_, _, opened) = file(&kit, &reader, contract.id(), copy.id(), false)
        .await
        .unwrap();
    let late = send(&kit, &owner, contract.id(), &pdf("b")).await;
    let by_reader = remove(&kit, &reader, contract.id(), copy.id()).await;

    assert!(removed.data.signed());
    assert_eq!(removed.data.attachments, kept);
    assert_eq!(opened, pdf("a"));
    assert!(matches!(late, Err(UseCaseError::NotFound(_))));
    assert!(matches!(
        by_reader,
        Err(UseCaseError::Forbidden("contract:update"))
    ));
    assert_eq!(stored(&kit), kept);

    let updater = kit.member(&["contract:update"]);
    remove(&kit, &updater, contract.id(), copy.id())
        .await
        .unwrap();

    assert!(stored(&kit)[0].is_removed());
    assert!(kit.storage.keys().is_empty());
}

#[tokio::test]
async fn the_company_purge_deletes_its_folder_first_and_counts_the_attachments() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let attachment = sent(&kit, &kit.owner(), contract.id(), &pdf("a")).await;

    let purged =
        PurgeCompanyFinanceUseCase::new(kit.store.clone(), kit.store.clone(), kit.storage.clone())
            .handle(
                &kit.system(),
                PurgeCompanyFinanceRequest {
                    inbox: inbox("finance.CompanyPurged"),
                },
            )
            .await
            .unwrap();

    assert_eq!(purged.data.unwrap().contract_attachments, 1);
    assert!(kit.storage.object(&attachment.key()).is_none());
    assert!(stored(&kit).is_empty());
}

#[tokio::test]
async fn a_storage_failure_stops_the_purge_before_the_rows() {
    let kit = Kit::new();
    let contract = contract(&kit);
    sent(&kit, &kit.owner(), contract.id(), &pdf("a")).await;
    kit.storage.fail_deletes(true);

    let failed =
        PurgeCompanyFinanceUseCase::new(kit.store.clone(), kit.store.clone(), kit.storage.clone())
            .handle(
                &kit.system(),
                PurgeCompanyFinanceRequest {
                    inbox: inbox("finance.CompanyPurged"),
                },
            )
            .await;

    assert!(failed.is_err());
    assert_eq!(stored(&kit).len(), 1);
}

#[tokio::test]
async fn a_file_shorter_than_the_sniffed_head_is_stored_whole() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let tiny = b"%PDF-1.4\n%%EOF\n".to_vec();
    let usecase = sender(&kit);
    let owner = kit.owner();
    let permit = usecase.authorize(&owner, contract.id()).await.unwrap();
    let (sender, mut receiver) = tokio::sync::mpsc::channel::<Result<Bytes, UseCaseError>>(1);
    sender.send(Ok(Bytes::from(tiny.clone()))).await.unwrap();
    drop(sender);
    let body = futures_util::stream::poll_fn(move |context| receiver.poll_recv(context)).boxed();

    let attachment = usecase
        .handle(
            &owner,
            SendContractAttachmentRequest {
                permit,
                body,
                original_name: Default::default(),
            },
        )
        .await
        .unwrap()
        .data
        .attachment;

    assert_eq!(kit.storage.object(&attachment.key()).unwrap(), tiny);
}

#[tokio::test]
async fn the_original_name_captured_during_the_upload_is_stored_and_audited_as_personal() {
    let kit = Kit::new();
    let contract = contract(&kit);
    let owner = kit.owner();
    let usecase = sender(&kit);
    let permit = usecase.authorize(&owner, contract.id()).await.unwrap();
    let cell = FileNameCell::default();
    *cell.lock().unwrap() = shared_kernel::storage::OriginalName::new("assinado.pdf");

    let response = usecase
        .handle(
            &owner,
            SendContractAttachmentRequest {
                permit,
                original_name: cell,
                body: chunks(&pdf("named")),
            },
        )
        .await
        .unwrap();

    let attachment = response.data.attachment;
    assert_eq!(
        attachment.original_name().map(|name| name.as_str()),
        Some("assinado.pdf")
    );
    let actions = kit.store.actions();
    let action = actions.last().unwrap();
    assert_eq!(action.action, "finance.contract_attachment.create");
    assert_eq!(
        action.after.as_ref().unwrap()["original_name"],
        "assinado.pdf"
    );
    assert_eq!(action.personal_fields, ["/original_name"]);
    assert_eq!(action.subject_ids, [contract.partner_id()]);
}

#[tokio::test]
async fn a_failed_put_deletes_nothing_stored_and_saves_no_attachment() {
    let kit = Kit::new();
    let contract = contract(&kit);
    kit.storage.fail_puts(true);

    let result = send(&kit, &kit.owner(), contract.id(), &pdf("fail")).await;

    assert!(result.is_err());
    assert!(kit.storage.keys().is_empty());
    assert!(stored(&kit).is_empty());
    assert!(kit.store.actions().is_empty());
}
