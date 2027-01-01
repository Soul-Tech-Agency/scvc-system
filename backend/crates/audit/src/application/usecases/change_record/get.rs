use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::as_read_by;
use crate::application::ports::actor_directory::ActorDirectory;
use crate::application::ports::pay_directory::PayDirectory;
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
    pay_directory: Arc<dyn PayDirectory>,
}

impl GetChangeRecordUseCase {
    pub fn new(
        change_record_repository: Arc<dyn ChangeRecordRepository>,
        actor_directory: Arc<dyn ActorDirectory>,
        pay_directory: Arc<dyn PayDirectory>,
    ) -> Self {
        Self {
            change_record_repository,
            actor_directory,
            pay_directory,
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
            .filter(|record| {
                actor.caller().assistant_connection_id().is_none() || !record.is_about_a_document()
            })
            .ok_or(UseCaseError::NotFound("change_record"))?;

        let data = name_actors(
            self.actor_directory.as_ref(),
            actor.company_id(),
            as_read_by(actor, self.pay_directory.as_ref(), vec![record]).await?,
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
    use crate::application::ports::fakes::pay_directory::FakePayDirectory;
    use crate::application::repositories::fakes::change_record_repository::FakeChangeRecordRepository;
    use crate::application::usecases::fixtures::{
        change_record, change_record_fields, minutes_ago, movement_line, movement_record, owner_of,
        payment_account_record, restricted_in,
    };
    use crate::enterprise::entities::change_record::RESTRICTED;

    fn usecase(
        records: Vec<ChangeRecord>,
        directory: FakeActorDirectory,
    ) -> GetChangeRecordUseCase {
        GetChangeRecordUseCase::new(
            Arc::new(FakeChangeRecordRepository::with(records)),
            Arc::new(directory),
            Arc::new(FakePayDirectory::default()),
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

    /// A person reads the harvest record's ticket and the company withdrawal's answer as stored;
    /// `reader` gets each of them hidden, and everything else.
    async fn reads_all_but_what_is_for_people(reader: &Actor) {
        let company_id = reader.company_id();
        let answer = serde_json::json!({
            "status": "answered",
            "purpose": "donation",
            "reason": "Festa da comunidade",
            "recipient_id": Uuid::now_v7(),
            "answered_by": Uuid::now_v7()
        });
        let ticket = serde_json::json!({
            "company_id": Uuid::now_v7(), "code": "1042", "weighed_on": "2026-10-14",
            "net_grams": 30_000_000, "final_grams": 29_500_000
        });
        for (action, state, paths) in [
            (
                "farming.harvest_record.update",
                serde_json::json!({ "ticket_code": "1042", "ticket": ticket }),
                &["/ticket"][..],
            ),
            (
                "finance.company_withdrawal.update",
                answer.clone(),
                &["/reason", "/recipient_id", "/answered_by"],
            ),
            (
                "finance.sale.cancel",
                serde_json::json!({ "status": "canceled", "company_withdrawal": answer }),
                &[
                    "/company_withdrawal/reason",
                    "/company_withdrawal/recipient_id",
                    "/company_withdrawal/answered_by",
                ],
            ),
            (
                "finance.input_purchase.undo",
                serde_json::json!({ "reason": "Pedido em dobro" }),
                &["/reason"],
            ),
            (
                "finance.input_receipt.undo",
                serde_json::json!({ "received_on": "2026-10-14", "reason": "Contagem errada" }),
                &["/reason"],
            ),
            (
                "finance.input_purchase.close_rest",
                serde_json::json!({ "items": [], "reason": "Não vem mais" }),
                &["/reason"],
            ),
            (
                "finance.input_purchase.reopen_rest",
                serde_json::json!({ "items": [], "reason": "Chegou depois" }),
                &["/reason"],
            ),
            (
                "finance.input_receipt.register",
                serde_json::json!({ "items": [], "excess_reason": "Veio a mais" }),
                &["/excess_reason"],
            ),
            (
                "finance.broker_debit.decline",
                serde_json::json!({ "amount": 5_000, "reason": "Combinado com o corretor" }),
                &["/reason"],
            ),
            (
                "finance.purchase_withholding.recompute_competence",
                serde_json::json!({ "force": true, "note": "Conferido com o contador" }),
                &["/note"],
            ),
            (
                "finance.settings.set_farm",
                serde_json::json!({ "farm_name": "Fazenda Exemplo", "partner_id": null }),
                &["/farm_name"],
            ),
        ] {
            let mut fields = change_record_fields(
                Some(company_id),
                CallerKind::User(Uuid::now_v7()),
                minutes_ago(1),
            );
            fields.action = action.to_string();
            fields.before = Some(state.clone());
            fields.after = Some(state.clone());
            fields.personal_fields = Vec::new();
            let record = ChangeRecord::new(fields).unwrap();
            let mut hidden = state;
            for path in paths {
                *hidden.pointer_mut(path).unwrap() = serde_json::json!(RESTRICTED);
            }

            let read = read_by(reader, record.clone()).await;
            let person = restricted_in(company_id, &["change_record:read"]);

            assert_eq!(read.before(), Some(&hidden), "{action}");
            assert_eq!(read.after(), Some(&hidden), "{action}");
            assert_eq!(read_by(&person, record.clone()).await, record, "{action}");
        }
    }

    #[tokio::test]
    async fn an_integration_key_never_reads_what_is_for_people_only() {
        let permissions = ["change_record:read", "field_harvest:read", "sale:read"];
        reads_all_but_what_is_for_people(&Actor::integration(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            permissions.map(String::from).into(),
        ))
        .await;
    }

    #[tokio::test]
    async fn the_assistant_never_reads_what_is_for_people_only_not_even_the_owners() {
        reads_all_but_what_is_for_people(
            &owner_of(Uuid::now_v7()).with_assistant_connection(Uuid::now_v7()),
        )
        .await;
    }

    #[tokio::test]
    async fn the_farm_of_a_partner_is_read_by_the_owner_and_by_who_reads_the_position() {
        let company_id = Uuid::now_v7();
        let mut fields = change_record_fields(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(1),
        );
        fields.action = "finance.settings.set_farm".to_string();
        fields.entity = "settings".to_string();
        fields.before =
            Some(serde_json::json!({ "farm_name": "Fazenda Exemplo", "partner_id": null }));
        fields.after = Some(
            serde_json::json!({ "farm_name": "Fazenda Exemplo", "partner_id": Uuid::now_v7() }),
        );
        fields.personal_fields = ["/farm_name", "/partner_id"].map(String::from).to_vec();
        fields.read_permission = Some("shareholder_account:read".to_string());
        let record = ChangeRecord::new(fields).unwrap();
        let reader = restricted_in(
            company_id,
            &["change_record:read", "shareholder_account:read"],
        );

        let hidden = read_by(
            &restricted_in(company_id, &["change_record:read", "title:read"]),
            record.clone(),
        )
        .await;

        assert_eq!(
            hidden.before(),
            Some(&serde_json::json!({ "farm_name": RESTRICTED, "partner_id": null }))
        );
        assert_eq!(
            hidden.after(),
            Some(&serde_json::json!({ "farm_name": RESTRICTED, "partner_id": RESTRICTED }))
        );
        assert_eq!(read_by(&reader, record.clone()).await, record);
        assert_eq!(read_by(&owner_of(company_id), record.clone()).await, record);
    }

    #[tokio::test]
    async fn the_guides_of_a_month_correction_are_read_only_with_the_bills() {
        let company_id = Uuid::now_v7();
        let mut fields = change_record_fields(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(1),
        );
        let guides = serde_json::json!([{ "number": 1, "amount": 48_900, "settled": 20_000 }]);
        fields.action = "finance.purchase_withholding.recompute_competence".to_string();
        fields.before = Some(serde_json::json!({ "guides": guides }));
        fields.after = Some(serde_json::json!({ "force": true, "guides": guides }));
        fields.personal_fields = Vec::new();
        let record = ChangeRecord::new(fields).unwrap();
        let reads = |permissions: &[&str]| restricted_in(company_id, permissions);

        let hidden = read_by(
            &reads(&["change_record:read", "purchase:read"]),
            record.clone(),
        )
        .await;
        let shown = read_by(
            &reads(&["change_record:read", "title:read"]),
            record.clone(),
        )
        .await;

        assert_eq!(hidden.before().unwrap()["guides"], RESTRICTED);
        assert_eq!(
            hidden.after(),
            Some(&serde_json::json!({ "force": true, "guides": RESTRICTED }))
        );
        assert_eq!(shown, record);
        assert_eq!(read_by(&owner_of(company_id), record.clone()).await, record);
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
    async fn the_line_of_the_other_company_hides_its_ids_from_every_reader_in_both_directions() {
        let (matriz, filial) = (Uuid::now_v7(), Uuid::now_v7());

        for (company_id, other) in [(matriz, filial), (filial, matriz)] {
            let (own, foreign) = (movement_line(company_id), movement_line(other));
            let record = movement_record(
                company_id,
                serde_json::json!([own, foreign]),
                minutes_ago(1),
            );
            let mut hidden = foreign.clone();
            for field in ["product_id", "owner_id", "harvest_id"] {
                hidden[field] = serde_json::json!(RESTRICTED);
            }
            let expected = serde_json::json!([own, hidden]);
            let owner = owner_of(company_id);

            for reader in [
                owner.clone().with_assistant_connection(Uuid::now_v7()),
                owner,
                restricted_in(company_id, &["change_record:read"]),
                Actor::integration(
                    None,
                    Uuid::now_v7(),
                    company_id,
                    ["change_record:read".to_string()].into(),
                ),
            ] {
                let read = read_by(&reader, record.clone()).await;

                assert_eq!(read.before().unwrap()["lines"], expected);
                assert_eq!(read.after().unwrap()["lines"], expected);
                assert_eq!(read.after().unwrap()["kind"], "transfer");
            }
        }
    }

    #[tokio::test]
    async fn the_balance_the_other_company_was_left_with_hides_its_ids_and_its_quantity() {
        let company_id = Uuid::now_v7();
        let (own, foreign) = (movement_line(company_id), movement_line(Uuid::now_v7()));
        let mut unplaced = foreign.clone();
        unplaced.as_object_mut().unwrap().remove("company_id");
        let mut fields = change_record_fields(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(1),
        );
        fields.action = "inventory.movement.reverse".to_string();
        fields.after = Some(serde_json::json!({
            "lines": [foreign],
            "negative_balances": [own, foreign, unplaced]
        }));
        let record = ChangeRecord::new(fields).unwrap();
        let hide = |entry: &serde_json::Value, fields: &[&str]| {
            let mut hidden = entry.clone();
            for field in fields {
                hidden[*field] = serde_json::json!(RESTRICTED);
            }
            hidden
        };
        let ids = ["product_id", "owner_id", "harvest_id"];
        let balance = ["product_id", "owner_id", "harvest_id", "quantity"];

        let read = read_by(&owner_of(company_id), record).await;

        assert_eq!(
            read.after(),
            Some(&serde_json::json!({
                "lines": [hide(&foreign, &ids)],
                "negative_balances": [own, hide(&foreign, &balance), hide(&unplaced, &balance)]
            }))
        );
    }

    #[tokio::test]
    async fn the_company_stock_of_the_other_company_stays_null() {
        let company_id = Uuid::now_v7();
        let mut foreign = movement_line(Uuid::now_v7());
        foreign["owner_id"] = serde_json::Value::Null;
        let record = movement_record(company_id, serde_json::json!([foreign]), minutes_ago(1));

        let read = read_by(&owner_of(company_id), record).await;

        let line = &read.after().unwrap()["lines"][0];
        assert_eq!(line["owner_id"], serde_json::Value::Null);
        assert_eq!(line["product_id"], RESTRICTED);
    }

    #[tokio::test]
    async fn a_malformed_movement_line_never_fails_and_hides_what_it_does_not_place() {
        let company_id = Uuid::now_v7();
        let own = movement_line(company_id);
        let lines = serde_json::json!([
            null,
            42,
            "line",
            {},
            { "product_id": "p1" },
            { "company_id": 7, "harvest_id": "h1" },
            { "company_id": "not an id", "owner_id": "o1" },
            own
        ]);

        let read = read_by(
            &owner_of(company_id),
            movement_record(company_id, lines, minutes_ago(1)),
        )
        .await;

        assert_eq!(
            read.after().unwrap()["lines"],
            serde_json::json!([
                null,
                42,
                "line",
                {},
                { "product_id": RESTRICTED },
                { "company_id": 7, "harvest_id": RESTRICTED },
                { "company_id": "not an id", "owner_id": RESTRICTED },
                own
            ])
        );
        for lines in [
            serde_json::Value::Null,
            serde_json::json!("lines"),
            serde_json::json!({}),
        ] {
            let record = movement_record(company_id, lines, minutes_ago(1));

            assert_eq!(read_by(&owner_of(company_id), record.clone()).await, record);
        }
    }

    #[tokio::test]
    async fn hiding_the_values_never_rewrites_the_stored_record() {
        let company_id = Uuid::now_v7();
        let record = payment_account_record(company_id, Some("partner_payment_account:read"));
        let repository = Arc::new(FakeChangeRecordRepository::with(vec![record.clone()]));
        let usecase = GetChangeRecordUseCase::new(
            repository.clone(),
            Arc::new(FakeActorDirectory::default()),
            Arc::new(FakePayDirectory::default()),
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

    #[tokio::test]
    async fn a_documents_record_is_not_found_through_an_assistant_connection() {
        let company_id = Uuid::now_v7();
        let mut fields = change_record_fields(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(1),
        );
        fields.action = "finance.document.update".to_owned();
        let id = fields.id;
        let usecase = usecase(
            vec![ChangeRecord::new(fields).unwrap()],
            FakeActorDirectory::default(),
        );
        let owner = owner_of(company_id);
        let request = || GetChangeRecordRequest { id };
        assert!(usecase.handle(&owner, request()).await.is_ok());
        let through_assistant = owner.with_assistant_connection(Uuid::now_v7());
        assert!(matches!(
            usecase.handle(&through_assistant, request()).await,
            Err(UseCaseError::NotFound("change_record"))
        ));
    }
}
