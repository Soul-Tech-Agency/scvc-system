use async_trait::async_trait;
use shared_kernel::RepositoryError;

use super::{FakeFinance, State};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::enterprise::entities::settings::Settings;

fn conflict(table: &str) -> RepositoryError {
    RepositoryError::Conflict(format!("finance.{table}"))
}

macro_rules! check_versions {
    ($stored:expr, $changes:expr, $table:literal) => {
        for change in $changes {
            if let Stored::Changed(entity) = change {
                let current = $stored.iter().find(|stored| stored.id() == entity.id());
                if current.is_none_or(|current| current.version() != entity.version()) {
                    return Err(conflict($table));
                }
            }
        }
    };
}

macro_rules! apply_versioned {
    ($stored:expr, $changes:expr) => {
        for change in $changes {
            match change {
                Stored::New(entity) => $stored.push(entity),
                Stored::Changed(entity) => {
                    if let Some(slot) = $stored.iter_mut().find(|stored| stored.id() == entity.id())
                    {
                        *slot = entity.next_version();
                    }
                }
            }
        }
    };
}

macro_rules! apply_plain {
    ($stored:expr, $changes:expr) => {
        for change in $changes {
            match change {
                Stored::New(entity) => $stored.push(entity),
                Stored::Changed(entity) => {
                    if let Some(slot) = $stored.iter_mut().find(|stored| stored.id() == entity.id())
                    {
                        *slot = entity;
                    }
                }
            }
        }
    };
}

fn check(state: &State, changes: &Changes) -> Result<(), RepositoryError> {
    check_versions!(state.accounts, &changes.accounts, "accounts");
    check_versions!(state.titles, &changes.titles, "titles");
    check_versions!(state.contracts, &changes.contracts, "contracts");
    check_versions!(state.purchases, &changes.purchases, "purchases");
    check_versions!(state.sales, &changes.sales, "sales");
    check_versions!(state.withdrawals, &changes.withdrawals, "withdrawals");
    check_versions!(
        state.input_purchases,
        &changes.input_purchases,
        "input_purchases"
    );
    check_versions!(state.freights, &changes.freights, "freights");
    for touched in &changes.touched_contracts {
        let current = state
            .contracts
            .iter()
            .find(|stored| stored.id() == touched.id());
        if current.is_none_or(|current| current.version() != touched.version()) {
            return Err(conflict("contracts"));
        }
    }
    for change in &changes.accounts {
        let account = change.entity();
        if !account.is_removed()
            && state.accounts.iter().any(|stored| {
                stored.id() != account.id()
                    && stored.company_id() == account.company_id()
                    && !stored.is_removed()
                    && stored.name() == account.name()
            })
        {
            return Err(conflict("accounts_name_key"));
        }
    }
    for change in &changes.categories {
        let category = change.entity();
        if !category.is_removed()
            && state.categories.iter().any(|stored| {
                stored.id() != category.id()
                    && stored.company_id() == category.company_id()
                    && !stored.is_removed()
                    && stored.name() == category.name()
            })
        {
            return Err(conflict("categories_name_key"));
        }
    }
    for change in &changes.links {
        let link = change.entity();
        if state.links.iter().any(|stored| {
            stored.id() != link.id()
                && stored.sale_contract_id() == link.sale_contract_id()
                && stored.purchase_contract_id() == link.purchase_contract_id()
        }) {
            return Err(conflict("contract_links_pair_key"));
        }
    }
    for change in &changes.titles {
        let title = change.entity();
        if title.origin().id().is_some()
            && !title.is_removed()
            && state.titles.iter().any(|stored| {
                stored.id() != title.id()
                    && !stored.is_removed()
                    && stored.origin() == title.origin()
            })
        {
            return Err(conflict("titles_origin_key"));
        }
    }
    for board_price in &changes.board_prices {
        if state.board_prices.iter().any(|stored| {
            stored.company_id() == board_price.company_id()
                && stored.product_id() == board_price.product_id()
                && stored.effective_at() == board_price.effective_at()
        }) {
            return Err(conflict("board_prices_effective_key"));
        }
    }
    Ok(())
}

#[async_trait]
impl UnitOfWork for FakeFinance {
    async fn commit(&self, changes: Changes) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        if let Some(inbox) = &changes.inbox
            && state
                .inbox
                .contains(&(inbox.event_id, inbox.subscriber.to_string()))
        {
            return Ok(false);
        }
        check(&state, &changes)?;
        let writes = !changes.accounts.is_empty()
            || !changes.purged_accounts.is_empty()
            || !changes.transactions.is_empty()
            || !changes.categories.is_empty()
            || !changes.titles.is_empty()
            || !changes.purged_titles.is_empty()
            || !changes.settlements.is_empty()
            || !changes.board_prices.is_empty()
            || !changes.deleted_board_prices.is_empty()
            || changes.settings.is_some()
            || !changes.contracts.is_empty()
            || !changes.fixations.is_empty()
            || !changes.deleted_fixations.is_empty()
            || !changes.links.is_empty()
            || !changes.deleted_links.is_empty()
            || !changes.purchases.is_empty()
            || !changes.sales.is_empty()
            || !changes.withdrawals.is_empty()
            || !changes.input_purchases.is_empty()
            || !changes.freights.is_empty()
            || !changes.events.is_empty();
        assert!(
            !writes || !changes.actions.is_empty(),
            "a commit that writes data must carry its ActionPerformed"
        );

        let Changes {
            accounts,
            purged_accounts,
            transactions,
            categories,
            titles,
            purged_titles,
            settlements,
            board_prices,
            deleted_board_prices,
            settings,
            contracts,
            touched_contracts,
            fixations,
            deleted_fixations,
            links,
            deleted_links,
            purchases,
            sales,
            withdrawals,
            input_purchases,
            freights,
            actions,
            events,
            inbox,
        } = changes;

        apply_versioned!(state.accounts, accounts);
        state.accounts.retain(|stored| {
            !purged_accounts
                .iter()
                .any(|purged| purged.id() == stored.id())
        });
        apply_plain!(state.transactions, transactions);
        apply_plain!(state.categories, categories);
        apply_versioned!(state.titles, titles);
        state.titles.retain(|stored| {
            !purged_titles
                .iter()
                .any(|purged| purged.id() == stored.id())
        });
        apply_plain!(state.settlements, settlements);
        state.board_prices.extend(board_prices);
        state.board_prices.retain(|stored| {
            !deleted_board_prices
                .iter()
                .any(|deleted| deleted.id() == stored.id())
        });
        if let Some(change) = settings {
            let company_id = change.after.company_id();
            let mut current = state
                .settings
                .iter()
                .find(|stored| stored.company_id() == company_id)
                .cloned()
                .unwrap_or_else(|| Settings::defaults(company_id));
            if change.before.withdrawal_markup_per_sack()
                != change.after.withdrawal_markup_per_sack()
            {
                current
                    .set_withdrawal_markup(change.after.withdrawal_markup_per_sack())
                    .unwrap();
            }
            if change.before.drying_cleaning_fee_per_sack()
                != change.after.drying_cleaning_fee_per_sack()
                && let Some(fee) = change.after.drying_cleaning_fee_per_sack()
            {
                current.set_drying_cleaning_fee(fee).unwrap();
            }
            state
                .settings
                .retain(|stored| stored.company_id() != company_id);
            state.settings.push(current);
        }
        apply_versioned!(state.contracts, contracts);
        for touched in touched_contracts {
            if let Some(slot) = state
                .contracts
                .iter_mut()
                .find(|stored| stored.id() == touched.id())
            {
                *slot = slot.clone().next_version();
            }
        }
        state.fixations.extend(fixations);
        state.fixations.retain(|stored| {
            !deleted_fixations
                .iter()
                .any(|deleted| deleted.id() == stored.id())
        });
        apply_plain!(state.links, links);
        state.links.retain(|stored| {
            !deleted_links
                .iter()
                .any(|deleted| deleted.id() == stored.id())
        });
        apply_versioned!(state.purchases, purchases);
        apply_versioned!(state.sales, sales);
        apply_versioned!(state.withdrawals, withdrawals);
        apply_versioned!(state.input_purchases, input_purchases);
        apply_versioned!(state.freights, freights);
        state.actions.extend(actions);
        state.events.extend(events);
        if let Some(inbox) = inbox {
            state
                .inbox
                .insert((inbox.event_id, inbox.subscriber.to_string()));
        }
        state.commits += 1;
        Ok(true)
    }
}
