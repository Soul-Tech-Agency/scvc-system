use std::collections::HashMap;

use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::list::{ListTitlesRequest, TitleTotals};
use super::{hide_payroll, label_ids};
use crate::application::repositories::traits::credit_card_repository::Payable;
use crate::application::usecases::document::summary::{TitleDocumentsSummary, title_summaries};
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, page};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::calendar::today;

pub struct ListPayablesResponse {
    pub data: Vec<Payable>,
    pub meta: PageMeta,
    pub totals: TitleTotals,
    pub labels: Labels,
    pub documents: HashMap<Uuid, TitleDocumentsSummary>,
}

/// Contas a pagar: the payable titles and the credit cards' bills (ADR 0053 D4).
pub struct ListPayablesUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListPayablesUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    /// The titles' filters; `kind` is always payable.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListTitlesRequest,
    ) -> Result<ListPayablesResponse, UseCaseError> {
        actor.require("title:read")?;
        let page = page(request.page, request.per_page)?;
        let filter = request.filter(actor)?;

        let mut payables = self
            .repositories
            .credit_cards
            .payables(actor.company_id(), &filter, today(), &page)
            .await?;
        let shown = payables
            .items
            .iter_mut()
            .filter_map(|item| match item {
                Payable::Title(title) => Some(title.as_mut()),
                Payable::Bill(_) => None,
            })
            .collect();
        hide_payroll(&self.repositories, actor, shown).await?;
        let titles: Vec<&Title> = payables
            .items
            .iter()
            .filter_map(|item| match item {
                Payable::Title(title) => Some(title.as_ref()),
                Payable::Bill(_) => None,
            })
            .collect();
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(titles.iter().copied(), &[]),
        )
        .await?;
        let ids: Vec<Uuid> = titles.iter().map(|title| title.id()).collect();
        let documents = title_summaries(
            &self.repositories,
            self.ports.partners.as_ref(),
            actor,
            &ids,
        )
        .await?;

        Ok(ListPayablesResponse {
            meta: PageMeta::new(&page, payables.total),
            totals: TitleTotals {
                open_amount: payables.open_amount,
                overdue_amount: payables.overdue_amount,
            },
            data: payables.items,
            labels,
            documents,
        })
    }
}
