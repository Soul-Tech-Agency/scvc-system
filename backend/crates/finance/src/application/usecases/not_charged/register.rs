use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::commission::{ConfirmedDebit, confirmed_debits, forgiven_marks};
use super::token::PreviewKey;
use super::{
    NotChargedInput, READ_PERMISSION, check, claims, offset_summary, preview_stale,
    require_owner_on_screen, title_summary,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::broker_debit::BROKER_DEBIT_ACTIVE;
use crate::application::usecases::broker_debit::charge::{Charge, charge};
use crate::application::usecases::brokerage::{bill_months, books_json, brokers, write_books};
use crate::application::usecases::period_lock;
use crate::application::usecases::settlement::marked_json;
use crate::application::usecases::title::{TitleView, label_ids};
use crate::application::usecases::{
    Labels, Ports, Repositories, attempt_of, load_labels, record_removed,
};
use crate::enterprise::entities::broker_debit::BrokerDebit;
use crate::enterprise::value_objects::broker_debit::BrokerDebitEventKind;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

pub struct RegisterNotChargedRequest {
    pub input: NotChargedInput,
    pub preview_token: String,
    pub retry: Option<RequestKey>,
}

pub struct RegisterNotChargedResponse {
    pub data: TitleView,
    pub labels: Labels,
    /// An earlier request with the same key saved it; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterNotChargedUseCase {
    repositories: Repositories,
    ports: Ports,
    key: PreviewKey,
    confirms_debits: bool,
}

impl RegisterNotChargedUseCase {
    pub fn new(repositories: Repositories, ports: Ports, key: PreviewKey) -> Self {
        Self {
            repositories,
            ports,
            key,
            confirms_debits: BROKER_DEBIT_ACTIVE,
        }
    }

    /// A2.3: one commit writes the offset, its settlements (oldest due first) and the title's new
    /// version, with no account and no transaction, and, when asked, the commission taken back
    /// with the broker's bill, and what he was already paid of it charged. The token must match what
    /// was previewed now.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterNotChargedRequest,
    ) -> Result<RegisterNotChargedResponse, UseCaseError> {
        let user_id = require_owner_on_screen(actor)?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;
        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, user_id, &request, attempt.as_ref()),
        )
        .await?;
        let replayed = match outcome {
            Outcome::Saved(()) => false,
            Outcome::Replayed(id) => {
                self.repositories
                    .settlements
                    .offset(actor.company_id(), id)
                    .await?
                    .ok_or_else(record_removed)?;
                true
            }
        };
        self.respond(actor, request.input.title_id, replayed).await
    }

    async fn save(
        &self,
        actor: &Actor,
        user_id: Uuid,
        request: &RegisterNotChargedRequest,
        attempt: Option<&Attempt>,
    ) -> Result<(), UseCaseError> {
        let input = &request.input;
        let checked = check(&self.repositories, actor, user_id, input).await?;
        let books = &checked.commission.books;
        let confirmed =
            confirmed_debits(&self.ports, actor.company_id(), books, self.confirms_debits).await?;
        if !self.key.verify(
            &request.preview_token,
            &claims(actor, user_id, &checked, input, &confirmed),
            Utc::now(),
        ) {
            return Err(preview_stale());
        }

        let offset = &checked.planned.offset;
        let marks = forgiven_marks(
            &self.repositories,
            &checked.title,
            &checked.planned.settlements,
        )
        .await?;
        let mut changes = Changes::default();
        let charged = self
            .charge_brokers(actor, user_id, &confirmed, &mut changes)
            .await?;
        let mut after = json!({
            "title": title_summary(&checked.title),
            "offset": offset_summary(offset),
            "reason": offset.reason(),
            "open_before": checked.title.open_amount(),
            "open_after": checked.after.open_amount(),
            "settlements": checked
                .planned
                .settlements
                .iter()
                .map(|settlement| marked_json(settlement, &marks))
                .collect::<Vec<_>>(),
        });
        if !books.is_empty()
            && let Some(object) = after.as_object_mut()
        {
            object.insert("commissions".to_string(), books_json(books));
            if !charged.is_empty() {
                object.insert("broker_debit_changes".to_string(), json!(charged));
            }
        }
        let action = ActionPerformed::new(
            actor,
            "finance.title.not_charged",
            "title",
            checked.title.id(),
        )
        .after(after)
        .personal_fields(["/reason", "/title/description"])
        .read_permission(READ_PERMISSION)
        .subject_ids(checked.title.partner_id().into_iter().chain(brokers(books)));
        changes.actions.insert(0, action);
        write_books(books, &mut changes);
        changes
            .periods
            .push(PeriodTouch::month(actor.company_id(), offset.settled_on()));
        changes.periods.extend(bill_months(books));
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), offset.id()));
        changes.titles.push(Stored::Changed(checked.after));
        changes.offsets.push(Stored::New(checked.planned.offset));
        changes
            .settlements
            .extend(checked.planned.settlements.into_iter().map(Stored::New));
        changes.commission_marks.extend(marks);
        period_lock::commit(&self.repositories, changes).await?;
        Ok(())
    }

    /// What was already paid of the commission taken back is owed by its broker from today on.
    async fn charge_brokers(
        &self,
        actor: &Actor,
        by: Uuid,
        confirmed: &[ConfirmedDebit<'_>],
        changes: &mut Changes,
    ) -> Result<Vec<serde_json::Value>, UseCaseError> {
        let mut charged = Vec::new();
        for (book, proposal) in confirmed {
            let mut debit = BrokerDebit::proposed(proposal);
            let charge_of = Charge {
                broker_id: proposal.broker_id(),
                due_on: today(),
                by,
            };
            let title_id = charge(
                &self.repositories,
                &self.ports,
                actor,
                book.contract(),
                &mut debit,
                charge_of,
                changes,
            )
            .await?;
            charged.push(json!({
                "id": proposal.id(),
                "kind": BrokerDebitEventKind::Confirmed.as_str(),
                "amount_after": proposal.amount(),
                "title_id": title_id,
            }));
        }
        Ok(charged)
    }

    async fn respond(
        &self,
        actor: &Actor,
        title_id: Uuid,
        replayed: bool,
    ) -> Result<RegisterNotChargedResponse, UseCaseError> {
        let company_id = actor.company_id();
        let title = self
            .repositories
            .titles
            .find(company_id, title_id)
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
            replayed,
        })
    }
}

#[cfg(test)]
impl RegisterNotChargedUseCase {
    /// Lets the tests confirm the broker's debit while a release has it off.
    pub fn confirming_debits(mut self) -> Self {
        self.confirms_debits = true;
        self
    }
}
