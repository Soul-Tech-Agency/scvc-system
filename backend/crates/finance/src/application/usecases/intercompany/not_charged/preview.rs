use std::sync::Arc;

use chrono::{NaiveDate, Utc};
use shared_kernel::{Actor, UseCaseError};

use super::{check, claims};
use crate::application::ports::owner_directory::OwnerDirectory;
use crate::application::usecases::Repositories;
use crate::application::usecases::not_charged::token::PreviewKey;
use crate::application::usecases::not_charged::{NotChargedInput, require_owner_on_screen};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::title_kind::TitleKind;

pub type PreviewIntercompanyNotChargedRequest = NotChargedInput;

/// The active company's side in full; of the other company, only its name and its title's kind.
pub struct IntercompanyNotChargedPreview {
    pub company_name: String,
    pub title: Title,
    pub open_after: i64,
    pub other_company_name: String,
    pub other_title_kind: TitleKind,
    pub amount: i64,
    pub settled_on: NaiveDate,
    pub reason: String,
    pub preview_token: String,
}

pub struct PreviewIntercompanyNotChargedResponse {
    pub data: IntercompanyNotChargedPreview,
}

pub struct PreviewIntercompanyNotChargedUseCase {
    repositories: Repositories,
    owners: Arc<dyn OwnerDirectory>,
    key: PreviewKey,
}

impl PreviewIntercompanyNotChargedUseCase {
    pub fn new(
        repositories: Repositories,
        owners: Arc<dyn OwnerDirectory>,
        key: PreviewKey,
    ) -> Self {
        Self {
            repositories,
            owners,
            key,
        }
    }

    /// Writes nothing. Closed to the assistant, as every route of the pair (A4).
    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewIntercompanyNotChargedRequest,
    ) -> Result<PreviewIntercompanyNotChargedResponse, UseCaseError> {
        let user_id = require_owner_on_screen(actor)?;
        let checked = check(
            &self.repositories,
            self.owners.as_ref(),
            actor,
            user_id,
            &request,
        )
        .await?;
        let preview_token = self
            .key
            .sign_now(&claims(actor, user_id, &checked, &request), Utc::now());
        Ok(PreviewIntercompanyNotChargedResponse {
            data: IntercompanyNotChargedPreview {
                open_after: checked.own.after.open_amount(),
                company_name: checked.own.company_name,
                title: checked.own.title,
                other_title_kind: checked.other.title.kind(),
                other_company_name: checked.other.company_name,
                amount: request.amount,
                settled_on: request.settled_on,
                reason: checked.reason.into_string(),
                preview_token,
            },
        })
    }
}
