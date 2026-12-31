use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::readable_by;
use crate::application::ports::actor_directory::ActorDirectory;
use crate::application::repositories::traits::change_record_repository::ChangeRecordRepository;
use crate::application::usecases::{Named, name_actors};
use crate::enterprise::entities::change_record::ChangeRecord;

pub struct GetChangeRecordRequest {
    pub id: Uuid,
}

pub struct GetChangeRecordResponse {
    pub data: Named<ChangeRecord>,
}

pub struct GetChangeRecordUseCase {
    change_record_repository: Arc<dyn ChangeRecordRepository>,
    actor_directory: Arc<dyn ActorDirectory>,
}

impl GetChangeRecordUseCase {
    pub fn new(
        change_record_repository: Arc<dyn ChangeRecordRepository>,
        actor_directory: Arc<dyn ActorDirectory>,
    ) -> Self {
        Self {
            change_record_repository,
            actor_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetChangeRecordRequest,
    ) -> Result<GetChangeRecordResponse, UseCaseError> {
        actor.require("change_record:read")?;

        let record = self
            .change_record_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("change_record"))?;

        let data = name_actors(
            self.actor_directory.as_ref(),
            actor.company_id(),
            vec![readable_by(actor, record)],
            ChangeRecord::actor,
        )
        .await?
        .pop()
        .ok_or(UseCaseError::NotFound("change_record"))?;

        Ok(GetChangeRecordResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::ports::fakes::actor_directory::FakeActorDirectory;
    use crate::application::repositories::fakes::change_record_repository::FakeChangeRecordRepository;
    use crate::application::usecases::fixtures::{
        change_record, change_record_fields, minutes_ago, owner_of, payment_account_record,
        restricted_in,
    };
    use crate::enterprise::entities::change_record::RESTRICTED;

    fn usecase(
        records: Vec<ChangeRecord>,
        directory: FakeActorDirectory,
    ) -> GetChangeRecordUseCase {
        GetChangeRecordUseCase::new(
            Arc::new(FakeChangeRecordRepository::with(records)),
            Arc::new(directory),
        )
    }

    #[tokio::test]
    async fn returns_the_record_with_the_name_of_the_user_who_made_it() {
        let (company_id, user_id) = (Uuid::now_v7(), Uuid::now_v7());
        let record = change_record(Some(company_id), CallerKind::User(user_id), minutes_ago(1));
        let id = record.id();

        let response = usecase(
            vec![record.clone()],
            FakeActorDirectory::default().with_user(user_id, "Ana Souza"),
        )
        .handle(
            &restricted_in(company_id, &["change_record:read"]),
            GetChangeRecordRequest { id },
        )
        .await
        .unwrap();

        assert_eq!(response.data.record, record);
        assert_eq!(response.data.actor_name.as_deref(), Some("Ana Souza"));
    }

    #[tokio::test]
    async fn a_change_by_the_system_has_no_name() {
        let company_id = Uuid::now_v7();
        let record = change_record(Some(company_id), CallerKind::System, minutes_ago(1));
        let id = record.id();

        let response = usecase(vec![record], FakeActorDirectory::default())
            .handle(&owner_of(company_id), GetChangeRecordRequest { id })
            .await
            .unwrap();

        assert_eq!(response.data.actor_name, None);
    }

    #[tokio::test]
    async fn a_record_of_another_company_or_without_one_is_not_found() {
        let elsewhere = change_record(Some(Uuid::now_v7()), CallerKind::System, minutes_ago(1));
        let without_company = change_record(None, CallerKind::System, minutes_ago(1));
        let ids = [elsewhere.id(), without_company.id()];
        let usecase = usecase(
            vec![elsewhere, without_company],
            FakeActorDirectory::default(),
        );

        for id in ids {
            assert!(matches!(
                usecase
                    .handle(&owner_of(Uuid::now_v7()), GetChangeRecordRequest { id })
                    .await,
                Err(UseCaseError::NotFound("change_record"))
            ));
        }
    }

    async fn read_by(actor: &Actor, record: ChangeRecord) -> ChangeRecord {
        let id = record.id();
        usecase(vec![record], FakeActorDirectory::default())
            .handle(actor, GetChangeRecordRequest { id })
            .await
            .unwrap()
            .data
            .record
    }

    #[tokio::test]
    async fn a_member_without_the_records_read_permission_gets_its_personal_values_hidden() {
        let company_id = Uuid::now_v7();
        let record = payment_account_record(company_id, Some("partner_payment_account:read"));

        let read = read_by(
            &restricted_in(company_id, &["change_record:read", "partner:read"]),
            record.clone(),
        )
        .await;

        let (before, after) = (read.before().unwrap(), read.after().unwrap());
        assert_eq!(before["pix_key"], RESTRICTED);
        assert_eq!(before["holder"]["name"], RESTRICTED);
        assert_eq!(before["holder"]["document"], RESTRICTED);
        assert_eq!(after["pix_key"], RESTRICTED);
        assert_eq!(after["notes"], RESTRICTED);
        assert_eq!(before["notes"], serde_json::Value::Null);
        assert_eq!(after["holder"], serde_json::Value::Null);
        assert_eq!(after["pix_key_type"], "email");
        assert_eq!(after["method"], "pix");
        let shown = format!("{before} {after}");
        for protected in [
            "52998224725",
            "Maria da Silva",
            "11144477735",
            "joao@example.com",
            "chave nova",
        ] {
            assert!(!shown.contains(protected), "{protected}");
        }
        assert_eq!(read.id(), record.id());
        assert_eq!(read.subject_ids(), record.subject_ids());
    }

    #[tokio::test]
    async fn a_member_with_the_records_read_permission_reads_it_as_stored() {
        let company_id = Uuid::now_v7();
        let record = payment_account_record(company_id, Some("partner_payment_account:read"));

        let read = read_by(
            &restricted_in(
                company_id,
                &["change_record:read", "partner_payment_account:read"],
            ),
            record.clone(),
        )
        .await;

        assert_eq!(read, record);
    }

    #[tokio::test]
    async fn the_owner_reads_a_protected_record_as_stored() {
        let company_id = Uuid::now_v7();
        let record = payment_account_record(company_id, Some("partner_payment_account:read"));

        assert_eq!(read_by(&owner_of(company_id), record.clone()).await, record);
    }

    #[tokio::test]
    async fn a_record_without_a_read_permission_is_shown_as_stored_to_any_reader() {
        let company_id = Uuid::now_v7();
        let record = payment_account_record(company_id, None);

        let read = read_by(
            &restricted_in(company_id, &["change_record:read"]),
            record.clone(),
        )
        .await;

        assert_eq!(read, record);
        assert_eq!(read.before().unwrap()["pix_key"], "52998224725");
    }

    #[tokio::test]
    async fn an_integration_key_without_the_records_read_permission_gets_its_values_hidden() {
        let company_id = Uuid::now_v7();
        let record = payment_account_record(company_id, Some("partner_payment_account:read"));
        let key = |permissions: &[&str]| {
            Actor::integration(
                None,
                Uuid::now_v7(),
                company_id,
                permissions.iter().map(|value| value.to_string()).collect(),
            )
        };

        let hidden = read_by(&key(&["change_record:read"]), record.clone()).await;
        let shown = read_by(
            &key(&["change_record:read", "partner_payment_account:read"]),
            record.clone(),
        )
        .await;

        assert_eq!(hidden.after().unwrap()["pix_key"], RESTRICTED);
        assert_eq!(shown, record);
    }

    #[tokio::test]
    async fn an_integration_key_never_reads_the_kind_or_the_days_of_an_absence() {
        let company_id = Uuid::now_v7();
        let mut fields = change_record_fields(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(1),
        );
        fields.action = "staff.employee.absence_register".to_string();
        fields.entity = "employee".to_string();
        fields.before = None;
        fields.after = Some(serde_json::json!({
            "kind": "justified_absence", "starts_on": "2026-10-14", "ends_on": "2026-10-14"
        }));
        fields.personal_fields = ["/kind", "/starts_on", "/ends_on"]
            .map(String::from)
            .to_vec();
        fields.read_permission = Some("time_punch:read".to_string());
        let record = ChangeRecord::new(fields).unwrap();
        let granted = ["change_record:read", "time_punch:read"];
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            company_id,
            granted.map(String::from).into_iter().collect(),
        );

        let hidden = read_by(&key, record.clone()).await;
        let shown = read_by(&restricted_in(company_id, &granted), record.clone()).await;

        for field in ["kind", "starts_on", "ends_on"] {
            assert_eq!(hidden.after().unwrap()[field], RESTRICTED, "{field}");
        }
        assert_eq!(shown, record);
    }

    #[tokio::test]
    async fn an_assistant_connection_never_reads_a_partner_contracts_protected_values() {
        let company_id = Uuid::now_v7();
        let mut fields = change_record_fields(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(1),
        );
        fields.action = "finance.partner_contract.update".to_string();
        fields.entity = "partner_contract".to_string();
        fields.before = Some(serde_json::json!({ "price_per_sack": 13_000, "number": "001/2026" }));
        fields.after = Some(serde_json::json!({ "price_per_sack": 13_500, "number": "001/2026" }));
        fields.personal_fields = vec!["/price_per_sack".to_string()];
        fields.read_permission = Some("partner_contract:read".to_string());
        let record = ChangeRecord::new(fields).unwrap();
        let payment = payment_account_record(company_id, Some("partner_payment_account:read"));
        let owner = owner_of(company_id);
        let through_assistant = owner.clone().with_assistant_connection(Uuid::now_v7());

        let hidden = read_by(&through_assistant, record.clone()).await;
        let on_screen = read_by(&owner, record.clone()).await;
        let other_protected = read_by(&through_assistant, payment.clone()).await;

        assert_eq!(hidden.before().unwrap()["price_per_sack"], RESTRICTED);
        assert_eq!(hidden.after().unwrap()["price_per_sack"], RESTRICTED);
        assert_eq!(hidden.after().unwrap()["number"], "001/2026");
        assert_eq!(on_screen, record);
        assert_eq!(other_protected, payment);
    }

    #[tokio::test]
    async fn hiding_the_values_never_rewrites_the_stored_record() {
        let company_id = Uuid::now_v7();
        let record = payment_account_record(company_id, Some("partner_payment_account:read"));
        let repository = Arc::new(FakeChangeRecordRepository::with(vec![record.clone()]));
        let usecase = GetChangeRecordUseCase::new(
            repository.clone(),
            Arc::new(FakeActorDirectory::default()),
        );

        usecase
            .handle(
                &restricted_in(company_id, &["change_record:read"]),
                GetChangeRecordRequest { id: record.id() },
            )
            .await
            .unwrap();

        assert_eq!(repository.all(), [record]);
    }

    #[tokio::test]
    async fn a_protected_record_of_another_company_is_not_found_even_for_who_could_read_it() {
        let record = payment_account_record(Uuid::now_v7(), Some("partner_payment_account:read"));
        let id = record.id();

        let result = usecase(vec![record], FakeActorDirectory::default())
            .handle(
                &restricted_in(
                    Uuid::now_v7(),
                    &["change_record:read", "partner_payment_account:read"],
                ),
                GetChangeRecordRequest { id },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::NotFound("change_record"))
        ));
    }

    #[tokio::test]
    async fn requires_change_record_read() {
        let company_id = Uuid::now_v7();
        let record = change_record(Some(company_id), CallerKind::System, minutes_ago(1));
        let id = record.id();

        assert!(matches!(
            usecase(vec![record], FakeActorDirectory::default())
                .handle(
                    &restricted_in(company_id, &["request_record:read"]),
                    GetChangeRecordRequest { id }
                )
                .await,
            Err(UseCaseError::Forbidden("change_record:read"))
        ));
    }
}
