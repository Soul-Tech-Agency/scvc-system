use std::collections::HashMap;
use std::time::Duration;

use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::finance_directory::{
    FinanceDirectory, MAX_MATCHES, MatchQuery, OperationRef, Visibility,
};
use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
use crate::enterprise::value_objects::invoice::OperationKind;

const MAX_DAYS_APART: i64 = 30;
const SEARCH_AT_MOST: Duration = Duration::from_secs(3);

/// A note can't be linked to a bill, so none is asked for.
const NO_BILLS: Visibility = Visibility {
    titles: false,
    payroll: false,
};

pub fn read_permission(kind: OperationKind) -> Option<&'static str> {
    match kind {
        OperationKind::Purchase => Some("purchase:read"),
        OperationKind::InputPurchase => Some("input_purchase:read"),
        OperationKind::Sale => Some("sale:read"),
        OperationKind::Freight => Some("freight:read"),
        OperationKind::Title => None,
    }
}

/// What `search` finds, or nothing when it fails or takes too long, with the reason in the log: a
/// suggestion never stops the note's page nor an import, and neither does what completes the answer
/// of a note already saved.
pub async fn or_nothing<T: Default>(
    company_id: Uuid,
    search: impl Future<Output = Result<T, UseCaseError>>,
) -> T {
    let reason = match tokio::time::timeout(SEARCH_AT_MOST, search).await {
        Ok(Ok(found)) => return found,
        Ok(Err(UseCaseError::Repository(RepositoryError::Unexpected(source)))) => {
            source.to_string()
        }
        Ok(Err(error)) => error.to_string(),
        Err(late) => late.to_string(),
    };
    tracing::warn!(%company_id, read = std::any::type_name::<T>(), error = %reason, "an optional read failed and was left out");
    T::default()
}

/// What each note seems to belong to, by its index in `notes` (ADR 0018 Decision 7): the only
/// operation of its partner for exactly its total, up to 30 days before or after it, that has no
/// note. What the actor may read is asked last: two that match are two, even when he reads one.
pub async fn link_suggestions(
    finance: &dyn FinanceDirectory,
    invoices: &dyn InvoiceRepository,
    actor: &Actor,
    notes: &[MatchQuery],
) -> Result<HashMap<usize, OperationRef>, UseCaseError> {
    let company_id = actor.company_id();
    let mut near: HashMap<usize, Vec<OperationRef>> = HashMap::new();
    for found in finance
        .matching_operations(company_id, notes, NO_BILLS)
        .await?
    {
        let is_near = notes.get(found.query).is_some_and(|note| {
            (found.operation.date - note.issued_on).num_days().abs() <= MAX_DAYS_APART
        });
        if is_near {
            near.entry(found.query).or_default().push(found.operation);
        }
    }
    let pairs: Vec<_> = near
        .values()
        .flatten()
        .map(|operation| (operation.kind, operation.id))
        .collect();
    let linked = invoices.linked_operations(company_id, &pairs).await?;
    Ok(near
        .into_iter()
        .filter(|(_, operations)| operations.len() < MAX_MATCHES)
        .filter_map(|(note, operations)| {
            let mut open = operations
                .into_iter()
                .filter(|operation| !linked.contains(&(operation.kind, operation.id)));
            let only = open.next()?;
            let readable =
                read_permission(only.kind).is_some_and(|permission| actor.has(permission));
            (open.next().is_none() && readable).then_some((note, only))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use shared_kernel::nfe::CompanyRole;

    use super::*;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::usecases::fixtures::{date, member, received};
    use crate::enterprise::value_objects::invoice::InvoiceOperation;

    const TOTAL: i64 = 2_196_000;

    fn operation(kind: OperationKind, day: &str) -> OperationRef {
        OperationRef {
            kind,
            id: Uuid::now_v7(),
            date: date(day),
            label: "Compra de insumos".to_string(),
        }
    }

    /// What a note of 2026-10-10 gets, for a member with `granted`, when `operations` have its
    /// partner and its total and those in `with_note` already have a note.
    async fn suggested(
        granted: &[&str],
        operations: &[OperationRef],
        with_note: &[InvoiceOperation],
    ) -> Option<OperationRef> {
        let (company_id, partner_id) = (Uuid::now_v7(), Uuid::now_v7());
        let mut finance = FakeFinanceDirectory::default();
        for operation in operations {
            finance =
                finance.with_candidate(company_id, partner_id, TOTAL, operation.clone(), false);
        }
        let invoices = FakeInvoiceRepository::with(
            with_note
                .iter()
                .map(|operation| received(company_id, Some(*operation)))
                .collect(),
        );
        let note = MatchQuery {
            partner_id,
            total: TOTAL,
            role: CompanyRole::Recipient,
            issued_on: date("2026-10-10"),
        };
        link_suggestions(&finance, &invoices, &member(company_id, granted), &[note])
            .await
            .unwrap()
            .remove(&0)
    }

    #[tokio::test]
    async fn each_kind_is_suggested_only_to_who_may_read_it() {
        let kinds = [
            (OperationKind::Purchase, "purchase:read"),
            (OperationKind::InputPurchase, "input_purchase:read"),
            (OperationKind::Sale, "sale:read"),
            (OperationKind::Freight, "freight:read"),
        ];
        for (kind, permission) in kinds {
            let operations = [operation(kind, "2026-10-12")];
            let others: Vec<&str> = kinds
                .iter()
                .map(|(_, other)| *other)
                .filter(|other| *other != permission)
                .collect();

            let to_reader = suggested(&[permission], &operations, &[]).await;
            let to_others = suggested(&others, &operations, &[]).await;

            assert_eq!(to_reader, Some(operations[0].clone()), "{permission}");
            assert_eq!(to_others, None, "{permission}");
        }
    }

    #[tokio::test]
    async fn two_that_match_are_two_even_when_only_one_can_be_read() {
        let both = [
            operation(OperationKind::InputPurchase, "2026-10-12"),
            operation(OperationKind::Freight, "2026-10-12"),
        ];

        let found = suggested(&["input_purchase:read"], &both, &[]).await;

        assert_eq!(found, None);
    }

    #[tokio::test]
    async fn only_what_is_up_to_30_days_before_or_after_the_note_counts() {
        for (day, near) in [
            ("2026-09-09", false),
            ("2026-09-10", true),
            ("2026-11-09", true),
            ("2026-11-10", false),
        ] {
            let operations = [operation(OperationKind::Purchase, day)];

            let found = suggested(&["purchase:read"], &operations, &[]).await;

            assert_eq!(found.is_some(), near, "{day}");
        }
        let far_and_near = [
            operation(OperationKind::Purchase, "2026-12-01"),
            operation(OperationKind::Purchase, "2026-10-12"),
        ];
        let found = suggested(&["purchase:read"], &far_and_near, &[]).await;
        assert_eq!(found, Some(far_and_near[1].clone()));
    }

    #[tokio::test]
    async fn a_bill_is_neither_suggested_nor_counted() {
        let operations = [
            operation(OperationKind::Title, "2026-10-12"),
            operation(OperationKind::Purchase, "2026-10-12"),
        ];
        let granted = ["purchase:read", "title:read"];

        let bill_alone = suggested(&granted, &operations[..1], &[]).await;
        let with_a_purchase = suggested(&granted, &operations, &[]).await;

        assert_eq!(bill_alone, None);
        assert_eq!(with_a_purchase, Some(operations[1].clone()));
    }

    #[tokio::test]
    async fn a_full_answer_from_finance_may_hide_another_match_and_suggests_nothing() {
        let trips: Vec<OperationRef> = (0..MAX_MATCHES)
            .map(|_| operation(OperationKind::Freight, "2026-10-12"))
            .collect();
        let with_note: Vec<InvoiceOperation> = trips[1..]
            .iter()
            .map(|trip| InvoiceOperation::Freight(trip.id))
            .collect();

        let full = suggested(&["freight:read"], &trips, &with_note).await;
        let one_less = suggested(&["freight:read"], &trips[..MAX_MATCHES - 1], &with_note).await;

        assert_eq!(full, None);
        assert_eq!(one_less, Some(trips[0].clone()));
    }

    #[tokio::test(start_paused = true)]
    async fn a_search_that_fails_or_never_ends_finds_nothing() {
        let company_id = Uuid::now_v7();
        let out = UseCaseError::from(RepositoryError::Unexpected("finance is out".into()));

        let found = or_nothing(company_id, async { Ok(vec![1]) }).await;
        let failed = or_nothing(company_id, async { Err::<Vec<i32>, _>(out) }).await;
        let endless = or_nothing(company_id, std::future::pending::<Result<Vec<i32>, _>>()).await;

        assert_eq!(found, vec![1]);
        assert!(failed.is_empty());
        assert!(endless.is_empty());
    }
}
