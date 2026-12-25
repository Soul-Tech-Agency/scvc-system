use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::StreamExt;
use uuid::Uuid;

use super::{
    ByteStream, MediaType, StagedClaim, StagedFile, StagedRefusal, StagedUploads, UploadPurpose,
    UploadTargetKey, upload_member,
};
use crate::actor::Actor;
use crate::error::UseCaseError;

const CHUNK: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StagedUploadState {
    Open,
    Complete,
    Claimed,
    Settled,
    Expired,
    Canceled,
    Failed,
}

/// A file as the parts left it, for `InMemoryStagedUploads::stage`.
#[derive(Clone)]
pub struct StagedContent {
    pub purpose: UploadPurpose,
    pub target: UploadTargetKey,
    pub media_type: MediaType,
    pub sha256: [u8; 32],
    pub bytes: Vec<u8>,
}

struct Session {
    company_id: Uuid,
    user_id: Uuid,
    content: StagedContent,
    state: StagedUploadState,
    lease_id: Option<Uuid>,
    lease_over: bool,
    corrupt: bool,
}

impl Session {
    fn end_lease(&mut self, state: StagedUploadState) {
        self.state = state;
        self.lease_id = None;
        self.lease_over = false;
    }
}

type Sessions = Arc<Mutex<BTreeMap<Uuid, Session>>>;

/// A fake for the modules' tests: it keeps the claim, settle and release rules of ADR 0029 D5
/// without a database or a clock (`run_out_lease` ends a lease). It never checks the `sha256` of
/// a `StagedContent` against its bytes: a test stages the bytes' true digest, or calls `corrupt`.
#[derive(Default)]
pub struct InMemoryStagedUploads {
    sessions: Sessions,
    failing_settle: AtomicBool,
    failing_release: AtomicBool,
}

fn locked(sessions: &Sessions) -> MutexGuard<'_, BTreeMap<Uuid, Session>> {
    sessions.lock().unwrap_or_else(PoisonError::into_inner)
}

fn down() -> UseCaseError {
    UseCaseError::Gateway {
        service: "staged_uploads",
        source: "the staging area is down".into(),
    }
}

impl InMemoryStagedUploads {
    /// A file whose parts all arrived, sent by the actor's member; answers its upload id.
    pub fn stage(&self, actor: &Actor, content: StagedContent) -> Uuid {
        let id = Uuid::now_v7();
        locked(&self.sessions).insert(
            id,
            Session {
                company_id: actor.company_id(),
                user_id: actor.user_id().unwrap_or_default(),
                content,
                state: StagedUploadState::Complete,
                lease_id: None,
                lease_over: false,
                corrupt: false,
            },
        );
        id
    }

    pub fn state(&self, id: Uuid) -> Option<StagedUploadState> {
        locked(&self.sessions).get(&id).map(|session| session.state)
    }

    pub fn set_state(&self, id: Uuid, state: StagedUploadState) {
        if let Some(session) = locked(&self.sessions).get_mut(&id) {
            session.end_lease(state);
            if state == StagedUploadState::Claimed {
                session.lease_id = Some(Uuid::now_v7());
            }
        }
    }

    pub fn run_out_lease(&self, id: Uuid) {
        if let Some(session) = locked(&self.sessions).get_mut(&id) {
            session.lease_over = true;
        }
    }

    /// The next claim's body ends as one whose bytes don't match the declared SHA-256.
    pub fn corrupt(&self, id: Uuid) {
        if let Some(session) = locked(&self.sessions).get_mut(&id) {
            session.corrupt = true;
        }
    }

    pub fn fail_settles(&self, failing: bool) {
        self.failing_settle.store(failing, Ordering::SeqCst);
    }

    pub fn fail_releases(&self, failing: bool) {
        self.failing_release.store(failing, Ordering::SeqCst);
    }

    fn end(&self, claim: &StagedClaim, state: StagedUploadState) {
        end_claim(&self.sessions, claim, state);
    }
}

fn end_claim(sessions: &Sessions, claim: &StagedClaim, state: StagedUploadState) {
    if let Some(session) = locked(sessions).get_mut(&claim.upload_id)
        && session.lease_id == Some(claim.lease_id)
    {
        session.end_lease(state);
    }
}

fn mismatch(sessions: Sessions, claim: StagedClaim) -> ByteStream {
    futures_util::stream::once(async move {
        end_claim(&sessions, &claim, StagedUploadState::Failed);
        Err(StagedRefusal::corrupt())
    })
    .boxed()
}

#[async_trait]
impl StagedUploads for InMemoryStagedUploads {
    async fn claim(
        &self,
        actor: &Actor,
        id: Uuid,
        purpose: UploadPurpose,
        target: &UploadTargetKey,
    ) -> Result<StagedFile, UseCaseError> {
        let user_id = upload_member(actor)?;
        let mut sessions = locked(&self.sessions);
        let session = sessions
            .get_mut(&id)
            .filter(|session| {
                session.company_id == actor.company_id() && session.user_id == user_id
            })
            .ok_or_else(StagedRefusal::not_found)?;
        if session.content.purpose != purpose || session.content.target != *target {
            return Err(StagedRefusal::other_target());
        }
        match session.state {
            StagedUploadState::Complete => {}
            StagedUploadState::Claimed if session.lease_over => {}
            StagedUploadState::Claimed => return Err(StagedRefusal::in_use()),
            StagedUploadState::Open => return Err(StagedRefusal::incomplete()),
            StagedUploadState::Settled
            | StagedUploadState::Expired
            | StagedUploadState::Canceled
            | StagedUploadState::Failed => return Err(StagedRefusal::expired()),
        }
        let claim = StagedClaim {
            upload_id: id,
            lease_id: Uuid::now_v7(),
        };
        session.end_lease(StagedUploadState::Claimed);
        session.lease_id = Some(claim.lease_id);
        let content = &session.content;
        let chunks: Vec<Result<Bytes, UseCaseError>> = content
            .bytes
            .chunks(CHUNK)
            .map(|chunk| Ok(Bytes::copy_from_slice(chunk)))
            .collect();
        let bytes = futures_util::stream::iter(chunks);
        let body = if session.corrupt {
            bytes.chain(mismatch(self.sessions.clone(), claim)).boxed()
        } else {
            bytes.boxed()
        };
        Ok(StagedFile {
            claim,
            size_bytes: content.bytes.len() as u64,
            sha256: content.sha256,
            media_type: content.media_type,
            body,
        })
    }

    async fn settle(&self, claim: &StagedClaim) -> Result<(), UseCaseError> {
        if self.failing_settle.load(Ordering::SeqCst) {
            return Err(down());
        }
        self.end(claim, StagedUploadState::Settled);
        Ok(())
    }

    async fn release(&self, claim: &StagedClaim) -> Result<(), UseCaseError> {
        if self.failing_release.load(Ordering::SeqCst) {
            return Err(down());
        }
        self.end(claim, StagedUploadState::Complete);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::error::{DetailedStatus, DomainError};

    const PURPOSE: UploadPurpose = UploadPurpose::FinanceContractAttachment;
    const TARGET: UploadTargetKey = UploadTargetKey([1; 32]);

    fn member(user_id: Uuid, company_id: Uuid) -> Actor {
        Actor::user(None, user_id, company_id, true, BTreeSet::new())
    }

    fn staged() -> (InMemoryStagedUploads, Actor, Uuid) {
        let uploads = InMemoryStagedUploads::default();
        let actor = member(Uuid::now_v7(), Uuid::now_v7());
        let id = uploads.stage(
            &actor,
            StagedContent {
                purpose: PURPOSE,
                target: TARGET,
                media_type: MediaType::Pdf,
                sha256: [9; 32],
                bytes: vec![5; 2 * CHUNK + 1],
            },
        );
        (uploads, actor, id)
    }

    async fn refused(uploads: &InMemoryStagedUploads, actor: &Actor, id: Uuid) -> UseCaseError {
        uploads
            .claim(actor, id, PURPOSE, &TARGET)
            .await
            .unwrap_err()
    }

    fn is_not_found(error: &UseCaseError) -> bool {
        matches!(error, UseCaseError::Detailed(detailed)
            if detailed.status == DetailedStatus::NotFound
                && detailed.field.as_deref() == Some("upload_id"))
    }

    fn is_conflict(error: &UseCaseError, expected: &str) -> bool {
        matches!(error, UseCaseError::Conflict { code, .. } if *code == expected)
    }

    fn is_expired(error: &UseCaseError) -> bool {
        matches!(error, UseCaseError::Detailed(detailed)
            if detailed.status == DetailedStatus::Gone && detailed.code == "upload_expired")
    }

    #[tokio::test]
    async fn a_claimed_file_streams_its_bytes_and_is_held_until_it_settles() {
        let (uploads, actor, id) = staged();

        let file = uploads.claim(&actor, id, PURPOSE, &TARGET).await.unwrap();

        assert_eq!(file.size_bytes, 2 * CHUNK as u64 + 1);
        assert_eq!(file.media_type, MediaType::Pdf);
        assert_eq!(file.sha256, [9; 32]);
        assert!(is_conflict(
            &refused(&uploads, &actor, id).await,
            "upload_in_use"
        ));
        let chunks: Vec<_> = file.body.collect().await;
        let bytes: usize = chunks
            .iter()
            .map(|chunk| chunk.as_ref().unwrap().len())
            .sum();
        assert_eq!(bytes, 2 * CHUNK + 1);
        uploads.settle(&file.claim).await.unwrap();
        assert_eq!(uploads.state(id), Some(StagedUploadState::Settled));
        assert!(is_expired(&refused(&uploads, &actor, id).await));
    }

    #[tokio::test]
    async fn a_released_file_can_be_claimed_again() {
        let (uploads, actor, id) = staged();
        let file = uploads.claim(&actor, id, PURPOSE, &TARGET).await.unwrap();

        uploads.release(&file.claim).await.unwrap();

        assert_eq!(uploads.state(id), Some(StagedUploadState::Complete));
        assert!(uploads.claim(&actor, id, PURPOSE, &TARGET).await.is_ok());
    }

    #[tokio::test]
    async fn a_lost_lease_neither_settles_nor_releases() {
        let (uploads, actor, id) = staged();
        let first = uploads.claim(&actor, id, PURPOSE, &TARGET).await.unwrap();
        uploads.run_out_lease(id);
        let second = uploads.claim(&actor, id, PURPOSE, &TARGET).await.unwrap();

        uploads.settle(&first.claim).await.unwrap();
        uploads.release(&first.claim).await.unwrap();

        assert_eq!(uploads.state(id), Some(StagedUploadState::Claimed));
        uploads.settle(&second.claim).await.unwrap();
        assert_eq!(uploads.state(id), Some(StagedUploadState::Settled));
        uploads.release(&second.claim).await.unwrap();
        assert_eq!(uploads.state(id), Some(StagedUploadState::Settled));
    }

    #[tokio::test]
    async fn another_member_company_or_id_is_unknown() {
        let (uploads, actor, id) = staged();
        let user_id = actor.user_id().unwrap();

        for (other, id) in [
            (member(Uuid::now_v7(), actor.company_id()), id),
            (member(user_id, Uuid::now_v7()), id),
            (actor.clone(), Uuid::now_v7()),
        ] {
            assert!(is_not_found(&refused(&uploads, &other, id).await));
        }
        assert_eq!(uploads.state(id), Some(StagedUploadState::Complete));
    }

    #[tokio::test]
    async fn the_assistant_never_claims_a_file() {
        let (uploads, actor, id) = staged();
        let assistant = actor.with_assistant_connection(Uuid::now_v7());

        assert!(matches!(
            refused(&uploads, &assistant, id).await,
            UseCaseError::Forbidden("user")
        ));
    }

    #[tokio::test]
    async fn another_purpose_or_record_is_refused_and_keeps_the_file() {
        let (uploads, actor, id) = staged();

        for (purpose, target) in [
            (UploadPurpose::FinanceDocument, TARGET),
            (PURPOSE, UploadTargetKey([2; 32])),
        ] {
            assert!(matches!(
                uploads.claim(&actor, id, purpose, &target).await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "upload_id",
                    ..
                }))
            ));
        }
        assert_eq!(uploads.state(id), Some(StagedUploadState::Complete));
    }

    #[tokio::test]
    async fn an_unfinished_or_ended_file_is_not_claimed() {
        let (uploads, actor, id) = staged();

        uploads.set_state(id, StagedUploadState::Open);
        assert!(is_conflict(
            &refused(&uploads, &actor, id).await,
            "upload_incomplete"
        ));
        uploads.set_state(id, StagedUploadState::Claimed);
        assert!(is_conflict(
            &refused(&uploads, &actor, id).await,
            "upload_in_use"
        ));
        for state in [
            StagedUploadState::Settled,
            StagedUploadState::Expired,
            StagedUploadState::Canceled,
            StagedUploadState::Failed,
        ] {
            uploads.set_state(id, state);
            assert!(is_expired(&refused(&uploads, &actor, id).await));
        }
    }

    #[tokio::test]
    async fn a_corrupt_file_ends_its_stream_and_fails() {
        let (uploads, actor, id) = staged();
        uploads.corrupt(id);
        let file = uploads.claim(&actor, id, PURPOSE, &TARGET).await.unwrap();

        let chunks: Vec<_> = file.body.collect().await;

        assert!(matches!(
            chunks.last(),
            Some(Err(UseCaseError::Domain(DomainError::Rule {
                code: "upload_corrupt",
                ..
            })))
        ));
        assert_eq!(uploads.state(id), Some(StagedUploadState::Failed));
        uploads.release(&file.claim).await.unwrap();
        assert_eq!(uploads.state(id), Some(StagedUploadState::Failed));
    }

    #[tokio::test]
    async fn a_failing_settle_or_release_keeps_the_claim() {
        let (uploads, actor, id) = staged();
        let file = uploads.claim(&actor, id, PURPOSE, &TARGET).await.unwrap();
        uploads.fail_settles(true);
        uploads.fail_releases(true);

        assert!(uploads.settle(&file.claim).await.is_err());
        assert!(uploads.release(&file.claim).await.is_err());
        assert_eq!(uploads.state(id), Some(StagedUploadState::Claimed));
    }
}
