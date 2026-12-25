use std::sync::Arc;

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::json;
use shared_kernel::events::{ActionPerformed, EventEnvelope, EventSubscriber, MemberRemoved};
use shared_kernel::{Caller, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::subscribers;
use crate::application::repositories::traits::dashboard_repository::DashboardRepository;
use crate::infra::database::dashboard_repository::PgDashboardRepository;
use crate::infra::database::testing::{actions, migrate};

fn subscriber(pool: &PgPool) -> Arc<dyn EventSubscriber> {
    subscribers(pool.clone())
        .into_iter()
        .find(|subscriber| subscriber.name() == "dashboard.MemberRemoved")
        .unwrap()
}

fn removed(company_id: Uuid, user_id: Uuid, removed_at: DateTime<Utc>) -> EventEnvelope {
    EventEnvelope::new(
        &Caller::system(None),
        &MemberRemoved {
            company_id,
            user_id,
            removed_at,
        },
    )
}

async fn save(pool: &PgPool, company_id: Uuid, user_id: Uuid, created_at: DateTime<Utc>) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO dashboard.dashboards
           (id, company_id, user_id, version, layout_schema, layout, created_at, updated_at)
         VALUES ($1, $2, $3, 1, 1, $4, $5, now())",
    )
    .bind(id)
    .bind(company_id)
    .bind(user_id)
    .bind(json!({ "cards": [{
        "id": Uuid::now_v7(), "kind": "number", "title": "Caixa da Maria", "width": 1,
        "format": "auto", "formula": { "const": "1" },
    }] }))
    .bind(created_at)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn kept(pool: &PgPool) -> Vec<Uuid> {
    sqlx::query_scalar("SELECT id FROM dashboard.dashboards ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_repeated_event_deletes_and_audits_once(pool: PgPool) {
    migrate(&pool).await;
    let (company_id, user_id, now) = (Uuid::now_v7(), Uuid::now_v7(), Utc::now());
    let id = save(&pool, company_id, user_id, now - TimeDelta::hours(1)).await;
    let event = removed(company_id, user_id, now);
    let subscriber = subscriber(&pool);

    subscriber.handle(&event).await.unwrap();
    assert!(kept(&pool).await.is_empty());
    let again = save(&pool, company_id, user_id, now - TimeDelta::hours(1)).await;
    subscriber.handle(&event).await.unwrap();

    assert_eq!(kept(&pool).await, [again]);
    let audited = actions(&pool).await;
    assert_eq!(audited.len(), 1);
    assert_eq!(audited[0].action, "dashboard.dashboard.delete");
    assert_eq!(audited[0].entity_id, id);
    assert_eq!(audited[0].subject_ids, [id, user_id]);
    assert_eq!(audited[0].personal_fields, ["/cards/0/title"]);
}

#[sqlx::test(migrations = false)]
async fn a_late_event_keeps_the_dashboard_of_a_member_added_again(pool: PgPool) {
    migrate(&pool).await;
    let (company_id, user_id, now) = (Uuid::now_v7(), Uuid::now_v7(), Utc::now());
    let id = save(&pool, company_id, user_id, now - TimeDelta::minutes(1)).await;
    let event = removed(company_id, user_id, now - TimeDelta::hours(1));
    assert!(event.occurred_at > now - TimeDelta::minutes(1));

    subscriber(&pool).handle(&event).await.unwrap();

    assert_eq!(kept(&pool).await, [id]);
    assert!(actions(&pool).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn only_that_member_in_that_company_loses_the_dashboard(pool: PgPool) {
    migrate(&pool).await;
    let (company_id, user_id, other, now) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Utc::now() - TimeDelta::hours(1),
    );
    save(&pool, company_id, user_id, now).await;
    let elsewhere = save(&pool, other, user_id, now).await;
    let colleague = save(&pool, company_id, other, now).await;

    subscriber(&pool)
        .handle(&removed(company_id, user_id, Utc::now()))
        .await
        .unwrap();

    assert_eq!(kept(&pool).await, [elsewhere, colleague]);
}

#[sqlx::test(migrations = false)]
async fn an_old_queue_delivered_at_once_deletes_only_what_was_created_before_each_removal(
    pool: PgPool,
) {
    migrate(&pool).await;
    let (company_id, back, gone, now) =
        (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7(), Utc::now());
    let ago = |days| now - TimeDelta::days(days);
    let current = save(&pool, company_id, back, ago(1)).await;
    let ended = save(&pool, company_id, gone, ago(10)).await;
    let subscriber = subscriber(&pool);

    for (user_id, removed_at) in [
        (back, ago(2)),
        (gone, ago(3)),
        (back, ago(30)),
        (gone, ago(40)),
        (back, ago(20)),
    ] {
        subscriber
            .handle(&removed(company_id, user_id, removed_at))
            .await
            .unwrap();
    }

    assert_eq!(kept(&pool).await, [current]);
    let audited: Vec<Uuid> = actions(&pool)
        .await
        .iter()
        .map(|action| action.entity_id)
        .collect();
    assert_eq!(audited, [ended]);
}

#[sqlx::test(migrations = false)]
async fn a_dashboard_changed_after_the_read_is_a_conflict_that_leaves_the_event_for_a_retry(
    pool: PgPool,
) {
    migrate(&pool).await;
    let (company_id, user_id, now) = (Uuid::now_v7(), Uuid::now_v7(), Utc::now());
    let id = save(&pool, company_id, user_id, now - TimeDelta::hours(1)).await;
    let repository = PgDashboardRepository::new(pool.clone());
    let read = repository
        .find_created_until(company_id, user_id, now)
        .await
        .unwrap()
        .unwrap();
    sqlx::query("UPDATE dashboard.dashboards SET version = 2")
        .execute(&pool)
        .await
        .unwrap();
    let event = removed(company_id, user_id, now);
    let action = ActionPerformed::new(&Caller::system(None), "dashboard.test", "dashboard", id);
    let entry = shared_kernel::events::InboxEntry {
        event_id: event.id,
        subscriber: "dashboard.MemberRemoved",
    };

    let refused = repository.delete(&read, &action, &entry).await;

    assert!(matches!(refused, Err(RepositoryError::Conflict(_))));
    assert_eq!(kept(&pool).await, [id]);
    assert!(actions(&pool).await.is_empty());
    subscriber(&pool).handle(&event).await.unwrap();
    assert!(kept(&pool).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_card_this_version_cannot_read_is_audited_as_stored_and_personal_whole(pool: PgPool) {
    migrate(&pool).await;
    let (company_id, user_id, now) = (Uuid::now_v7(), Uuid::now_v7(), Utc::now());
    let subscriber = subscriber(&pool);
    let known = json!({
        "id": Uuid::now_v7(), "kind": "number", "title": "Caixa da Maria", "width": 1,
        "format": "auto", "formula": { "const": "1" },
    });
    let chart = json!({
        "id": Uuid::now_v7(), "kind": "chart", "title": "Vendas", "width": 2,
        "series": [{ "label": "Lavoura da Maria", "formula": { "const": "1" } }],
    });
    let with_another_field = json!({ "cards": [known], "tabs": [{ "name": "Maria" }] });
    for (layout, personal) in [
        (
            json!({ "cards": [known, chart] }),
            &["/cards/0/title", "/cards/1"][..],
        ),
        (with_another_field, &["/cards", "/tabs"][..]),
    ] {
        let id = save(&pool, company_id, user_id, now - TimeDelta::hours(1)).await;
        sqlx::query("UPDATE dashboard.dashboards SET layout = $2 WHERE id = $1")
            .bind(id)
            .bind(&layout)
            .execute(&pool)
            .await
            .unwrap();

        subscriber
            .handle(&removed(company_id, user_id, now))
            .await
            .unwrap();

        assert!(kept(&pool).await.is_empty());
        let audited = actions(&pool).await.pop().unwrap();
        assert_eq!(audited.entity_id, id);
        assert_eq!(audited.before, Some(layout));
        assert_eq!(audited.personal_fields, personal);
    }
}
