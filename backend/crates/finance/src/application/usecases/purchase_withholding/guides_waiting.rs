use std::collections::{BTreeSet, HashSet};

use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::purchase_withholding_repository::WaitingGuide;
use crate::application::usecases::{Repositories, invalid};
use crate::enterprise::value_objects::calendar::first_of_month;

pub struct ListGuidesWaitingRequest {
    pub guides: Option<String>,
    pub competence: Option<NaiveDate>,
}

pub struct ListGuidesWaitingResponse {
    pub data: Vec<WaitingGuide>,
    /// The purchases of the guides listed; one with two taxes is in two guides and counts once.
    pub purchases_count: i64,
    pub amount: i64,
    /// The months of the chosen guides, newest first, whatever month was asked.
    pub months: Vec<NaiveDate>,
    /// The purchases that wait in guides already paid, whatever was asked.
    pub paid_purchases_count: i64,
}

pub struct ListGuidesWaitingUseCase {
    repositories: Repositories,
}

fn only_paid(value: Option<&str>) -> Result<bool, UseCaseError> {
    match value.filter(|value| !value.is_empty()) {
        None | Some("open") => Ok(false),
        Some("paid") => Ok(true),
        Some(_) => Err(invalid(
            "guides",
            "Escolha as guias a pagar ou as já pagas.",
        )),
    }
}

fn purchases_of<'a>(guides: impl Iterator<Item = &'a WaitingGuide>) -> i64 {
    guides
        .flat_map(|guide| &guide.purchase_ids)
        .collect::<HashSet<&Uuid>>()
        .len() as i64
}

impl ListGuidesWaitingUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListGuidesWaitingRequest,
    ) -> Result<ListGuidesWaitingResponse, UseCaseError> {
        actor.require("purchase:read")?;
        let paid = only_paid(request.guides.as_deref())?;
        let mut guides = self
            .repositories
            .purchase_withholdings
            .guides_waiting_for_note(actor.company_id(), None)
            .await?;

        let paid_purchases_count = purchases_of(guides.iter().filter(|guide| guide.paid));
        guides.retain(|guide| guide.paid == paid);
        let months: BTreeSet<NaiveDate> = guides.iter().map(|guide| guide.month).collect();
        if let Some(month) = request.competence.map(first_of_month) {
            guides.retain(|guide| guide.month == month);
        }

        Ok(ListGuidesWaitingResponse {
            purchases_count: purchases_of(guides.iter()),
            amount: guides.iter().map(|guide| guide.amount).sum(),
            months: months.into_iter().rev().collect(),
            paid_purchases_count,
            data: guides,
        })
    }
}
