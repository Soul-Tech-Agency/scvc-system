use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::token::PreviewKey;
use super::{
    NotChargedInput, READ_PERMISSION, check, claims, offset_summary, preview_stale,
    require_owner_on_screen, title_summary,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::settlement::settlement_json;
use crate::application::usecases::title::{TitleView, label_ids};
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};

pub struct RegisterNotChargedRequest {
    pub input: NotChargedInput,
    pub preview_token: String,
}

pub struct RegisterNotChargedResponse {
    pub data: TitleView,
    pub labels: Labels,
}

pub struct RegisterNotChargedUseCase {
    repositories: Repositories,
    ports: Ports,
    key: PreviewKey,
}

impl RegisterNotChargedUseCase {
    pub fn new(repositories: Repositories, ports: Ports, key: PreviewKey) -> Self {
        Self {
            repositories,
            ports,
            key,
        }
    }

    /// A2.3: one commit writes the offset, its settlements (oldest due first) and the title's new
    /// version, with no account and no transaction. The token must match what was previewed now.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterNotChargedRequest,
    ) -> Result<RegisterNotChargedResponse, UseCaseError> {
        let user_id = require_owner_on_screen(actor)?;
        let input = request.input;
        let checked = check(&self.repositories, actor, user_id, &input).await?;
        if !self.key.verify(
            &request.preview_token,
            &claims(actor, user_id, &checked, &input),
            Utc::now(),
        ) {
            return Err(preview_stale());
        }

        let offset = &checked.planned.offset;
        let action = ActionPerformed::new(
            actor,
            "finance.title.not_charged",
            "title",
            checked.title.id(),
        )
        .after(json!({
            "title": title_summary(&checked.title),
            "offset": offset_summary(offset),
            "reason": offset.reason(),
            "open_before": checked.title.open_amount(),
            "open_after": checked.after.open_amount(),
            "settlements": checked
                .planned
                .settlements
                .iter()
                .map(settlement_json)
                .collect::<Vec<_>>(),
        }))
        .personal_fields(["/reason", "/title/description"])
        .read_permission(READ_PERMISSION)
        .subject_ids(checked.title.partner_id());
        let mut changes = Changes::audited(action);
        changes.titles.push(Stored::Changed(checked.after));
        changes.offsets.push(Stored::New(checked.planned.offset));
        changes
            .settlements
            .extend(checked.planned.settlements.into_iter().map(Stored::New));
        self.repositories.unit_of_work.commit(changes).await?;

        let company_id = actor.company_id();
        let title = self
            .repositories
            .titles
            .find(company_id, input.title_id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        let settlements = self
            .repositories
            .settlements
            .of_title(company_id, title.id())
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            company_id,
            crate::application::usecases::title::with_not_charged_history(
                label_ids(std::iter::once(&title), &settlements),
                &title,
            ),
        )
        .await?;
        Ok(RegisterNotChargedResponse {
            data: TitleView { title, settlements },
            labels,
        })
    }
}
