//! `POST /documents`: one file with one or more targets (Decision 4, Amendment 2).
use chrono::{DateTime, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::nfe::{ContentDigest, same_content};
use shared_kernel::storage::{ByteStream, UploadTargetKey};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::replace::{ReplaceInput, replace_with};
use super::upload::{Content, Unsaved, incoming, store, xml_only_as_invoice};
use super::{
    DocumentAnswer, Documents, DuplicateAnswer, acting_user, answers, audited, document_json,
    duplicate_report, idempotency_caller, idempotency_key_reused, link_action, link_json,
    partners_of, read_invoice_xml, replayed_file, request_hash, require_attach, require_manage,
    require_payroll, seen_view, visibility,
};
use crate::application::repositories::traits::document_repository::{
    DuplicateQuery, Idempotency, IdempotencyCaller, KeyHolder, NewDocument, Saved,
    StoredIdempotency, TargetInfo,
};
use crate::application::usecases::refund_proof;
use crate::application::usecases::staged_upload::document_key;
use crate::application::usecases::{conflict, hides_pay, rule};
use crate::enterprise::entities::document::{
    Document, DocumentLink, FieldInput, InvoiceFields, LinkTarget, Satellite, VersionUpload,
    check_targets, description, file_name, limit_reached, offset_has_no_payment, target_reversed,
};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::doc_type::DocType;
use crate::enterprise::value_objects::document_media::DocumentMedia;
use shared_kernel::storage::OriginalName;

/// The parts before `file` (API sketch).
#[derive(Debug, Clone)]
pub struct CreateForm {
    pub doc_type: DocType,
    pub fields: FieldInput,
    pub description: Option<String>,
    pub links: Vec<LinkTarget>,
    pub captured_at: Option<DateTime<Utc>>,
    pub original_name: Option<OriginalName>,
    pub idempotency_key: Uuid,
    pub confirm_duplicate: bool,
    pub confirm_unverified_signature: bool,
    pub link_existing: bool,
    pub upgrade_existing: bool,
    /// The proof that the money of the linked settlements came back.
    pub refund: bool,
}

/// Checked before the body is read: permissions, targets alive, limits (Decision 4).
pub struct CreatePermit {
    form: CreateForm,
    targets: Vec<TargetInfo>,
    satellite: Option<Satellite>,
    description: Option<String>,
    user_id: Uuid,
    caller: IdempotencyCaller,
}

impl CreatePermit {
    pub fn upload_key(&self) -> UploadTargetKey {
        document_key(self.form.doc_type, &self.form.links)
    }

    fn request_hash(&self, sha256: &str) -> String {
        let form = &self.form;
        let mut sorted_links: Vec<_> = form
            .links
            .iter()
            .map(|target| json!([target.kind().as_str(), target.id()]))
            .collect();
        sorted_links.sort_by_key(|value| value.to_string());
        let mut request = json!({
            "type": form.doc_type.as_str(),
            "links": sorted_links,
            "fields": form.fields,
            "description": self.description,
            "sha256": sha256,
        });
        if form.refund {
            request["refund"] = json!(true);
        }
        request_hash(&request)
    }
}

pub enum CreateOutcome {
    Saved {
        answer: Box<DocumentAnswer>,
        created: bool,
        linked_existing: bool,
    },
    PossibleDuplicate {
        duplicates: Vec<DuplicateAnswer>,
        restricted_count: usize,
    },
    ConflictingContent {
        /// The holder a resend with `link_existing=true` can link; `None` when the note is only
        /// fiscal's or the caller may not link it (AC-60).
        existing: Option<(Uuid, String)>,
        /// One code, two texts chosen by the caller's link right (AC-60).
        message: &'static str,
    },
    VerifiedXmlAvailable {
        existing: (Uuid, String),
    },
}

pub struct CreateDocumentUseCase {
    documents: Documents,
}

const CONFLICTING_CONTENT: &str =
    "O conteúdo deste XML é diferente da nota já cadastrada com esta chave.";
/// AC-60: without the link right there is no offer to link.
const CONFLICTING_CONTENT_NO_LINK: &str = "O conteúdo deste XML é diferente da nota já cadastrada com esta chave. Nada foi guardado. Se a nota é a mesma, peça ao dono da empresa ou a quem registra baixas para ligá-la a esta conta.";

/// AC-60: the key is held, there is no proof of the same content and no link right.
pub fn note_already_attached() -> UseCaseError {
    conflict(
        "note_already_attached",
        "Esta nota já está anexada em outro registro. Nada foi guardado. Peça ao dono da empresa ou a quem registra baixas para ligá-la a esta conta.",
    )
}

pub fn restricted_note() -> UseCaseError {
    conflict(
        "restricted_note",
        "Esta nota já está anexada em uma conta restrita. Peça a quem acessa a Folha para vincular.",
    )
}

/// Checks every target before a body is read: it exists in the company and is alive, a
/// settlement is not reversed, a receipt does not go on a barter offset (L6), the caller may
/// attach to it (and holds Folha for a payroll one), and it has fewer than 10 visible links.
pub async fn checked_targets(
    documents: &Documents,
    actor: &Actor,
    doc_type: DocType,
    links: &[LinkTarget],
    refund: bool,
) -> Result<Vec<TargetInfo>, UseCaseError> {
    check_targets(doc_type, links)?;
    if refund {
        actor.require("settlement:delete")?;
    } else {
        for target in links {
            require_attach(actor, target.kind())?;
        }
    }
    let targets = documents
        .repositories
        .documents
        .targets(actor.company_id(), links)
        .await?;
    for link in links {
        let missing = || {
            UseCaseError::NotFound(match link {
                LinkTarget::Title(_) => "title",
                LinkTarget::Settlement(_) => "settlement",
                LinkTarget::CardBillPayment(_) => "card_bill_payment",
            })
        };
        let target = targets
            .iter()
            .find(|target| target.target == *link)
            .ok_or_else(missing)?;
        if target.payroll {
            if hides_pay(actor) && !matches!(link, LinkTarget::CardBillPayment(_)) {
                return Err(missing());
            }
            require_payroll(actor)?;
        }
        if target.settlement_reversed && !(refund && target.credited) {
            return Err(target_reversed(*link).into());
        }
        if target.settlement_offset && doc_type.is_payment_proof() {
            return Err(offset_has_no_payment().into());
        }
        if target.is_full(refund) {
            return Err(limit_reached().into());
        }
    }
    if refund {
        refund_proof::check_targets(&documents.repositories, actor, doc_type, &targets).await?;
    }
    Ok(targets)
}

pub fn saved_error(saved: &Saved) -> UseCaseError {
    match saved {
        Saved::TargetGone(LinkTarget::Title(_)) => UseCaseError::NotFound("title"),
        Saved::TargetGone(LinkTarget::Settlement(_)) => UseCaseError::NotFound("settlement"),
        Saved::TargetGone(LinkTarget::CardBillPayment(_)) => {
            UseCaseError::NotFound("card_bill_payment")
        }
        Saved::SettlementReversed(target) => target_reversed(*target).into(),
        Saved::LimitReached(_) => limit_reached().into(),
        Saved::DocumentGone => UseCaseError::NotFound("document"),
        Saved::VersionChanged => conflict(
            "conflict",
            "O documento foi alterado por outra pessoa. Recarregue e tente de novo.",
        ),
        Saved::AlreadyLinked(_) => conflict(
            "already_linked",
            "O documento já está vinculado a este destino.",
        ),
        Saved::KeyTaken => conflict(
            "conflict",
            "Outra nota com esta chave foi anexada ao mesmo tempo. Tente de novo.",
        ),
        Saved::Created | Saved::Replayed(_) | Saved::SameBytes(_) => {
            conflict("conflict", "Requisição simultânea. Tente de novo.")
        }
    }
}

enum KeyPath {
    /// No finance document holds the key.
    New,
    Link(Uuid),
    Upgrade(Box<crate::application::repositories::traits::document_repository::DocumentView>),
}

impl CreateDocumentUseCase {
    pub fn new(documents: Documents) -> Self {
        Self { documents }
    }

    pub async fn authorize(
        &self,
        actor: &Actor,
        form: CreateForm,
    ) -> Result<CreatePermit, UseCaseError> {
        let user_id = acting_user(actor)?;
        let caller = idempotency_caller(actor)?;
        let targets = checked_targets(
            &self.documents,
            actor,
            form.doc_type,
            &form.links,
            form.refund,
        )
        .await?;
        let description = description(form.doc_type, form.description.as_deref())?;
        let satellite = Satellite::typed(form.doc_type, &form.fields, None, today())?;
        Ok(CreatePermit {
            form,
            targets,
            satellite,
            description,
            user_id,
            caller,
        })
    }

    async fn answer(
        &self,
        actor: &Actor,
        document_id: Uuid,
        created: bool,
        linked_existing: bool,
    ) -> Result<CreateOutcome, UseCaseError> {
        let views = self.documents.views(actor, &[document_id]).await?;
        // S-1: never answer a Folha-restricted document to a caller without Folha (the same
        // bytes, a replay, or a key held elsewhere).
        if views.iter().any(|view| view.restricted) && !visibility(actor).payroll {
            return Err(restricted_note());
        }
        let answer = answers(&self.documents, actor, views, true)
            .await?
            .into_iter()
            .next()
            .ok_or(UseCaseError::NotFound("document"))?;
        Ok(CreateOutcome::Saved {
            answer: Box::new(answer),
            created,
            linked_existing,
        })
    }

    /// The same bytes on every target already: the same document, unless one proves the payment and
    /// the other its refund.
    async fn already_there(
        &self,
        actor: &Actor,
        permit: &CreatePermit,
        document_id: Uuid,
    ) -> Result<CreateOutcome, UseCaseError> {
        let views = self.documents.views(actor, &[document_id]).await?;
        let refund = permit.form.refund;
        if views.iter().any(|view| view.document.is_refund() != refund) {
            return Err(if refund {
                refund_proof::proof_of_the_payment()
            } else {
                refund_proof::proof_of_the_refund()
            });
        }
        self.answer(actor, document_id, false, false).await
    }

    async fn replayed(
        &self,
        actor: &Actor,
        stored: StoredIdempotency,
        hash: &str,
    ) -> Result<CreateOutcome, UseCaseError> {
        if stored.request_hash != hash {
            return Err(idempotency_key_reused());
        }
        self.answer(actor, stored.document_id, false, false).await
    }

    /// The answer of a retry whose upload in parts is over and whose `Idempotency-Key` was already
    /// used (ADR 0029 D5): the stored file's digest stands for the one no longer there.
    pub async fn replay(
        &self,
        actor: &Actor,
        permit: &CreatePermit,
    ) -> Result<Option<CreateOutcome>, UseCaseError> {
        let Some((stored, sha256)) = replayed_file(
            &self.documents,
            actor,
            permit.caller,
            permit.form.idempotency_key,
        )
        .await?
        else {
            return Ok(None);
        };
        self.replayed(actor, stored, &permit.request_hash(&sha256))
            .await
            .map(Some)
    }

    async fn holder_name(&self, actor: &Actor, document_id: Uuid) -> Result<String, UseCaseError> {
        let view = self
            .documents
            .views(actor, &[document_id])
            .await?
            .into_iter()
            .next()
            .ok_or(UseCaseError::NotFound("document"))?;
        Ok(file_name(
            &view.document,
            view.satellite.as_ref(),
            &view.current,
        ))
    }

    /// Decision 6 and Amendment 5 M8: what a nota fiscal with a key held elsewhere does.
    async fn key_path(
        &self,
        actor: &Actor,
        form: &CreateForm,
        satellite: &mut Satellite,
        sha256: &str,
    ) -> Result<Result<KeyPath, CreateOutcome>, UseCaseError> {
        let Some(key) = satellite.access_key().map(|key| key.as_str().to_string()) else {
            return Ok(Ok(KeyPath::New));
        };
        let company_id = actor.company_id();
        let new_digest = satellite.invoice().and_then(InvoiceFields::digest);
        let new_verified = satellite
            .invoice()
            .and_then(|fields| fields.signature)
            .is_some_and(|signature| signature.is_verified());
        let hidden_partners = self.documents.hidden_partners(actor).await?;
        let holder = self
            .documents
            .repositories
            .documents
            .by_access_key(company_id, &key, &hidden_partners)
            .await?;
        let fiscal = self
            .documents
            .document_ports
            .fiscal_notes
            .by_access_key(company_id, &key)
            .await?;
        if let Some(KeyHolder {
            document_id,
            restricted,
            signature,
            content_digest,
            sha256: holder_sha256,
            ..
        }) = holder
        {
            if restricted && !visibility(actor).payroll {
                return Err(restricted_note());
            }
            // AC-60 (ADR 0016 Erratum 1): holding the identical file is the proof that lets the
            // attach right link; every other link needs the link right (Decision 8).
            let may_link = require_manage(actor).is_ok();
            let same_bytes = holder_sha256 == sha256;
            let proof = same_bytes || same_content(new_digest.as_ref(), content_digest.as_ref());
            // Different content only when both digests are known and not the same one.
            if !proof && let (Some(new), Some(old)) = (&new_digest, &content_digest) {
                if form.link_existing && may_link {
                    return Ok(Ok(KeyPath::Link(document_id)));
                }
                self.conflict_detected(actor, &key, new, old, Some(document_id), None)
                    .await?;
                if !may_link {
                    return Ok(Err(CreateOutcome::ConflictingContent {
                        existing: None,
                        message: CONFLICTING_CONTENT_NO_LINK,
                    }));
                }
                let name = self.holder_name(actor, document_id).await?;
                return Ok(Err(CreateOutcome::ConflictingContent {
                    existing: Some((document_id, name)),
                    message: CONFLICTING_CONTENT,
                }));
            }
            let existing_verified = signature.is_some_and(|signature| signature.is_verified());
            // Upgrade only to a verified XML whose content digest the verifier recomputed.
            // The offer and the upgrade (a replace, S-2 / Decision 8) need the link right;
            // without it `upgrade_existing` is ignored and the proof decides below (L-1).
            if !existing_verified
                && new_verified
                && new_digest.is_some()
                && !form.link_existing
                && may_link
            {
                if !form.upgrade_existing {
                    let name = self.holder_name(actor, document_id).await?;
                    return Ok(Err(CreateOutcome::VerifiedXmlAvailable {
                        existing: (document_id, name),
                    }));
                }
                let view = seen_view(&self.documents, actor, document_id).await?;
                return Ok(Ok(KeyPath::Upgrade(Box::new(view))));
            }
            if !proof && !may_link {
                return Err(note_already_attached());
            }
            return Ok(Ok(KeyPath::Link(document_id)));
        }
        if let Some(fiscal) = fiscal {
            if let (Some(new), Some(old)) = (&new_digest, &fiscal.content_digest)
                && !same_content(Some(new), Some(old))
            {
                // Erratum 1: only fiscal holds the key, so there is nothing to link and
                // `link_existing` is ignored; the conflicting XML is never kept (M8).
                self.conflict_detected(actor, &key, new, old, None, Some(fiscal.invoice_id))
                    .await?;
                return Ok(Err(CreateOutcome::ConflictingContent {
                    existing: None,
                    message: CONFLICTING_CONTENT,
                }));
            }
            if let Some(fields) = satellite.invoice_mut() {
                fields.fiscal_invoice_id = Some(fiscal.invoice_id);
            }
        } else if let Some(invoice_id) = self
            .documents
            .repositories
            .documents
            .fiscal_note_by_key(company_id, &key)
            .await?
            && let Some(fields) = satellite.invoice_mut()
        {
            fields.fiscal_invoice_id = Some(invoice_id);
        }
        Ok(Ok(KeyPath::New))
    }

    async fn conflict_detected(
        &self,
        actor: &Actor,
        key: &str,
        new_digest: &ContentDigest,
        existing_digest: &ContentDigest,
        document_id: Option<Uuid>,
        invoice_id: Option<Uuid>,
    ) -> Result<(), UseCaseError> {
        let action = ActionPerformed::new(
            actor,
            "finance.document.conflict_detected",
            "document",
            document_id.or(invoice_id).unwrap_or_else(Uuid::nil),
        )
        .after(json!({
            "access_key": key,
            "new_content_digest": new_digest.as_str(),
            "existing_content_digest": existing_digest.as_str(),
            "document_id": document_id,
            "fiscal_invoice_id": invoice_id,
        }));
        self.documents
            .repositories
            .documents
            .record(vec![action])
            .await?;
        Ok(())
    }

    async fn link_existing(
        &self,
        actor: &Actor,
        permit: &CreatePermit,
        document_id: Uuid,
    ) -> Result<CreateOutcome, UseCaseError> {
        let view = self
            .documents
            .views(actor, &[document_id])
            .await?
            .into_iter()
            .next()
            .ok_or(UseCaseError::NotFound("document"))?;
        let missing: Vec<LinkTarget> = permit
            .form
            .links
            .iter()
            .copied()
            .filter(|target| !view.visible_links().any(|link| link.link.target == *target))
            .collect();
        if !missing.is_empty() {
            let links: Vec<DocumentLink> = missing
                .iter()
                .map(|target| DocumentLink::new(&view.document, *target, permit.user_id))
                .collect();
            let payroll = view.restricted || permit.targets.iter().any(|target| target.payroll);
            let partners = partners_of(&permit.targets);
            let actions = links
                .iter()
                .map(|link| link_action(actor, link, &partners, payroll, false))
                .collect();
            match self
                .documents
                .repositories
                .documents
                .link(actor.company_id(), document_id, &links, actions)
                .await?
            {
                Saved::Created => {}
                other => return Err(saved_error(&other)),
            }
        }
        self.answer(actor, document_id, false, true).await
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        permit: CreatePermit,
        body: ByteStream,
    ) -> Result<CreateOutcome, UseCaseError> {
        let company_id = actor.company_id();
        let incoming = incoming(body).await?;
        let media = incoming.media;
        let (content, mut satellite) = if media == DocumentMedia::Xml {
            if permit.form.doc_type != DocType::NotaFiscal {
                return Err(xml_only_as_invoice().into());
            }
            let bytes = incoming.whole().await?;
            let satellite = read_invoice_xml(
                &self.documents,
                &bytes,
                permit.form.confirm_unverified_signature,
            )
            .await?;
            (Content::Whole(media, bytes), Some(satellite))
        } else {
            (Content::Stream(incoming), permit.satellite.clone())
        };

        let upload = VersionUpload::new(company_id, media);
        let mut unsaved = Unsaved::new(
            self.documents.file_storage.clone(),
            self.documents.repositories.documents.clone(),
            &upload,
        );
        let stored = match store(&*self.documents.file_storage, &upload, content).await {
            Ok(stored) => stored,
            Err(error) => {
                unsaved.discard().await;
                return Err(error);
            }
        };
        match self
            .save(
                actor,
                &permit,
                stored,
                &mut satellite,
                (&upload, &mut unsaved),
            )
            .await
        {
            Ok(outcome) => {
                unsaved.discard().await;
                Ok(outcome)
            }
            Err(error) => {
                unsaved.discard_unless_saved().await;
                Err(error)
            }
        }
    }

    /// Everything after the file is stored. `unsaved` is marked as soon as the file's version is
    /// saved, so nothing that fails later deletes its objects.
    async fn save(
        &self,
        actor: &Actor,
        permit: &CreatePermit,
        stored: super::upload::Stored,
        satellite: &mut Option<Satellite>,
        (upload, unsaved): (&VersionUpload, &mut Unsaved),
    ) -> Result<CreateOutcome, UseCaseError> {
        let company_id = actor.company_id();
        let form = &permit.form;
        let hash = permit.request_hash(&stored.sha256);
        if let Some(found) = self
            .documents
            .repositories
            .documents
            .idempotency(company_id, permit.caller, form.idempotency_key)
            .await?
        {
            return self.replayed(actor, found, &hash).await;
        }
        let hidden_partners = self.documents.hidden_partners(actor).await?;
        if let Some(existing) = self
            .documents
            .repositories
            .documents
            .same_bytes(
                company_id,
                &stored.sha256,
                &form.links,
                visibility(actor).payroll,
                &hidden_partners,
            )
            .await?
        {
            return self.already_there(actor, permit, existing).await;
        }

        for _ in 0..2 {
            if let Some(satellite) = satellite.as_mut() {
                match self
                    .key_path(actor, form, satellite, &stored.sha256)
                    .await?
                {
                    Err(outcome) => return Ok(outcome),
                    Ok(KeyPath::Link(document_id)) => {
                        return self.link_existing(actor, permit, document_id).await;
                    }
                    Ok(KeyPath::Upgrade(view)) => {
                        let document_id = view.document.id();
                        let version = upload.stored(
                            document_id,
                            view.current.number + 1,
                            stored.size_bytes,
                            stored.sha256.clone(),
                            permit.user_id,
                            form.original_name.clone(),
                            form.captured_at,
                        )?;
                        replace_with(
                            &self.documents,
                            actor,
                            ReplaceInput {
                                view: *view,
                                version,
                                satellite: Some(satellite.clone()),
                                idempotency: None,
                                reason: Some("verified_xml"),
                                expected_version: None,
                            },
                        )
                        .await?;
                        unsaved.mark_saved();
                        return self.link_existing(actor, permit, document_id).await;
                    }
                    Ok(KeyPath::New) => {}
                }
            }

            if !form.confirm_duplicate {
                let matches = self
                    .documents
                    .repositories
                    .documents
                    .duplicates(
                        company_id,
                        &DuplicateQuery {
                            sha256: Some(stored.sha256.clone()),
                            access_key: None,
                            transaction_id: satellite
                                .as_ref()
                                .and_then(Satellite::transaction_id)
                                .map(|id| id.as_str().to_string()),
                            except: None,
                        },
                    )
                    .await?;
                let (duplicates, restricted_count) = duplicate_report(
                    &self.documents,
                    company_id,
                    visibility(actor),
                    &hidden_partners,
                    &matches,
                )
                .await?;
                if !duplicates.is_empty() || restricted_count > 0 {
                    return Ok(CreateOutcome::PossibleDuplicate {
                        duplicates,
                        restricted_count,
                    });
                }
            }

            let document = Document::new(
                company_id,
                form.doc_type,
                permit.description.clone(),
                permit.user_id,
            )
            .with_refund(form.refund);
            let version = upload.stored(
                document.id(),
                1,
                stored.size_bytes,
                stored.sha256.clone(),
                permit.user_id,
                form.original_name.clone(),
                form.captured_at,
            )?;
            let links: Vec<DocumentLink> = form
                .links
                .iter()
                .map(|target| DocumentLink::new(&document, *target, permit.user_id))
                .collect();
            let payroll = permit.targets.iter().any(|target| target.payroll);
            let partners = partners_of(&permit.targets);
            let mut state = document_json(&document, satellite.as_ref(), &version);
            state["link"] = link_json(&links[0]);
            let mut actions = vec![audited(
                ActionPerformed::new(actor, "finance.document.create", "document", document.id())
                    .after(state),
                &[],
                &partners,
                payroll,
            )];
            actions.extend(
                links
                    .iter()
                    .skip(1)
                    .map(|link| link_action(actor, link, &partners, payroll, false)),
            );
            let idempotency = Idempotency {
                company_id,
                caller: permit.caller,
                key: form.idempotency_key,
                request_hash: hash.clone(),
                document_id: document.id(),
                version_id: version.id,
            };
            let new = NewDocument {
                document,
                version,
                satellite: satellite.clone(),
                links,
                see_restricted: visibility(actor).payroll,
                hidden_partners: hidden_partners.clone(),
            };
            match self
                .documents
                .repositories
                .documents
                .create(&new, Some(&idempotency), actions)
                .await?
            {
                Saved::Created => {
                    unsaved.mark_saved();
                    return self.answer(actor, new.document.id(), true, false).await;
                }
                Saved::Replayed(found) => {
                    return self.replayed(actor, found, &hash).await;
                }
                Saved::SameBytes(existing) => {
                    return self.already_there(actor, permit, existing).await;
                }
                Saved::KeyTaken => continue,
                other => return Err(saved_error(&other)),
            }
        }
        Err(rule(
            "conflict",
            "Outra nota com esta chave foi anexada ao mesmo tempo. Tente de novo.",
        ))
    }
}
