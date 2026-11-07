use std::collections::HashSet;

use shared_kernel::value_objects::PAYROLL_READ;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::finance_directory::FinanceDirectory;
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::value_objects::invoice::InvoiceOperation;

pub async fn hidden_by_payroll(
    finance: &dyn FinanceDirectory,
    actor: &Actor,
    invoices: &[Invoice],
) -> Result<HashSet<Uuid>, UseCaseError> {
    if actor.has(PAYROLL_READ) {
        return Ok(HashSet::new());
    }
    let linked: Vec<(Uuid, Uuid)> = invoices
        .iter()
        .filter_map(|invoice| match invoice.operation() {
            Some(InvoiceOperation::Title(title_id)) => Some((invoice.id(), title_id)),
            _ => None,
        })
        .collect();
    if linked.is_empty() {
        return Ok(HashSet::new());
    }
    let mut title_ids: Vec<Uuid> = linked.iter().map(|(_, title_id)| *title_id).collect();
    title_ids.sort();
    title_ids.dedup();
    let payroll: HashSet<Uuid> = finance
        .payroll_titles(actor.company_id(), &title_ids)
        .await?
        .into_iter()
        .collect();
    Ok(linked
        .into_iter()
        .filter(|(_, title_id)| payroll.contains(title_id))
        .map(|(invoice_id, _)| invoice_id)
        .collect())
}

pub async fn ensure_visible(
    finance: &dyn FinanceDirectory,
    actor: &Actor,
    invoice: &Invoice,
) -> Result<(), UseCaseError> {
    if hidden_by_payroll(finance, actor, std::slice::from_ref(invoice))
        .await?
        .is_empty()
    {
        Ok(())
    } else {
        Err(UseCaseError::NotFound("invoice"))
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::ports::finance_directory::OperationRef;
    use crate::application::usecases::fixtures::{member, owner, received};
    use crate::enterprise::value_objects::invoice::OperationKind;

    fn title(id: Uuid) -> OperationRef {
        OperationRef {
            kind: OperationKind::Title,
            id,
            date: NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
            label: "Folha outubro".to_string(),
        }
    }

    #[tokio::test]
    async fn a_note_linked_to_a_payroll_title_is_hidden_without_payroll_read() {
        let company_id = Uuid::now_v7();
        let payroll_title = Uuid::now_v7();
        let other_title = Uuid::now_v7();
        let finance = FakeFinanceDirectory::default().with_candidate(
            company_id,
            Uuid::now_v7(),
            1,
            title(payroll_title),
            true,
        );
        let hidden = received(company_id, Some(InvoiceOperation::Title(payroll_title)));
        let shown = received(company_id, Some(InvoiceOperation::Title(other_title)));
        let unlinked = received(company_id, None);
        let notes = [hidden.clone(), shown, unlinked];

        let without = hidden_by_payroll(&finance, &member(company_id, &["invoice:read"]), &notes)
            .await
            .unwrap();
        let with = hidden_by_payroll(
            &finance,
            &member(company_id, &["invoice:read", PAYROLL_READ]),
            &notes,
        )
        .await
        .unwrap();
        let as_owner = hidden_by_payroll(&finance, &owner(company_id), &notes)
            .await
            .unwrap();

        assert_eq!(without, HashSet::from([hidden.id()]));
        assert!(with.is_empty());
        assert!(as_owner.is_empty());
        assert!(matches!(
            ensure_visible(&finance, &member(company_id, &["invoice:read"]), &hidden).await,
            Err(UseCaseError::NotFound("invoice"))
        ));
    }
}
