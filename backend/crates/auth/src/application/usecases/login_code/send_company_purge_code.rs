use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::value_objects::{Channel, LoginCodePurpose};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::{CodeOrder, IssuedCode, issue};
use crate::application::repositories::traits::login_code_repository::LoginCodeRepository;
use crate::application::usecases::require_system;
use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;

pub struct SendCompanyPurgeCodeRequest {
    pub purge_request_id: Uuid,
    pub user_id: Uuid,
    pub channel: Channel,
    pub destination: String,
    pub requested_at: DateTime<Utc>,
    pub inbox: InboxEntry,
}

pub struct SendCompanyPurgeCodeResponse {
    pub data: Option<IssuedCode>,
}

pub struct SendCompanyPurgeCodeUseCase {
    login_code_repository: Arc<dyn LoginCodeRepository>,
    code_secret: CodeSecret,
}

impl SendCompanyPurgeCodeUseCase {
    pub fn new(
        login_code_repository: Arc<dyn LoginCodeRepository>,
        code_secret: CodeSecret,
    ) -> Self {
        Self {
            login_code_repository,
            code_secret,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: SendCompanyPurgeCodeRequest,
    ) -> Result<SendCompanyPurgeCodeResponse, UseCaseError> {
        require_system(caller)?;

        let data = issue(
            self.login_code_repository.as_ref(),
            &self.code_secret,
            caller,
            CodeOrder {
                action: "auth.login_code.send_company_purge_code",
                user_id: request.user_id,
                purpose: LoginCodePurpose::CompanyPurge,
                purge_request_id: Some(request.purge_request_id),
                channel: request.channel,
                destination: &request.destination,
                requested_at: Some(request.requested_at),
                inbox: Some(&request.inbox),
            },
        )
        .await?;

        Ok(SendCompanyPurgeCodeResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use shared_kernel::CallerKind;
    use shared_kernel::events::LoginCodeRequested;

    use super::*;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::usecases::fixtures::{code_secret, sent_hours_ago};
    use crate::enterprise::entities::login_code::{LoginCode, LoginCodeRecord};

    fn request(user_id: Uuid, channel: Channel, destination: &str) -> SendCompanyPurgeCodeRequest {
        SendCompanyPurgeCodeRequest {
            purge_request_id: Uuid::now_v7(),
            user_id,
            channel,
            destination: destination.to_string(),
            requested_at: Utc::now(),
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "auth.CompanyPurgeRequested",
            },
        }
    }

    fn usecase(repository: &Arc<FakeLoginCodeRepository>) -> SendCompanyPurgeCodeUseCase {
        SendCompanyPurgeCodeUseCase::new(repository.clone(), code_secret())
    }

    fn sent_minutes_ago(destination: &str, minutes: i64) -> LoginCode {
        let created_at = Utc::now() - TimeDelta::minutes(minutes);
        LoginCode::restore(LoginCodeRecord {
            id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            purpose: LoginCodePurpose::Login,
            purge_request_id: None,
            channel: Channel::Email,
            destination: destination.to_string(),
            code_hash: "hash".to_string(),
            attempts: 0,
            expires_at: created_at + TimeDelta::minutes(10),
            used_at: None,
            created_at,
        })
        .unwrap()
    }

    #[tokio::test]
    async fn sends_a_company_purge_code_by_email_bound_to_the_request() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let user_id = Uuid::now_v7();
        let request = request(user_id, Channel::Email, "ana@example.com");
        let (purge_request_id, inbox) = (request.purge_request_id, request.inbox);

        let issued = usecase(&repository)
            .handle(&Caller::system(None), request)
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(issued.login_code.purpose(), LoginCodePurpose::CompanyPurge);
        assert_eq!(issued.login_code.purge_request_id(), Some(purge_request_id));
        assert_eq!(issued.login_code.user_id(), user_id);
        assert_eq!(issued.login_code.channel(), Channel::Email);
        assert_eq!(issued.login_code.destination(), "ana@example.com");
        assert!(repository.inbox_contains(&inbox));
        let event: LoginCodeRequested = repository.events()[0].decode().unwrap();
        assert_eq!(event.user_id, user_id);
        assert_eq!(event.purpose, LoginCodePurpose::CompanyPurge);
        assert_eq!(event.channel, Channel::Email);
        assert_eq!(event.destination, "ana@example.com");
        assert_eq!(event.code, issued.code.as_str());
        assert_eq!(event.expires_at, issued.login_code.expires_at());
    }

    #[tokio::test]
    async fn sends_the_code_by_whatsapp_to_the_owners_phone() {
        let repository = Arc::new(FakeLoginCodeRepository::default());

        let issued = usecase(&repository)
            .handle(
                &Caller::system(None),
                request(Uuid::now_v7(), Channel::WhatsApp, "+5514999999999"),
            )
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(issued.login_code.channel(), Channel::WhatsApp);
        assert_eq!(issued.login_code.destination(), "+5514999999999");
    }

    #[tokio::test]
    async fn the_code_dates_from_when_the_purge_was_asked() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let mut asked = request(Uuid::now_v7(), Channel::Email, "ana@example.com");
        asked.requested_at = Utc::now() - TimeDelta::seconds(30);
        let requested_at = asked.requested_at;

        let issued = usecase(&repository)
            .handle(&Caller::system(None), asked)
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(issued.login_code.created_at(), requested_at);
    }

    #[tokio::test]
    async fn a_code_handled_late_still_lasts_ten_minutes_from_when_it_is_sent() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let mut late = request(Uuid::now_v7(), Channel::Email, "ana@example.com");
        late.requested_at = Utc::now() - TimeDelta::minutes(4);
        let before = Utc::now();

        let issued = usecase(&repository)
            .handle(&Caller::system(None), late)
            .await
            .unwrap()
            .data
            .unwrap();

        assert!(issued.login_code.expires_at() >= before + TimeDelta::minutes(10));
        let event: LoginCodeRequested = repository.events()[0].decode().unwrap();
        assert_eq!(event.expires_at, issued.login_code.expires_at());
    }

    #[tokio::test]
    async fn the_newest_code_of_a_request_is_the_one_asked_last_even_when_handled_first() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let user_id = Uuid::now_v7();
        let asked = Utc::now() - TimeDelta::seconds(5);
        let mut first = request(user_id, Channel::Email, "ana@example.com");
        first.requested_at = asked;
        let mut second = request(user_id, Channel::WhatsApp, "+5514999999999");
        second.purge_request_id = first.purge_request_id;
        second.requested_at = asked + TimeDelta::seconds(2);
        let purge_request_id = first.purge_request_id;

        for request in [second, first] {
            usecase(&repository)
                .handle(&Caller::system(None), request)
                .await
                .unwrap();
        }

        let newest = repository
            .latest_of_purge_request(user_id, purge_request_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(newest.destination(), "+5514999999999");
        assert_eq!(repository.all().len(), 2);
    }

    #[tokio::test]
    async fn audits_the_code_without_the_code_and_with_the_destination_as_personal_data() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let user_id = Uuid::now_v7();
        let request = request(user_id, Channel::Email, "ana@example.com");
        let purge_request_id = request.purge_request_id;

        let issued = usecase(&repository)
            .handle(&Caller::system(None), request)
            .await
            .unwrap()
            .data
            .unwrap();

        let actions = repository.actions();
        assert_eq!(actions.len(), 1);
        let action = &actions[0];
        assert_eq!(action.action, "auth.login_code.send_company_purge_code");
        assert_eq!(action.entity, "login_code");
        assert_eq!(action.entity_id, issued.login_code.id());
        assert_eq!(action.personal_fields, ["/destination"]);
        assert_eq!(action.subject_ids, [user_id]);
        let after = action.after.as_ref().unwrap();
        assert_eq!(
            after["purge_request_id"],
            serde_json::json!(purge_request_id)
        );
        let text = serde_json::to_string(action).unwrap();
        assert!(!text.contains(issued.code.as_str()));
        assert!(!text.contains(issued.login_code.code_hash()));
    }

    #[tokio::test]
    async fn an_event_delivered_twice_sends_one_code() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let first = request(Uuid::now_v7(), Channel::Email, "ana@example.com");
        let again = SendCompanyPurgeCodeRequest {
            purge_request_id: first.purge_request_id,
            user_id: first.user_id,
            channel: first.channel,
            destination: first.destination.clone(),
            requested_at: first.requested_at,
            inbox: first.inbox,
        };
        usecase(&repository)
            .handle(&Caller::system(None), first)
            .await
            .unwrap();

        let response = usecase(&repository)
            .handle(&Caller::system(None), again)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.all().len(), 1);
        assert_eq!(repository.events().len(), 1);
    }

    #[tokio::test]
    async fn a_second_code_within_a_minute_for_the_same_destination_is_not_sent() {
        let repository = Arc::new(FakeLoginCodeRepository::with(vec![sent_minutes_ago(
            "ana@example.com",
            0,
        )]));
        let limited = request(Uuid::now_v7(), Channel::Email, "ana@example.com");
        let inbox = limited.inbox;

        let response = usecase(&repository)
            .handle(&Caller::system(None), limited)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.all().len(), 1);
        assert!(repository.events().is_empty());
        assert!(repository.actions().is_empty());
        assert!(repository.inbox_contains(&inbox));
    }

    #[tokio::test]
    async fn a_sixth_code_within_an_hour_for_the_same_destination_is_not_sent() {
        let repository = Arc::new(FakeLoginCodeRepository::with(
            (1..=5)
                .map(|step| sent_minutes_ago("ana@example.com", step * 10))
                .collect(),
        ));

        let response = usecase(&repository)
            .handle(
                &Caller::system(None),
                request(Uuid::now_v7(), Channel::Email, "ana@example.com"),
            )
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.all().len(), 5);
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn a_user_at_the_failed_try_cap_is_not_sent_a_code_and_the_inbox_entry_is_recorded() {
        let user_id = Uuid::now_v7();
        let repository = Arc::new(FakeLoginCodeRepository::default());
        repository.add_failed_tries(user_id, 20, Utc::now() - TimeDelta::hours(1));
        let limited = request(user_id, Channel::Email, "ana@example.com");
        let inbox = limited.inbox;

        let response = usecase(&repository)
            .handle(&Caller::system(None), limited)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.all().is_empty());
        assert!(repository.events().is_empty());
        assert!(repository.actions().is_empty());
        assert!(repository.inbox_contains(&inbox));
    }

    #[tokio::test]
    async fn the_21st_code_for_a_user_in_24_hours_is_not_sent_and_records_the_inbox_entry() {
        let user_id = Uuid::now_v7();
        let repository = Arc::new(FakeLoginCodeRepository::with(
            (1..=20)
                .map(|hours| sent_hours_ago(user_id, hours))
                .collect(),
        ));
        let limited = request(user_id, Channel::Email, "ana@example.com");
        let inbox = limited.inbox;

        let response = usecase(&repository)
            .handle(&Caller::system(None), limited)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.all().len(), 20);
        assert!(repository.events().is_empty());
        assert!(repository.actions().is_empty());
        assert!(repository.inbox_contains(&inbox));
    }

    #[tokio::test]
    async fn only_the_system_sends_a_company_purge_code() {
        let repository = Arc::new(FakeLoginCodeRepository::default());

        for kind in [
            CallerKind::Anonymous,
            CallerKind::User(Uuid::now_v7()),
            CallerKind::Integration(Uuid::now_v7()),
        ] {
            let result = usecase(&repository)
                .handle(
                    &Caller::new(None, kind),
                    request(Uuid::now_v7(), Channel::Email, "ana@example.com"),
                )
                .await;

            assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
        }
        assert!(repository.all().is_empty());
        assert!(repository.events().is_empty());
    }
}
