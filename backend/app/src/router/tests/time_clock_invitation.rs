#![allow(clippy::unwrap_used)]

use super::*;

struct Farm {
    api: Running,
    token: String,
    company: String,
    partner: String,
    employee: String,
}

impl Farm {
    async fn start(pool: PgPool) -> Self {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let mut farm = Self {
            api,
            token,
            company,
            partner: String::new(),
            employee: String::new(),
        };
        let partner = farm
            .post(
                "/partners",
                Some(json!({
                    "name": "Ana Souza",
                    "phone": "(14) 98888-7777",
                    "document": "529.982.247-25",
                    "types": ["employee"]
                })),
            )
            .await;
        farm.partner = partner["data"]["id"].as_str().unwrap().to_string();
        let employee = farm
            .post(
                "/employees",
                Some(json!({
                    "partner_id": farm.partner,
                    "kind": "day_laborer",
                    "job_title": "Operador",
                    "admitted_on": "2026-01-05"
                })),
            )
            .await;
        farm.employee = employee["data"]["id"].as_str().unwrap().to_string();
        farm
    }

    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let (status, _, answer) = self
            .api
            .call(method, path, Some(&self.token), Some(&self.company), body)
            .await;
        (status, answer)
    }

    async fn post(&self, path: &str, body: Option<Value>) -> Value {
        let (status, answer) = self.call("POST", path, body).await;
        assert!(status.is_success(), "{path}: {answer}");
        answer
    }

    async fn state(&self) -> Value {
        let path = format!("/employees/{}/time-clock", self.employee);
        let (status, answer) = self.call("GET", &path, None).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer["data"]["state"].clone()
    }

    async fn invite(&self) {
        self.post(
            &format!("/employees/{}/time-clock/invitation", self.employee),
            Some(json!({ "phone": "(14) 99999-9999" })),
        )
        .await;
    }

    async fn show_name(&self) -> Value {
        let path = format!("/employees/{}/time-clock/account-name", self.employee);
        self.post(&path, None).await["data"].clone()
    }

    async fn release(&self) -> Value {
        let shown = self.show_name().await;
        self.post(
            &format!("/employees/{}/time-clock/release", self.employee),
            Some(json!({ "reference": shown["reference"] })),
        )
        .await["data"]
            .clone()
    }

    async fn unlink(&self) {
        let path = format!("/employees/{}", self.employee);
        let (_, employee) = self.call("GET", &path, None).await;
        let body = json!({ "user_id": null, "version": employee["data"]["version"] });
        let (status, answer) = self.call("PATCH", &path, Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
    }

    async fn remove_member(&self, member_id: &str) {
        let (status, _) = self
            .call("DELETE", &format!("/members/{member_id}"), None)
            .await;
        assert_eq!(status, StatusCode::OK);
    }

    async fn member_id(&self, user_id: Uuid) -> String {
        let (_, answer) = self.call("GET", "/members", None).await;
        answer["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|member| member["user_id"] == json!(user_id))
            .and_then(|member| member["id"].as_str())
            .unwrap()
            .to_string()
    }

    async fn access_of(&self, user_id: Uuid) -> Option<Value> {
        self.api.dispatcher.deliver_pending().await;
        let (status, answer) = self.call("GET", "/members", None).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|member| member["user_id"] == json!(user_id))
            .map(|member| json!([member["role"], member["permissions"]]))
    }
}

#[sqlx::test]
async fn the_released_person_becomes_a_member_without_permissions(pool: PgPool) {
    let farm = Farm::start(pool).await;
    assert_eq!(farm.state().await, "not_invited");
    farm.invite().await;
    assert_eq!(farm.state().await, "invited");
    let ana = confirmed_user_ana(&farm.api).await;
    assert_eq!(farm.state().await, "registered");
    assert_eq!(farm.access_of(ana).await, None);

    let released = farm.release().await;

    assert_eq!(released["state"], "ready");
    assert_eq!(released["phone"], "+5514999999999");
    assert_eq!(farm.access_of(ana).await, Some(json!(["restricted", []])));
    assert_eq!(farm.state().await, "ready");
    assert_eq!(farm.api.sent_with("member_added").await.len(), 2);
}

#[sqlx::test]
async fn a_released_member_keeps_the_permissions(pool: PgPool) {
    let farm = Farm::start(pool).await;
    let ana = confirmed_user_ana(&farm.api).await;
    add_ana(&farm.api, &farm.token, &farm.company).await;
    farm.invite().await;

    farm.release().await;

    assert_eq!(
        farm.access_of(ana).await,
        Some(json!(["restricted", ["partner:read"]]))
    );
    assert_eq!(farm.state().await, "ready");
}

#[sqlx::test]
async fn the_purge_of_the_partner_hides_the_invited_phone_in_the_audit(pool: PgPool) {
    let farm = Farm::start(pool).await;
    farm.invite().await;
    farm.api.dispatcher.deliver_pending().await;
    let records = format!(
        "/change-records?entity=employee&entity_id={}",
        farm.employee
    );
    let (_, before) = farm.call("GET", &records, None).await;
    assert!(
        before.to_string().contains("\"phone_ending\":\"9999\""),
        "{before}"
    );
    assert!(
        before
            .to_string()
            .contains("\"differs_from_register\":true"),
        "{before}"
    );
    assert!(!before.to_string().contains("99999999"), "{before}");

    farm.post(&format!("/partners/{}/purge", farm.partner), None)
        .await;
    farm.api.dispatcher.deliver_pending().await;

    let (_, after) = farm.call("GET", &records, None).await;
    assert_eq!(after["meta"]["total"], before["meta"]["total"]);
    assert!(!after.to_string().contains("9999"), "{after}");
    let invitations: i64 = sqlx::query_scalar("SELECT count(*) FROM staff.time_clock_invitations")
        .fetch_one(&farm.api.pool)
        .await
        .unwrap();
    assert_eq!(invitations, 0);
}

#[sqlx::test]
async fn an_invited_phone_finds_only_the_account_that_confirmed_it_by_whatsapp(pool: PgPool) {
    let farm = Farm::start(pool).await;
    let api = &farm.api;
    let sign_up = async |body: Value| {
        let (status, _, answer) = api.call("POST", "/users", None, None, Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        code_in(api.sent_with("sign_up_code").await.last().unwrap())
    };
    let log_in = async |contact: &str, code: String| {
        let body = json!({ "contact": contact, "code": code });
        let (status, headers, answer) = api
            .call("POST", "/auth/sessions", None, None, Some(body))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        api.dispatcher.deliver_pending().await;
        let token = session_cookie(&headers);
        api.call("GET", "/me", Some(&token), None, None).await.2["data"].clone()
    };
    let code_for = async |contact: &str| {
        sqlx::query("UPDATE auth.login_codes SET created_at = created_at - interval '5 minutes'")
            .execute(&api.pool)
            .await
            .unwrap();
        let body = json!({ "contact": contact });
        let (status, _, _) = api
            .call("POST", "/auth/codes", None, None, Some(body))
            .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        code_in(api.sent_with("login_code").await.last().unwrap())
    };
    let code = sign_up(json!({
        "name": "Maria", "email": "maria@example.com", "phone": "(14) 99999-9999",
        "document": "111.444.777-35", "confirmation_channel": "email"
    }))
    .await;
    let maria = log_in("maria@example.com", code).await;
    farm.invite().await;
    assert_eq!(farm.state().await, "invited");

    let code = sign_up(json!({
        "name": "José", "phone": "(14) 99999-9999",
        "document": "529.982.247-25", "confirmation_channel": "whatsapp"
    }))
    .await;
    let jose = log_in("(14) 99999-9999", code).await;

    assert_eq!(jose["name"], "José");
    assert_eq!(jose["phone_proven"], true);
    assert_eq!(farm.state().await, "registered");
    assert_eq!(farm.show_name().await["name"], "José");
    let code = code_for("(14) 99999-9999").await;
    assert_eq!(log_in("(14) 99999-9999", code).await["id"], jose["id"]);
    let code = code_for("maria@example.com").await;
    assert_eq!(log_in("maria@example.com", code).await, maria);
    assert_eq!(maria["phone"], "+5514999999999");
    assert_eq!(maria["phone_proven"], false);
}

#[derive(Clone, Copy, Debug)]
enum Undone {
    Unlinked,
    Terminated,
    Removed,
}

async fn released_and_undone_before_the_event(pool: PgPool, undone: Undone) {
    let farm = Farm::start(pool).await;
    let ana = confirmed_user_ana(&farm.api).await;
    farm.invite().await;
    farm.release().await;
    let path = format!("/employees/{}", farm.employee);
    match undone {
        Undone::Unlinked => farm.unlink().await,
        Undone::Terminated => {
            farm.post(
                &format!("{path}/terminate"),
                Some(json!({ "terminated_on": "2026-01-06" })),
            )
            .await;
        }
        Undone::Removed => {
            let (status, answer) = farm.call("DELETE", &path, None).await;
            assert_eq!(status, StatusCode::OK, "{answer}");
        }
    }

    assert_eq!(farm.access_of(ana).await, None, "{undone:?}");
    assert!(farm.api.sent_with("member_added").await.is_empty());
}

#[sqlx::test]
async fn nobody_is_added_when_the_event_arrives_after_the_unlinking(pool: PgPool) {
    released_and_undone_before_the_event(pool, Undone::Unlinked).await;
}

#[sqlx::test]
async fn nobody_is_added_when_the_event_arrives_after_the_termination(pool: PgPool) {
    released_and_undone_before_the_event(pool, Undone::Terminated).await;
}

#[sqlx::test]
async fn nobody_is_added_when_the_event_arrives_after_the_removal_of_the_employee(pool: PgPool) {
    released_and_undone_before_the_event(pool, Undone::Removed).await;
}

#[sqlx::test]
async fn nobody_is_added_when_the_event_arrives_after_a_manager_removed_the_member(pool: PgPool) {
    let farm = Farm::start(pool).await;
    let ana = confirmed_user_ana(&farm.api).await;
    let member = add_ana(&farm.api, &farm.token, &farm.company).await;
    let told = farm.api.sent_with("member_added").await.len();
    farm.invite().await;
    farm.release().await;

    farm.remove_member(&member).await;

    assert_eq!(farm.access_of(ana).await, None);
    assert_eq!(farm.api.sent_with("member_added").await.len(), told);
    assert_eq!(farm.state().await, "not_a_member");
}

#[sqlx::test]
async fn an_employee_unlinked_and_then_removed_from_the_members_is_released_again(pool: PgPool) {
    let farm = Farm::start(pool).await;
    let ana = confirmed_user_ana(&farm.api).await;
    let alone = Some(json!(["restricted", []]));
    farm.invite().await;
    farm.release().await;
    assert_eq!(farm.access_of(ana).await, alone);

    farm.unlink().await;
    assert_eq!(farm.state().await, "not_invited");
    farm.invite().await;
    assert_eq!(farm.release().await["state"], "ready");
    assert_eq!(farm.access_of(ana).await, alone);

    farm.remove_member(&farm.member_id(ana).await).await;
    assert_eq!(farm.access_of(ana).await, None);
    farm.unlink().await;
    farm.invite().await;
    farm.release().await;

    assert_eq!(farm.access_of(ana).await, alone);
    assert_eq!(farm.state().await, "ready");
    assert_eq!(farm.api.sent_with("member_added").await.len(), 4);
}
