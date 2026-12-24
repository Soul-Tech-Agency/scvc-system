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
    assert!(before.to_string().contains("+5514999999999"), "{before}");

    farm.post(&format!("/partners/{}/purge", farm.partner), None)
        .await;
    farm.api.dispatcher.deliver_pending().await;

    let (_, after) = farm.call("GET", &records, None).await;
    assert_eq!(after["meta"]["total"], before["meta"]["total"]);
    assert!(!after.to_string().contains("99999"), "{after}");
    let invitations: i64 = sqlx::query_scalar("SELECT count(*) FROM staff.time_clock_invitations")
        .fetch_one(&farm.api.pool)
        .await
        .unwrap();
    assert_eq!(invitations, 0);
}
