#[cfg(test)]
mod tests;

use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use futures_util::future::try_join_all;
use sha2::{Digest, Sha256};
use shared_kernel::storage::{
    ByteStream, FileStorage, MediaType, StagedClaim, StagedFile, StagedRefusal, StagedUploads,
    UploadPurpose, UploadTargetKey, upload_member,
};
use shared_kernel::{
    Actor, CONTENTION, Detailed, DetailedStatus, RepositoryError, UseCaseError, contention,
    root_cause,
};
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, PgPool, Row};
use uuid::Uuid;

/// Every part but the last has this size (ADR 0029 D1).
pub const PART_SIZE: u64 = 1024 * 1024;
/// The first key of the per-user advisory lock taken when an upload is opened ("upld").
const OPEN_LOCK: i32 = 0x7570_6c64;
const OPENS_PER_HOUR: i64 = 200;
/// The most that the uploads of one member hold together, in every company (ADR 0029 D4 step 6).
pub const BYTES_IN_FLIGHT: u64 = 100 * 1024 * 1024;
const CLAIM_TRIES: usize = 2;
const DELETES_AT_ONCE: usize = 8;
/// How long a cancel waits for the storage before it leaves the parts to the sweep.
const CLEAN_LIMIT: Duration = Duration::from_secs(10);
const STAGED_MEDIA: &[MediaType] = &[
    MediaType::Jpeg,
    MediaType::Png,
    MediaType::Webp,
    MediaType::Mp4,
    MediaType::QuickTime,
    MediaType::Webm,
    MediaType::Pdf,
    MediaType::Xml,
    MediaType::Zip,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    Open,
    Complete,
    Claimed,
    Settled,
    Expired,
    Canceled,
    Failed,
}

impl SessionState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Complete => "complete",
            Self::Claimed => "claimed",
            Self::Settled => "settled",
            Self::Expired => "expired",
            Self::Canceled => "canceled",
            Self::Failed => "failed",
        }
    }

    pub fn is_live(self) -> bool {
        matches!(self, Self::Open | Self::Complete | Self::Claimed)
    }
}

impl FromStr for SessionState {
    type Err = RepositoryError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        [
            Self::Open,
            Self::Complete,
            Self::Claimed,
            Self::Settled,
            Self::Expired,
            Self::Canceled,
            Self::Failed,
        ]
        .into_iter()
        .find(|state| state.as_str() == value)
        .ok_or_else(|| unexpected("unknown upload state"))
    }
}

/// The member and the company an upload belongs to: every query of a session filters by both.
#[derive(Clone, Copy)]
pub struct UploadOwner {
    user_id: Uuid,
    company_id: Uuid,
}

impl UploadOwner {
    pub fn of(actor: &Actor) -> Result<Self, UseCaseError> {
        Ok(Self {
            user_id: upload_member(actor)?,
            company_id: actor.company_id(),
        })
    }
}

pub struct NewUpload {
    pub purpose: UploadPurpose,
    pub target: UploadTargetKey,
    pub size_bytes: u64,
    pub sha256: [u8; 32],
}

pub struct UploadSession {
    pub id: Uuid,
    pub purpose: UploadPurpose,
    pub size_bytes: u64,
    pub parts_total: i32,
    pub received: Vec<i32>,
    /// `Expired` as soon as `expires_at` passes, before the sweep writes it.
    pub state: SessionState,
    pub expires_at: DateTime<Utc>,
    media_type: Option<MediaType>,
}

impl UploadSession {
    /// The exact size of part `number`, or `None` when the upload has no such part.
    pub fn part_size(&self, number: i32) -> Option<u64> {
        if !(1..=self.parts_total).contains(&number) {
            return None;
        }
        let before = u64::from(number.unsigned_abs() - 1) * PART_SIZE;
        Some((self.size_bytes - before).min(PART_SIZE))
    }

    pub fn first_part_passed(&self) -> bool {
        self.media_type.is_some()
    }
}

pub enum OpenedUpload {
    New(UploadSession),
    Resumed(UploadSession),
}

pub struct LiveUpload {
    pub id: Uuid,
    pub purpose: UploadPurpose,
    pub size_bytes: u64,
    pub received_bytes: u64,
    pub state: SessionState,
    pub last_activity_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

/// What a member's uploads hold of `BYTES_IN_FLIGHT`: in the company at hand and in the others.
pub struct HeldRoom {
    pub here: u64,
    pub elsewhere: u64,
}

pub struct UploadPart {
    pub number: i32,
    pub sha256: [u8; 32],
    pub bytes: Bytes,
    /// Set for part 1 only: the type read from its bytes.
    pub media_type: Option<MediaType>,
}

enum Recorded {
    Stored,
    Ended,
    OtherContent,
}

enum ClaimRefusal {
    Final(UseCaseError),
    Claimable,
}

pub fn part_key(company_id: Uuid, upload_id: Uuid, number: i32) -> String {
    format!("upload/{company_id}/{upload_id}.{number}")
}

/// Deletes every key the upload may have written: its parts, and an object left before its row.
pub async fn delete_parts(
    file_storage: &dyn FileStorage,
    company_id: Uuid,
    id: Uuid,
    parts_total: i32,
) -> Result<(), UseCaseError> {
    let mut numbers = 1..=parts_total;
    loop {
        let deletes: Vec<_> =
            numbers
                .by_ref()
                .take(DELETES_AT_ONCE)
                .map(|number| async move {
                    file_storage.delete(&part_key(company_id, id, number)).await
                })
                .collect();
        if deletes.is_empty() {
            return Ok(());
        }
        try_join_all(deletes).await?;
    }
}

pub fn other_content() -> UseCaseError {
    UseCaseError::Conflict {
        code: "conflict",
        message: "Esta parte já foi recebida com outro conteúdo. Selecione o arquivo de novo."
            .to_string(),
    }
}

fn unexpected(message: &'static str) -> RepositoryError {
    RepositoryError::Unexpected(message.into())
}

fn database(error: sqlx::Error) -> UseCaseError {
    RepositoryError::from(error).into()
}

/// The answer when another open of the same member holds the lock for too long.
fn busy(error: sqlx::Error) -> UseCaseError {
    match contention(error.into()) {
        RepositoryError::Conflict(what) if what == CONTENTION => Detailed::new(
            DetailedStatus::ServiceUnavailable,
            "busy",
            "Muitos arquivos sendo enviados agora. Tente novamente em instantes.",
        )
        .into(),
        other => other.into(),
    }
}

fn media_type(mime: &str) -> Result<MediaType, RepositoryError> {
    STAGED_MEDIA
        .iter()
        .copied()
        .find(|media| media.mime() == mime)
        .ok_or_else(|| unexpected("unknown media type of an upload"))
}

fn size_of(row: &PgRow) -> Result<u64, UseCaseError> {
    let size: i64 = row.try_get("size_bytes").map_err(database)?;
    Ok(size.unsigned_abs())
}

fn session(row: &PgRow) -> Result<UploadSession, UseCaseError> {
    let state: SessionState = row.try_get::<&str, _>("state").map_err(database)?.parse()?;
    let overdue: bool = row.try_get("overdue").map_err(database)?;
    Ok(UploadSession {
        id: row.try_get("id").map_err(database)?,
        purpose: row
            .try_get::<&str, _>("purpose")
            .map_err(database)?
            .parse()?,
        size_bytes: size_of(row)?,
        parts_total: row.try_get("parts_total").map_err(database)?,
        received: row.try_get("received").map_err(database)?,
        state: if overdue {
            SessionState::Expired
        } else {
            state
        },
        expires_at: row.try_get("expires_at").map_err(database)?,
        media_type: row
            .try_get::<Option<&str>, _>("media_type")
            .map_err(database)?
            .map(media_type)
            .transpose()?,
    })
}

fn live_upload(row: &PgRow) -> Result<LiveUpload, UseCaseError> {
    let received: i64 = row.try_get("received_bytes").map_err(database)?;
    Ok(LiveUpload {
        id: row.try_get("id").map_err(database)?,
        purpose: row
            .try_get::<&str, _>("purpose")
            .map_err(database)?
            .parse()?,
        size_bytes: size_of(row)?,
        received_bytes: received.unsigned_abs(),
        state: row.try_get::<&str, _>("state").map_err(database)?.parse()?,
        last_activity_at: row.try_get("last_activity_at").map_err(database)?,
        expires_at: row.try_get("expires_at").map_err(database)?,
    })
}

/// The files sent in parts, over the schema `upload` and one object per part (ADR 0029 D4, D5).
#[derive(Clone)]
pub struct PgStagedUploads {
    pool: PgPool,
    file_storage: Arc<dyn FileStorage>,
}

impl PgStagedUploads {
    pub fn new(pool: PgPool, file_storage: Arc<dyn FileStorage>) -> Self {
        Self { pool, file_storage }
    }

    /// Opens an upload, or answers the live one of the same file on the same target. One
    /// transaction under the member's lock, so two tabs never pass a budget together.
    pub async fn open(
        &self,
        owner: UploadOwner,
        upload: &NewUpload,
    ) -> Result<OpenedUpload, UseCaseError> {
        let mut transaction = self.pool.begin().await.map_err(database)?;
        sqlx::query("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *transaction)
            .await
            .map_err(database)?;
        sqlx::query("SELECT pg_advisory_xact_lock($1, hashtext($2::text))")
            .bind(OPEN_LOCK)
            .bind(owner.user_id.to_string())
            .execute(&mut *transaction)
            .await
            .map_err(busy)?;
        expire_same_file(&mut transaction, owner, upload).await?;
        if let Some(live) = live_session(&mut transaction, owner, upload).await? {
            transaction.commit().await.map_err(database)?;
            return Ok(OpenedUpload::Resumed(live));
        }
        check_budgets(&mut transaction, owner, upload.size_bytes).await?;
        let inserted = sqlx::query(INSERT_SESSION)
            .bind(Uuid::now_v7())
            .bind(owner.company_id)
            .bind(owner.user_id)
            .bind(upload.purpose.as_str())
            .bind(&upload.target.0[..])
            .bind(upload.size_bytes.cast_signed())
            .bind(&upload.sha256[..])
            .execute(&mut *transaction)
            .await
            .map_err(database)?
            .rows_affected();
        let live = live_session(&mut transaction, owner, upload)
            .await?
            .ok_or_else(|| unexpected("an opened upload has no live session"))?;
        transaction.commit().await.map_err(database)?;
        Ok(if inserted == 1 {
            OpenedUpload::New(live)
        } else {
            OpenedUpload::Resumed(live)
        })
    }

    pub async fn find(
        &self,
        owner: UploadOwner,
        id: Uuid,
    ) -> Result<Option<UploadSession>, UseCaseError> {
        sqlx::query(FIND_SESSION)
            .bind(id)
            .bind(owner.company_id)
            .bind(owner.user_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(database)?
            .as_ref()
            .map(session)
            .transpose()
    }

    /// The member's live uploads in the company, the largest first and at most 100, and the room
    /// that all of the member's uploads hold.
    pub async fn live(
        &self,
        owner: UploadOwner,
    ) -> Result<(Vec<LiveUpload>, HeldRoom), UseCaseError> {
        let mut connection = self.pool.acquire().await.map_err(database)?;
        let live = sqlx::query(LIVE_UPLOADS)
            .bind(owner.user_id)
            .bind(owner.company_id)
            .fetch_all(&mut *connection)
            .await
            .map_err(database)?
            .iter()
            .map(live_upload)
            .collect::<Result<Vec<_>, _>>()?;
        Ok((live, held_room(&mut connection, owner).await?))
    }

    /// The digest of a part already stored.
    pub async fn part_digest(
        &self,
        id: Uuid,
        number: i32,
    ) -> Result<Option<Vec<u8>>, UseCaseError> {
        sqlx::query_scalar("SELECT sha256 FROM upload.parts WHERE session_id = $1 AND number = $2")
            .bind(id)
            .bind(number)
            .fetch_optional(&self.pool)
            .await
            .map_err(database)
    }

    /// Ends an upload whose first part was refused. An upload with a first part already accepted
    /// is left alone.
    pub async fn refuse_first_part(
        &self,
        owner: UploadOwner,
        id: Uuid,
    ) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE upload.sessions SET state = 'failed', ended_at = now()
             WHERE id = $1 AND company_id = $2 AND user_id = $3
               AND state = 'open' AND media_type IS NULL",
        )
        .bind(id)
        .bind(owner.company_id)
        .bind(owner.user_id)
        .execute(&self.pool)
        .await
        .map_err(database)?;
        Ok(())
    }

    /// Writes the part's object, then records it. An object left without its row is deleted by
    /// the sweep, with every other key of the upload; only that of an upload that no longer
    /// exists is deleted here.
    pub async fn store_part(
        &self,
        owner: UploadOwner,
        id: Uuid,
        part: UploadPart,
    ) -> Result<(), UseCaseError> {
        let key = part_key(owner.company_id, id, part.number);
        let body = futures_util::stream::iter([Ok(part.bytes.clone())]).boxed();
        self.file_storage.put(&key, body).await?;

        let refusal = match self.record_part(owner, id, &part).await {
            Ok(Recorded::Stored) => return Ok(()),
            Ok(Recorded::OtherContent) => return Err(other_content()),
            Ok(Recorded::Ended) => StagedRefusal::expired(),
            Err(error) => error,
        };
        match self.exists(id).await {
            Ok(true) => {}
            Ok(false) => self.discard(&key).await,
            Err(error) => {
                tracing::warn!(error = %error, "could not tell whether a part's upload still exists; its object is kept");
            }
        }
        Err(refusal)
    }

    async fn exists(&self, id: Uuid) -> Result<bool, UseCaseError> {
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM upload.sessions WHERE id = $1)")
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .map_err(database)
    }

    async fn record_part(
        &self,
        owner: UploadOwner,
        id: Uuid,
        part: &UploadPart,
    ) -> Result<Recorded, UseCaseError> {
        let mut transaction = self.pool.begin().await.map_err(database)?;
        let live: Option<bool> = sqlx::query_scalar(
            "SELECT state IN ('open', 'complete', 'claimed') AND expires_at > now()
             FROM upload.sessions
             WHERE id = $1 AND company_id = $2 AND user_id = $3
             FOR NO KEY UPDATE",
        )
        .bind(id)
        .bind(owner.company_id)
        .bind(owner.user_id)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(database)?;
        if live != Some(true) {
            return Ok(Recorded::Ended);
        }

        let size = i32::try_from(part.bytes.len()).map_err(|_| unexpected("a part too large"))?;
        let inserted = sqlx::query(
            "INSERT INTO upload.parts (session_id, number, size_bytes, sha256, received_at)
             VALUES ($1, $2, $3, $4, now())
             ON CONFLICT (session_id, number) DO NOTHING",
        )
        .bind(id)
        .bind(part.number)
        .bind(size)
        .bind(&part.sha256[..])
        .execute(&mut *transaction)
        .await
        .map_err(database)?
        .rows_affected()
            == 1;
        if !inserted {
            let stored: Vec<u8> = sqlx::query_scalar(
                "SELECT sha256 FROM upload.parts WHERE session_id = $1 AND number = $2",
            )
            .bind(id)
            .bind(part.number)
            .fetch_one(&mut *transaction)
            .await
            .map_err(database)?;
            if stored == part.sha256 {
                return Ok(Recorded::Stored);
            }
            sqlx::query(
                "UPDATE upload.sessions SET state = 'failed', ended_at = now()
                 WHERE id = $1 AND state IN ('open', 'complete')",
            )
            .bind(id)
            .execute(&mut *transaction)
            .await
            .map_err(database)?;
            transaction.commit().await.map_err(database)?;
            return Ok(Recorded::OtherContent);
        }

        sqlx::query(
            "UPDATE upload.sessions
             SET media_type = COALESCE($2, media_type),
                 expires_at = CASE WHEN $2 IS NULL THEN expires_at
                                   ELSE created_at + interval '24 hours' END,
                 state = CASE WHEN (SELECT count(*) FROM upload.parts WHERE session_id = $1) = parts_total
                              THEN 'complete' ELSE state END
             WHERE id = $1 AND state = 'open'",
        )
        .bind(id)
        .bind(part.media_type.map(MediaType::mime))
        .execute(&mut *transaction)
        .await
        .map_err(database)?;
        transaction.commit().await.map_err(database)?;
        Ok(Recorded::Stored)
    }

    async fn discard(&self, key: &str) {
        if let Err(error) = self.file_storage.delete(key).await {
            tracing::error!(error = %error, "a part of an upload that no longer exists was not deleted");
        }
    }

    /// Cancels a live upload that is not claimed, and deletes the parts of any that ended, so its
    /// room is free at once. The parts that the storage does not delete now stay for the sweep, and
    /// so does one still arriving: only the sweep marks the upload as cleaned.
    pub async fn cancel(&self, owner: UploadOwner, id: Uuid) -> Result<(), UseCaseError> {
        self.end(owner, id).await?;
        let left = match tokio::time::timeout(CLEAN_LIMIT, self.empty(owner, id)).await {
            Ok(Ok(())) => return Ok(()),
            Ok(Err(error)) => error.to_string(),
            Err(elapsed) => elapsed.to_string(),
        };
        tracing::warn!(error = %left, "the parts of a canceled upload were left to the sweep");
        Ok(())
    }

    async fn empty(&self, owner: UploadOwner, id: Uuid) -> Result<(), UseCaseError> {
        let ended: Option<i32> = sqlx::query_scalar(
            "SELECT parts_total FROM upload.sessions
             WHERE id = $1 AND company_id = $2 AND user_id = $3
               AND ended_at IS NOT NULL AND cleaned_at IS NULL
               AND EXISTS (SELECT 1 FROM upload.parts WHERE session_id = sessions.id)",
        )
        .bind(id)
        .bind(owner.company_id)
        .bind(owner.user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(database)?;
        let Some(parts_total) = ended else {
            return Ok(());
        };
        delete_parts(
            self.file_storage.as_ref(),
            owner.company_id,
            id,
            parts_total,
        )
        .await?;
        sqlx::query("DELETE FROM upload.parts WHERE session_id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(database)?;
        Ok(())
    }

    async fn end(&self, owner: UploadOwner, id: Uuid) -> Result<(), UseCaseError> {
        for _ in 0..CLAIM_TRIES {
            let canceled = sqlx::query(
                "UPDATE upload.sessions SET state = 'canceled', ended_at = now()
                 WHERE id = $1 AND company_id = $2 AND user_id = $3
                   AND state IN ('open', 'complete')",
            )
            .bind(id)
            .bind(owner.company_id)
            .bind(owner.user_id)
            .execute(&self.pool)
            .await
            .map_err(database)?
            .rows_affected();
            if canceled == 1 {
                return Ok(());
            }
            let state: Option<String> = sqlx::query_scalar(
                "SELECT state FROM upload.sessions
                 WHERE id = $1 AND company_id = $2 AND user_id = $3",
            )
            .bind(id)
            .bind(owner.company_id)
            .bind(owner.user_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(database)?;
            match state.as_deref().map(str::parse).transpose()? {
                None => return Err(UseCaseError::NotFound("upload")),
                Some(SessionState::Claimed) => return Err(StagedRefusal::in_use()),
                Some(SessionState::Open | SessionState::Complete) => {}
                Some(_) => return Ok(()),
            }
        }
        Err(StagedRefusal::in_use())
    }

    async fn claim_refusal(
        &self,
        owner: UploadOwner,
        id: Uuid,
        purpose: UploadPurpose,
        target: &UploadTargetKey,
    ) -> Result<ClaimRefusal, UseCaseError> {
        let Some(row) = sqlx::query(
            "SELECT state, purpose = $4 AND target_key = $5 AS same_target,
                    expires_at <= now() AS overdue,
                    COALESCE(leased_until >= now(), false) AS leased
             FROM upload.sessions
             WHERE id = $1 AND company_id = $2 AND user_id = $3",
        )
        .bind(id)
        .bind(owner.company_id)
        .bind(owner.user_id)
        .bind(purpose.as_str())
        .bind(&target.0[..])
        .fetch_optional(&self.pool)
        .await
        .map_err(database)?
        else {
            return Ok(ClaimRefusal::Final(StagedRefusal::not_found()));
        };
        let same_target: bool = row.try_get("same_target").map_err(database)?;
        let overdue: bool = row.try_get("overdue").map_err(database)?;
        let leased: bool = row.try_get("leased").map_err(database)?;
        let state: SessionState = row.try_get::<&str, _>("state").map_err(database)?.parse()?;
        Ok(match state {
            _ if !same_target => ClaimRefusal::Final(StagedRefusal::other_target()),
            SessionState::Claimed if leased => ClaimRefusal::Final(StagedRefusal::in_use()),
            _ if overdue || !state.is_live() => ClaimRefusal::Final(StagedRefusal::expired()),
            SessionState::Open => ClaimRefusal::Final(StagedRefusal::incomplete()),
            _ => ClaimRefusal::Claimable,
        })
    }

    fn body(&self, claim: StagedClaim, owner: UploadOwner, expected: Expected) -> ByteStream {
        let reading = Reading {
            uploads: self.clone(),
            claim,
            owner,
            expected,
            next_part: 1,
            part: None,
            size: 0,
            digest: Sha256::new(),
        };
        futures_util::stream::unfold(Some(reading), |reading| async move {
            let mut reading = reading?;
            match reading.next().await {
                Ok(Some(chunk)) => Some((Ok(chunk), Some(reading))),
                Ok(None) => None,
                Err(error) => Some((Err(error), None)),
            }
        })
        .boxed()
    }

    async fn fail_claim(&self, claim: &StagedClaim) {
        let failed = sqlx::query(
            "UPDATE upload.sessions
             SET state = 'failed', ended_at = now(), lease_id = NULL, leased_until = NULL
             WHERE id = $1 AND lease_id = $2 AND state = 'claimed'",
        )
        .bind(claim.upload_id)
        .bind(claim.lease_id)
        .execute(&self.pool)
        .await;
        if let Err(error) = failed {
            tracing::error!(error = %root_cause(&error), "a corrupt upload could not be marked as failed");
        }
    }
}

struct Expected {
    parts_total: i32,
    size_bytes: u64,
    sha256: Vec<u8>,
}

struct Reading {
    uploads: PgStagedUploads,
    claim: StagedClaim,
    owner: UploadOwner,
    expected: Expected,
    next_part: i32,
    part: Option<ByteStream>,
    size: u64,
    digest: Sha256,
}

impl Reading {
    async fn next(&mut self) -> Result<Option<Bytes>, UseCaseError> {
        loop {
            if let Some(part) = &mut self.part {
                if let Some(chunk) = part.next().await {
                    let chunk = chunk?;
                    self.size += chunk.len() as u64;
                    if self.size > self.expected.size_bytes {
                        return Err(self.corrupt().await);
                    }
                    self.digest.update(&chunk);
                    return Ok(Some(chunk));
                }
                self.part = None;
            }
            if self.next_part > self.expected.parts_total {
                let digest = self.digest.finalize_reset();
                if self.size != self.expected.size_bytes || digest[..] != self.expected.sha256[..] {
                    return Err(self.corrupt().await);
                }
                return Ok(None);
            }
            let key = part_key(self.owner.company_id, self.claim.upload_id, self.next_part);
            match self.uploads.file_storage.get(&key).await? {
                Some(file) => self.part = Some(file.body),
                None => return Err(self.corrupt().await),
            }
            self.next_part += 1;
        }
    }

    async fn corrupt(&mut self) -> UseCaseError {
        self.uploads.fail_claim(&self.claim).await;
        StagedRefusal::corrupt()
    }
}

#[async_trait]
impl StagedUploads for PgStagedUploads {
    async fn claim(
        &self,
        actor: &Actor,
        id: Uuid,
        purpose: UploadPurpose,
        target: &UploadTargetKey,
    ) -> Result<StagedFile, UseCaseError> {
        let owner = UploadOwner::of(actor)?;
        for _ in 0..CLAIM_TRIES {
            let claim = StagedClaim {
                upload_id: id,
                lease_id: Uuid::now_v7(),
            };
            let claimed = sqlx::query(CLAIM_SESSION)
                .bind(id)
                .bind(owner.company_id)
                .bind(owner.user_id)
                .bind(purpose.as_str())
                .bind(&target.0[..])
                .bind(claim.lease_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(database)?;
            if let Some(row) = claimed {
                let sha256: Vec<u8> = row.try_get("sha256").map_err(database)?;
                let expected = Expected {
                    parts_total: row.try_get("parts_total").map_err(database)?,
                    size_bytes: size_of(&row)?,
                    sha256: sha256.clone(),
                };
                return Ok(StagedFile {
                    claim,
                    size_bytes: expected.size_bytes,
                    sha256: sha256
                        .try_into()
                        .map_err(|_| unexpected("an upload digest of another length"))?,
                    media_type: media_type(row.try_get("media_type").map_err(database)?)?,
                    body: self.body(claim, owner, expected),
                });
            }
            if let ClaimRefusal::Final(refusal) =
                self.claim_refusal(owner, id, purpose, target).await?
            {
                return Err(refusal);
            }
        }
        Err(StagedRefusal::in_use())
    }

    async fn settle(&self, claim: &StagedClaim) -> Result<(), UseCaseError> {
        let settled = sqlx::query(
            "UPDATE upload.sessions
             SET state = 'settled', settled_at = now(), ended_at = now(),
                 lease_id = NULL, leased_until = NULL
             WHERE id = $1 AND lease_id = $2 AND state = 'claimed'",
        )
        .bind(claim.upload_id)
        .bind(claim.lease_id)
        .execute(&self.pool)
        .await
        .map_err(database)?
        .rows_affected();
        if settled == 0 {
            tracing::warn!("a settled upload had already lost its lease: nothing changed");
        }
        Ok(())
    }

    async fn release(&self, claim: &StagedClaim) -> Result<(), UseCaseError> {
        let released = sqlx::query(
            "UPDATE upload.sessions
             SET state = 'complete', lease_id = NULL, leased_until = NULL
             WHERE id = $1 AND lease_id = $2 AND state = 'claimed'",
        )
        .bind(claim.upload_id)
        .bind(claim.lease_id)
        .execute(&self.pool)
        .await
        .map_err(database)?
        .rows_affected();
        if released == 0 {
            tracing::warn!("a released upload had already lost its lease: nothing changed");
        }
        Ok(())
    }
}

pub(crate) const CLAIM_SESSION: &str = "UPDATE upload.sessions
     SET state = 'claimed', lease_id = $6, leased_until = now() + interval '15 minutes'
     WHERE id = $1 AND company_id = $2 AND user_id = $3 AND purpose = $4 AND target_key = $5
       AND (state = 'complete' OR (state = 'claimed' AND leased_until < now()))
       AND expires_at > now()
     RETURNING size_bytes, sha256, media_type, parts_total";

const EXPIRE_SAME_FILE: &str = "UPDATE upload.sessions
     SET state = 'expired', ended_at = now(), lease_id = NULL, leased_until = NULL
     WHERE user_id = $1 AND company_id = $2 AND purpose = $3 AND target_key = $4
       AND size_bytes = $5 AND sha256 = $6 AND state IN ('open', 'complete', 'claimed')
       AND expires_at <= now()
       AND (state <> 'claimed' OR leased_until < now())";

const INSERT_SESSION: &str = "INSERT INTO upload.sessions
       (id, company_id, user_id, purpose, target_key, size_bytes, sha256, part_size, parts_total,
        state, created_at, expires_at)
     VALUES ($1, $2, $3, $4, $5, $6, $7, 1048576, ($6 + 1048575) / 1048576,
             'open', now(), now() + interval '1 hour')
     ON CONFLICT (user_id, company_id, purpose, target_key, size_bytes, sha256)
       WHERE state IN ('open', 'complete', 'claimed') DO NOTHING";

macro_rules! select_session {
    ($condition:literal) => {
        concat!(
            "SELECT id, purpose, size_bytes, parts_total, media_type, state, expires_at,
                    expires_at <= now()
                      AND (state IN ('open', 'complete')
                           OR (state = 'claimed' AND leased_until < now())) AS overdue,
                    ARRAY(SELECT number FROM upload.parts
                          WHERE session_id = sessions.id ORDER BY number) AS received
             FROM upload.sessions
             WHERE ",
            $condition
        )
    };
}

const FIND_SESSION: &str = select_session!("id = $1 AND company_id = $2 AND user_id = $3");

const LIVE_SESSION: &str = select_session!(
    "user_id = $1 AND company_id = $2 AND purpose = $3 AND target_key = $4
       AND size_bytes = $5 AND sha256 = $6 AND state IN ('open', 'complete', 'claimed')"
);

const LIVE_UPLOADS: &str = "SELECT s.id, s.purpose, s.size_bytes, s.state, s.expires_at,
       COALESCE(p.received_bytes, 0)::bigint AS received_bytes,
       COALESCE(p.last_received_at, s.created_at) AS last_activity_at
     FROM upload.sessions s
     CROSS JOIN LATERAL (
       SELECT sum(size_bytes) AS received_bytes, max(received_at) AS last_received_at
       FROM upload.parts WHERE session_id = s.id) p
     WHERE s.user_id = $1 AND s.company_id = $2 AND s.state IN ('open', 'complete', 'claimed')
       AND (s.expires_at > now() OR s.leased_until >= now())
     ORDER BY s.size_bytes DESC, s.id
     LIMIT 100";

/// A live upload holds its whole size, and an ended one while it keeps a part. A settled one holds
/// nothing.
const HELD_ROOM: &str = "SELECT
       COALESCE(sum(size_bytes) FILTER (WHERE company_id = $2), 0)::bigint,
       COALESCE(sum(size_bytes) FILTER (WHERE company_id <> $2), 0)::bigint
     FROM upload.sessions
     WHERE user_id = $1 AND state <> 'settled' AND cleaned_at IS NULL
       AND (ended_at IS NULL
            OR EXISTS (SELECT 1 FROM upload.parts WHERE session_id = sessions.id))";

/// The same file past its deadline and not swept yet starts from zero (ADR 0029 D4 step 4). One
/// still claimed under a live lease is left alone.
async fn expire_same_file(
    connection: &mut PgConnection,
    owner: UploadOwner,
    upload: &NewUpload,
) -> Result<(), UseCaseError> {
    sqlx::query(EXPIRE_SAME_FILE)
        .bind(owner.user_id)
        .bind(owner.company_id)
        .bind(upload.purpose.as_str())
        .bind(&upload.target.0[..])
        .bind(upload.size_bytes.cast_signed())
        .bind(&upload.sha256[..])
        .execute(connection)
        .await
        .map_err(database)?;
    Ok(())
}

async fn live_session(
    connection: &mut PgConnection,
    owner: UploadOwner,
    upload: &NewUpload,
) -> Result<Option<UploadSession>, UseCaseError> {
    sqlx::query(LIVE_SESSION)
        .bind(owner.user_id)
        .bind(owner.company_id)
        .bind(upload.purpose.as_str())
        .bind(&upload.target.0[..])
        .bind(upload.size_bytes.cast_signed())
        .bind(&upload.sha256[..])
        .fetch_optional(connection)
        .await
        .map_err(database)?
        .as_ref()
        .map(session)
        .transpose()
}

async fn held_room(
    connection: &mut PgConnection,
    owner: UploadOwner,
) -> Result<HeldRoom, UseCaseError> {
    let (here, elsewhere): (i64, i64) = sqlx::query_as(HELD_ROOM)
        .bind(owner.user_id)
        .bind(owner.company_id)
        .fetch_one(connection)
        .await
        .map_err(database)?;
    Ok(HeldRoom {
        here: here.unsigned_abs(),
        elsewhere: elsewhere.unsigned_abs(),
    })
}

async fn check_budgets(
    connection: &mut PgConnection,
    owner: UploadOwner,
    size_bytes: u64,
) -> Result<(), UseCaseError> {
    let opens: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM upload.sessions
         WHERE user_id = $1 AND created_at > now() - interval '1 hour'",
    )
    .bind(owner.user_id)
    .fetch_one(&mut *connection)
    .await
    .map_err(database)?;
    if opens >= OPENS_PER_HOUR {
        return Err(UseCaseError::RateLimited {
            code: "too_many_requests",
            message: "Muitas tentativas. Tente novamente mais tarde.".to_string(),
        });
    }
    let room = held_room(connection, owner).await?;
    if room.here + room.elsewhere + size_bytes > BYTES_IN_FLIGHT {
        let message = if room.elsewhere > 0 {
            "Você já tem 100 MB de arquivos sendo enviados, contando os de outra companhia. Termine ou cancele um envio e tente de novo."
        } else {
            "Você já tem 100 MB de arquivos sendo enviados. Termine ou cancele um envio e tente de novo."
        };
        return Err(UseCaseError::RateLimited {
            code: "upload_budget",
            message: message.to_string(),
        });
    }
    Ok(())
}
