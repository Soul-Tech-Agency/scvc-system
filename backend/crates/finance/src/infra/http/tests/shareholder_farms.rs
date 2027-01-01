//! The sócio the owner chooses for each farm (SOC-P7), over HTTP and on a real database.
use super::*;
use crate::application::repositories::traits::shareholder_repository::{
    FarmChoice, FarmChoiceChange,
};
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::infra::database::export::export_sharing;
use crate::infra::database::testing::{reapply_after, revert_after};
use chrono::Utc;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;

const FARMS: &str = "/shareholder-farms";
const SET: &str = "finance.settings.set_farm";
const BEFORE: &str = "20270319100000";
const DOWN: &str =
    include_str!("../../../../migrations/20270320100000_create_shareholder_farms.down.sql");

struct Case {
    api: Api,
    joao: Uuid,
    maria: Uuid,
    pedro: Uuid,
    /// It has João's CPF.
    farm: Uuid,
}

impl Case {
    async fn new(pool: &PgPool) -> Self {
        let api = api(pool).await;
        let (joao, maria, pedro) = (api.producer, api.buyer, api.supplier);
        for (partner, name) in [(joao, "João"), (maria, "Maria"), (pedro, "Pedro")] {
            api.partners.set(api.company_id, partner, name);
        }
        api.members.set(api.company_id, api.user_id, "Ana");
        api.ok(
            Method::PATCH,
            "/finance/settings",
            Some(json!({ "shareholder_ids": [joao, maria, pedro] })),
        )
        .await;
        let farm = Uuid::now_v7();
        api.owners.farm(farm, "Fazenda Exemplo", &[joao]);
        api.owners.grant(farm, api.user_id, "title:read");
        Self {
            api,
            joao,
            maria,
            pedro,
            farm,
        }
    }

    fn body(&self, partner_id: Option<Uuid>, seen: Option<Uuid>) -> Option<Value> {
        Some(json!({
            "farm_company_id": self.farm,
            "partner_id": partner_id,
            "current_partner_id": seen,
        }))
    }

    async fn set(&self, partner_id: Option<Uuid>, seen: Option<Uuid>) -> (StatusCode, Value) {
        self.api
            .owner(Method::PUT, FARMS, self.body(partner_id, seen))
            .await
    }

    async fn stored(&self) -> Vec<FarmChoice> {
        self.stored_by(self.api.company_id).await
    }

    async fn stored_by(&self, company_id: Uuid) -> Vec<FarmChoice> {
        repositories(&self.api.pool)
            .shareholders
            .farm_choices(company_id)
            .await
            .unwrap()
    }

    /// The choice of another company for a farm, or ours for another farm.
    async fn insert(&self, company_id: Uuid, farm: Uuid, partner_id: Uuid) {
        sqlx::query(
            "INSERT INTO finance.shareholder_farms
               (company_id, farm_company_id, partner_id, linked_by, linked_at)
             VALUES ($1, $2, $3, $4, now())",
        )
        .bind(company_id)
        .bind(farm)
        .bind(partner_id)
        .bind(self.api.user_id)
        .execute(&self.api.pool)
        .await
        .unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn the_owner_chooses_sees_it_in_the_position_and_goes_back_to_the_cpf(pool: PgPool) {
    let case = Case::new(&pool).await;
    let api = &case.api;
    api.ok(Method::GET, "/categories", None).await;
    owed_by_company(api, case.farm, 125_000).await;
    case.insert(Uuid::now_v7(), case.farm, Uuid::now_v7()).await;
    let debts = async |partner: Uuid| {
        let uri = format!("/shareholder-positions/{partner}");
        api.ok(Method::GET, &uri, None).await["data"]["farm_debts"].clone()
    };
    let by_cpf = json!({
        "farm_company_id": case.farm,
        "farm_name": "Fazenda Exemplo",
        "by_cpf": { "partner_id": case.joao, "partner_name": "João" },
        "by_cpf_reason": null,
        "choice": null,
    });
    let his = json!([{ "farm_name": "Fazenda Exemplo", "open_amount": 125_000 }]);

    let before = api.ok(Method::GET, FARMS, None).await;
    let (status, chosen) = case.set(Some(case.maria), None).await;

    assert_eq!(before, json!({ "data": [by_cpf] }));
    assert_eq!(status, StatusCode::OK, "{chosen}");
    let mut expected = by_cpf.clone();
    expected["choice"] = json!({
        "partner_id": case.maria,
        "partner_name": "Maria",
        "in_force": true,
        "linked_by_name": "Ana",
        "linked_at": chosen["data"]["choice"]["linked_at"],
    });
    assert!(chosen["data"]["choice"]["linked_at"].is_string());
    assert_eq!(chosen["data"], expected);
    assert_eq!(
        api.ok(Method::GET, FARMS, None).await,
        json!({ "data": [expected] })
    );
    assert_eq!(debts(case.maria).await, his);
    assert_eq!(debts(case.joao).await, json!([]));

    let (status, back) = case.set(None, Some(case.maria)).await;

    assert_eq!(status, StatusCode::OK, "{back}");
    assert_eq!(back["data"], by_cpf);
    assert_eq!(debts(case.joao).await, his);
    assert!(case.stored().await.is_empty());
    assert_eq!(api.audits(SET).await, 2);
}

#[sqlx::test(migrations = false)]
async fn the_farm_routes_answer_the_documented_errors(pool: PgPool) {
    let case = Case::new(&pool).await;
    let api = &case.api;
    let merchant = Uuid::now_v7();
    api.owners.company(merchant, "Comércio Exemplo");
    api.owners.grant(merchant, api.user_id, "title:read");
    let of = |farm: Uuid, partner: Uuid, seen: Option<Uuid>| json!({ "farm_company_id": farm, "partner_id": partner, "current_partner_id": seen });

    for (body, status, code) in [
        (
            of(Uuid::now_v7(), case.maria, None),
            StatusCode::FORBIDDEN,
            "forbidden",
        ),
        (
            of(merchant, case.maria, None),
            StatusCode::NOT_FOUND,
            "not_found",
        ),
        (
            of(case.farm, api.carrier, None),
            StatusCode::UNPROCESSABLE_ENTITY,
            "not_a_shareholder",
        ),
        (
            of(case.farm, case.maria, Some(case.joao)),
            StatusCode::CONFLICT,
            "conflict",
        ),
        (
            json!({ "farm_company_id": case.farm, "partner_id": case.maria }),
            StatusCode::BAD_REQUEST,
            "bad_request",
        ),
        (
            json!({ "farm_company_id": case.farm, "current_partner_id": null }),
            StatusCode::BAD_REQUEST,
            "bad_request",
        ),
        (
            json!({
                "farm_company_id": case.farm, "partner_id": case.maria,
                "current_partner_id": null, "from": "2026-12-30"
            }),
            StatusCode::BAD_REQUEST,
            "bad_request",
        ),
    ] {
        assert_eq!(
            api.error(Method::PUT, FARMS, Some(body.clone())).await,
            (status, code.to_string()),
            "{body}"
        );
    }
    let member: Option<&[&str]> = Some(&["shareholder_account:read", "title:read"]);
    for (method, body) in [
        (Method::GET, None),
        (Method::PUT, case.body(Some(case.maria), None)),
    ] {
        let (status, _) = api.call(member, method, FARMS, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    assert!(case.stored().await.is_empty());
    assert_eq!(api.audits(SET).await, 0);
}

#[sqlx::test(migrations = false)]
async fn of_two_owners_at_once_one_chooses_and_the_other_gets_the_conflict(pool: PgPool) {
    let case = Case::new(&pool).await;
    let statuses = |one: (StatusCode, Value), other: (StatusCode, Value)| {
        let mut both = [one.0.as_u16(), other.0.as_u16()];
        both.sort();
        both
    };

    let (one, other) = tokio::join!(
        case.set(Some(case.maria), None),
        case.set(Some(case.joao), None)
    );
    assert_eq!(statuses(one, other), [200, 409]);
    let first = case.stored().await;
    assert_eq!(first.len(), 1);
    assert_eq!(case.api.audits(SET).await, 1);

    let seen = Some(first[0].partner_id);
    let (one, other) = tokio::join!(case.set(Some(case.pedro), seen), case.set(None, seen));
    assert_eq!(statuses(one, other), [200, 409]);
    assert_eq!(case.api.audits(SET).await, 2);
}

#[sqlx::test(migrations = false)]
async fn each_write_fits_only_the_choice_its_author_saw(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.insert(case.api.company_id, case.farm, case.maria)
        .await;
    let before = case.stored().await;

    for (seen, partner_id) in [
        (None, Some(case.pedro)),
        (Some(case.joao), Some(case.pedro)),
        (Some(case.joao), None),
    ] {
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "test",
            case.farm,
        ));
        changes.shareholder.farm_choices.push(FarmChoiceChange {
            company_id: case.api.company_id,
            farm_company_id: case.farm,
            seen,
            partner_id,
            linked_by: case.api.user_id,
            linked_at: Utc::now(),
        });

        let refused = repositories(&pool).unit_of_work.commit(changes).await;

        assert!(
            matches!(&refused, Err(RepositoryError::Conflict(name)) if name == "finance.shareholder_farms"),
            "{refused:?}"
        );
        assert_eq!(case.stored().await, before);
    }
    assert_eq!(case.api.audits("finance.test").await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_purge_of_either_company_takes_the_choice_and_leaves_the_others(pool: PgPool) {
    let case = Case::new(&pool).await;
    let (ours, stranger, kept) = (case.api.company_id, Uuid::now_v7(), Uuid::now_v7());
    case.insert(ours, case.farm, case.maria).await;
    case.insert(ours, kept, case.maria).await;
    case.insert(stranger, kept, Uuid::now_v7()).await;

    case.api
        .deliver(&CompanyPurged {
            company_id: case.farm,
        })
        .await;
    let after_the_farm: Vec<Uuid> = case
        .stored()
        .await
        .iter()
        .map(|choice| choice.farm_company_id)
        .collect();
    case.api.deliver(&CompanyPurged { company_id: ours }).await;

    assert_eq!(after_the_farm, [kept]);
    assert_eq!(case.api.audits("finance.company_purged").await, 2);
    assert!(case.stored().await.is_empty());
    assert_eq!(case.stored_by(stranger).await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn the_export_names_the_farm_without_its_id_and_leaves_out_a_removed_one(pool: PgPool) {
    let case = Case::new(&pool).await;
    let api = &case.api;
    let removed = Uuid::now_v7();
    api.owners.farm(removed, "Fazenda Removida", &[]);
    case.insert(api.company_id, case.farm, case.maria).await;
    case.insert(api.company_id, removed, case.maria).await;
    case.insert(Uuid::now_v7(), case.farm, case.joao).await;
    api.owners.remove_company(removed);

    let files = export_sharing(&pool, &*api.owners, api.company_id)
        .await
        .unwrap();

    let file = files
        .iter()
        .find(|file| file.path() == "financeiro/socios_fazendas.csv")
        .unwrap();
    let text = String::from_utf8(file.bytes().to_vec()).unwrap();
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert_eq!(lines[0], "Id do sócio;Fazenda;Escolhido por;Escolhido em");
    assert!(
        lines[1].starts_with(&format!("{};Fazenda Exemplo;{};", case.maria, api.user_id)),
        "{text}"
    );
    assert!(!text.contains(&case.farm.to_string()));
}

#[sqlx::test(migrations = false)]
async fn the_way_down_refuses_with_a_choice_and_comes_back_without_one(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.insert(case.api.company_id, case.farm, case.maria)
        .await;
    let before = case.stored().await;

    let refused = sqlx::raw_sql(DOWN).execute(&pool).await.unwrap_err();

    assert!(
        refused.to_string().contains("undoing would lose it"),
        "{refused}"
    );
    assert_eq!(case.stored().await, before);
    let (status, _) = case.set(None, Some(case.maria)).await;
    assert_eq!(status, StatusCode::OK);
    revert_after(&pool, BEFORE).await;
    reapply_after(&pool, BEFORE).await;
    assert!(case.stored().await.is_empty());
}
