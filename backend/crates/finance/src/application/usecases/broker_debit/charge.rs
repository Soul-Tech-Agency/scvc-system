use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::brokerage::describe_account;
use crate::application::usecases::category::category_json;
use crate::application::usecases::commercial::{GeneratedTitle, generated};
use crate::application::usecases::period_lock::due_months;
use crate::application::usecases::{Ports, Repositories, conflict};
use crate::enterprise::entities::broker_debit::BrokerDebit;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::title::InstallmentDraft;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub(super) const RETURNED: &str = "Devolução de comissão";
/// The category's name when an expense already has the first one.
pub(super) const RETURNED_BESIDE: &str = "Devolução de comissão (a receber)";
const BOTH_TAKEN: &str = "Já existem categorias de despesa com os nomes “Devolução de comissão” e “Devolução de comissão (a receber)”. Mude o nome de uma delas e tente de novo.";

/// Who owes a confirmed debit, from when, and who confirmed it.
pub struct Charge {
    pub broker_id: Uuid,
    pub due_on: NaiveDate,
    pub by: Uuid,
}

/// Confirms `debit` in `changes`: its receivable, the change that names it, and the category when
/// the company has none. Answers the receivable's id.
pub async fn charge(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    contract: &Contract,
    debit: &mut BrokerDebit,
    charge: Charge,
    changes: &mut Changes,
) -> Result<Uuid, UseCaseError> {
    let category_id = category(repositories, actor, changes).await?;
    let description = describe_account(ports, RETURNED, contract).await?;
    let title = generated(GeneratedTitle {
        company_id: debit.company_id,
        kind: TitleKind::Receivable,
        partner_id: charge.broker_id,
        description: &description,
        category_id,
        origin: TitleOrigin::BrokerDebit(debit.proposal_id),
        installments: vec![InstallmentDraft {
            due_on: charge.due_on,
            amount: debit.amount,
        }],
    })?;
    let title_id = title.id();
    changes
        .broker_debit_events
        .push(debit.confirm(title_id, charge.by));
    changes.periods.extend(due_months(&title));
    changes.titles.push(Stored::New(title));
    Ok(title_id)
}

/// Found by its name, in the company or in `changes`, or created with them.
async fn category(
    repositories: &Repositories,
    actor: &Actor,
    changes: &mut Changes,
) -> Result<Uuid, UseCaseError> {
    let company_id = actor.company_id();
    for name in [RETURNED, RETURNED_BESIDE] {
        let created = changes
            .categories
            .iter()
            .map(Stored::entity)
            .find(|category| category.name() == name)
            .cloned();
        let known = match created {
            Some(created) => Some(created),
            None => repositories.categories.by_name(company_id, name).await?,
        };
        let Some(known) = known else {
            let category = Category::new(company_id, name, CategoryKind::Income)?;
            let id = category.id();
            changes.actions.push(
                ActionPerformed::new(actor, "finance.category.register", "category", id)
                    .after(category_json(&category))
                    .personal_fields(["/name"]),
            );
            changes.categories.push(Stored::New(category));
            return Ok(id);
        };
        if known.kind() == CategoryKind::Income {
            return Ok(known.id());
        }
    }
    Err(conflict("category_name_in_use", BOTH_TAKEN))
}
