use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, State, paginate};
use crate::application::repositories::traits::contract_attachment_repository::{
    AttachmentAdded, AttachmentRemoved, ContractAttachmentRepository,
};
use crate::application::repositories::traits::service_contract_repository::{
    ServiceContractFilter, ServiceContractRepository, ServiceContractUsage, ServiceStatementFilter,
    ShortfallChargeFilter, WaiverAmounts,
};
use crate::enterprise::entities::contract_attachment::{ContractAttachment, LIMIT};
use crate::enterprise::entities::service_contract::ServiceContract;
use crate::enterprise::entities::service_statement::ServiceStatement;
use crate::enterprise::entities::service_ticket_link::ServiceTicketLink;
use crate::enterprise::entities::waiver_shortfall_charge::{
    ShortfallReduction, WaiverShortfallCharge,
};
use crate::enterprise::entities::withdrawal::WaiverBalance;
use crate::enterprise::value_objects::contract_number::ContractNumber;

pub fn waiver_remaining(state: &State, company_id: Uuid, contract_id: Uuid) -> i64 {
    let amounts = waiver_amounts(state, company_id, contract_id);
    amounts.measured - amounts.waived
}

pub fn waiver_amounts(state: &State, company_id: Uuid, contract_id: Uuid) -> WaiverAmounts {
    let measured: i64 = state
        .service_links
        .iter()
        .filter(|link| link.company_id() == company_id && link.service_contract_id() == contract_id)
        .map(ServiceTicketLink::measured_grams)
        .sum();
    let waived: i64 = state
        .withdrawals
        .iter()
        .filter(|withdrawal| withdrawal.company_id() == company_id && !withdrawal.is_undone())
        .flat_map(|withdrawal| withdrawal.waiver().active())
        .filter(|share| share.target_id() == contract_id)
        .map(|share| share.quantity())
        .sum();
    WaiverAmounts { measured, waived }
}

pub fn highest_service_sequence(
    contracts: &[ServiceContract],
    company_id: Uuid,
    year: i32,
) -> Option<i64> {
    contracts
        .iter()
        .filter(|contract| contract.company_id() == company_id)
        .filter_map(|contract| contract.number().sequence_in(year))
        .max()
}

fn signed(state: &State, contract_id: Uuid) -> bool {
    state
        .service_contract_attachments
        .iter()
        .any(|attachment| attachment.contract_id() == contract_id && !attachment.is_removed())
}

fn passes(state: &State, contract: &ServiceContract, filter: &ServiceContractFilter) -> bool {
    filter.open.is_none_or(|open| contract.is_open() == open)
        && filter
            .partner_id
            .is_none_or(|id| contract.partner_id() == id)
        && filter
            .product_id
            .is_none_or(|id| contract.product_id() == id)
        && filter
            .harvest_id
            .is_none_or(|id| contract.harvest_id() == id)
        && filter
            .number
            .as_deref()
            .map(str::trim)
            .filter(|number| !number.is_empty())
            .is_none_or(|number| contract.number().as_str().to_lowercase() == number.to_lowercase())
        && filter
            .signed
            .is_none_or(|wanted| signed(state, contract.id()) == wanted)
}

fn statement_passes(
    state: &State,
    statement: &ServiceStatement,
    filter: &ServiceStatementFilter,
) -> bool {
    filter
        .service_contract_id
        .is_none_or(|id| statement.service_contract_id() == id)
        && filter.partner_id.is_none_or(|partner_id| {
            state.service_contracts.iter().any(|contract| {
                contract.id() == statement.service_contract_id()
                    && contract.partner_id() == partner_id
            })
        })
        && filter
            .status
            .is_none_or(|status| statement.status() == status)
        && filter.from.is_none_or(|from| statement.issued_on() >= from)
        && filter
            .until
            .is_none_or(|until| statement.issued_on() <= until)
}

#[async_trait]
impl ServiceContractRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ServiceContract>, RepositoryError> {
        Ok(self
            .state()
            .service_contracts
            .iter()
            .find(|contract| {
                contract.company_id() == company_id && contract.id() == id && !contract.is_removed()
            })
            .cloned())
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<ServiceContract>, RepositoryError> {
        Ok(self
            .state()
            .service_contracts
            .iter()
            .filter(|contract| contract.company_id() == company_id && ids.contains(&contract.id()))
            .cloned()
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ServiceContractFilter,
        page: &PageRequest,
    ) -> Result<Page<ServiceContract>, RepositoryError> {
        let state = self.state();
        let mut contracts: Vec<ServiceContract> = state
            .service_contracts
            .iter()
            .filter(|contract| {
                contract.company_id() == company_id
                    && !contract.is_removed()
                    && passes(&state, contract, filter)
            })
            .cloned()
            .collect();
        contracts.sort_by_key(|contract| std::cmp::Reverse((contract.created_at(), contract.id())));
        Ok(paginate(contracts, page))
    }

    async fn number_taken(
        &self,
        company_id: Uuid,
        number: &ContractNumber,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.state().service_contracts.iter().any(|contract| {
            contract.company_id() == company_id
                && !contract.is_removed()
                && Some(contract.id()) != except
                && contract.number().as_str().to_lowercase() == number.as_str().to_lowercase()
        }))
    }

    async fn highest_sequence(
        &self,
        company_id: Uuid,
        year: i32,
    ) -> Result<Option<i64>, RepositoryError> {
        Ok(highest_service_sequence(
            &self.state().service_contracts,
            company_id,
            year,
        ))
    }

    async fn waiver_balances(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        product_id: Uuid,
        on: NaiveDate,
    ) -> Result<Vec<WaiverBalance>, RepositoryError> {
        let state = self.state();
        let mut matching: Vec<&ServiceContract> = state
            .service_contracts
            .iter()
            .filter(|contract| {
                contract.company_id() == company_id
                    && contract.partner_id() == partner_id
                    && contract.product_id() == product_id
                    && contract.waives_on(on)
            })
            .collect();
        matching.sort_by_key(|contract| (contract.created_at(), contract.id()));
        Ok(matching
            .into_iter()
            .map(|contract| WaiverBalance {
                service_contract_id: contract.id(),
                remaining: waiver_remaining(&state, company_id, contract.id()),
            })
            .collect())
    }

    async fn waiver_amounts(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, WaiverAmounts>, RepositoryError> {
        let state = self.state();
        Ok(contract_ids
            .iter()
            .filter(|id| {
                state
                    .service_contracts
                    .iter()
                    .any(|contract| contract.company_id() == company_id && contract.id() == **id)
            })
            .map(|id| (*id, waiver_amounts(&state, company_id, *id)))
            .collect())
    }

    async fn list_shortfall_charges(
        &self,
        company_id: Uuid,
        filter: &ShortfallChargeFilter,
        page: &PageRequest,
    ) -> Result<Page<WaiverShortfallCharge>, RepositoryError> {
        let mut charges: Vec<WaiverShortfallCharge> = self
            .state()
            .shortfall_charges
            .iter()
            .filter(|charge| {
                charge.company_id() == company_id
                    && filter.status.is_none_or(|status| charge.status() == status)
                    && filter
                        .service_contract_id
                        .is_none_or(|id| charge.service_contract_id() == id)
                    && filter.partner_id.is_none_or(|id| charge.partner_id() == id)
            })
            .cloned()
            .collect();
        charges.sort_by_key(|charge| std::cmp::Reverse((charge.created_at(), charge.id())));
        Ok(paginate(charges, page))
    }

    async fn shortfall_reductions(
        &self,
        company_id: Uuid,
        charge_ids: &[Uuid],
    ) -> Result<Vec<ShortfallReduction>, RepositoryError> {
        let mut reductions: Vec<ShortfallReduction> = self
            .state()
            .shortfall_reductions
            .iter()
            .filter(|reduction| {
                reduction.company_id == company_id && charge_ids.contains(&reduction.charge_id)
            })
            .cloned()
            .collect();
        reductions.sort_by_key(|reduction| (reduction.created_at, reduction.id));
        Ok(reductions)
    }

    async fn shortfall_charge(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<WaiverShortfallCharge>, RepositoryError> {
        Ok(self
            .state()
            .shortfall_charges
            .iter()
            .find(|charge| charge.company_id() == company_id && charge.id() == id)
            .cloned())
    }

    async fn shortfall_charges(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<WaiverShortfallCharge>, RepositoryError> {
        Ok(self
            .state()
            .shortfall_charges
            .iter()
            .filter(|charge| {
                charge.company_id() == company_id
                    && contract_ids.contains(&charge.service_contract_id())
            })
            .cloned()
            .collect())
    }

    async fn usage(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<ServiceContractUsage, RepositoryError> {
        let state = self.state();
        let statements: Vec<&ServiceStatement> = state
            .service_statements
            .iter()
            .filter(|statement| {
                statement.company_id() == company_id
                    && statement.service_contract_id() == contract_id
            })
            .collect();
        Ok(ServiceContractUsage {
            links: state
                .service_links
                .iter()
                .filter(|link| {
                    link.company_id() == company_id && link.service_contract_id() == contract_id
                })
                .count() as i64,
            statements: statements.len() as i64,
            confirmed_statements: statements
                .iter()
                .filter(|statement| statement.is_confirmed())
                .count() as i64,
        })
    }

    async fn links_of_tickets(
        &self,
        company_id: Uuid,
        ticket_ids: &[Uuid],
    ) -> Result<Vec<ServiceTicketLink>, RepositoryError> {
        Ok(self
            .state()
            .service_links
            .iter()
            .filter(|link| {
                link.company_id() == company_id && ticket_ids.contains(&link.ticket_id())
            })
            .cloned()
            .collect())
    }

    async fn links(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
        billed: Option<bool>,
        page: &PageRequest,
    ) -> Result<Page<ServiceTicketLink>, RepositoryError> {
        let mut links: Vec<ServiceTicketLink> = self
            .state()
            .service_links
            .iter()
            .filter(|link| {
                link.company_id() == company_id
                    && link.service_contract_id() == contract_id
                    && billed.is_none_or(|billed| link.is_billed() == billed)
            })
            .cloned()
            .collect();
        links.sort_by_key(|link| (link.created_at(), link.id()));
        Ok(paginate(links, page))
    }

    async fn first_links(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
        billed: bool,
        limit: usize,
    ) -> Result<Vec<ServiceTicketLink>, RepositoryError> {
        let mut links: Vec<ServiceTicketLink> = self
            .state()
            .service_links
            .iter()
            .filter(|link| {
                link.company_id() == company_id
                    && link.service_contract_id() == contract_id
                    && link.is_billed() == billed
            })
            .cloned()
            .collect();
        links.sort_by_key(|link| (link.created_at(), link.id()));
        links.truncate(limit);
        Ok(links)
    }

    async fn statement(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ServiceStatement>, RepositoryError> {
        Ok(self
            .state()
            .service_statements
            .iter()
            .find(|statement| statement.company_id() == company_id && statement.id() == id)
            .cloned())
    }

    async fn statements(
        &self,
        company_id: Uuid,
        filter: &ServiceStatementFilter,
        page: &PageRequest,
    ) -> Result<Page<ServiceStatement>, RepositoryError> {
        let state = self.state();
        let mut statements: Vec<ServiceStatement> = state
            .service_statements
            .iter()
            .filter(|statement| {
                statement.company_id() == company_id && statement_passes(&state, statement, filter)
            })
            .cloned()
            .collect();
        statements
            .sort_by_key(|statement| std::cmp::Reverse((statement.issued_on(), statement.id())));
        Ok(paginate(statements, page))
    }

    async fn confirmed_statements(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<ServiceStatement>, RepositoryError> {
        Ok(self
            .state()
            .service_statements
            .iter()
            .filter(|statement| {
                statement.company_id() == company_id
                    && statement.is_confirmed()
                    && contract_ids.contains(&statement.service_contract_id())
            })
            .cloned()
            .collect())
    }

    async fn numbers(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, RepositoryError> {
        Ok(self
            .state()
            .service_contracts
            .iter()
            .filter(|contract| contract.company_id() == company_id && ids.contains(&contract.id()))
            .map(|contract| (contract.id(), contract.number().as_str().to_string()))
            .collect())
    }

    async fn open_client_products(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, RepositoryError> {
        let mut pairs: Vec<(Uuid, Uuid)> = self
            .state()
            .service_contracts
            .iter()
            .filter(|contract| {
                contract.company_id() == company_id && contract.is_open() && !contract.is_removed()
            })
            .map(|contract| (contract.partner_id(), contract.product_id()))
            .collect();
        pairs.sort();
        pairs.dedup();
        Ok(pairs)
    }
}

pub struct FakeServiceAttachments(pub Arc<FakeFinance>);

#[async_trait]
impl ContractAttachmentRepository for FakeServiceAttachments {
    async fn of_contracts(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<ContractAttachment>, RepositoryError> {
        let mut attachments: Vec<ContractAttachment> = self
            .0
            .state()
            .service_contract_attachments
            .iter()
            .filter(|attachment| {
                attachment.company_id() == company_id
                    && contract_ids.contains(&attachment.contract_id())
            })
            .cloned()
            .collect();
        attachments.sort_by_key(|attachment| (attachment.uploaded_at(), attachment.id()));
        Ok(attachments)
    }

    async fn is_saved(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
        id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(self
            .0
            .state()
            .service_contract_attachments
            .iter()
            .any(|attachment| {
                attachment.company_id() == company_id
                    && attachment.contract_id() == contract_id
                    && attachment.id() == id
            }))
    }

    async fn add(
        &self,
        attachment: &ContractAttachment,
        action: ActionPerformed,
    ) -> Result<AttachmentAdded, RepositoryError> {
        let mut state = self.0.state();
        let live = state.service_contracts.iter().any(|contract| {
            contract.company_id() == attachment.company_id()
                && contract.id() == attachment.contract_id()
                && !contract.is_removed()
        });
        if !live {
            return Ok(AttachmentAdded::ContractGone);
        }
        let kept: Vec<&ContractAttachment> = state
            .service_contract_attachments
            .iter()
            .filter(|stored| {
                stored.contract_id() == attachment.contract_id() && !stored.is_removed()
            })
            .collect();
        if let Some(same) = kept
            .iter()
            .find(|stored| stored.sha256() == attachment.sha256())
        {
            return Ok(AttachmentAdded::Existing((*same).clone()));
        }
        if kept.len() >= LIMIT {
            return Ok(AttachmentAdded::LimitReached);
        }
        state.service_contract_attachments.push(attachment.clone());
        state.actions.push(action);
        Ok(AttachmentAdded::Added)
    }

    async fn mark_removed(
        &self,
        attachment: &ContractAttachment,
        action: ActionPerformed,
        even_closed: bool,
    ) -> Result<AttachmentRemoved, RepositoryError> {
        let mut state = self.0.state();
        let closed = state.service_contracts.iter().any(|contract| {
            contract.company_id() == attachment.company_id()
                && contract.id() == attachment.contract_id()
                && !contract.is_open()
        });
        if closed && !even_closed {
            return Ok(AttachmentRemoved::ContractClosed);
        }
        let Some(stored) = state
            .service_contract_attachments
            .iter_mut()
            .find(|stored| {
                stored.company_id() == attachment.company_id()
                    && stored.id() == attachment.id()
                    && !stored.is_removed()
            })
        else {
            return Ok(AttachmentRemoved::Gone);
        };
        *stored = attachment.clone();
        state.actions.push(action);
        Ok(AttachmentRemoved::Removed)
    }
}
