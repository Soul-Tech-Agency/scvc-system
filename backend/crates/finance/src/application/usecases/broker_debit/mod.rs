pub mod get;
pub mod list;

use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::commission_repository::BrokerDebitLine;
use crate::application::usecases::{
    LabelIds, Labels, Ports, Repositories, load_labels, reads_reasons,
};
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// Off until a debit can be confirmed or declined: until then the reads answer as if there were none.
pub const BROKER_DEBIT_ACTIVE: bool = false;

fn authorize(actor: &Actor) -> Result<(), UseCaseError> {
    actor.caller().require_user()?;
    actor.require("commission:read")?;
    actor.require("title:read")
}

async fn with_labels(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    lines: &mut [BrokerDebitLine],
) -> Result<Labels, UseCaseError> {
    let sees_reasons = reads_reasons(actor);
    let mut ids = LabelIds::default();
    for line in lines {
        ids.partners.push(line.broker_id);
        ids.contracts.push(line.contract_id);
        ids.titles.push(TitleOrigin::BrokerDebit(line.proposal_id));
        for event in &mut line.events {
            ids.members.extend(event.created_by);
            if !sees_reasons {
                event.reason = None;
            }
        }
    }
    load_labels(repositories, ports, actor.company_id(), ids).await
}
