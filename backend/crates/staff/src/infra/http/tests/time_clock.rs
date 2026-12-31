use chrono::DateTime;
use shared_kernel::UseCaseError;
use shared_kernel::events::{CompanyPurged, Event, EventEnvelope, PartnerPurged};

use super::*;
use crate::application::ports::fakes::clock::FixedClock;
use crate::application::ports::fakes::membership_directory::FakeMembershipDirectory;
use crate::application::usecases::time_clock::release::ReleaseTimeClockRequest;
use crate::application::usecases::time_clock::show_name::ShowAccountNameRequest;
use crate::infra::database::testing::events;

const ALL: &[&str] = &[
    "employee:read",
    "employee:update",
    "time_punch:update",
    "member:create",
];
const PHONE: &str = "+5514966665555";
const OTHER_PHONE: &str = "+5514955554444";

struct Setup {
    api: Api,
    memberships: FakeMembershipDirectory,
    limits: Arc<FakeTimeClockLimits>,
    maria: Uuid,
    account: Uuid,
}

async fn setup(pool: &PgPool) -> Setup {
    let mut api = api(pool).await;
    let memberships = api.world.memberships();
    let limits = Arc::new(FakeTimeClockLimits::default());
    api.router = router_with_finance(
        pool.clone(),
        Arc::new(api.world.partners()),
        Arc::new(memberships.clone()),
        Arc::new(api.world.companies()),
        Arc::new(UnwiredFinanceDirectory),
        Arc::new(FakeCostCenterDirectory::default()),
        limits.clone(),
    );
    Setup {
        maria: api.world.maria.id(),
        api,
        memberships,
        limits,
        account: Uuid::now_v7(),
    }
}

impl Setup {
    async fn manager(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let uri = format!("/employees/{}/time-clock{path}", self.maria);
        self.api.call(As::Member(ALL), method, &uri, body).await
    }

    async fn state(&self) -> Value {
        let (status, body) = self.manager(Method::GET, "", None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"].clone()
    }

    async fn invite(&self, phone: &str) -> (StatusCode, Value) {
        self.manager(Method::POST, "/invitation", Some(json!({ "phone": phone })))
            .await
    }

    async fn show_name(&self) -> (StatusCode, Value) {
        self.manager(Method::POST, "/account-name", None).await
    }

    async fn release(&self, reference: &Value) -> (StatusCode, Value) {
        self.manager(
            Method::POST,
            "/release",
            Some(json!({ "reference": reference })),
        )
        .await
    }

    /// Maria invited and signed up; answers the reference of the name shown.
    async fn shown(&self) -> Value {
        assert_eq!(self.invite(PHONE).await.0, StatusCode::OK);
        self.memberships
            .sign_up(PHONE, self.account, "Maria de Souza Lima");
        let (status, body) = self.show_name().await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"]["reference"].clone()
    }

    async fn assert_nothing_released(&self) {
        let user_id: Option<Uuid> =
            sqlx::query_scalar("SELECT user_id FROM staff.employees WHERE id = $1")
                .bind(self.maria)
                .fetch_one(&self.api.pool)
                .await
                .unwrap();
        assert_eq!(user_id, None);
        assert!(events(&self.api.pool, "TimeClockReleased").await.is_empty());
        assert!(self.limits.released_names().is_empty());
    }

    async fn age_invitation(&self, days: i32) {
        sqlx::query(
            "UPDATE staff.time_clock_invitations
             SET invited_at = now() - make_interval(days => $1)",
        )
        .bind(days)
        .execute(&self.api.pool)
        .await
        .unwrap();
    }

    async fn invitations(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM staff.time_clock_invitations")
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }

    async fn put_invitation(&self, employee_id: Uuid) {
        sqlx::query(
            "INSERT INTO staff.time_clock_invitations
               (employee_id, company_id, phone, invited_by, invited_at)
             VALUES ($1, $2, $3, $4, now())
             ON CONFLICT (employee_id) DO NOTHING",
        )
        .bind(employee_id)
        .bind(self.api.world.company_id)
        .bind(PHONE)
        .bind(self.api.world.manager_user)
        .execute(&self.api.pool)
        .await
        .unwrap();
    }

    fn ports(&self, shown: Arc<ShownAccounts>, now: DateTime<Utc>) -> TimeClockPorts {
        TimeClockPorts {
            employees: Arc::new(PgEmployeeRepository::new(self.api.pool.clone())),
            invitations: Arc::new(PgTimeClockInvitationRepository::new(self.api.pool.clone())),
            partners: Arc::new(self.api.world.partners()),
            memberships: Arc::new(self.memberships.clone()),
            limits: self.limits.clone(),
            shown,
            clock: Arc::new(FixedClock(now)),
        }
    }

    fn actor(&self) -> Actor {
        Actor::user(
            None,
            self.api.world.manager_user,
            self.api.world.company_id,
            false,
            ALL.iter().map(|value| value.to_string()).collect(),
        )
    }

    async fn deliver<E: Event>(&self, event: &E) {
        let envelope = EventEnvelope::new(&Caller::system(None), event);
        crate::infra::events::subscribers(
            self.api.pool.clone(),
            Arc::new(UnwiredFinanceDirectory),
            Arc::new(self.api.world.companies()),
        )
        .iter()
        .find(|subscriber| subscriber.event_type() == envelope.event_type)
        .unwrap()
        .handle(&envelope)
        .await
        .unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn goes_from_the_invitation_to_the_release(pool: PgPool) {
    let s = setup(&pool).await;
    assert_eq!(
        s.state().await,
        json!({
            "state": "not_invited", "phone": null, "invited_at": null,
            "differs_from_register": null, "ready_from": null
        })
    );

    let (status, invited) = s.invite("(14) 96666-5555").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(invited["data"]["state"], "invited");
    assert_eq!(invited["data"]["phone"], PHONE);
    assert_eq!(s.state().await["state"], "invited");
    assert_eq!(s.show_name().await.0, StatusCode::CONFLICT);

    s.memberships
        .sign_up(PHONE, s.account, "Maria de Souza Lima");
    let registered = s.state().await;
    assert_eq!(registered["state"], "registered");
    assert_eq!(registered["phone"], PHONE);

    let (_, name) = s.show_name().await;
    assert_eq!(name["data"]["name"], "Maria S. L.");
    assert_eq!(name["data"]["phone"], PHONE);
    let (status, released) = s.release(&name["data"]["reference"]).await;

    assert_eq!(status, StatusCode::OK, "{released}");
    assert_eq!(
        released["data"],
        json!({
            "state": "ready", "phone": PHONE, "invited_at": null,
            "differs_from_register": null, "ready_from": null
        })
    );
    assert_eq!(
        events(&pool, "TimeClockReleased").await,
        [json!({
            "company_id": s.api.world.company_id,
            "employee_id": s.maria,
            "user_id": s.account,
        })]
    );
    let updates = actions(&pool, "staff.employee.update").await;
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0]["after"]["user_id"], json!(s.account));
    assert_eq!(s.limits.released_names(), [(s.maria, s.account)]);
    assert_eq!(s.invitations().await, 0);
    assert_eq!(s.state().await["state"], "not_a_member");
}

#[sqlx::test(migrations = false)]
async fn a_member_released_is_ready_at_once_even_for_who_cannot_read_members(pool: PgPool) {
    let s = setup(&pool).await;
    s.invite(PHONE).await;
    let member = s.api.world.manager_user;
    s.memberships.sign_up(PHONE, member, "Ana Gestora");
    sqlx::query("UPDATE staff.employees SET admitted_on = current_date + 40 WHERE id = $1")
        .bind(s.maria)
        .execute(&pool)
        .await
        .unwrap();
    let (_, name) = s.show_name().await;

    let (status, released) = s.release(&name["data"]["reference"]).await;

    assert_eq!(status, StatusCode::OK);
    assert!(released["data"]["ready_from"].is_string());
    let state = s.state().await;
    assert_eq!(state["state"], "ready");
    assert_eq!(state["phone"], "14977777777");
    assert_eq!(state["ready_from"], released["data"]["ready_from"]);
}

#[sqlx::test(migrations = false)]
async fn the_state_and_the_employee_never_carry_the_name_or_the_account(pool: PgPool) {
    let s = setup(&pool).await;
    let carries = async |step: &str| {
        let (_, employee) = s
            .api
            .call(
                As::Member(ALL),
                Method::GET,
                &format!("/employees/{}", s.maria),
                None,
            )
            .await;
        let answers = format!("{}{employee}", s.state().await);
        assert!(!answers.contains("Lima"), "{step}: {answers}");
        assert!(!answers.contains("S. L."), "{step}: {answers}");
        answers.contains(&s.account.to_string())
    };

    assert!(!carries("not invited").await);
    s.invite(PHONE).await;
    assert!(!carries("invited").await);
    s.memberships
        .sign_up(PHONE, s.account, "Maria de Souza Lima");
    assert!(!carries("registered").await);
    s.show_name().await;
    assert!(!carries("shown").await);
}

#[sqlx::test(migrations = false)]
async fn a_release_is_refused_when_the_account_changed(pool: PgPool) {
    let s = setup(&pool).await;
    let reference = s.shown().await;
    s.memberships.sign_up(PHONE, Uuid::now_v7(), "Outra Pessoa");

    let (status, body) = s.release(&reference).await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "conflict");
    s.assert_nothing_released().await;
}

#[sqlx::test(migrations = false)]
async fn a_release_is_refused_when_the_invitation_was_made_again(pool: PgPool) {
    let s = setup(&pool).await;
    for phone in [PHONE, OTHER_PHONE] {
        let reference = s.shown().await;
        assert_eq!(s.invite(phone).await.0, StatusCode::OK);

        assert_eq!(s.release(&reference).await.0, StatusCode::CONFLICT);
    }
    s.assert_nothing_released().await;
}

#[sqlx::test(migrations = false)]
async fn a_reference_lasts_ten_minutes(pool: PgPool) {
    let s = setup(&pool).await;
    s.shown().await;
    let now = Utc::now();
    let shown = Arc::new(ShownAccounts::default());
    let show = ShowAccountNameUseCase::new(s.ports(shown.clone(), now));
    let request = || ShowAccountNameRequest {
        employee_id: s.maria,
    };
    let release_after = async |reference: Uuid, seconds: i64| {
        ReleaseTimeClockUseCase::new(s.ports(shown.clone(), now + Duration::seconds(seconds)))
            .handle(
                &s.actor(),
                ReleaseTimeClockRequest {
                    employee_id: s.maria,
                    reference,
                },
            )
            .await
            .map(|_| ())
    };

    let expired = show.handle(&s.actor(), request()).await.unwrap().reference;
    let refused = release_after(expired, 600).await;
    assert!(matches!(refused, Err(UseCaseError::Repository(_))));
    s.assert_nothing_released().await;

    let fresh = show.handle(&s.actor(), request()).await.unwrap().reference;
    release_after(fresh, 599).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_reference_works_once_and_only_for_who_saw_the_name(pool: PgPool) {
    let s = setup(&pool).await;
    let reference = s.shown().await;
    let uri = format!("/employees/{}/time-clock/release", s.maria);
    let body = || Some(json!({ "reference": reference }));

    let (status, _) = s.api.owner(Method::POST, &uri, body()).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let unknown = s.release(&json!(Uuid::now_v7())).await.0;
    assert_eq!(unknown, StatusCode::CONFLICT);
    s.assert_nothing_released().await;

    assert_eq!(s.release(&reference).await.0, StatusCode::OK);
    assert_eq!(s.release(&reference).await.0, StatusCode::CONFLICT);
    assert_eq!(s.limits.released_names().len(), 1);
    assert_eq!(events(&pool, "TimeClockReleased").await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn two_releases_at_the_same_time_make_one(pool: PgPool) {
    let s = setup(&pool).await;
    let first = s.shown().await;
    let second = s.show_name().await.1["data"]["reference"].clone();

    let (a, b) = tokio::join!(s.release(&first), s.release(&second));

    let mut statuses = [a.0, b.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);
    assert_eq!(events(&pool, "TimeClockReleased").await.len(), 1);
    assert_eq!(s.limits.released_names().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn an_account_of_another_employee_is_not_released(pool: PgPool) {
    let s = setup(&pool).await;
    s.invite(PHONE).await;
    s.memberships
        .sign_up(PHONE, s.api.world.jose_user, "José da Silva");
    let (_, name) = s.show_name().await;

    let (status, body) = s.release(&name["data"]["reference"]).await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "employee_account_in_use");
    s.assert_nothing_released().await;
}

#[sqlx::test(migrations = false)]
async fn two_employees_racing_for_one_account_make_one_link(pool: PgPool) {
    let s = setup(&pool).await;
    sqlx::query("UPDATE staff.employees SET user_id = NULL")
        .execute(&pool)
        .await
        .unwrap();
    s.memberships.sign_up(PHONE, s.account, "Maria de Souza");
    let mut requests = Vec::new();
    for employee in [s.maria, s.api.world.jose.id()] {
        let base = format!("/employees/{employee}/time-clock");
        let post = async |path: &str, body| {
            let uri = format!("{base}{path}");
            let (status, answer) = s.api.call(As::Member(ALL), Method::POST, &uri, body).await;
            assert_eq!(status, StatusCode::OK, "{answer}");
            answer["data"].clone()
        };
        post("/invitation", Some(json!({ "phone": PHONE }))).await;
        let shown = post("/account-name", None).await;
        requests.push((
            format!("{base}/release"),
            json!({ "reference": shown["reference"] }),
        ));
    }
    let release = |(uri, body): &(String, Value)| {
        let (uri, body) = (uri.clone(), body.clone());
        let s = &s;
        async move {
            s.api
                .call(As::Member(ALL), Method::POST, &uri, Some(body))
                .await
        }
    };

    let (first, second) = tokio::join!(release(&requests[0]), release(&requests[1]));

    let mut statuses = [first.0, second.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);
    let refused = if first.0 == StatusCode::OK {
        second.1
    } else {
        first.1
    };
    assert_eq!(refused["error"]["code"], "employee_account_in_use");
    assert_eq!(events(&pool, "TimeClockReleased").await.len(), 1);
    let linked: i64 = sqlx::query_scalar("SELECT count(*) FROM staff.employees WHERE user_id = $1")
        .bind(s.account)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(linked, 1);
}

/// Links `account` to José in a transaction that commits only when `call` waits on it, so `call`
/// passes the check and is refused by the unique index.
async fn refused_by_the_index(
    s: &Setup,
    account: Uuid,
    call: impl Future<Output = (StatusCode, Value)>,
) {
    let mut other = s.api.pool.begin().await.unwrap();
    sqlx::query("UPDATE staff.employees SET user_id = $2 WHERE id = $1")
        .bind(s.api.world.jose.id())
        .bind(account)
        .execute(&mut *other)
        .await
        .unwrap();
    let commit = async {
        loop {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(&s.api.pool)
            .await
            .unwrap();
            if waiting > 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        other.commit().await.unwrap();
    };
    let race = async { tokio::join!(call, commit).0 };

    let (status, body) = tokio::time::timeout(std::time::Duration::from_secs(20), race)
        .await
        .expect("the call waits on the index");

    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "employee_account_in_use");
}

#[sqlx::test(migrations = false)]
async fn a_release_that_meets_the_index_says_the_account_is_in_use(pool: PgPool) {
    let s = setup(&pool).await;
    let reference = s.shown().await;

    refused_by_the_index(&s, s.account, s.release(&reference)).await;

    s.assert_nothing_released().await;
}

#[sqlx::test(migrations = false)]
async fn linking_by_hand_that_meets_the_index_says_the_account_is_in_use(pool: PgPool) {
    let s = setup(&pool).await;
    let account = s.api.world.manager_user;
    let uri = format!("/employees/{}", s.maria);
    let (_, maria) = s.api.owner(Method::GET, &uri, None).await;
    let body = json!({ "user_id": account, "version": maria["data"]["version"] });

    refused_by_the_index(&s, account, s.api.owner(Method::PATCH, &uri, Some(body))).await;
}

#[sqlx::test(migrations = false)]
async fn registering_that_meets_the_index_says_the_account_is_in_use(pool: PgPool) {
    let s = setup(&pool).await;
    let account = s.api.world.manager_user;
    let body = json!({
        "partner_id": s.api.world.carlos_partner,
        "kind": "day_laborer",
        "user_id": account,
        "job_title": "Operador",
        "admitted_on": "2026-01-05"
    });

    refused_by_the_index(
        &s,
        account,
        s.api.owner(Method::POST, "/employees", Some(body)),
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn every_route_is_for_a_member_with_the_four_permissions(pool: PgPool) {
    let s = setup(&pool).await;
    let base = format!("/employees/{}/time-clock", s.maria);
    let routes = [
        (Method::GET, base.clone(), None),
        (
            Method::POST,
            format!("{base}/invitation"),
            Some(json!({ "phone": PHONE })),
        ),
        (Method::POST, format!("{base}/account-name"), None),
        (
            Method::POST,
            format!("{base}/release"),
            Some(json!({ "reference": Uuid::now_v7() })),
        ),
    ];
    const WITHOUT: [&[&str]; 4] = [
        &["employee:update", "time_punch:update", "member:create"],
        &["employee:read", "time_punch:update", "member:create"],
        &["employee:read", "employee:update", "member:create"],
        &["employee:read", "employee:update", "time_punch:update"],
    ];

    for (method, uri, body) in &routes {
        let (status, _) = s
            .api
            .call(As::Key(ALL), method.clone(), uri, body.clone())
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "key: {method} {uri}");
        let (status, _) = s
            .api
            .call(As::Assistant(ALL), method.clone(), uri, body.clone())
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "assistant: {method} {uri}");
        for permissions in WITHOUT {
            let (status, _) = s
                .api
                .call(As::Member(permissions), method.clone(), uri, body.clone())
                .await;
            assert_eq!(
                status,
                StatusCode::FORBIDDEN,
                "{permissions:?}: {method} {uri}"
            );
        }
    }
    assert!(s.limits.asked().is_empty(), "a 403 uses no limit");
    for (method, uri, body) in &routes {
        let (status, _) = s
            .api
            .call(As::Stranger, method.clone(), uri, body.clone())
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
    assert_eq!(s.invitations().await, 0);
}

#[sqlx::test(migrations = false)]
async fn above_a_limit_answers_429_and_writes_nothing(pool: PgPool) {
    let s = setup(&pool).await;
    s.shown().await;
    s.limits.refuse();

    for (status, body) in [
        s.invite(OTHER_PHONE).await,
        s.show_name().await,
        s.manager(Method::GET, "", None).await,
    ] {
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(body["error"]["code"], "too_many_requests");
    }
    assert_eq!(actions(&pool, "staff.employee.invite").await.len(), 1);
    assert_eq!(
        actions(&pool, "staff.employee.show_account_name")
            .await
            .len(),
        1
    );
}

#[sqlx::test(migrations = false)]
async fn an_invitation_older_than_thirty_days_is_gone_before_the_daily_job(pool: PgPool) {
    let s = setup(&pool).await;
    let reference = s.shown().await;
    s.age_invitation(29).await;
    assert_eq!(s.state().await["state"], "registered");
    assert_eq!(
        crate::clear_time_clock_invitations(pool.clone(), None)
            .await
            .unwrap(),
        0
    );

    s.age_invitation(30).await;

    assert_eq!(s.state().await["state"], "not_invited");
    assert_eq!(s.show_name().await.0, StatusCode::CONFLICT);
    assert_eq!(s.release(&reference).await.0, StatusCode::CONFLICT);
    s.assert_nothing_released().await;
    assert_eq!(s.invitations().await, 1);
    assert_eq!(
        crate::clear_time_clock_invitations(pool.clone(), None)
            .await
            .unwrap(),
        1
    );
    assert_eq!(s.invite(PHONE).await.0, StatusCode::OK);
}

#[sqlx::test(migrations = false)]
async fn the_audit_hides_the_phone_and_leaves_the_name_out(pool: PgPool) {
    let s = setup(&pool).await;
    s.shown().await;
    let partner = s.api.world.maria.partner_id();

    let invited = actions(&pool, "staff.employee.invite").await;
    let shown = actions(&pool, "staff.employee.show_account_name").await;

    assert_eq!(invited[0]["after"]["phone_ending"], "5555");
    assert!(!invited[0].to_string().contains("66665555"));
    assert_eq!(invited[0]["personal_fields"], json!(["/phone_ending"]));
    assert_eq!(invited[0]["subject_ids"], json!([partner]));
    assert_eq!(invited[0]["read_permission"], "employee:read");
    assert_eq!(shown[0]["entity_id"], json!(s.maria));
    assert_eq!(shown[0]["subject_ids"], json!([partner, s.account]));
    assert_eq!(shown[0]["after"], Value::Null);
    assert!(!shown[0].to_string().contains("Maria"));
}

#[sqlx::test(migrations = false)]
async fn a_phone_other_than_the_registers_is_told_in_the_state_and_in_the_audit(pool: PgPool) {
    let s = setup(&pool).await;
    let before_the_ninth_digit = "+551466665555";
    for (phone, differs) in [
        (PHONE, false),
        (before_the_ninth_digit, false),
        (OTHER_PHONE, true),
    ] {
        let (_, invited) = s.invite(phone).await;
        assert_eq!(invited["data"]["differs_from_register"], differs, "{phone}");
        assert_eq!(s.state().await["differs_from_register"], differs, "{phone}");
    }
    s.memberships
        .sign_up(OTHER_PHONE, s.account, "Maria de Souza Lima");
    let registered = s.state().await;
    sqlx::query("UPDATE staff.employees SET user_id = NULL")
        .execute(&pool)
        .await
        .unwrap();
    let without_a_phone = format!("/employees/{}/time-clock/invitation", s.api.world.jose.id());
    let body = Some(json!({ "phone": PHONE }));
    let (status, unknown) = s.api.owner(Method::POST, &without_a_phone, body).await;

    assert_eq!(registered["state"], "registered");
    assert_eq!(registered["differs_from_register"], true);
    assert_eq!(status, StatusCode::OK, "{unknown}");
    assert_eq!(unknown["data"]["differs_from_register"], Value::Null);
    let told: Vec<Value> = actions(&pool, "staff.employee.invite")
        .await
        .iter()
        .map(|record| record["after"]["differs_from_register"].clone())
        .collect();
    assert_eq!(told, [json!(false), json!(false), json!(true), Value::Null]);
}

#[sqlx::test(migrations = false)]
async fn the_account_is_found_with_or_without_the_ninth_digit(pool: PgPool) {
    let s = setup(&pool).await;
    for (typed, invited, signed_up) in [
        ("(14) 6666-1111", "+5514966661111", "+5514966661111"),
        ("(14) 6666-2222", "+5514966662222", "+551466662222"),
        ("(14) 96666-3333", "+5514966663333", "+551466663333"),
    ] {
        let (_, answer) = s.invite(typed).await;
        assert_eq!(answer["data"]["phone"], invited);
        assert_eq!(s.state().await["state"], "invited", "{typed}");

        s.memberships
            .sign_up(signed_up, s.account, "Maria de Souza Lima");

        assert_eq!(s.state().await["state"], "registered", "{typed}");
    }
}

#[sqlx::test(migrations = false)]
async fn an_invitation_stored_without_the_ninth_digit_is_released(pool: PgPool) {
    let s = setup(&pool).await;
    s.invite(PHONE).await;
    sqlx::query("UPDATE staff.time_clock_invitations SET phone = '+551466665555'")
        .execute(&pool)
        .await
        .unwrap();
    s.memberships
        .sign_up(PHONE, s.account, "Maria de Souza Lima");

    let (_, name) = s.show_name().await;
    let (status, released) = s.release(&name["data"]["reference"]).await;

    assert_eq!(status, StatusCode::OK, "{released}");
    assert_eq!(released["data"]["state"], "ready");
    assert_eq!(s.invitations().await, 0);
}

#[sqlx::test(migrations = false)]
async fn an_employee_whose_partner_is_gone_is_not_invited(pool: PgPool) {
    let s = setup(&pool).await;
    sqlx::query("UPDATE staff.employees SET partner_id = $2 WHERE id = $1")
        .bind(s.maria)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();

    let (status, body) = s.invite(PHONE).await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "conflict");
    assert_eq!(s.invitations().await, 0);
}

#[sqlx::test(migrations = false)]
async fn invites_only_who_is_active_and_not_linked_with_a_valid_phone(pool: PgPool) {
    let s = setup(&pool).await;
    let (status, body) = s.invite("123").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["field"], "phone");

    let linked = format!("/employees/{}/time-clock/invitation", s.api.world.jose.id());
    let (status, _) = s
        .api
        .owner(Method::POST, &linked, Some(json!({ "phone": PHONE })))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    sqlx::query("UPDATE staff.employees SET terminated_on = current_date - 2 WHERE id = $1")
        .bind(s.maria)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(s.invite(PHONE).await.0, StatusCode::CONFLICT);

    sqlx::query(
        "UPDATE staff.employees SET terminated_on = NULL, deleted_at = now() WHERE id = $1",
    )
    .bind(s.maria)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(s.invite(PHONE).await.0, StatusCode::NOT_FOUND);
    assert_eq!(s.invitations().await, 0);
}

#[sqlx::test(migrations = false)]
async fn linking_terminating_and_removing_delete_the_invitation(pool: PgPool) {
    let s = setup(&pool).await;
    let uri = format!("/employees/{}", s.maria);
    let writes = [
        (
            Method::PATCH,
            uri.clone(),
            Some(json!({ "user_id": s.api.world.manager_user })),
        ),
        (Method::PATCH, uri.clone(), Some(json!({ "user_id": null }))),
        (
            Method::POST,
            format!("{uri}/terminate"),
            Some(json!({ "terminated_on": days_ago(3) })),
        ),
        (Method::DELETE, uri.clone(), None),
    ];
    for (turn, (method, uri, body)) in writes.into_iter().enumerate() {
        s.put_invitation(s.maria).await;
        let (status, answer) = s.api.owner(method, &uri, body).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let kept = i64::from(turn == 1);
        assert_eq!(s.invitations().await, kept, "write {turn}");
    }
    assert_eq!(
        s.limits.links(),
        [
            (s.maria, Some(s.api.world.manager_user)),
            (s.maria, None),
            (s.maria, None)
        ]
    );
}

/// The version before this table deletes the employee without knowing the invitation.
#[sqlx::test(migrations = false)]
async fn deleting_the_employee_alone_takes_the_invitation(pool: PgPool) {
    let s = setup(&pool).await;
    s.put_invitation(s.maria).await;

    sqlx::query("DELETE FROM staff.employees WHERE id = $1")
        .bind(s.maria)
        .execute(&pool)
        .await
        .unwrap();

    assert_eq!(s.invitations().await, 0);
}

#[sqlx::test(migrations = false)]
async fn every_purge_takes_the_invitation_with_it(pool: PgPool) {
    let s = setup(&pool).await;
    s.put_invitation(s.maria).await;
    s.deliver(&PartnerPurged {
        partner_id: s.api.world.maria.partner_id(),
        company_id: s.api.world.company_id,
    })
    .await;
    assert_eq!(s.invitations().await, 0, "partner");

    let uri = format!("/employees/{}", s.maria);
    assert_eq!(
        s.api.owner(Method::DELETE, &uri, None).await.0,
        StatusCode::OK
    );
    s.put_invitation(s.maria).await;
    let (status, body) = s
        .api
        .owner(Method::POST, &format!("{uri}/purge"), None)
        .await;
    assert!(status.is_success(), "{body}");
    assert_eq!(s.invitations().await, 0, "employee");

    s.put_invitation(s.api.world.jose.id()).await;
    s.deliver(&CompanyPurged {
        company_id: s.api.world.company_id,
    })
    .await;
    assert_eq!(s.invitations().await, 0, "company");
    let purge = actions(&pool, "staff.company_purged").await;
    assert_eq!(purge[0]["after"]["time_clock_invitations"], 1);
}
