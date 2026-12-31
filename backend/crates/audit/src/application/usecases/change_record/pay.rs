use serde_json::Value;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::pay_directory::PayDirectory;
use crate::application::usecases::hides_pay;
use crate::enterprise::entities::change_record::ChangeRecord;

const PAY_ACTIONS: &[&str] = &[
    "payroll.",
    "finance.employee_payment.",
    "staff.employee.salary_",
];
const PAY_PERMISSIONS: &[&str] = &["payroll:read", "employee_payment:read"];
const BILL_ENTITIES: &[&str] = &["title", "settlement", "transaction", "document"];
const BILL_KEYS: &[&str] = &["title_id", "settlement_id", "transaction_id", "document_id"];

#[derive(Default)]
struct NamedIds {
    all: Vec<Uuid>,
    bills: Vec<Uuid>,
}

/// Hides whole the records of a person's pay from who may not see it (#158): those marked as pay
/// and, in the others, old ones included, those that name anything that shows it or a bill that no
/// longer exists.
pub async fn hide(
    actor: &Actor,
    pay_directory: &dyn PayDirectory,
    mut records: Vec<ChangeRecord>,
) -> Result<Vec<ChangeRecord>, UseCaseError> {
    if records.is_empty() || !hides_pay(actor) {
        return Ok(records);
    }
    let named: Vec<NamedIds> = records.iter().map(named_ids).collect();
    let all: Vec<Uuid> = named.iter().flat_map(|ids| &ids.all).copied().collect();
    let bills: Vec<Uuid> = named.iter().flat_map(|ids| &ids.bills).copied().collect();
    let pay = pay_directory
        .pay_among(actor.company_id(), &all, &bills)
        .await?;
    for (record, ids) in records.iter_mut().zip(&named) {
        if is_marked(record) || ids.all.iter().any(|id| pay.contains(id)) {
            record.restrict_everything();
        }
    }
    Ok(records)
}

fn is_marked(record: &ChangeRecord) -> bool {
    PAY_ACTIONS
        .iter()
        .any(|prefix| record.action().starts_with(prefix))
        || record
            .read_permission()
            .is_some_and(|permission| PAY_PERMISSIONS.contains(&permission))
}

fn named_ids(record: &ChangeRecord) -> NamedIds {
    let mut ids = NamedIds::default();
    ids.all.push(record.entity_id());
    if record.action().starts_with("finance.") && BILL_ENTITIES.contains(&record.entity()) {
        ids.bills.push(record.entity_id());
    }
    for state in [record.before(), record.after()].into_iter().flatten() {
        collect(state, false, &mut ids);
    }
    ids
}

fn collect(value: &Value, is_bill: bool, ids: &mut NamedIds) {
    match value {
        Value::String(text) => collect_text(text, is_bill, ids),
        Value::Array(items) => {
            for item in items {
                collect(item, is_bill, ids);
            }
        }
        Value::Object(fields) => {
            for (key, value) in fields {
                collect_text(key, false, ids);
                let one = key.strip_suffix('s').unwrap_or(key);
                let is_bill = BILL_KEYS.iter().any(|bill| one.ends_with(bill));
                collect(value, is_bill, ids);
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

fn collect_text(text: &str, is_bill: bool, ids: &mut NamedIds) {
    const LENGTH: usize = 36;
    for start in 0..(text.len() + 1).saturating_sub(LENGTH) {
        let found = text
            .get(start..start + LENGTH)
            .and_then(|part| Uuid::try_parse(part).ok());
        if let Some(id) = found {
            ids.all.push(id);
            if is_bill {
                ids.bills.push(id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::ports::fakes::actor_directory::FakeActorDirectory;
    use crate::application::ports::fakes::pay_directory::FakePayDirectory;
    use crate::application::repositories::fakes::change_record_repository::FakeChangeRecordRepository;
    use crate::application::usecases::change_record::get::{
        GetChangeRecordRequest, GetChangeRecordUseCase,
    };
    use crate::application::usecases::change_record::list::{
        ListChangeRecordsRequest, ListChangeRecordsUseCase,
    };
    use crate::application::usecases::fixtures::{
        WITHOUT_PAY, change_record_fields, minutes_ago, owner_of, restricted_in,
    };
    use crate::enterprise::entities::change_record::RESTRICTED;

    const CARLA: &[&str] = &["change_record:read", "title:read", WITHOUT_PAY];

    fn record(company_id: Uuid, action: &str, entity: &str, after: Value) -> ChangeRecord {
        let mut fields = change_record_fields(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(1),
        );
        fields.action = action.to_string();
        fields.entity = entity.to_string();
        fields.before = None;
        fields.after = Some(after);
        fields.personal_fields = Vec::new();
        ChangeRecord::new(fields).unwrap()
    }

    fn everything() -> ListChangeRecordsRequest {
        ListChangeRecordsRequest {
            page: None,
            per_page: None,
            from: None,
            to: None,
            actor_id: None,
            action: None,
            entity: None,
            entity_id: None,
            request_id: None,
            assistant_connection_id: None,
        }
    }

    /// The record as `actor` reads it, the same in the list and by its id, with the stored one
    /// untouched.
    async fn read_by(
        actor: &Actor,
        directory: &Arc<FakePayDirectory>,
        record: &ChangeRecord,
    ) -> ChangeRecord {
        let repository = Arc::new(FakeChangeRecordRepository::with(vec![record.clone()]));
        let names = Arc::new(FakeActorDirectory::default());
        let list =
            ListChangeRecordsUseCase::new(repository.clone(), names.clone(), directory.clone());
        let get = GetChangeRecordUseCase::new(repository.clone(), names, directory.clone());

        let mut listed = list.handle(actor, everything()).await.unwrap();
        let request = GetChangeRecordRequest { id: record.id() };
        let one = get.handle(actor, request).await.unwrap().data.record;

        assert_eq!(listed.meta.total, 1);
        assert_eq!(listed.data.pop().unwrap().record, one);
        assert_eq!(repository.all(), std::slice::from_ref(record));
        one
    }

    #[tokio::test]
    async fn who_may_not_see_the_pay_reads_only_who_when_and_what_was_done() {
        let company_id = Uuid::now_v7();
        let pay = Uuid::now_v7();
        let directory = Arc::new(FakePayDirectory::default().with_pay(company_id, pay));
        let carla = restricted_in(company_id, CARLA);

        for after in [
            json!({ "title_id": pay, "amount": 300_000 }),
            json!({ "lines": [{ "line": { "category_id": pay } }], "amount": 300_000 }),
            json!({ "amount": 300_000, "note": format!("Ref. {pay}, é o vale") }),
            json!({ "amount": 300_000, "by_id": { pay.to_string(): 1 } }),
        ] {
            let stored = record(company_id, "finance.offset.create", "offset", after);

            let read = read_by(&carla, &directory, &stored).await;

            let fields = read.after().unwrap().as_object().unwrap();
            assert!(
                fields.values().all(|value| value == RESTRICTED),
                "{fields:?}"
            );
            assert_eq!(read.action(), stored.action());
            assert_eq!(read.entity_id(), stored.entity_id());
            assert_eq!(read.actor(), stored.actor());
            assert_eq!(read.occurred_at(), stored.occurred_at());
        }
    }

    #[tokio::test]
    async fn a_record_marked_as_pay_is_hidden_without_naming_a_known_bill() {
        let company_id = Uuid::now_v7();
        let directory = Arc::new(FakePayDirectory::default());
        let carla = restricted_in(company_id, CARLA);
        let after = json!({ "amount": 300_000 });

        for action in [
            "payroll.run.close",
            "finance.employee_payment.register",
            "staff.employee.salary_set",
        ] {
            let stored = record(company_id, action, "employee", after.clone());
            let read = read_by(&carla, &directory, &stored).await;
            assert_eq!(read.after(), Some(&json!({ "amount": RESTRICTED })));
        }
        for permission in PAY_PERMISSIONS {
            let mut fields =
                change_record_fields(Some(company_id), CallerKind::System, minutes_ago(1));
            fields.after = Some(after.clone());
            fields.personal_fields = Vec::new();
            fields.read_permission = Some(permission.to_string());
            let stored = ChangeRecord::new(fields).unwrap();
            let read = read_by(&carla, &directory, &stored).await;
            assert_eq!(read.after(), Some(&json!({ "amount": RESTRICTED })));
        }
    }

    #[tokio::test]
    async fn a_record_of_a_bill_that_no_longer_exists_is_hidden() {
        let company_id = Uuid::now_v7();
        let gone = Uuid::now_v7();
        let carla = restricted_in(company_id, CARLA);
        for entity in BILL_ENTITIES {
            let stored = record(company_id, "finance.x", entity, json!({ "amount": 1 }));
            let directory = Arc::new(FakePayDirectory::default().without_bill(stored.entity_id()));
            let read = read_by(&carla, &directory, &stored).await;
            assert_eq!(read.after().unwrap()["amount"], RESTRICTED, "{entity}");
        }
        let directory = Arc::new(FakePayDirectory::default().without_bill(gone));
        for (after, hidden) in [
            (json!({ "payable_title_id": gone, "amount": 1 }), true),
            (json!({ "transaction_ids": [gone], "amount": 1 }), true),
            (json!({ "partner_id": gone, "amount": 1 }), false),
        ] {
            let stored = record(company_id, "finance.offset.create", "offset", after);
            let read = read_by(&carla, &directory, &stored).await;
            assert_eq!(read.after().unwrap()["amount"] == RESTRICTED, hidden);
        }
    }

    #[tokio::test]
    async fn an_ordinary_record_and_another_companys_pay_stay_as_they_were() {
        let company_id = Uuid::now_v7();
        let title = Uuid::now_v7();
        let directory = Arc::new(FakePayDirectory::default().with_pay(Uuid::now_v7(), title));
        let stored = record(
            company_id,
            "finance.settlement.register",
            "settlement",
            json!({ "title_id": title, "amount": 80_000 }),
        );

        let read = read_by(&restricted_in(company_id, CARLA), &directory, &stored).await;

        assert_eq!(read, stored);
    }

    #[tokio::test]
    async fn everyone_else_reads_what_they_read_today_without_a_question() {
        let company_id = Uuid::now_v7();
        let title = Uuid::now_v7();
        let directory = Arc::new(FakePayDirectory::default().with_pay(company_id, title));
        let stored = record(
            company_id,
            "finance.settlement.register",
            "settlement",
            json!({ "title_id": title, "amount": 300_000 }),
        );

        for actor in [
            owner_of(company_id),
            restricted_in(company_id, &["change_record:read"]),
            restricted_in(company_id, &["change_record:read", "title:read"]),
        ] {
            assert_eq!(read_by(&actor, &directory, &stored).await, stored);
        }
        assert_eq!(directory.calls(), 0);
    }
}
