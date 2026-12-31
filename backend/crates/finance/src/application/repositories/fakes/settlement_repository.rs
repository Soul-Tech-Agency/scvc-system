use std::collections::HashSet;

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::shareholder_repository::is_payroll;
use super::{FakeFinance, State, paginate};
use crate::application::repositories::traits::settlement_repository::{
    CreditMoveLine, EncontroFilter, EncontroLine, EncontroLineSide, EncontroStatus,
    ForgivenPayables, NotChargedOfTitles, NotChargedShare, PartnerCreditLine, PayableAuthor,
    SettlementFilter, SettlementRepository,
};
use crate::application::repositories::traits::title_repository::{TitleAuthor, TitleRepository};
use crate::enterprise::entities::offset::Offset;
use crate::enterprise::entities::partner_credit::{CreditMoveTarget, PartnerCredit};
use crate::enterprise::entities::settlement::{Settlement, SettlementKind};
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::title_kind::TitleKind;

fn encontro_lines(state: &State, company_id: Uuid, filter: &EncontroFilter) -> Vec<EncontroLine> {
    let side = |offset_id: Uuid, kind: TitleKind| {
        state
            .settlements
            .iter()
            .filter(|settlement| settlement.offset_id() == Some(offset_id))
            .find_map(|settlement| {
                let title = state.titles.iter().find(|title| {
                    title.id() == settlement.title_id()
                        && title.company_id() == company_id
                        && title.kind() == kind
                })?;
                Some((title, settlement.installment_number()))
            })
    };
    let mut lines: Vec<EncontroLine> = state
        .offsets
        .iter()
        .filter(|offset| {
            offset.company_id() == company_id && offset.purpose() == OffsetPurpose::Encontro
        })
        .filter_map(|offset| {
            let (payable, payable_installment) = side(offset.id(), TitleKind::Payable)?;
            let (receivable, receivable_installment) = side(offset.id(), TitleKind::Receivable)?;
            if filter.hide_payroll && (is_payroll(state, payable) || is_payroll(state, receivable))
            {
                return None;
            }
            let (kind, user) = match state.title_authors.get(&payable.id()) {
                Some(TitleAuthor::User(user)) => (Some("user"), Some(*user)),
                Some(TitleAuthor::Assistant(user)) => (Some("assistant"), Some(*user)),
                Some(TitleAuthor::Integration) => (Some("integration"), None),
                None => (None, None),
            };
            let line = EncontroLine {
                offset_id: offset.id(),
                settled_on: offset.settled_on(),
                amount: offset.amount(),
                reason: offset.reason().map(str::to_string),
                partner_id: receivable.partner_id(),
                payable: EncontroLineSide {
                    title_id: payable.id(),
                    description: payable.description().to_string(),
                    installment_number: payable_installment,
                },
                receivable: EncontroLineSide {
                    title_id: receivable.id(),
                    description: receivable.description().to_string(),
                    installment_number: receivable_installment,
                },
                created_by: offset.created_by(),
                created_at: offset.created_at(),
                payable_created_by_kind: kind.map(str::to_string),
                payable_created_by: user,
                payable_created_at: payable.created_at(),
                reversed_at: offset.deleted_at(),
                reversed_by: offset.reversed_by(),
                reversal_reason: offset.reversal_reason().map(str::to_string),
            };
            let author = filter.payable_author.is_none_or(|wanted| match wanted {
                PayableAuthor::Same => user.is_some() && user == line.created_by,
                PayableAuthor::Different => user.is_some() && user != line.created_by,
                PayableAuthor::Unknown => kind.is_none(),
                PayableAuthor::System | PayableAuthor::Integration => kind == Some(wanted.as_str()),
            });
            let status = match filter.status {
                EncontroStatus::Live => line.reversed_at.is_none(),
                EncontroStatus::Reversed => line.reversed_at.is_some(),
                EncontroStatus::All => true,
            };
            (author
                && status
                && filter.period.contains(line.settled_on)
                && filter
                    .partner_id
                    .is_none_or(|id| line.partner_id == Some(id))
                && filter
                    .created_by
                    .is_none_or(|id| line.created_by == Some(id))
                && filter.payable_created_by.is_none_or(|id| user == Some(id)))
            .then_some(line)
        })
        .collect();
    lines.sort_by(|a, b| {
        (b.settled_on, b.created_at, a.offset_id).cmp(&(a.settled_on, a.created_at, b.offset_id))
    });
    lines
}

fn credit_lines(
    state: &State,
    company_id: Uuid,
    asked: impl Fn(&PartnerCredit) -> bool,
) -> Vec<PartnerCreditLine> {
    let title_of = |settlement: &Settlement| {
        state
            .titles
            .iter()
            .find(|title| title.id() == settlement.title_id())
            .map(|title| (title.id(), title.description().to_string()))
    };
    state
        .partner_credits
        .iter()
        .filter(|credit| credit.company_id == company_id && asked(credit))
        .filter_map(|credit| {
            let settlement = state
                .settlements
                .iter()
                .find(|settlement| Some(settlement.id()) == credit.settlement_id)?;
            let (title_id, title_description) = title_of(settlement)?;
            let moves = state
                .partner_credit_moves
                .iter()
                .filter(|entry| entry.credit_id == credit.id)
                .map(|entry| CreditMoveLine {
                    entry: entry.clone(),
                    title: state
                        .settlements
                        .iter()
                        .find(|settlement| match entry.target {
                            CreditMoveTarget::Use { offset_id } => {
                                settlement.offset_id() == Some(offset_id)
                            }
                            CreditMoveTarget::Return { .. } => false,
                        })
                        .and_then(title_of),
                })
                .collect();
            Some(PartnerCreditLine {
                credit: credit.clone(),
                title_id,
                title_description,
                settled_on: settlement.settled_on(),
                reason: settlement.reversal_reason().map(str::to_string),
                moves,
            })
        })
        .collect()
}

#[async_trait]
impl SettlementRepository for FakeFinance {
    async fn encontros(
        &self,
        company_id: Uuid,
        filter: &EncontroFilter,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<EncontroLine>, RepositoryError> {
        Ok(encontro_lines(&self.state(), company_id, filter)
            .into_iter()
            .skip(usize::try_from(offset).unwrap_or(0))
            .take(usize::try_from(limit).unwrap_or(0))
            .collect())
    }

    async fn count_encontros(
        &self,
        company_id: Uuid,
        filter: &EncontroFilter,
    ) -> Result<i64, RepositoryError> {
        Ok(encontro_lines(&self.state(), company_id, filter).len() as i64)
    }

    async fn encontro_authors(
        &self,
        company_id: Uuid,
        hide_payroll: bool,
    ) -> Result<Vec<Uuid>, RepositoryError> {
        let filter = EncontroFilter {
            hide_payroll,
            ..EncontroFilter::default()
        };
        let mut ids: Vec<Uuid> = encontro_lines(&self.state(), company_id, &filter)
            .into_iter()
            .flat_map(|line| [line.created_by, line.payable_created_by])
            .flatten()
            .collect();
        ids.sort_unstable();
        ids.dedup();
        Ok(ids)
    }

    async fn partner_credits(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<Vec<PartnerCreditLine>, RepositoryError> {
        Ok(credit_lines(&self.state(), company_id, |credit| {
            credit.partner_id == partner_id
        }))
    }

    async fn partner_credit(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PartnerCreditLine>, RepositoryError> {
        Ok(credit_lines(&self.state(), company_id, |credit| credit.id == id).pop())
    }

    async fn open_partner_credits(&self, company_id: Uuid) -> Result<i64, RepositoryError> {
        Ok(credit_lines(&self.state(), company_id, |_| true)
            .iter()
            .map(PartnerCreditLine::balance)
            .sum())
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Settlement>, RepositoryError> {
        Ok(self
            .state()
            .settlements
            .iter()
            .find(|settlement| {
                settlement.company_id() == company_id
                    && settlement.id() == id
                    && !settlement.is_removed()
            })
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &SettlementFilter,
        page: &PageRequest,
    ) -> Result<Page<Settlement>, RepositoryError> {
        let hidden = if filter.hide_pay {
            let ids: Vec<Uuid> = self
                .state()
                .settlements
                .iter()
                .map(Settlement::id)
                .collect();
            self.payroll_among(company_id, &ids).await?
        } else {
            HashSet::new()
        };
        let mut settlements: Vec<Settlement> = self
            .state()
            .settlements
            .iter()
            .filter(|settlement| settlement.company_id() == company_id && !settlement.is_removed())
            .filter(|settlement| {
                filter.title_id.is_none_or(|id| settlement.title_id() == id)
                    && filter
                        .account_id
                        .is_none_or(|id| settlement.account_id() == Some(id))
                    && filter.period.contains(settlement.settled_on())
                    && !hidden.contains(&settlement.id())
            })
            .cloned()
            .collect();
        settlements.sort_by_key(|settlement| {
            std::cmp::Reverse((
                settlement.settled_on(),
                settlement.created_at(),
                settlement.id(),
            ))
        });
        Ok(paginate(settlements, page))
    }

    async fn of_title(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<Settlement>, RepositoryError> {
        let mut settlements: Vec<Settlement> = self
            .state()
            .settlements
            .iter()
            .filter(|settlement| {
                settlement.company_id() == company_id
                    && settlement.title_id() == title_id
                    && !settlement.is_removed()
            })
            .cloned()
            .collect();
        settlements.sort_by_key(|settlement| {
            (
                settlement.settled_on(),
                settlement.created_at(),
                settlement.id(),
            )
        });
        Ok(settlements)
    }

    async fn reversed_payments(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<Settlement>, RepositoryError> {
        let mut settlements: Vec<Settlement> = self
            .state()
            .settlements
            .iter()
            .filter(|settlement| {
                settlement.company_id() == company_id
                    && settlement.title_id() == title_id
                    && settlement.offset_id().is_none()
                    && settlement.is_removed()
            })
            .cloned()
            .collect();
        settlements.sort_by_key(|settlement| (settlement.deleted_at(), settlement.id()));
        Ok(settlements)
    }

    async fn of_offset(
        &self,
        company_id: Uuid,
        offset_id: Uuid,
    ) -> Result<Vec<Settlement>, RepositoryError> {
        Ok(self
            .state()
            .settlements
            .iter()
            .filter(|settlement| {
                settlement.company_id() == company_id
                    && settlement.offset_id() == Some(offset_id)
                    && !settlement.is_removed()
            })
            .cloned()
            .collect())
    }

    async fn has_offset_history(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(has_offset_history(&self.state(), company_id, title_id))
    }

    async fn encontros_of_title(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<Settlement>, RepositoryError> {
        let state = self.state();
        let mine: Vec<Uuid> = state
            .settlements
            .iter()
            .filter(|settlement| {
                settlement.company_id() == company_id && settlement.title_id() == title_id
            })
            .filter_map(Settlement::offset_id)
            .filter(|id| {
                state.offsets.iter().any(|offset| {
                    offset.id() == *id
                        && offset.purpose()
                            == crate::enterprise::value_objects::offset_purpose::OffsetPurpose::Encontro
                })
            })
            .collect();
        Ok(state
            .settlements
            .iter()
            .filter(|settlement| {
                settlement.company_id() == company_id
                    && settlement.offset_id().is_some_and(|id| mine.contains(&id))
            })
            .cloned()
            .collect())
    }

    async fn has_live_encontro(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<bool, RepositoryError> {
        let state = self.state();
        Ok(state.settlements.iter().any(|settlement| {
            settlement.company_id() == company_id
                && title_ids.contains(&settlement.title_id())
                && !settlement.is_removed()
                && state.offsets.iter().any(|offset| {
                    Some(offset.id()) == settlement.offset_id()
                    && offset.deleted_at().is_none()
                    && offset.purpose()
                        == crate::enterprise::value_objects::offset_purpose::OffsetPurpose::Encontro
                })
        }))
    }

    async fn has_live_not_charged(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<bool, RepositoryError> {
        let state = self.state();
        Ok(state
            .settlements
            .iter()
            .any(|settlement| live_not_charged(&state, company_id, title_ids, settlement)))
    }

    async fn not_charged_shares(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<Vec<NotChargedShare>, RepositoryError> {
        let state = self.state();
        let mut shares: std::collections::BTreeMap<(Uuid, i16), (i64, i64, i64, i64)> =
            Default::default();
        for settlement in state.settlements.iter().filter(|settlement| {
            settlement.company_id() == company_id
                && title_ids.contains(&settlement.title_id())
                && !settlement.is_removed()
        }) {
            let Some(offset) = state.offsets.iter().find(|offset| {
                Some(offset.id()) == settlement.offset_id()
                    && offset.company_id() == company_id
                    && !offset.is_removed()
            }) else {
                continue;
            };
            let key = (settlement.title_id(), settlement.installment_number());
            match offset.purpose() {
                OffsetPurpose::NotCharged
                | OffsetPurpose::CreditorForgave
                | OffsetPurpose::IntercompanyNotCharged => {
                    shares.entry(key).or_default().0 += settlement.amount();
                }
                OffsetPurpose::Reversal => {
                    shares.entry(key).or_default().1 += settlement.amount();
                }
                OffsetPurpose::Encontro => {
                    shares.entry(key).or_default().2 += settlement.amount();
                }
                OffsetPurpose::ContractAdvance => {
                    shares.entry(key).or_default().3 += settlement.amount();
                }
                _ => {}
            }
        }
        Ok(shares
            .into_iter()
            .map(
                |((title_id, installment_number), (amount, reversed, encontro, advance))| {
                    NotChargedShare {
                        title_id,
                        installment_number,
                        amount,
                        reversed,
                        encontro,
                        advance,
                    }
                },
            )
            .collect())
    }

    async fn not_charged_of_titles(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<Vec<NotChargedOfTitles>, RepositoryError> {
        let state = self.state();
        let mut found: Vec<NotChargedOfTitles> = state
            .offsets
            .iter()
            .filter(|offset| {
                offset.company_id() == company_id
                    && matches!(
                        offset.purpose(),
                        OffsetPurpose::NotCharged
                            | OffsetPurpose::CreditorForgave
                            | OffsetPurpose::IntercompanyNotCharged
                    )
            })
            .map(|offset| NotChargedOfTitles {
                offset: offset.clone(),
                commission_reversed: state
                    .commission_reversals
                    .iter()
                    .any(|reversal| reversal.offset_id() == Some(offset.id())),
                settlements: state
                    .settlements
                    .iter()
                    .filter(|settlement| {
                        settlement.company_id() == company_id
                            && settlement.offset_id() == Some(offset.id())
                            && title_ids.contains(&settlement.title_id())
                    })
                    .cloned()
                    .collect(),
            })
            .filter(|entry| !entry.settlements.is_empty())
            .map(|mut entry| {
                entry.settlements.sort_by_key(|settlement| {
                    (
                        settlement.settled_on(),
                        settlement.created_at(),
                        settlement.id(),
                    )
                });
                entry
            })
            .collect();
        found.sort_by_key(|entry| (entry.offset.created_at(), entry.offset.id()));
        Ok(found)
    }

    async fn live_not_charged_amount(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<i64, RepositoryError> {
        let state = self.state();
        Ok(state
            .settlements
            .iter()
            .filter(|settlement| live_not_charged(&state, company_id, &[title_id], settlement))
            .map(Settlement::amount)
            .sum())
    }

    async fn forgiven_payables(
        &self,
        company_id: Uuid,
        category_id: Uuid,
    ) -> Result<ForgivenPayables, RepositoryError> {
        let state = self.state();
        let mut found = ForgivenPayables::default();
        for title in state.titles.iter().filter(|title| {
            title.company_id() == company_id
                && title.category_id() == category_id
                && title.kind() == TitleKind::Payable
                && !title.is_removed()
        }) {
            let forgiven: i64 = state
                .settlements
                .iter()
                .filter(|settlement| {
                    settlement.company_id() == company_id
                        && settlement.title_id() == title.id()
                        && !settlement.is_removed()
                        && settlement.offset_id().is_some_and(|offset_id| {
                            state.offsets.iter().any(|offset| {
                                offset.id() == offset_id
                                    && offset.company_id() == company_id
                                    && !offset.is_removed()
                                    && offset.purpose() == OffsetPurpose::CreditorForgave
                            })
                        })
                })
                .map(Settlement::amount)
                .sum();
            if forgiven > 0 {
                found.count += 1;
                found.amount += forgiven;
            }
        }
        Ok(found)
    }

    async fn offset(&self, company_id: Uuid, id: Uuid) -> Result<Option<Offset>, RepositoryError> {
        Ok(self
            .state()
            .offsets
            .iter()
            .find(|offset| {
                offset.company_id() == company_id && offset.id() == id && !offset.is_removed()
            })
            .cloned())
    }

    async fn offsets(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Offset>, RepositoryError> {
        Ok(self
            .state()
            .offsets
            .iter()
            .filter(|offset| offset.company_id() == company_id && ids.contains(&offset.id()))
            .cloned()
            .collect())
    }

    async fn offsets_of_contract(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Offset>, RepositoryError> {
        Ok(self
            .state()
            .offsets
            .iter()
            .filter(|offset| {
                offset.company_id() == company_id
                    && offset.purpose() == OffsetPurpose::Barter
                    && offset.contract_id() == Some(contract_id)
                    && !offset.is_removed()
            })
            .cloned()
            .collect())
    }

    async fn offsets_of_sale(
        &self,
        company_id: Uuid,
        sale_id: Uuid,
    ) -> Result<Vec<Offset>, RepositoryError> {
        Ok(self
            .state()
            .offsets
            .iter()
            .filter(|offset| {
                offset.company_id() == company_id
                    && offset.purpose() == OffsetPurpose::Barter
                    && offset.sale_id() == Some(sale_id)
                    && !offset.is_removed()
            })
            .cloned()
            .collect())
    }
}

pub(super) fn has_offset_history(state: &State, company_id: Uuid, title_id: Uuid) -> bool {
    state.settlements.iter().any(|settlement| {
        settlement.company_id() == company_id
            && settlement.title_id() == title_id
            && match settlement.kind() {
                SettlementKind::Offset { offset_id } => state.offsets.iter().any(|offset| {
                    offset.id() == offset_id
                        && offset.company_id() == company_id
                        && offset.purpose() != OffsetPurpose::Barter
                }),
                _ => false,
            }
    })
}

fn live_not_charged(
    state: &State,
    company_id: Uuid,
    title_ids: &[Uuid],
    settlement: &Settlement,
) -> bool {
    settlement.company_id() == company_id
        && title_ids.contains(&settlement.title_id())
        && !settlement.is_removed()
        && settlement.offset_id().is_some_and(|offset_id| {
            state.offsets.iter().any(|offset| {
                offset.id() == offset_id
                    && offset.company_id() == company_id
                    && !offset.is_removed()
                    && offset.is_not_charged()
            })
        })
}
