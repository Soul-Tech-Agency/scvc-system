mod account_period_reopened;
mod certificate_expiry_detected;
mod company_export_ready;
mod company_purge_canceled;
mod company_purge_scheduled;
mod login_code_requested;
mod member_added;
mod partner_payment_account_changed;
mod scale_auto_reversal_cap_reached;
mod scale_auto_reversals_summarized;
mod ticket_awaiting_link_detected;
mod ticket_scale_removal_to_review;
mod tickets_awaiting_link_summarized;
mod tickets_awaiting_stock_detected;
mod user_purged;
mod withholding_tax_payment_changed;

use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::events::{EventEnvelope, EventSubscriber};
use sqlx::PgPool;
use uuid::Uuid;

use super::Settings;
use crate::application::gateways::message_gateway::MessageGateway;
use crate::application::ports::recipient_directory::{
    MemberRecipient, Recipient, RecipientDirectory,
};
use crate::application::repositories::traits::delivery_repository::DeliveryRepository;
use crate::application::usecases::delivery::purge_user::PurgeUserDeliveriesUseCase;
use crate::application::usecases::delivery::send_account_period_reopened::SendAccountPeriodReopenedUseCase;
use crate::application::usecases::delivery::send_alert::SendAlertUseCase;
use crate::application::usecases::delivery::send_awaiting_link_alert::SendAwaitingLinkAlertUseCase;
use crate::application::usecases::delivery::send_awaiting_link_summary::SendAwaitingLinkSummaryUseCase;
use crate::application::usecases::delivery::send_certificate_alert::SendCertificateAlertUseCase;
use crate::application::usecases::delivery::send_code::SendCodeUseCase;
use crate::application::usecases::delivery::send_company_export_ready::SendCompanyExportReadyUseCase;
use crate::application::usecases::delivery::send_company_purge_canceled::SendCompanyPurgeCanceledUseCase;
use crate::application::usecases::delivery::send_company_purge_scheduled::SendCompanyPurgeScheduledUseCase;
use crate::application::usecases::delivery::send_member_added::SendMemberAddedUseCase;
use crate::application::usecases::delivery::send_payment_account_changed::SendPaymentAccountChangedUseCase;
use crate::application::usecases::delivery::send_scale_notice::SendScaleNoticeUseCase;
use crate::application::usecases::delivery::send_withholding_tax_payment_changed::SendWithholdingTaxPaymentChangedUseCase;
use crate::infra::database::delivery_repository::PgDeliveryRepository;
use account_period_reopened::AccountPeriodReopenedSubscriber;
use certificate_expiry_detected::CertificateExpiryDetectedSubscriber;
use company_export_ready::CompanyExportReadySubscriber;
use company_purge_canceled::CompanyPurgeCanceledSubscriber;
use company_purge_scheduled::CompanyPurgeScheduledSubscriber;
use login_code_requested::LoginCodeRequestedSubscriber;
use member_added::MemberAddedSubscriber;
use partner_payment_account_changed::PartnerPaymentAccountChangedSubscriber;
use scale_auto_reversal_cap_reached::ScaleAutoReversalCapReachedSubscriber;
use scale_auto_reversals_summarized::ScaleAutoReversalsSummarizedSubscriber;
use ticket_awaiting_link_detected::TicketAwaitingLinkDetectedSubscriber;
use ticket_scale_removal_to_review::TicketScaleRemovalToReviewSubscriber;
use tickets_awaiting_link_summarized::TicketsAwaitingLinkSummarizedSubscriber;
use tickets_awaiting_stock_detected::TicketsAwaitingStockDetectedSubscriber;
use user_purged::UserPurgedSubscriber;
use withholding_tax_payment_changed::WithholdingTaxPaymentChangedSubscriber;

/// The recipients of the warnings that live only in the bell (user, 2026-12-29): nobody, so their
/// events are recorded as handled and nothing is sent.
struct Nobody;

#[async_trait]
impl RecipientDirectory for Nobody {
    async fn members(&self, _: Uuid) -> Result<Vec<MemberRecipient>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn owners(&self, _: Uuid) -> Result<Vec<Recipient>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn users(&self, _: &[Uuid]) -> Result<Vec<Recipient>, UseCaseError> {
        Ok(Vec::new())
    }
}

pub fn subscribers(
    pool: PgPool,
    recipient_directory: Arc<dyn RecipientDirectory>,
    message_gateway: Arc<dyn MessageGateway>,
    settings: Settings,
) -> Vec<Arc<dyn EventSubscriber>> {
    let deliveries: Arc<dyn DeliveryRepository> = Arc::new(PgDeliveryRepository::new(pool));
    let directory = recipient_directory;
    let nobody: Arc<dyn RecipientDirectory> = Arc::new(Nobody);
    let gateway = message_gateway;
    let app_name = settings.app_name;
    let app_url = settings.app_url;

    let mut subscribers: Vec<Arc<dyn EventSubscriber>> = vec![
        Arc::new(LoginCodeRequestedSubscriber::new(SendCodeUseCase::new(
            deliveries.clone(),
            gateway.clone(),
            app_name.clone(),
        ))),
        Arc::new(TicketsAwaitingStockDetectedSubscriber::new(
            SendAlertUseCase::new(
                deliveries.clone(),
                nobody.clone(),
                gateway.clone(),
                app_name.clone(),
            ),
        )),
        Arc::new(CertificateExpiryDetectedSubscriber::new(
            SendCertificateAlertUseCase::new(
                deliveries.clone(),
                nobody.clone(),
                gateway.clone(),
                app_name.clone(),
            ),
        )),
        Arc::new(MemberAddedSubscriber::new(SendMemberAddedUseCase::new(
            deliveries.clone(),
            directory.clone(),
            gateway.clone(),
            app_name.clone(),
            app_url.clone(),
        ))),
        Arc::new(CompanyPurgeScheduledSubscriber::new(
            SendCompanyPurgeScheduledUseCase::new(
                deliveries.clone(),
                directory.clone(),
                gateway.clone(),
                app_name.clone(),
            ),
        )),
        Arc::new(CompanyPurgeCanceledSubscriber::new(
            SendCompanyPurgeCanceledUseCase::new(
                deliveries.clone(),
                directory.clone(),
                gateway.clone(),
                app_name.clone(),
            ),
        )),
        Arc::new(CompanyExportReadySubscriber::new(
            SendCompanyExportReadyUseCase::new(
                deliveries.clone(),
                directory.clone(),
                gateway.clone(),
                app_name.clone(),
            ),
        )),
        Arc::new(PartnerPaymentAccountChangedSubscriber::new(
            SendPaymentAccountChangedUseCase::new(
                deliveries.clone(),
                nobody.clone(),
                gateway.clone(),
                app_name.clone(),
            ),
        )),
        Arc::new(WithholdingTaxPaymentChangedSubscriber::new(
            SendWithholdingTaxPaymentChangedUseCase::new(
                deliveries.clone(),
                directory.clone(),
                gateway.clone(),
                app_name.clone(),
            ),
        )),
        Arc::new(TicketScaleRemovalToReviewSubscriber::new(
            SendScaleNoticeUseCase::new(
                deliveries.clone(),
                nobody.clone(),
                gateway.clone(),
                app_name.clone(),
            ),
        )),
        Arc::new(ScaleAutoReversalCapReachedSubscriber::new(
            SendScaleNoticeUseCase::new(
                deliveries.clone(),
                directory.clone(),
                gateway.clone(),
                app_name.clone(),
            ),
        )),
        Arc::new(ScaleAutoReversalsSummarizedSubscriber::new(
            SendScaleNoticeUseCase::new(
                deliveries.clone(),
                directory.clone(),
                gateway.clone(),
                app_name.clone(),
            ),
        )),
        Arc::new(AccountPeriodReopenedSubscriber::new(
            SendAccountPeriodReopenedUseCase::new(
                deliveries.clone(),
                directory.clone(),
                gateway.clone(),
                app_name.clone(),
            ),
        )),
        Arc::new(UserPurgedSubscriber::new(PurgeUserDeliveriesUseCase::new(
            deliveries.clone(),
        ))),
    ];

    if let Some(app_url) = app_url {
        subscribers.push(Arc::new(TicketAwaitingLinkDetectedSubscriber::new(
            SendAwaitingLinkAlertUseCase::new(
                deliveries.clone(),
                nobody.clone(),
                gateway.clone(),
                app_name.clone(),
                app_url.clone(),
            ),
        )));
        subscribers.push(Arc::new(TicketsAwaitingLinkSummarizedSubscriber::new(
            SendAwaitingLinkSummaryUseCase::new(deliveries, nobody, gateway, app_name, app_url),
        )));
    }

    subscribers
}

fn span(subscriber: &'static str, event: &EventEnvelope) -> tracing::Span {
    tracing::info_span!(
        "subscriber",
        subscriber,
        event_id = %event.id,
        request_id = ?event.request_id
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::application::ports::fakes::recipient_directory::FakeRecipientDirectory;

    fn registered() -> Vec<Arc<dyn EventSubscriber>> {
        registered_with(Some("https://app.example.com".to_string()))
    }

    fn registered_with(app_url: Option<String>) -> Vec<Arc<dyn EventSubscriber>> {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();
        subscribers(
            pool,
            Arc::new(FakeRecipientDirectory::default()),
            Arc::new(FakeMessageGateway::default()),
            Settings {
                app_name: "Safra".to_string(),
                app_url,
            },
        )
    }

    #[tokio::test]
    async fn without_an_app_url_the_awaiting_link_events_are_not_consumed() {
        let names: Vec<&str> = registered_with(None)
            .iter()
            .map(|subscriber| subscriber.event_type())
            .collect();

        assert!(!names.iter().any(|name| name.contains("AwaitingLink")));
        assert!(names.contains(&"TicketsAwaitingStockDetected"));
    }

    #[tokio::test]
    async fn registers_one_subscriber_per_event_the_module_consumes() {
        let registered: Vec<(&str, &str)> = registered()
            .iter()
            .map(|subscriber| (subscriber.name(), subscriber.event_type()))
            .collect();

        assert_eq!(
            registered,
            [
                ("notification.LoginCodeRequested", "LoginCodeRequested"),
                (
                    "notification.TicketsAwaitingStockDetected",
                    "TicketsAwaitingStockDetected"
                ),
                (
                    "notification.CertificateExpiryDetected",
                    "CertificateExpiryDetected"
                ),
                ("notification.MemberAdded", "MemberAdded"),
                (
                    "notification.CompanyPurgeScheduled",
                    "CompanyPurgeScheduled"
                ),
                ("notification.CompanyPurgeCanceled", "CompanyPurgeCanceled"),
                ("notification.CompanyExportReady", "CompanyExportReady"),
                (
                    "notification.PartnerPaymentAccountChanged",
                    "PartnerPaymentAccountChanged"
                ),
                (
                    "notification.WithholdingTaxPaymentChanged",
                    "WithholdingTaxPaymentChanged"
                ),
                (
                    "notification.TicketScaleRemovalToReview",
                    "TicketScaleRemovalToReview"
                ),
                (
                    "notification.ScaleAutoReversalCapReached",
                    "ScaleAutoReversalCapReached"
                ),
                (
                    "notification.ScaleAutoReversalsSummarized",
                    "ScaleAutoReversalsSummarized"
                ),
                (
                    "notification.AccountPeriodReopened",
                    "AccountPeriodReopened"
                ),
                ("notification.UserPurged", "UserPurged"),
                (
                    "notification.TicketAwaitingLinkDetected",
                    "TicketAwaitingLinkDetected"
                ),
                (
                    "notification.TicketsAwaitingLinkSummarized",
                    "TicketsAwaitingLinkSummarized"
                ),
            ]
        );
    }

    #[tokio::test]
    async fn every_subscriber_is_named_after_the_module_and_its_event() {
        for subscriber in registered() {
            assert_eq!(
                subscriber.name(),
                format!("notification.{}", subscriber.event_type())
            );
        }
    }

    #[tokio::test]
    async fn a_payload_no_subscriber_can_decode_fails_without_showing_its_values() {
        let value = serde_json::json!(52998224725_i64);
        let payload: serde_json::Map<String, serde_json::Value> = [
            "company_id",
            "company_name",
            "destination",
            "export_id",
            "scale_name",
            "user_id",
        ]
        .into_iter()
        .map(|field| (field.to_string(), value.clone()))
        .collect();

        for subscriber in registered() {
            let mut event = EventEnvelope::new(
                &shared_kernel::Caller::system(None),
                &shared_kernel::events::UserPurged {
                    user_id: uuid::Uuid::now_v7(),
                },
            );
            event.event_type = subscriber.event_type().to_string();
            event.payload = serde_json::Value::Object(payload.clone());

            let error = subscriber.handle(&event).await.unwrap_err().to_string();

            assert!(
                !error.contains("52998224725"),
                "{}: {error}",
                subscriber.name()
            );
            assert!(
                error.contains("could not decode"),
                "{}: {error}",
                subscriber.name()
            );
        }
    }
}

#[cfg(test)]
mod persistence_tests {
    use chrono::{TimeDelta, Utc};
    use serde_json::{Value, json};
    use shared_kernel::events::{
        AccountPeriodReopened, ActionPerformed, AwaitingSummaryReason, CertificateExpiryDetected,
        CompanyExportReady, CompanyPurgeScheduled, InboxEntry, LoginCodeRequested, MemberAdded,
        PartnerPaymentAccountChanged, ScaleReviewKind, TicketAwaitingLinkDetected,
        TicketScaleRemovalToReview, TicketsAwaitingLinkSummarized, TicketsAwaitingStockDetected,
        UserPurged, WithholdingTaxPaymentChanged,
    };
    use shared_kernel::value_objects::{Channel, LoginCodePurpose};
    use shared_kernel::{Caller, inbox};
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::application::ports::fakes::recipient_directory::FakeRecipientDirectory;
    use crate::application::repositories::traits::delivery_repository::DeliveryRepository;
    use crate::application::usecases::delivery::fixtures::{ana, bruno, owner};
    use crate::enterprise::entities::delivery::Delivery;
    use crate::enterprise::value_objects::delivery::destination::Destination;
    use crate::enterprise::value_objects::delivery::template::Template;
    use crate::infra::database::testing::migrate;

    fn subscriber(
        pool: &PgPool,
        directory: FakeRecipientDirectory,
        gateway: Arc<FakeMessageGateway>,
        name: &str,
    ) -> Arc<dyn EventSubscriber> {
        subscribers(
            pool.clone(),
            Arc::new(directory),
            gateway,
            Settings {
                app_name: "Safra".to_string(),
                app_url: Some("https://app.example.com".to_string()),
            },
        )
        .into_iter()
        .find(|subscriber| subscriber.name() == name)
        .unwrap()
    }

    async fn count(pool: &PgPool, table: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn audits(pool: &PgPool) -> Vec<Value> {
        sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events
             WHERE event_type = 'ActionPerformed' ORDER BY id",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }

    fn member_added(company_id: Uuid, user_id: Uuid) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(Some(Uuid::now_v7())),
            &MemberAdded {
                company_id,
                company_name: "Cerealista Boa Safra".to_string(),
                user_id,
            },
        )
    }

    #[sqlx::test(migrations = false)]
    async fn the_systems_address_reaches_the_member_added(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, ana) = (Uuid::now_v7(), ana());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber = subscriber(
            &pool,
            FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]),
            gateway.clone(),
            "notification.MemberAdded",
        );

        subscriber
            .handle(&member_added(company_id, ana.user_id))
            .await
            .unwrap();

        let sent = gateway.sent();
        assert!(!sent.is_empty());
        for message in sent {
            assert!(message.body.contains("https://app.example.com"));
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_member_added_event_delivered_twice_sends_and_saves_once(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, ana) = (Uuid::now_v7(), ana());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber = subscriber(
            &pool,
            FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]),
            gateway.clone(),
            "notification.MemberAdded",
        );
        let event = member_added(company_id, ana.user_id);

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        assert_eq!(gateway.sent().len(), 2);
        assert_eq!(count(&pool, "notification.deliveries").await, 2);
        assert_eq!(count(&pool, "notification.inbox").await, 1);
        let audits = audits(&pool).await;
        assert_eq!(audits.len(), 2);
        for audit in &audits {
            assert_eq!(audit["action"], "notification.delivery.register");
            assert_eq!(audit["company_id"], json!(company_id));
            assert_eq!(audit["request_id"], json!(event.request_id));
            assert_eq!(audit["actor"], json!({ "kind": "system" }));
            assert_eq!(audit["subject_ids"], json!([ana.user_id]));
            assert_eq!(audit["personal_fields"], json!(["/destination"]));
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_send_that_fails_midway_keeps_the_first_delivery_and_the_retry_sends_only_the_rest(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (company_id, ana) = (Uuid::now_v7(), ana());
        let directory =
            || FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]);
        let event = member_added(company_id, ana.user_id);
        let failing = subscriber(
            &pool,
            directory(),
            Arc::new(FakeMessageGateway::failing_after(1)),
            "notification.MemberAdded",
        );

        let error = failing.handle(&event).await.unwrap_err();

        assert_eq!(error.to_string(), "fake failed");
        assert_eq!(count(&pool, "notification.deliveries").await, 1);
        assert_eq!(count(&pool, "notification.inbox").await, 0);

        let healthy = Arc::new(FakeMessageGateway::default());
        subscriber(
            &pool,
            directory(),
            healthy.clone(),
            "notification.MemberAdded",
        )
        .handle(&event)
        .await
        .unwrap();

        let sent = healthy.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert_eq!(count(&pool, "notification.deliveries").await, 2);
        assert_eq!(count(&pool, "notification.inbox").await, 1);
        assert_eq!(audits(&pool).await.len(), 2);
    }

    #[sqlx::test(migrations = false)]
    async fn nothing_is_recorded_when_the_first_send_fails(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, ana) = (Uuid::now_v7(), ana());
        let failing = subscriber(
            &pool,
            FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]),
            Arc::new(FakeMessageGateway::failing_after(0)),
            "notification.MemberAdded",
        );

        failing
            .handle(&member_added(company_id, ana.user_id))
            .await
            .unwrap_err();

        assert_eq!(count(&pool, "notification.deliveries").await, 0);
        assert_eq!(count(&pool, "notification.inbox").await, 0);
        assert!(audits(&pool).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_member_removed_before_the_message_goes_out_gets_nothing_but_the_event_is_done(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (company_id, ana, bruno) = (Uuid::now_v7(), ana(), bruno());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber = subscriber(
            &pool,
            FakeRecipientDirectory::default().with_members(company_id, vec![owner(&bruno)]),
            gateway.clone(),
            "notification.MemberAdded",
        );

        subscriber
            .handle(&member_added(company_id, ana.user_id))
            .await
            .unwrap();

        assert!(gateway.sent().is_empty());
        assert_eq!(count(&pool, "notification.deliveries").await, 0);
        assert_eq!(count(&pool, "notification.inbox").await, 1);
        assert!(audits(&pool).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn the_code_and_the_text_never_reach_the_database_or_the_audit_records(pool: PgPool) {
        migrate(&pool).await;
        let user_id = Uuid::now_v7();
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber = subscriber(
            &pool,
            FakeRecipientDirectory::default(),
            gateway.clone(),
            "notification.LoginCodeRequested",
        );
        let event = EventEnvelope::new(
            &Caller::system(Some(Uuid::now_v7())),
            &LoginCodeRequested {
                user_id,
                purpose: LoginCodePurpose::Login,
                channel: Channel::Email,
                destination: "ana@example.com".to_string(),
                code: "654321".to_string(),
                expires_at: Utc::now() + TimeDelta::minutes(10),
            },
        );

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        assert_eq!(gateway.sent().len(), 1);
        assert!(gateway.sent()[0].body.contains("654321"));
        let stored: Vec<String> = sqlx::query_scalar(
            "SELECT row_to_json(d)::text FROM notification.deliveries d
             UNION ALL SELECT row_to_json(i)::text FROM notification.inbox i
             UNION ALL SELECT payload::text FROM outbox.events",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert!(stored.len() >= 3);
        for text in stored {
            assert!(!text.contains("654321"), "{text}");
            assert!(!text.contains("Use o código"), "{text}");
        }
        assert_eq!(count(&pool, "notification.deliveries").await, 1);
        let audits = audits(&pool).await;
        assert_eq!(audits.len(), 1);
        assert_eq!(audits[0]["company_id"], Value::Null);
        assert_eq!(audits[0]["subject_ids"], json!([user_id]));
        assert_eq!(audits[0]["after"]["template"], "login_code");
        assert_eq!(audits[0]["after"]["destination"], "ana@example.com");
    }

    #[sqlx::test(migrations = false)]
    async fn an_expired_code_writes_nothing_to_the_database(pool: PgPool) {
        migrate(&pool).await;
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber = subscriber(
            &pool,
            FakeRecipientDirectory::default(),
            gateway.clone(),
            "notification.LoginCodeRequested",
        );
        let event = EventEnvelope::new(
            &Caller::system(None),
            &LoginCodeRequested {
                user_id: Uuid::now_v7(),
                purpose: LoginCodePurpose::SignUp,
                channel: Channel::WhatsApp,
                destination: "+5514999999999".to_string(),
                code: "654321".to_string(),
                expires_at: Utc::now() - TimeDelta::seconds(1),
            },
        );

        subscriber.handle(&event).await.unwrap();

        assert!(gateway.sent().is_empty());
        assert_eq!(count(&pool, "notification.deliveries").await, 0);
        assert_eq!(count(&pool, "notification.inbox").await, 0);
        assert!(audits(&pool).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_purge_notice_goes_to_the_owners_with_the_name_of_who_asked(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, ana, bruno) = (Uuid::now_v7(), ana(), bruno());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber = subscriber(
            &pool,
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&ana), owner(&bruno)]),
            gateway.clone(),
            "notification.CompanyPurgeScheduled",
        );
        let event = EventEnvelope::new(
            &Caller::system(None),
            &CompanyPurgeScheduled {
                company_id,
                company_name: "Fazenda Santa Rita".to_string(),
                requested_by: ana.user_id,
                purge_at: Utc::now() + TimeDelta::hours(24),
            },
        );

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let sent = gateway.sent();
        assert_eq!(sent.len(), 4);
        assert!(sent.iter().all(|message| {
            message.template == Template::CompanyPurgeScheduled
                && message.body.starts_with("Ana pediu para apagar")
        }));
        assert_eq!(count(&pool, "notification.deliveries").await, 4);
        assert_eq!(count(&pool, "notification.inbox").await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn the_export_ready_event_tells_the_requester_and_the_other_owners_once(pool: PgPool) {
        migrate(&pool).await;
        let (ana, bruno) = (ana(), bruno());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber = subscriber(
            &pool,
            FakeRecipientDirectory::default().with_users(vec![ana.clone(), bruno.clone()]),
            gateway.clone(),
            "notification.CompanyExportReady",
        );
        let event = EventEnvelope::new(
            &Caller::system(None),
            &CompanyExportReady {
                export_id: Uuid::now_v7(),
                company_id: Uuid::now_v7(),
                company_name: "Fazenda Santa Rita".to_string(),
                requested_by: ana.user_id,
                owner_ids: vec![ana.user_id, bruno.user_id],
                expires_at: Utc::now() + TimeDelta::days(30),
                owners_can_download: true,
            },
        );

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let templates: Vec<String> = sqlx::query_scalar(
            "SELECT template FROM notification.deliveries ORDER BY user_id, channel",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(templates.len(), 4);
        assert_eq!(
            templates
                .iter()
                .filter(|template| *template == "company_export_ready")
                .count(),
            2
        );
        assert_eq!(
            templates
                .iter()
                .filter(|template| *template == "company_purged_notice")
                .count(),
            2
        );
        assert_eq!(gateway.sent().len(), 4);
        assert_eq!(count(&pool, "notification.inbox").await, 1);
        let audits = audits(&pool).await;
        assert_eq!(audits.len(), 4);
        assert!(
            audits
                .iter()
                .all(|audit| audit["company_id"] == Value::Null)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_warning_the_bell_shows_is_recorded_once_and_sends_nothing(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, ana, bruno) = (Uuid::now_v7(), ana(), bruno());
        let (scale_id, scale_name) = (Uuid::now_v7(), "Balança 1".to_string());
        let responsible_user_id = ana.user_id;
        let now = Utc::now();
        let system = Caller::system(Some(Uuid::now_v7()));
        let events = [
            EventEnvelope::new(
                &system,
                &TicketsAwaitingStockDetected {
                    company_id,
                    scale_id,
                    scale_name: scale_name.clone(),
                    responsible_user_id,
                    ticket_count: 2,
                },
            ),
            EventEnvelope::new(
                &system,
                &TicketAwaitingLinkDetected {
                    company_id,
                    scale_id,
                    scale_name: scale_name.clone(),
                    responsible_user_id,
                    ticket_id: Uuid::now_v7(),
                    scale_code: "48213".to_string(),
                    second_weighing_at: now,
                    producer_name: None,
                    missing_product: None,
                    missing_producer: None,
                    held: false,
                    owner_to_confirm: false,
                },
            ),
            EventEnvelope::new(
                &system,
                &TicketsAwaitingLinkSummarized {
                    company_id,
                    scale_id,
                    scale_name: scale_name.clone(),
                    responsible_user_id,
                    reason: AwaitingSummaryReason::Night,
                    ticket_count: 2,
                    from: now,
                    to: now,
                    product_codes: Vec::new(),
                    product_code_count: 0,
                    producer_code_count: 0,
                    ceiling_window_start: None,
                },
            ),
            EventEnvelope::new(
                &system,
                &TicketScaleRemovalToReview {
                    company_id,
                    scale_id,
                    scale_name,
                    responsible_user_id,
                    ticket_id: Uuid::now_v7(),
                    scale_code: "48213".to_string(),
                    kind: ScaleReviewKind::Removal,
                },
            ),
            EventEnvelope::new(
                &system,
                &CertificateExpiryDetected {
                    company_id,
                    company_name: "Fazenda Santa Rita".to_string(),
                    expires_at: now + TimeDelta::days(7),
                    days_left: 7,
                },
            ),
            EventEnvelope::new(
                &system,
                &PartnerPaymentAccountChanged {
                    company_id,
                    company_name: "Fazenda Santa Rita".to_string(),
                    partner_id: Uuid::now_v7(),
                    partner_name: "João".to_string(),
                    account_id: Uuid::now_v7(),
                    method: "pix".to_string(),
                    change: "updated".to_string(),
                    primary: true,
                    changed_by: Some(bruno.user_id),
                },
            ),
        ];

        for (index, event) in (1..).zip(&events) {
            let gateway = Arc::new(FakeMessageGateway::default());
            let subscriber = subscriber(
                &pool,
                FakeRecipientDirectory::default()
                    .with_members(company_id, vec![owner(&ana), owner(&bruno)]),
                gateway.clone(),
                &format!("notification.{}", event.event_type),
            );

            subscriber.handle(event).await.unwrap();
            subscriber.handle(event).await.unwrap();

            assert!(gateway.sent().is_empty(), "{}", event.event_type);
            assert_eq!(count(&pool, "notification.inbox").await, index);
        }
        assert_eq!(count(&pool, "notification.deliveries").await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_withholding_tax_payment_notice_is_saved_once_per_owner_and_channel(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, ana, bruno) = (Uuid::now_v7(), ana(), bruno());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber = subscriber(
            &pool,
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&ana), owner(&bruno)]),
            gateway.clone(),
            "notification.WithholdingTaxPaymentChanged",
        );
        let event = EventEnvelope::new(
            &Caller::system(Some(Uuid::now_v7())),
            &WithholdingTaxPaymentChanged {
                company_id,
                tax_id: Uuid::now_v7(),
                tax_name: "Funrural".to_string(),
                previous_payee_id: Uuid::now_v7(),
                previous_payee_name: Some("Receita Federal".to_string()),
                payee_id: Uuid::now_v7(),
                payee_name: Some("Posto Estrada".to_string()),
                previous_due_day: 20,
                due_day: 20,
                changed_by: Some(bruno.user_id),
                previous_due_day_adjustment: None,
                due_day_adjustment: None,
            },
        );

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        assert_eq!(gateway.sent().len(), 4);
        let templates: Vec<String> =
            sqlx::query_scalar("SELECT template FROM notification.deliveries")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(templates, ["withholding_tax_payment_changed"; 4]);
        assert_eq!(count(&pool, "notification.inbox").await, 1);
        assert_eq!(audits(&pool).await.len(), 4);
    }

    #[sqlx::test(migrations = false)]
    async fn an_account_reopen_is_recorded_once_and_sends_nothing(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, ana, bruno) = (Uuid::now_v7(), ana(), bruno());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber = subscriber(
            &pool,
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&ana), owner(&bruno)]),
            gateway.clone(),
            "notification.AccountPeriodReopened",
        );
        let october = chrono::NaiveDate::from_ymd_opt(2026, 10, 1).unwrap();
        let event = EventEnvelope::new(
            &Caller::system(Some(Uuid::now_v7())),
            &AccountPeriodReopened {
                company_id,
                account_id: Uuid::now_v7(),
                months: vec![october],
                company_months: vec![october],
                reopened_by: bruno.user_id,
                reason: "Nota de energia lançada na conta errada".to_string(),
                occurred_at: Utc::now(),
                account_name: Some("Caixa".to_string()),
            },
        );

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        assert!(gateway.sent().is_empty());
        assert_eq!(count(&pool, "notification.deliveries").await, 0);
        assert_eq!(count(&pool, "notification.inbox").await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_purged_user_loses_the_deliveries_and_the_audit_keeps_only_the_count(pool: PgPool) {
        migrate(&pool).await;
        let (purged, stranger) = (Uuid::now_v7(), Uuid::now_v7());
        let repository = PgDeliveryRepository::new(pool.clone());
        let seed = |user_id: Uuid, channel: Channel, destination: &str| {
            Delivery::new(
                Uuid::now_v7(),
                user_id,
                Destination::new(channel, destination).unwrap(),
                Template::MemberAdded,
                None,
            )
            .unwrap()
        };
        for delivery in [
            seed(purged, Channel::Email, "ana@example.com"),
            seed(purged, Channel::WhatsApp, "+5514999999999"),
            seed(stranger, Channel::Email, "bruno@example.com"),
        ] {
            let action = ActionPerformed::new(
                &Caller::system(None),
                "notification.delivery.register",
                "delivery",
                delivery.id(),
            );
            repository.register(&delivery, &action, None).await.unwrap();
        }
        let subscriber = subscriber(
            &pool,
            FakeRecipientDirectory::default(),
            Arc::new(FakeMessageGateway::default()),
            "notification.UserPurged",
        );
        let event = EventEnvelope::new(&Caller::system(None), &UserPurged { user_id: purged });
        let before = audits(&pool).await.len();

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let remaining: Vec<Uuid> =
            sqlx::query_scalar("SELECT user_id FROM notification.deliveries")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(remaining, [stranger]);
        let audits = audits(&pool).await;
        assert_eq!(audits.len(), before + 1);
        let purge = audits.last().unwrap();
        assert_eq!(purge["action"], "notification.user_purged");
        assert_eq!(purge["entity"], "user");
        assert_eq!(purge["entity_id"], json!(purged));
        assert_eq!(purge["before"], Value::Null);
        assert_eq!(purge["after"], json!({ "deliveries": 2 }));
        assert_eq!(purge["subject_ids"], json!([purged]));
        assert!(!purge.to_string().contains("example.com"));
        let entry = inbox::contains(
            &mut pool.acquire().await.unwrap(),
            "notification.inbox",
            &InboxEntry {
                event_id: event.id,
                subscriber: "notification.UserPurged",
            },
        )
        .await
        .unwrap();
        assert!(entry);
    }
}
