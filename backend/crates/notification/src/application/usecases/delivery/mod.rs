pub mod purge_user;
pub mod send_account_period_reopened;
pub mod send_alert;
pub mod send_awaiting_link_alert;
pub mod send_awaiting_link_summary;
pub mod send_certificate_alert;
pub mod send_code;
pub mod send_company_export_ready;
pub mod send_company_purge_canceled;
pub mod send_company_purge_scheduled;
pub mod send_member_added;
pub mod send_payment_account_changed;
pub mod send_scale_notice;
pub mod send_withholding_tax_payment_changed;

use std::collections::HashSet;
use std::sync::atomic::{AtomicI64, Ordering};

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::value_objects::Channel;
use shared_kernel::{CallerKind, DomainError, Origin, UseCaseError};
use uuid::Uuid;

use crate::application::gateways::message_gateway::{Message, MessageGateway, SendFailure};
use crate::application::ports::recipient_directory::{
    MemberRecipient, Recipient, RecipientDirectory,
};
use crate::application::repositories::traits::delivery_repository::DeliveryRepository;
use crate::enterprise::entities::delivery::Delivery;
use crate::enterprise::value_objects::delivery::content::{Content, Text};
use crate::enterprise::value_objects::delivery::destination::Destination;

static DAILY_LIMIT_LOGGED: AtomicI64 = AtomicI64::new(0);
/// The outbox waits at least this long before it tries an event again.
const FIRST_RETRY: TimeDelta = TimeDelta::seconds(5);

const AN_INTEGRATION: &str = "Uma integração";
const A_MEMBER: &str = "Um membro";
const A_USER: &str = "um usuário da empresa";
const A_USER_FIRST: &str = "Um usuário da empresa";
const LAST_NOTICE: &str = "Este é o último aviso deste tipo nas próximas 24 horas. Se houver outros, eles só aparecem dentro do sistema.";

pub struct Outgoing {
    pub user_id: Uuid,
    pub destination: Destination,
    pub content: Content,
}

impl Outgoing {
    fn by_email_and_whatsapp(recipient: &Recipient, content: Content) -> Vec<Outgoing> {
        let by_email = recipient.usable_email().map(|email| Outgoing {
            user_id: recipient.user_id,
            destination: Destination::Email(email.clone()),
            content: content.clone(),
        });
        by_email
            .into_iter()
            .chain(Self::by_whatsapp(recipient, content))
            .collect()
    }

    fn by_whatsapp(recipient: &Recipient, content: Content) -> Option<Outgoing> {
        recipient.usable_phone().map(|phone| Outgoing {
            user_id: recipient.user_id,
            destination: Destination::WhatsApp(phone.clone()),
            content,
        })
    }
}

fn require_system(origin: &impl Origin) -> Result<(), UseCaseError> {
    match origin.caller().kind() {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

fn responsible_or_owners(
    members: &[MemberRecipient],
    responsible_user_id: Uuid,
) -> Vec<&Recipient> {
    match members.iter().find(|member| {
        member.recipient.user_id == responsible_user_id && member.recipient.usable_phone().is_some()
    }) {
        Some(responsible) => vec![&responsible.recipient],
        None => owners(members).collect(),
    }
}

fn owners(members: &[MemberRecipient]) -> impl Iterator<Item = &Recipient> {
    members
        .iter()
        .filter(|member| member.owner)
        .map(|member| &member.recipient)
}

fn changed_by_name(members: &[MemberRecipient], changed_by: Option<Uuid>) -> String {
    let Some(user_id) = changed_by else {
        return AN_INTEGRATION.to_string();
    };
    members
        .iter()
        .find(|member| member.recipient.user_id == user_id)
        .map_or_else(
            || A_MEMBER.to_string(),
            |member| member.recipient.name.clone(),
        )
}

async fn name_among_owners_or_members(
    recipient_directory: &dyn RecipientDirectory,
    company_id: Uuid,
    owners: &[Recipient],
    user_id: Uuid,
) -> Result<String, UseCaseError> {
    if let Some(owner) = owners.iter().find(|owner| owner.user_id == user_id) {
        return Ok(owner.name.clone());
    }
    Ok(recipient_directory
        .members(company_id)
        .await?
        .into_iter()
        .find(|member| member.recipient.user_id == user_id)
        .map_or_else(|| A_USER_FIRST.to_string(), |member| member.recipient.name))
}

fn registered(origin: &impl Origin, delivery: &Delivery) -> ActionPerformed {
    ActionPerformed::new(
        origin,
        "notification.delivery.register",
        "delivery",
        delivery.id(),
    )
    .after(json!({
        "id": delivery.id(),
        "event_id": delivery.event_id(),
        "user_id": delivery.user_id(),
        "channel": delivery.channel().as_str(),
        "destination": delivery.destination().as_str(),
        "template": delivery.template().as_str(),
        "provider_message_id": delivery.provider_message_id(),
        "sent_at": delivery.sent_at(),
    }))
    .personal_fields(["/destination"])
    .subject_ids([delivery.user_id()])
}

/// Whether nothing was logged yet in the day of `now`; `logged` keeps the last day that was.
fn first_in_the_day(logged: &AtomicI64, now: DateTime<Utc>) -> bool {
    let day = now.timestamp() / 86_400;
    logged.swap(day, Ordering::Relaxed) != day
}

async fn within_daily_limits(
    delivery_repository: &dyn DeliveryRepository,
    pending: Vec<(Outgoing, Text)>,
) -> Result<Vec<(Outgoing, Text)>, UseCaseError> {
    let now = Utc::now();
    let mut kept = Vec::with_capacity(pending.len());
    for (outgoing, mut text) in pending {
        let template = outgoing.content.template();
        if let Some(limit) = template.daily_limit() {
            let sent = delivery_repository
                .count_since(
                    outgoing.user_id,
                    outgoing.destination.channel(),
                    template,
                    now - TimeDelta::hours(24),
                )
                .await?;
            if sent >= limit {
                if first_in_the_day(&DAILY_LIMIT_LOGGED, now) {
                    tracing::warn!(
                        template = template.as_str(),
                        max = limit,
                        "the notices of one kind to a person reached their limit of 24 hours"
                    );
                }
                continue;
            }
            if sent + 1 == limit {
                text.body = format!("{}\n\n{LAST_NOTICE}", text.body);
            }
        }
        kept.push((outgoing, text));
    }
    Ok(kept)
}

/// Whether an event may have been tried before, by its age.
fn tried_before(event_id: Uuid, now: DateTime<Utc>) -> bool {
    event_id
        .get_timestamp()
        .and_then(|created| DateTime::from_timestamp(created.to_unix().0.try_into().ok()?, 0))
        .is_some_and(|created| now - created > FIRST_RETRY)
}

/// The message a try starts with: the first one in the first try, and any of them after it, so
/// that one that always times out doesn't keep the others of its channel waiting every time.
fn first_of_the_try(event_id: Uuid, now: DateTime<Utc>, messages: usize) -> usize {
    if !tried_before(event_id, now) {
        return 0;
    }
    now.timestamp_subsec_millis() as usize % messages
}

async fn deliver(
    origin: &impl Origin,
    delivery_repository: &dyn DeliveryRepository,
    message_gateway: &dyn MessageGateway,
    app_name: &str,
    inbox: &InboxEntry,
    outgoing: Vec<Outgoing>,
) -> Result<Vec<Delivery>, UseCaseError> {
    let mut done: HashSet<(Uuid, Channel)> = delivery_repository
        .list_of_event(inbox.event_id)
        .await?
        .iter()
        .map(|delivery| (delivery.user_id(), delivery.channel()))
        .collect();

    let pending = outgoing
        .into_iter()
        .filter(|outgoing| done.insert((outgoing.user_id, outgoing.destination.channel())))
        .map(|outgoing| {
            let text = outgoing
                .content
                .render(outgoing.destination.channel(), app_name)?;
            Ok((outgoing, text))
        })
        .collect::<Result<Vec<_>, DomainError>>()?;
    let mut pending = within_daily_limits(delivery_repository, pending).await?;

    let Some(last) = pending.len().checked_sub(1) else {
        delivery_repository.record_inbox(inbox).await?;
        return Ok(Vec::new());
    };
    let first = first_of_the_try(inbox.event_id, Utc::now(), pending.len());
    pending.rotate_left(first);

    let mut deliveries = Vec::with_capacity(pending.len());
    let mut failure = None;
    let mut timed_out = HashSet::new();
    for (index, (outgoing, text)) in pending.into_iter().enumerate() {
        let channel = outgoing.destination.channel();
        if timed_out.contains(&channel) {
            continue;
        }
        let template = outgoing.content.template();
        let message = Message {
            channel,
            destination: outgoing.destination.as_str().to_string(),
            template,
            subject: text.subject,
            body: text.body,
        };
        let provider_message_id = match message_gateway.send(&message).await {
            Ok(provider_message_id) => provider_message_id,
            Err(error) => {
                if SendFailure::of(&error) == Some(SendFailure::TimedOut) {
                    timed_out.insert(channel);
                }
                failure = failure.or(Some(error));
                continue;
            }
        };

        let delivery = Delivery::new(
            inbox.event_id,
            outgoing.user_id,
            outgoing.destination,
            template,
            provider_message_id.as_deref(),
        )?;
        delivery_repository
            .register(
                &delivery,
                &registered(origin, &delivery),
                (index == last && failure.is_none()).then_some(inbox),
            )
            .await?;
        deliveries.push(delivery);
    }

    match failure {
        Some(error) => Err(error),
        None => Ok(deliveries),
    }
}

#[cfg(test)]
pub(crate) mod fixtures {
    use shared_kernel::Actor;
    use shared_kernel::events::InboxEntry;
    use uuid::Uuid;

    use crate::application::ports::fakes::recipient_directory::recipient;
    use crate::application::ports::recipient_directory::{MemberRecipient, Recipient};

    pub const APP_NAME: &str = "Safra";

    pub fn inbox(subscriber: &'static str) -> InboxEntry {
        InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber,
        }
    }

    pub fn ana() -> Recipient {
        recipient("Ana", "ana@example.com", "+5514999999999")
    }

    pub fn bruno() -> Recipient {
        recipient("Bruno", "bruno@example.com", "+5514988888888")
    }

    pub fn carla() -> Recipient {
        recipient("Carla", "carla@example.com", "+5514977777777")
    }

    pub fn owner(recipient: &Recipient) -> MemberRecipient {
        MemberRecipient {
            recipient: recipient.clone(),
            owner: true,
        }
    }

    pub fn member(recipient: &Recipient) -> MemberRecipient {
        MemberRecipient {
            recipient: recipient.clone(),
            owner: false,
        }
    }

    pub fn user_actor(company_id: Uuid) -> Actor {
        Actor::user(
            None,
            Uuid::now_v7(),
            company_id,
            true,
            std::collections::BTreeSet::new(),
        )
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Caller;

    use super::fixtures::{APP_NAME, ana, bruno, inbox};
    use super::*;
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::enterprise::entities::delivery::DeliveryRecord;
    use crate::enterprise::value_objects::delivery::code::Code;
    use crate::enterprise::value_objects::delivery::content::LoginWith;
    use crate::enterprise::value_objects::delivery::template::Template;

    fn notice() -> Content {
        Content::MemberAdded {
            company_name: "Cerealista Boa Safra".to_string(),
            login_with: LoginWith::EmailOrPhone,
            app_url: None,
        }
    }

    fn outgoing(recipients: &[Recipient]) -> Vec<Outgoing> {
        recipients
            .iter()
            .flat_map(|recipient| Outgoing::by_email_and_whatsapp(recipient, notice()))
            .collect()
    }

    fn sent_by_email(user_id: Uuid, template: Template, hours_ago: i64) -> Delivery {
        Delivery::restore(DeliveryRecord {
            id: Uuid::now_v7(),
            event_id: Uuid::now_v7(),
            user_id,
            channel: Channel::Email,
            destination: "ana@example.com".to_string(),
            template,
            provider_message_id: None,
            sent_at: Utc::now() - TimeDelta::hours(hours_ago),
        })
        .unwrap()
    }

    #[test]
    fn ac26_an_unproven_email_is_left_out_and_ac32_so_is_an_unproven_phone() {
        let mut unproven_email = ana();
        unproven_email.email_proven = false;
        let mut unproven_phone = ana();
        unproven_phone.phone_proven = false;

        let by_email_only = Outgoing::by_email_and_whatsapp(&unproven_phone, notice());
        let by_whatsapp_only = Outgoing::by_email_and_whatsapp(&unproven_email, notice());

        assert_eq!(
            by_email_only
                .iter()
                .map(|outgoing| outgoing.destination.channel())
                .collect::<Vec<_>>(),
            [Channel::Email]
        );
        assert_eq!(
            by_whatsapp_only
                .iter()
                .map(|outgoing| outgoing.destination.channel())
                .collect::<Vec<_>>(),
            [Channel::WhatsApp]
        );
        assert!(Outgoing::by_whatsapp(&unproven_phone, notice()).is_none());
        assert!(Outgoing::by_whatsapp(&unproven_email, notice()).is_some());
    }

    #[tokio::test]
    async fn sends_each_message_and_saves_one_delivery_per_message() {
        let repository = FakeDeliveryRepository::default();
        let gateway = FakeMessageGateway::default();
        let entry = inbox("notification.MemberAdded");
        let ana = ana();

        let deliveries = deliver(
            &Caller::system(None),
            &repository,
            &gateway,
            APP_NAME,
            &entry,
            outgoing(std::slice::from_ref(&ana)),
        )
        .await
        .unwrap();

        let sent = gateway.sent();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0].channel, Channel::Email);
        assert_eq!(sent[0].destination, "ana@example.com");
        assert_eq!(sent[0].template, Template::MemberAdded);
        assert!(sent[0].subject.is_some());
        assert_eq!(sent[1].channel, Channel::WhatsApp);
        assert_eq!(sent[1].destination, "+5514999999999");
        assert_eq!(sent[1].subject, None);
        assert_eq!(repository.all(), deliveries);
        assert_eq!(deliveries[0].event_id(), entry.event_id);
        assert_eq!(deliveries[0].user_id(), ana.user_id);
        assert_eq!(deliveries[0].provider_message_id(), Some("provider-1"));
        assert_eq!(deliveries[1].provider_message_id(), Some("provider-2"));
        assert!(repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn every_delivery_is_audited_with_the_destination_as_personal_data() {
        let repository = FakeDeliveryRepository::default();
        let ana = ana();

        let deliveries = deliver(
            &Caller::system(None),
            &repository,
            &FakeMessageGateway::default(),
            APP_NAME,
            &inbox("notification.MemberAdded"),
            outgoing(std::slice::from_ref(&ana)),
        )
        .await
        .unwrap();

        let actions = repository.actions();
        assert_eq!(actions.len(), 2);
        let action = &actions[0];
        assert_eq!(action.action, "notification.delivery.register");
        assert_eq!(action.entity, "delivery");
        assert_eq!(action.entity_id, deliveries[0].id());
        assert_eq!(action.before, None);
        assert_eq!(action.personal_fields, ["/destination"]);
        assert_eq!(action.subject_ids, [ana.user_id]);
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["destination"], "ana@example.com");
        assert_eq!(after["channel"], "email");
        assert_eq!(after["template"], "member_added");
    }

    #[tokio::test]
    async fn the_audit_record_never_holds_the_message_text() {
        let repository = FakeDeliveryRepository::default();

        deliver(
            &Caller::system(None),
            &repository,
            &FakeMessageGateway::default(),
            APP_NAME,
            &inbox("notification.LoginCodeRequested"),
            vec![Outgoing {
                user_id: Uuid::now_v7(),
                destination: Destination::new(Channel::Email, "ana@example.com").unwrap(),
                content: Content::LoginCode(Code::new("654321").unwrap()),
            }],
        )
        .await
        .unwrap();

        let action = serde_json::to_string(&repository.actions()[0]).unwrap();
        assert!(!action.contains("654321"));
    }

    #[tokio::test]
    async fn with_nobody_to_send_to_records_only_the_inbox_entry() {
        let repository = FakeDeliveryRepository::default();
        let gateway = FakeMessageGateway::default();
        let entry = inbox("notification.MemberAdded");

        let deliveries = deliver(
            &Caller::system(None),
            &repository,
            &gateway,
            APP_NAME,
            &entry,
            Vec::new(),
        )
        .await
        .unwrap();

        assert!(deliveries.is_empty());
        assert!(gateway.sent().is_empty());
        assert!(repository.actions().is_empty());
        assert!(repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn a_failed_send_returns_the_error_without_recording_the_inbox_entry() {
        let repository = FakeDeliveryRepository::default();
        let entry = inbox("notification.MemberAdded");

        let result = deliver(
            &Caller::system(None),
            &repository,
            &FakeMessageGateway::failing_after(1),
            APP_NAME,
            &entry,
            outgoing(&[ana()]),
        )
        .await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
        assert_eq!(repository.all().len(), 1);
        assert!(!repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn the_retry_skips_the_recipients_that_already_have_a_delivery() {
        let repository = FakeDeliveryRepository::default();
        let entry = inbox("notification.MemberAdded");
        let (ana, bruno) = (ana(), bruno());
        let recipients = [ana.clone(), bruno.clone()];
        deliver(
            &Caller::system(None),
            &repository,
            &FakeMessageGateway::failing_after(3),
            APP_NAME,
            &entry,
            outgoing(&recipients),
        )
        .await
        .unwrap_err();
        let retry = FakeMessageGateway::default();

        let deliveries = deliver(
            &Caller::system(None),
            &repository,
            &retry,
            APP_NAME,
            &entry,
            outgoing(&recipients),
        )
        .await
        .unwrap();

        assert_eq!(retry.sent().len(), 1);
        assert_eq!(retry.sent()[0].destination, "+5514988888888");
        assert_eq!(deliveries.len(), 1);
        assert_eq!(repository.all().len(), 4);
        assert!(repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn a_send_that_fails_does_not_stop_the_next_ones_and_the_first_error_comes_back() {
        let repository = FakeDeliveryRepository::default();
        let entry = inbox("notification.MemberAdded");
        let recipients = [ana(), bruno()];
        let gateway = FakeMessageGateway::refusing(&["+5514999999999", "bruno@example.com"]);

        let result = deliver(
            &Caller::system(None),
            &repository,
            &gateway,
            APP_NAME,
            &entry,
            outgoing(&recipients),
        )
        .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Gateway { source, .. }) if source.to_string() == "+5514999999999"
        ));
        let sent = |gateway: &FakeMessageGateway| -> Vec<String> {
            let sent = gateway.sent().into_iter();
            sent.map(|message| message.destination).collect()
        };
        assert_eq!(sent(&gateway), ["ana@example.com", "+5514988888888"]);
        assert!(!repository.inbox_has(&entry));

        let retry = FakeMessageGateway::default();
        deliver(
            &Caller::system(None),
            &repository,
            &retry,
            APP_NAME,
            &entry,
            outgoing(&recipients),
        )
        .await
        .unwrap();

        assert_eq!(sent(&retry), ["+5514999999999", "bruno@example.com"]);
        assert!(repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn after_a_send_times_out_the_others_of_its_channel_wait_for_the_next_try() {
        let repository = FakeDeliveryRepository::default();
        let entry = inbox("notification.MemberAdded");
        let recipients = [ana(), bruno()];
        let stopped = FakeMessageGateway::failing_with(SendFailure::TimedOut, &["+5514999999999"]);
        let working = FakeMessageGateway::default();

        let mut results = Vec::new();
        for gateway in [&stopped, &working] {
            let sent = deliver(
                &Caller::system(None),
                &repository,
                gateway,
                APP_NAME,
                &entry,
                outgoing(&recipients),
            )
            .await;
            results.push((sent.is_ok(), repository.inbox_has(&entry)));
        }

        let sent = |gateway: &FakeMessageGateway| -> Vec<String> {
            let sent = gateway.sent().into_iter();
            sent.map(|message| message.destination).collect()
        };
        assert_eq!(sent(&stopped), ["ana@example.com", "bruno@example.com"]);
        assert_eq!(sent(&working), ["+5514999999999", "+5514988888888"]);
        assert_eq!(results, [(false, false), (true, true)]);
    }

    #[test]
    fn a_new_event_starts_at_its_first_message_and_a_later_try_at_any_of_them() {
        let event_id = Uuid::parse_str("01a3185c-5000-7000-8000-000000000000").unwrap();
        let first = |event_id: Uuid, millis: i64| {
            let now = DateTime::from_timestamp_millis(1_800_000_000_000 + millis).unwrap();
            first_of_the_try(event_id, now, 3)
        };

        assert_eq!([0, 1, 4_999].map(|millis| first(event_id, millis)), [0; 3]);
        assert_eq!(
            [15_000, 15_001, 15_002].map(|millis| first(event_id, millis)),
            [0, 1, 2]
        );
        assert_eq!(first(Uuid::nil(), 15_001), 0);
    }

    #[tokio::test]
    async fn a_retry_with_every_delivery_saved_records_only_the_inbox_entry() {
        let entry = inbox("notification.MemberAdded");
        let ana = ana();
        let saved = Delivery::new(
            entry.event_id,
            ana.user_id,
            Destination::Email(ana.email.clone().unwrap()),
            Template::MemberAdded,
            None,
        )
        .unwrap();
        let repository = FakeDeliveryRepository::with(vec![saved]);
        let gateway = FakeMessageGateway::default();

        deliver(
            &Caller::system(None),
            &repository,
            &gateway,
            APP_NAME,
            &entry,
            vec![
                Outgoing::by_email_and_whatsapp(&ana, notice())
                    .into_iter()
                    .next()
                    .unwrap(),
            ],
        )
        .await
        .unwrap();

        assert!(gateway.sent().is_empty());
        assert!(repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn the_same_recipient_and_channel_gets_one_message() {
        let repository = FakeDeliveryRepository::default();
        let gateway = FakeMessageGateway::default();
        let ana = ana();

        deliver(
            &Caller::system(None),
            &repository,
            &gateway,
            APP_NAME,
            &inbox("notification.MemberAdded"),
            outgoing(&[ana.clone(), ana]),
        )
        .await
        .unwrap();

        assert_eq!(gateway.sent().len(), 2);
    }

    #[tokio::test]
    async fn a_template_on_a_channel_it_does_not_use_fails_before_anything_is_sent() {
        let repository = FakeDeliveryRepository::default();
        let gateway = FakeMessageGateway::default();
        let alert = Content::TicketsAwaitingStock {
            scale_name: "Entrada".to_string(),
            ticket_count: 2,
        };

        let result = deliver(
            &Caller::system(None),
            &repository,
            &gateway,
            APP_NAME,
            &inbox("notification.TicketsAwaitingStockDetected"),
            Outgoing::by_email_and_whatsapp(&ana(), alert),
        )
        .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "channel",
                ..
            }))
        ));
        assert!(gateway.sent().is_empty());
    }

    #[tokio::test]
    async fn the_sixth_notice_of_a_kind_in_24_hours_is_not_sent_and_the_event_is_done() {
        let ana = ana();
        let repository = FakeDeliveryRepository::with(
            (1..=5)
                .map(|hours| sent_by_email(ana.user_id, Template::MemberAdded, hours))
                .collect(),
        );
        let gateway = FakeMessageGateway::default();
        let entry = inbox("notification.MemberAdded");

        let deliveries = deliver(
            &Caller::system(None),
            &repository,
            &gateway,
            APP_NAME,
            &entry,
            Outgoing::by_email_and_whatsapp(&ana, notice())
                .into_iter()
                .filter(|outgoing| outgoing.destination.channel() == Channel::Email)
                .collect(),
        )
        .await
        .unwrap();

        assert!(deliveries.is_empty());
        assert!(gateway.sent().is_empty());
        assert!(repository.actions().is_empty());
        assert!(repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn the_fifth_notice_of_a_kind_says_it_is_the_last_one_and_the_fourth_does_not() {
        let last = "\n\nEste é o último aviso deste tipo nas próximas 24 horas. Se houver outros, eles só aparecem dentro do sistema.";
        let repository = FakeDeliveryRepository::default();
        let gateway = FakeMessageGateway::default();
        let ana = ana();

        for _ in 0..5 {
            deliver(
                &Caller::system(None),
                &repository,
                &gateway,
                APP_NAME,
                &inbox("notification.MemberAdded"),
                outgoing(std::slice::from_ref(&ana)),
            )
            .await
            .unwrap();
        }

        let sent = gateway.sent();
        let said: Vec<(Channel, bool)> = sent[6..]
            .iter()
            .map(|message| (message.channel, message.body.ends_with(last)))
            .collect();
        assert_eq!(
            said,
            [
                (Channel::Email, false),
                (Channel::WhatsApp, false),
                (Channel::Email, true),
                (Channel::WhatsApp, true),
            ]
        );
        assert_eq!(sent[8].body, format!("{}{last}", sent[6].body));
    }

    #[tokio::test]
    async fn the_limit_of_one_channel_holds_neither_the_other_channel_nor_another_person() {
        let (ana, bruno) = (ana(), bruno());
        let repository = FakeDeliveryRepository::with(
            (1..=5)
                .map(|hours| sent_by_email(ana.user_id, Template::MemberAdded, hours))
                .collect(),
        );
        let gateway = FakeMessageGateway::default();
        let entry = inbox("notification.MemberAdded");

        deliver(
            &Caller::system(None),
            &repository,
            &gateway,
            APP_NAME,
            &entry,
            outgoing(&[ana, bruno]),
        )
        .await
        .unwrap();

        let destinations: Vec<String> = gateway
            .sent()
            .into_iter()
            .map(|message| message.destination)
            .collect();
        assert_eq!(
            destinations,
            ["+5514999999999", "bruno@example.com", "+5514988888888"]
        );
        assert!(repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn a_notice_of_another_kind_or_of_more_than_24_hours_ago_does_not_count() {
        let ana = ana();
        let mut sent: Vec<Delivery> = (1..=4)
            .map(|hours| sent_by_email(ana.user_id, Template::MemberAdded, hours))
            .collect();
        sent.push(sent_by_email(ana.user_id, Template::MemberAdded, 25));
        sent.push(sent_by_email(ana.user_id, Template::CertificateExpiring, 1));
        let repository = FakeDeliveryRepository::with(sent);
        let gateway = FakeMessageGateway::default();

        deliver(
            &Caller::system(None),
            &repository,
            &gateway,
            APP_NAME,
            &inbox("notification.MemberAdded"),
            outgoing(&[ana]),
        )
        .await
        .unwrap();

        assert_eq!(gateway.sent().len(), 2);
    }

    #[tokio::test]
    async fn a_code_is_sent_however_many_went_out_in_24_hours() {
        let user_id = Uuid::now_v7();
        let repository = FakeDeliveryRepository::with(
            (0..100)
                .map(|_| sent_by_email(user_id, Template::LoginCode, 1))
                .collect(),
        );
        let gateway = FakeMessageGateway::default();

        deliver(
            &Caller::system(None),
            &repository,
            &gateway,
            APP_NAME,
            &inbox("notification.LoginCodeRequested"),
            vec![Outgoing {
                user_id,
                destination: Destination::new(Channel::Email, "ana@example.com").unwrap(),
                content: Content::LoginCode(Code::new("654321").unwrap()),
            }],
        )
        .await
        .unwrap();

        assert_eq!(gateway.sent().len(), 1);
    }

    #[test]
    fn a_reached_limit_is_logged_once_in_each_day() {
        let logged = AtomicI64::new(0);
        let at = |time: &str| time.parse::<DateTime<Utc>>().unwrap();

        assert!(first_in_the_day(&logged, at("2026-12-31T00:05:00Z")));
        assert!(!first_in_the_day(&logged, at("2026-12-31T23:59:59Z")));
        assert!(first_in_the_day(&logged, at("2027-01-01T00:00:00Z")));
    }

    #[test]
    fn only_the_system_passes() {
        assert!(require_system(&Caller::system(None)).is_ok());
        assert!(matches!(
            require_system(&Caller::new(None, CallerKind::User(Uuid::now_v7()))),
            Err(UseCaseError::Forbidden("system"))
        ));
        assert!(matches!(
            require_system(&Caller::new(None, CallerKind::Anonymous)),
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
