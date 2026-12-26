use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::company_logo::CompanyLogo;

/// Builds the audit record from the logo there was, read under the company's lock.
pub type MakeAction<'a> = &'a (dyn Fn(Option<&CompanyLogo>) -> ActionPerformed + Send + Sync);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogoSet {
    /// Recorded, with the logo it replaced.
    Saved(Option<CompanyLogo>),
    /// The company already has this same file: nothing was written.
    Same(CompanyLogo),
    /// The company doesn't exist or was removed.
    NoCompany,
}

#[async_trait]
pub trait CompanyLogoRepository: Send + Sync {
    /// The logo of a company not removed.
    async fn find(&self, company_id: Uuid) -> Result<Option<CompanyLogo>, RepositoryError>;

    /// The logos of these companies, removed ones included.
    async fn find_many(&self, company_ids: &[Uuid]) -> Result<Vec<CompanyLogo>, RepositoryError>;

    async fn company_is_active(&self, company_id: Uuid) -> Result<bool, RepositoryError>;

    /// Whether this file is the company's logo, after any change under way ends.
    async fn is_saved(&self, company_id: Uuid, file_id: Uuid) -> Result<bool, RepositoryError>;

    async fn set(
        &self,
        logo: &CompanyLogo,
        action: MakeAction<'_>,
    ) -> Result<LogoSet, RepositoryError>;

    /// Removes the logo and answers it, or `None` when there was none.
    async fn remove(
        &self,
        company_id: Uuid,
        action: MakeAction<'_>,
    ) -> Result<Option<CompanyLogo>, RepositoryError>;
}
