use std::fmt;

use async_trait::async_trait;
use uuid::Uuid;

use super::{ByteStream, MediaType, UploadPurpose};
use crate::actor::Actor;
use crate::error::{Detailed, DetailedStatus, DomainError, UseCaseError};

/// The files sent in parts and not yet handed to their record (ADR 0029 D2, D5): a target route
/// claims one in place of its `file` part, reads it as one stream, and settles it after its own
/// commit or releases it when nothing was saved.
#[async_trait]
pub trait StagedUploads: Send + Sync {
    /// Takes the staged file of this user, company, purpose and target for 15 minutes. The body
    /// ends with `upload_corrupt` when the bytes don't match the declared size and SHA-256.
    async fn claim(
        &self,
        actor: &Actor,
        id: Uuid,
        purpose: UploadPurpose,
        target: &UploadTargetKey,
    ) -> Result<StagedFile, UseCaseError>;

    /// Ends the upload after the route's commit. A claim no longer held changes nothing.
    async fn settle(&self, claim: &StagedClaim) -> Result<(), UseCaseError>;

    /// Gives the upload back, to be claimed again. A claim no longer held changes nothing.
    async fn release(&self, claim: &StagedClaim) -> Result<(), UseCaseError>;
}

/// The checks a target route runs before its body, run when the upload is opened (ADR 0029 D2):
/// read-only, with the route's own codes and texts. One implementation per purpose.
#[async_trait]
pub trait UploadPrecheck: Send + Sync {
    async fn check(
        &self,
        actor: &Actor,
        target: &serde_json::Value,
        size_bytes: u64,
    ) -> Result<UploadTargetKey, UseCaseError>;
}

/// The SHA-256 of a target's canonical form, computed the same way by the precheck and by the
/// route, so a staged file is bound to one record.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct UploadTargetKey(pub [u8; 32]);

impl fmt::Debug for UploadTargetKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("UploadTargetKey(..)")
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct StagedClaim {
    pub upload_id: Uuid,
    pub lease_id: Uuid,
}

impl fmt::Debug for StagedClaim {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("StagedClaim(..)")
    }
}

pub struct StagedFile {
    pub claim: StagedClaim,
    /// Declared by the browser; it holds only once `body` ends without an error.
    pub size_bytes: u64,
    /// Declared by the browser; it holds only once `body` ends without an error.
    pub sha256: [u8; 32],
    pub media_type: MediaType,
    pub body: ByteStream,
}

impl fmt::Debug for StagedFile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StagedFile")
            .field("size_bytes", &self.size_bytes)
            .field("media_type", &self.media_type)
            .finish_non_exhaustive()
    }
}

/// The member an upload belongs to: only a user session sends files in parts, never an
/// integration key, the system or the assistant.
pub fn upload_member(actor: &Actor) -> Result<Uuid, UseCaseError> {
    let user_id = actor.caller().require_user()?;
    if actor.caller().assistant_connection_id().is_some() {
        return Err(UseCaseError::Forbidden("user"));
    }
    Ok(user_id)
}

/// The refusals of a claim, the same in every implementation of `StagedUploads`.
pub struct StagedRefusal;

impl StagedRefusal {
    pub fn not_found() -> UseCaseError {
        Detailed::new(
            DetailedStatus::NotFound,
            "not_found",
            "Envio não encontrado. Selecione o arquivo de novo.",
        )
        .with_field("upload_id")
        .into()
    }

    pub fn other_target() -> UseCaseError {
        DomainError::Invalid {
            field: "upload_id",
            message: "Este envio é de outro arquivo ou registro. Selecione o arquivo de novo."
                .to_string(),
        }
        .into()
    }

    pub fn incomplete() -> UseCaseError {
        UseCaseError::Conflict {
            code: "upload_incomplete",
            message: "O arquivo ainda não terminou de ser enviado.".to_string(),
        }
    }

    pub fn in_use() -> UseCaseError {
        UseCaseError::Conflict {
            code: "upload_in_use",
            message: "Este arquivo já está sendo anexado. Aguarde um instante.".to_string(),
        }
    }

    pub fn expired() -> UseCaseError {
        Detailed::new(
            DetailedStatus::Gone,
            "upload_expired",
            "O envio expirou. Selecione o arquivo de novo.",
        )
        .into()
    }

    pub fn corrupt() -> UseCaseError {
        DomainError::Rule {
            code: "upload_corrupt",
            message: "Não foi possível conferir o arquivo. Envie de novo.".to_string(),
        }
        .into()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use futures_util::StreamExt;

    use super::*;

    #[test]
    fn only_a_user_session_owns_an_upload() {
        let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
        let member = Actor::user(None, user_id, company_id, true, BTreeSet::new());

        assert_eq!(upload_member(&member).unwrap(), user_id);
        for refused in [
            member.with_assistant_connection(Uuid::now_v7()),
            Actor::integration(None, Uuid::now_v7(), company_id, BTreeSet::new()),
            Actor::system(None, company_id),
        ] {
            assert!(matches!(
                upload_member(&refused),
                Err(UseCaseError::Forbidden("user"))
            ));
        }
    }

    #[test]
    fn neither_the_digest_nor_the_ids_reach_a_debug_text() {
        let file = StagedFile {
            claim: StagedClaim {
                upload_id: Uuid::now_v7(),
                lease_id: Uuid::now_v7(),
            },
            size_bytes: 5,
            sha256: [7; 32],
            media_type: MediaType::Pdf,
            body: futures_util::stream::empty().boxed(),
        };

        assert_eq!(
            format!("{file:?}"),
            "StagedFile { size_bytes: 5, media_type: Pdf, .. }"
        );
        assert_eq!(format!("{:?}", file.claim), "StagedClaim(..)");
        assert_eq!(
            format!("{:?}", UploadTargetKey([7; 32])),
            "UploadTargetKey(..)"
        );
    }

    #[cfg(feature = "http")]
    #[test]
    fn each_refusal_answers_its_status() {
        use axum::http::StatusCode;
        use axum::response::IntoResponse;

        for (error, status) in [
            (StagedRefusal::not_found(), StatusCode::NOT_FOUND),
            (
                StagedRefusal::other_target(),
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (StagedRefusal::incomplete(), StatusCode::CONFLICT),
            (StagedRefusal::in_use(), StatusCode::CONFLICT),
            (StagedRefusal::expired(), StatusCode::GONE),
            (StagedRefusal::corrupt(), StatusCode::UNPROCESSABLE_ENTITY),
        ] {
            assert_eq!(error.into_response().status(), status);
        }
    }
}
