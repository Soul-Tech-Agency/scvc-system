use async_trait::async_trait;
use shared_kernel::storage::{
    StagedClaim, StagedFile, StagedRefusal, StagedUploads, UploadPurpose, UploadTargetKey,
    upload_member,
};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

pub(crate) struct NoStagedUploads;

#[async_trait]
impl StagedUploads for NoStagedUploads {
    async fn claim(
        &self,
        actor: &Actor,
        _id: Uuid,
        _purpose: UploadPurpose,
        _target: &UploadTargetKey,
    ) -> Result<StagedFile, UseCaseError> {
        upload_member(actor)?;
        Err(StagedRefusal::not_found())
    }

    async fn settle(&self, _claim: &StagedClaim) -> Result<(), UseCaseError> {
        Ok(())
    }

    async fn release(&self, _claim: &StagedClaim) -> Result<(), UseCaseError> {
        Ok(())
    }
}
