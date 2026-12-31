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

pub struct SendContactChangeCodeRequest {
    pub user_id: Uuid,
    pub channel: Channel,
    pub destination: String,
    pub requested_at: DateTime<Utc>,
    pub inbox: InboxEntry,
}

pub struct SendContactChangeCodeResponse {
    pub data: Option<IssuedCode>,
}

pub struct SendContactChangeCodeUseCase {
    login_code_repository: Arc<dyn LoginCodeRepository>,
    code_secret: CodeSecret,
}

impl SendContactChangeCodeUseCase {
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
        request: SendContactChangeCodeRequest,
    ) -> Result<SendContactChangeCodeResponse, UseCaseError> {
        require_system(caller)?;

        let data = issue(
            self.login_code_repository.as_ref(),
            &self.code_secret,
            caller,
            CodeOrder {
                action: "auth.login_code.send_contact_change_code",
                user_id: request.user_id,
                purpose: LoginCodePurpose::ContactChange,
                purge_request_id: None,
                channel: request.channel,
                destination: &request.destination,
                requested_at: Some(request.requested_at),
                inbox: Some(&request.inbox),
            },
        )
        .await?;

        Ok(SendContactChangeCodeResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use shared_kernel::CallerKind;
    use shared_kernel::events::LoginCodeRequested;

    use super::*;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::repositories::traits::login_code_repository::LoginCodeRepository;
    use crate::application::usecases::fixtures::{
        code_secret, code_sent_hours_ago, codes_sent_by_email, sent_hours_ago,
    };
    use crate::enterprise::entities::login_code::{LoginCode, LoginCodeRecord};

    fn request(user_id: Uuid, channel: Channel, destination: &str) -> SendContactChangeCodeRequest {
        SendContactChangeCodeRequest {
            user_id,
            channel,
            destination: destination.to_string(),
            requested_at: Utc::now(),
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "auth.ContactChangeRequested",
            },
        }
    }

    fn usecase(repository: &Arc<FakeLoginCodeRepository>) -> SendContactChangeCodeUseCase {
        SendContactChangeCodeUseCase::new(repository.clone(), code_secret())
    }

    fn sent_minutes_ago(destination: &str, minutes: i64) -> LoginCode {
        let code = LoginCode::new(
            Uuid::now_v7(),
            LoginCodePurpose::Login,
            None,
            Channel::Email,
            destination,
            "hash".to_string(),
        )
        .unwrap();
        let created_at = code.created_at() - TimeDelta::minutes(minutes);
        LoginCode::restore(LoginCodeRecord {
            id: code.id(),
            user_id: code.user_id(),
            purpose: code.purpose(),
            purge_request_id: None,
            channel: code.channel(),
            destination: destination.to_string(),
            code_hash: code.code_hash().to_string(),
            attempts: 0,
            expires_at: created_at + TimeDelta::minutes(10),
            used_at: None,
            created_at,
        })
        .unwrap()
    }

    #[tokio::test]
    async fn sends_a_contact_change_code_by_email_to_the_new_email() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let user_id = Uuid::now_v7();
        let request = request(user_id, Channel::Email, "nova@example.com");
        let inbox = request.inbox;

        let issued = usecase(&repository)
            .handle(&Caller::system(None), request)
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(issued.login_code.purpose(), LoginCodePurpose::ContactChange);
        assert_eq!(issued.login_code.user_id(), user_id);
        assert_eq!(issued.login_code.channel(), Channel::Email);
        assert_eq!(issued.login_code.destination(), "nova@example.com");
        assert!(repository.inbox_contains(&inbox));
        let event: LoginCodeRequested = repository.events()[0].decode().unwrap();
        assert_eq!(event.purpose, LoginCodePurpose::ContactChange);
        assert_eq!(event.channel, Channel::Email);
        assert_eq!(event.destination, "nova@example.com");
        assert_eq!(event.code, issued.code.as_str());
    }

    #[tokio::test]
    async fn sends_the_code_of_a_new_phone_by_whatsapp() {
        let repository = Arc::new(FakeLoginCodeRepository::default());

        let issued = usecase(&repository)
            .handle(
                &Caller::system(None),
                request(Uuid::now_v7(), Channel::WhatsApp, "+5514977776666"),
            )
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(issued.login_code.channel(), Channel::WhatsApp);
        assert_eq!(issued.login_code.destination(), "+5514977776666");
    }

    #[tokio::test]
    async fn audits_the_code_without_the_code_and_with_the_destination_as_personal_data() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let user_id = Uuid::now_v7();

        let issued = usecase(&repository)
            .handle(
                &Caller::system(None),
                request(user_id, Channel::Email, "nova@example.com"),
            )
            .await
            .unwrap()
            .data
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.action, "auth.login_code.send_contact_change_code");
        assert_eq!(action.personal_fields, ["/destination"]);
        assert_eq!(action.subject_ids, [user_id]);
        assert!(
            !serde_json::to_string(action)
                .unwrap()
                .contains(issued.code.as_str())
        );
    }

    #[tokio::test]
    async fn the_code_of_the_last_request_is_the_newest_even_when_handled_first() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let user_id = Uuid::now_v7();
        let asked = Utc::now() - TimeDelta::seconds(5);
        let mut first = request(user_id, Channel::Email, "primeira@example.com");
        first.requested_at = asked;
        let mut second = request(user_id, Channel::Email, "segunda@example.com");
        second.requested_at = asked + TimeDelta::seconds(2);

        for request in [second, first] {
            usecase(&repository)
                .handle(&Caller::system(None), request)
                .await
                .unwrap();
        }

        let newest = repository
            .latest(user_id, &[LoginCodePurpose::ContactChange])
            .await
            .unwrap();
        assert_eq!(newest.len(), 1);
        assert_eq!(newest[0].destination(), "segunda@example.com");
        assert_eq!(newest[0].created_at(), asked + TimeDelta::seconds(2));
        assert_eq!(repository.all().len(), 2);
    }

    #[tokio::test]
    async fn a_code_handled_late_still_lasts_ten_minutes_from_when_it_is_sent() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let mut late = request(Uuid::now_v7(), Channel::Email, "nova@example.com");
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
    async fn an_event_delivered_twice_sends_one_code() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let first = request(Uuid::now_v7(), Channel::Email, "nova@example.com");
        let again = SendContactChangeCodeRequest {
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
    }

    #[tokio::test]
    async fn a_second_code_within_a_minute_for_the_same_destination_is_not_sent() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        usecase(&repository)
            .handle(
                &Caller::system(None),
                request(Uuid::now_v7(), Channel::Email, "nova@example.com"),
            )
            .await
            .unwrap();
        let limited = request(Uuid::now_v7(), Channel::Email, "nova@example.com");
        let inbox = limited.inbox;

        let response = usecase(&repository)
            .handle(&Caller::system(None), limited)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.all().len(), 1);
        assert_eq!(repository.events().len(), 1);
        assert!(repository.inbox_contains(&inbox));
    }

    #[tokio::test]
    async fn a_sixth_code_within_an_hour_for_the_same_destination_is_not_sent() {
        let repository = Arc::new(FakeLoginCodeRepository::with(
            (1..=5)
                .map(|minutes| sent_minutes_ago("nova@example.com", minutes * 10))
                .collect(),
        ));

        let response = usecase(&repository)
            .handle(
                &Caller::system(None),
                request(Uuid::now_v7(), Channel::Email, "nova@example.com"),
            )
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.all().len(), 5);
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn with_the_protection_on_the_users_login_codes_no_longer_hold_a_contact_change_back() {
        for (sent, issued) in [
            (LoginCodePurpose::Login, true),
            (LoginCodePurpose::ContactChange, false),
        ] {
            let user_id = Uuid::now_v7();
            let sent = (1..=20).map(|hours| code_sent_hours_ago(user_id, sent, hours));
            let codes = FakeLoginCodeRepository::with(sent.collect()).protected_by(Arc::default());
            let repository = Arc::new(codes);

            let response = usecase(&repository)
                .handle(
                    &Caller::system(None),
                    request(user_id, Channel::Email, "nova@example.com"),
                )
                .await
                .unwrap();

            assert_eq!(response.data.is_some(), issued);
        }
    }

    #[tokio::test]
    async fn a_user_at_the_failed_try_cap_is_not_sent_a_code_and_the_inbox_entry_is_recorded() {
        let user_id = Uuid::now_v7();
        let repository = Arc::new(FakeLoginCodeRepository::default());
        repository.add_failed_tries(user_id, 20, Utc::now() - TimeDelta::hours(1));
        let limited = request(user_id, Channel::Email, "nova@example.com");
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
        let limited = request(user_id, Channel::Email, "nova@example.com");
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
    async fn the_101st_contact_change_code_in_24_hours_is_not_sent_and_records_the_inbox_entry() {
        let repository = Arc::new(FakeLoginCodeRepository::with(codes_sent_by_email(
            LoginCodePurpose::ContactChange,
            100,
        )));
        let limited = request(Uuid::now_v7(), Channel::WhatsApp, "+5514977776666");
        let inbox = limited.inbox;

        let response = usecase(&repository)
            .handle(&Caller::system(None), limited)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.all().len(), 100);
        assert!(repository.events().is_empty());
        assert!(repository.inbox_contains(&inbox));
    }

    #[tokio::test]
    async fn the_sign_up_codes_at_their_limit_do_not_hold_back_a_contact_change() {
        let repository = Arc::new(FakeLoginCodeRepository::with(codes_sent_by_email(
            LoginCodePurpose::SignUp,
            100,
        )));

        let response = usecase(&repository)
            .handle(
                &Caller::system(None),
                request(Uuid::now_v7(), Channel::Email, "nova@example.com"),
            )
            .await
            .unwrap();

        assert!(response.data.is_some());
    }

    #[tokio::test]
    async fn another_destination_is_not_held_back_by_the_limits_of_the_first() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let user_id = Uuid::now_v7();
        usecase(&repository)
            .handle(
                &Caller::system(None),
                request(user_id, Channel::Email, "primeira@example.com"),
            )
            .await
            .unwrap();

        let response = usecase(&repository)
            .handle(
                &Caller::system(None),
                request(user_id, Channel::Email, "segunda@example.com"),
            )
            .await
            .unwrap();

        assert!(response.data.is_some());
        assert_eq!(repository.all().len(), 2);
    }

    #[tokio::test]
    async fn only_the_system_sends_a_contact_change_code() {
        let repository = Arc::new(FakeLoginCodeRepository::default());

        for kind in [CallerKind::Anonymous, CallerKind::User(Uuid::now_v7())] {
            let result = usecase(&repository)
                .handle(
                    &Caller::new(None, kind),
                    request(Uuid::now_v7(), Channel::Email, "nova@example.com"),
                )
                .await;

            assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
        }
        assert!(repository.all().is_empty());
    }
}
