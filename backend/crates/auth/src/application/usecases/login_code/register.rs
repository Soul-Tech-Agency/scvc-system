use std::sync::Arc;
use std::time::Duration;

use shared_kernel::value_objects::LoginCodePurpose;
use shared_kernel::{Caller, UseCaseError};
use tokio::time::Instant;

use super::{CodeOrder, IssuedCode, issue};
use crate::application::ports::user_directory::UserDirectory;
use crate::application::repositories::traits::login_code_repository::LoginCodeRepository;
use crate::application::usecases::answer_floor::{ANSWER_FLOOR, wait_out};
use crate::application::usecases::lockout_protection::LockoutProtection;
use crate::enterprise::value_objects::contact::Contact;
use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;

pub struct RegisterLoginCodeRequest {
    pub contact: String,
    pub ip: Option<String>,
    pub device: Option<String>,
}

pub struct RegisterLoginCodeResponse {
    pub data: Option<IssuedCode>,
}

pub struct RegisterLoginCodeUseCase {
    login_code_repository: Arc<dyn LoginCodeRepository>,
    user_directory: Arc<dyn UserDirectory>,
    code_secret: CodeSecret,
    answer_floor: Duration,
    lockout_protection: Option<Arc<LockoutProtection>>,
}

impl RegisterLoginCodeUseCase {
    pub fn new(
        login_code_repository: Arc<dyn LoginCodeRepository>,
        user_directory: Arc<dyn UserDirectory>,
        code_secret: CodeSecret,
    ) -> Self {
        Self {
            login_code_repository,
            user_directory,
            code_secret,
            answer_floor: ANSWER_FLOOR,
            lockout_protection: None,
        }
    }

    pub fn protected_by(mut self, lockout_protection: Option<Arc<LockoutProtection>>) -> Self {
        self.lockout_protection = lockout_protection;
        self
    }

    #[cfg(test)]
    fn with_answer_floor(mut self, answer_floor: Duration) -> Self {
        self.answer_floor = answer_floor;
        self
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: RegisterLoginCodeRequest,
    ) -> Result<RegisterLoginCodeResponse, UseCaseError> {
        let started = Instant::now();
        let contact = Contact::parse(&request.contact)?;
        let response = self.send(caller, &contact, &request).await;
        wait_out(started, self.answer_floor, "login code request").await;
        response
    }

    async fn send(
        &self,
        caller: &Caller,
        contact: &Contact,
        request: &RegisterLoginCodeRequest,
    ) -> Result<RegisterLoginCodeResponse, UseCaseError> {
        let user = self.user_directory.find_by_contact(contact).await?;
        let user = user.filter(|user| user.logs_in_with(contact));
        if let Some(protection) = &self.lockout_protection {
            let user_id = user.as_ref().map(|user| user.id);
            let (ip, device) = (request.ip.as_deref(), request.device.as_deref());
            if !protection.allows_code_request(user_id, ip, device).await? {
                return Ok(RegisterLoginCodeResponse { data: None });
            }
        }
        let Some(user) = user else {
            return Ok(RegisterLoginCodeResponse { data: None });
        };
        let purpose = if user.confirmed {
            LoginCodePurpose::Login
        } else {
            LoginCodePurpose::SignUp
        };

        let data = issue(
            self.login_code_repository.as_ref(),
            &self.code_secret,
            caller,
            CodeOrder {
                action: "auth.login_code.register",
                user_id: user.id,
                purpose,
                purge_request_id: None,
                channel: contact.channel(),
                destination: contact.as_str(),
                requested_at: None,
                inbox: None,
            },
        )
        .await?;

        Ok(RegisterLoginCodeResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeDelta, Utc};
    use shared_kernel::DomainError;
    use shared_kernel::events::LoginCodeRequested;
    use shared_kernel::value_objects::Channel;

    use super::*;
    use crate::application::ports::fakes::user_directory::FakeUserDirectory;
    use crate::application::ports::user_directory::DirectoryUser;
    use crate::application::repositories::fakes::login_activity_repository::FakeLoginActivityRepository;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::application::usecases::fixtures::{
        OFFICE, SlowDirectory, ana, anonymous, code_secret, codes_sent_by_email, directory_user,
        lockout_protection, sent_hours_ago,
    };
    use crate::application::usecases::random_secret;
    use crate::application::usecases::session::list::tests::session_of;
    use crate::enterprise::entities::login_code::{LoginCode, LoginCodeRecord};
    use crate::enterprise::value_objects::secret::SecretHash;

    fn usecase(
        repository: &Arc<FakeLoginCodeRepository>,
        users: Vec<DirectoryUser>,
    ) -> RegisterLoginCodeUseCase {
        RegisterLoginCodeUseCase::new(
            repository.clone(),
            Arc::new(FakeUserDirectory::with(users)),
            code_secret(),
        )
        .with_answer_floor(Duration::ZERO)
    }

    fn request(contact: &str) -> RegisterLoginCodeRequest {
        RegisterLoginCodeRequest {
            contact: contact.to_string(),
            ip: Some(OFFICE.to_string()),
            device: None,
        }
    }

    struct Protected {
        codes: Arc<FakeLoginCodeRepository>,
        activity: Arc<FakeLoginActivityRepository>,
        usecase: RegisterLoginCodeUseCase,
    }

    fn protected(user: &DirectoryUser, sent: Vec<LoginCode>, device: &str) -> Protected {
        let activity = Arc::new(FakeLoginActivityRepository::default());
        let codes = FakeLoginCodeRepository::with(sent).protected_by(activity.clone());
        let codes = Arc::new(codes);
        let session = session_of(user.id).with_device(SecretHash::of(device));
        let sessions = Arc::new(FakeSessionRepository::with(vec![session]));
        Protected {
            usecase: usecase(&codes, vec![user.clone()])
                .protected_by(lockout_protection(&activity, &sessions)),
            codes,
            activity,
        }
    }

    #[tokio::test]
    async fn the_21st_request_from_an_address_in_24_hours_sends_nothing() {
        let setup = protected(&ana(), vec![], "browser");
        let ask = async |contact: &str, ip: &str| {
            let request = RegisterLoginCodeRequest {
                ip: Some(ip.to_string()),
                ..request(contact)
            };
            let response = setup.usecase.handle(&anonymous(), request).await;
            response.unwrap().data.is_some()
        };
        for number in 0..20 {
            assert!(!ask(&format!("pessoa{number}@example.com"), OFFICE).await);
        }

        assert!(!ask("ana@example.com", OFFICE).await);
        assert!(ask("ana@example.com", "198.51.100.4").await);
        assert_eq!(setup.codes.all().len(), 1);
        assert_eq!(setup.activity.code_requests().len(), 21);
    }

    #[tokio::test]
    async fn a_browser_that_signed_in_to_the_account_has_its_own_twenty_requests() {
        let known = random_secret().unwrap();
        let setup = protected(&ana(), vec![], known.as_str());
        for number in 0..20 {
            let contact = format!("pessoa{number}@example.com");
            let asked = setup.usecase.handle(&anonymous(), request(&contact)).await;
            assert!(asked.unwrap().data.is_none());
        }

        for (device, sent) in [
            (random_secret().unwrap().as_str(), false),
            (known.as_str(), true),
        ] {
            let request = RegisterLoginCodeRequest {
                device: Some(device.to_string()),
                ..request("ana@example.com")
            };
            let response = setup.usecase.handle(&anonymous(), request).await;

            assert_eq!(response.unwrap().data.is_some(), sent);
        }
    }

    #[tokio::test]
    async fn without_a_clients_address_no_request_is_counted_and_the_code_is_sent() {
        let setup = protected(&ana(), vec![], "browser");
        for number in 0..25 {
            let request = RegisterLoginCodeRequest {
                ip: Some("127.0.0.1".to_string()),
                ..request(&format!("pessoa{number}@example.com"))
            };
            setup.usecase.handle(&anonymous(), request).await.unwrap();
        }
        let from_inside = RegisterLoginCodeRequest {
            ip: None,
            ..request("ana@example.com")
        };

        let response = setup.usecase.handle(&anonymous(), from_inside).await;

        assert!(response.unwrap().data.is_some());
        assert!(setup.activity.code_requests().is_empty());
    }

    #[tokio::test]
    async fn with_the_protection_on_earlier_codes_and_wrong_tries_hold_no_login_code_back() {
        let user = ana();
        let sent = (1..=20)
            .map(|hours| sent_hours_ago(user.id, hours))
            .collect();
        let setup = protected(&user, sent, "browser");
        setup.codes.add_failed_tries(user.id, 20, Utc::now());

        let response = setup
            .usecase
            .handle(&anonymous(), request("ana@example.com"))
            .await;

        assert!(response.unwrap().data.is_some());
    }

    #[tokio::test]
    async fn sends_a_login_code_by_email_to_a_confirmed_user_who_typed_the_email() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let user = ana();

        let issued = usecase(&repository, vec![user.clone()])
            .handle(&anonymous(), request(" ANA@example.com "))
            .await
            .unwrap()
            .data
            .unwrap();

        let code = &issued.login_code;
        assert_eq!(code.user_id(), user.id);
        assert_eq!(code.purpose(), LoginCodePurpose::Login);
        assert_eq!(code.channel(), Channel::Email);
        assert_eq!(code.destination(), "ana@example.com");
        assert_eq!(
            code.expires_at() - code.created_at(),
            TimeDelta::minutes(10)
        );
        assert!(code_secret().matches(issued.code.as_str(), code.code_hash()));
        assert_eq!(repository.stored(code.id()).as_ref(), Some(code));
    }

    #[tokio::test]
    async fn sends_by_whatsapp_when_the_user_typed_the_phone() {
        let repository = Arc::new(FakeLoginCodeRepository::default());

        let issued = usecase(&repository, vec![ana()])
            .handle(&anonymous(), request("(14) 99999-9999"))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(issued.login_code.channel(), Channel::WhatsApp);
        assert_eq!(issued.login_code.destination(), "+5514999999999");
    }

    #[tokio::test]
    async fn ac4_a_user_without_email_gets_the_login_code_by_whatsapp() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let mut jose = directory_user("jose@example.com", "+5514999999999", true);
        jose.email = None;

        let issued = usecase(&repository, vec![jose.clone()])
            .handle(&anonymous(), request("(14) 99999-9999"))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(issued.login_code.user_id(), jose.id);
        assert_eq!(issued.login_code.purpose(), LoginCodePurpose::Login);
        assert_eq!(issued.login_code.channel(), Channel::WhatsApp);
        assert_eq!(issued.login_code.destination(), "+5514999999999");
    }

    #[tokio::test]
    async fn ac4_an_email_nobody_has_gets_the_same_answer_and_nothing_is_written() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let mut jose = directory_user("jose@example.com", "+5514999999999", true);
        jose.email = None;

        let response = usecase(&repository, vec![jose])
            .handle(&anonymous(), request("jose@example.com"))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.all().is_empty());
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn sends_a_sign_up_code_to_a_user_not_confirmed_yet() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let user = directory_user("bia@example.com", "+5514988888888", false);

        let issued = usecase(&repository, vec![user])
            .handle(&anonymous(), request("bia@example.com"))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(issued.login_code.purpose(), LoginCodePurpose::SignUp);
    }

    #[tokio::test]
    async fn publishes_login_code_requested_with_the_code() {
        let repository = Arc::new(FakeLoginCodeRepository::default());

        let issued = usecase(&repository, vec![ana()])
            .handle(&anonymous(), request("ana@example.com"))
            .await
            .unwrap()
            .data
            .unwrap();

        let events = repository.events();
        assert_eq!(events.len(), 1);
        assert!(events[0].sensitive);
        let event: LoginCodeRequested = events[0].decode().unwrap();
        assert_eq!(event.code, issued.code.as_str());
        assert_eq!(event.user_id, issued.login_code.user_id());
        assert_eq!(event.purpose, LoginCodePurpose::Login);
        assert_eq!(event.channel, Channel::Email);
        assert_eq!(event.destination, "ana@example.com");
        assert_eq!(event.expires_at, issued.login_code.expires_at());
    }

    #[tokio::test]
    async fn audits_without_the_code_and_with_the_destination_as_personal_data() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let user = ana();

        let issued = usecase(&repository, vec![user.clone()])
            .handle(&anonymous(), request("ana@example.com"))
            .await
            .unwrap()
            .data
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.action, "auth.login_code.register");
        assert_eq!(action.entity, "login_code");
        assert_eq!(action.entity_id, issued.login_code.id());
        assert_eq!(action.personal_fields, ["/destination"]);
        assert_eq!(action.subject_ids, [user.id]);
        let after = action.after.as_ref().unwrap().to_string();
        assert!(!after.contains(issued.code.as_str()));
        assert!(!after.contains(issued.login_code.code_hash()));
    }

    #[tokio::test]
    async fn an_unknown_contact_gets_the_same_answer_and_nothing_is_written() {
        let repository = Arc::new(FakeLoginCodeRepository::default());

        let response = usecase(&repository, vec![ana()])
            .handle(&anonymous(), request("ninguem@example.com"))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.all().is_empty());
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_an_invalid_contact() {
        let repository = Arc::new(FakeLoginCodeRepository::default());

        assert!(matches!(
            usecase(&repository, vec![ana()])
                .handle(&anonymous(), request("ana@"))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "contact",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn sends_nothing_a_second_time_within_a_minute_to_the_same_destination() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let usecase = usecase(&repository, vec![ana()]);
        usecase
            .handle(&anonymous(), request("ana@example.com"))
            .await
            .unwrap();

        let second = usecase
            .handle(&anonymous(), request("ana@example.com"))
            .await
            .unwrap();

        assert!(second.data.is_none());
        assert_eq!(repository.all().len(), 1);
        assert_eq!(repository.events().len(), 1);
    }

    #[tokio::test]
    async fn the_other_contact_of_the_same_user_has_its_own_limit() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let usecase = usecase(&repository, vec![ana()]);
        usecase
            .handle(&anonymous(), request("ana@example.com"))
            .await
            .unwrap();

        let by_phone = usecase
            .handle(&anonymous(), request("+5514999999999"))
            .await
            .unwrap();

        assert!(by_phone.data.is_some());
    }

    #[tokio::test]
    async fn with_the_sign_up_codes_at_their_limit_only_a_confirmed_user_gets_a_code() {
        let repository = Arc::new(FakeLoginCodeRepository::with(codes_sent_by_email(
            LoginCodePurpose::SignUp,
            100,
        )));
        let bia = directory_user("bia@example.com", "+5514988888888", false);
        let usecase = usecase(&repository, vec![ana(), bia]);

        let not_confirmed = usecase
            .handle(&anonymous(), request("bia@example.com"))
            .await
            .unwrap();
        let confirmed = usecase
            .handle(&anonymous(), request("ana@example.com"))
            .await
            .unwrap();

        assert!(not_confirmed.data.is_none());
        assert!(confirmed.data.is_some());
        assert_eq!(repository.all().len(), 101);
    }

    fn sent_minutes_ago(user_id: uuid::Uuid, minutes: i64) -> LoginCode {
        let code = LoginCode::new(
            user_id,
            LoginCodePurpose::Login,
            None,
            Channel::Email,
            "ana@example.com",
            "hash".to_string(),
        )
        .unwrap();
        let created_at = code.created_at() - TimeDelta::minutes(minutes);
        LoginCode::restore(crate::enterprise::entities::login_code::LoginCodeRecord {
            id: code.id(),
            user_id,
            purpose: code.purpose(),
            purge_request_id: None,
            channel: code.channel(),
            destination: code.destination().to_string(),
            code_hash: code.code_hash().to_string(),
            attempts: 0,
            expires_at: created_at + TimeDelta::minutes(10),
            used_at: None,
            created_at,
        })
        .unwrap()
    }

    #[tokio::test]
    async fn sends_nothing_above_five_codes_in_an_hour_to_the_same_destination() {
        let user = ana();
        let repository = Arc::new(FakeLoginCodeRepository::with(
            [5, 15, 25, 35, 45]
                .into_iter()
                .map(|minutes| sent_minutes_ago(user.id, minutes))
                .collect(),
        ));

        let response = usecase(&repository, vec![user])
            .handle(&anonymous(), request("ana@example.com"))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.all().len(), 5);
    }

    fn sent_seconds_ago(user_id: uuid::Uuid, destination: &str, seconds: i64) -> LoginCode {
        let code = LoginCode::new(
            user_id,
            LoginCodePurpose::Login,
            None,
            Channel::Email,
            destination,
            "hash".to_string(),
        )
        .unwrap();
        let created_at = code.created_at() - TimeDelta::seconds(seconds);
        LoginCode::restore(crate::enterprise::entities::login_code::LoginCodeRecord {
            id: code.id(),
            user_id,
            purpose: code.purpose(),
            purge_request_id: None,
            channel: code.channel(),
            destination: code.destination().to_string(),
            code_hash: code.code_hash().to_string(),
            attempts: 0,
            expires_at: created_at + TimeDelta::minutes(10),
            used_at: None,
            created_at,
        })
        .unwrap()
    }

    #[tokio::test]
    async fn the_minute_limit_holds_for_59_seconds_and_is_over_after_61() {
        let user = ana();

        for (seconds, sent) in [(59, false), (61, true)] {
            let repository = Arc::new(FakeLoginCodeRepository::with(vec![sent_seconds_ago(
                user.id,
                "ana@example.com",
                seconds,
            )]));

            let response = usecase(&repository, vec![user.clone()])
                .handle(&anonymous(), request("ana@example.com"))
                .await
                .unwrap();

            assert_eq!(response.data.is_some(), sent, "{seconds}s");
        }
    }

    #[tokio::test]
    async fn the_limit_is_per_destination_whoever_and_whatever_the_earlier_codes_were_for() {
        let user = ana();
        let repository = Arc::new(FakeLoginCodeRepository::with(vec![sent_seconds_ago(
            uuid::Uuid::now_v7(),
            "ana@example.com",
            10,
        )]));

        let same_destination = usecase(&repository, vec![user.clone()])
            .handle(&anonymous(), request("ana@example.com"))
            .await
            .unwrap();
        let other_destination = usecase(&repository, vec![user])
            .handle(&anonymous(), request("(14) 99999-9999"))
            .await
            .unwrap();

        assert!(same_destination.data.is_none());
        assert!(other_destination.data.is_some());
    }

    #[tokio::test]
    async fn a_limited_request_writes_no_action_and_no_event() {
        let user = ana();
        let repository = Arc::new(FakeLoginCodeRepository::with(vec![sent_seconds_ago(
            user.id,
            "ana@example.com",
            10,
        )]));

        usecase(&repository, vec![user])
            .handle(&anonymous(), request("ana@example.com"))
            .await
            .unwrap();

        assert!(repository.actions().is_empty());
        assert!(repository.events().is_empty());
        assert_eq!(repository.all().len(), 1);
    }

    #[tokio::test]
    async fn the_21st_code_for_a_user_in_24_hours_sends_nothing_whatever_the_destination() {
        let user = ana();
        let repository = Arc::new(FakeLoginCodeRepository::with(
            (1..=20)
                .map(|hours| sent_hours_ago(user.id, hours))
                .collect(),
        ));

        let response = usecase(&repository, vec![user])
            .handle(&anonymous(), request("ana@example.com"))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.all().len(), 20);
        assert!(repository.actions().is_empty());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn codes_of_every_purpose_and_destination_count_towards_the_user_limit() {
        let user = ana();
        let purposes = [
            LoginCodePurpose::SignUp,
            LoginCodePurpose::Login,
            LoginCodePurpose::ContactChange,
            LoginCodePurpose::CompanyPurge,
        ];
        let sent: Vec<LoginCode> = (1..=20)
            .map(|hours| {
                let base = sent_hours_ago(user.id, hours);
                let purpose = purposes[(hours % 4) as usize];
                LoginCode::restore(LoginCodeRecord {
                    id: base.id(),
                    user_id: base.user_id(),
                    purpose,
                    purge_request_id: (purpose == LoginCodePurpose::CompanyPurge)
                        .then(uuid::Uuid::now_v7),
                    channel: if hours % 2 == 0 {
                        Channel::Email
                    } else {
                        Channel::WhatsApp
                    },
                    destination: format!("destination-{hours}"),
                    code_hash: base.code_hash().to_string(),
                    attempts: 0,
                    expires_at: base.expires_at(),
                    used_at: None,
                    created_at: base.created_at(),
                })
                .unwrap()
            })
            .collect();
        let repository = Arc::new(FakeLoginCodeRepository::with(sent));

        let response = usecase(&repository, vec![user])
            .handle(&anonymous(), request("ana@example.com"))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.all().len(), 20);
    }

    #[tokio::test]
    async fn a_user_at_the_limit_gets_the_same_response_as_an_unknown_contact() {
        let user = ana();
        let repository = Arc::new(FakeLoginCodeRepository::with(
            (1..=20)
                .map(|hours| sent_hours_ago(user.id, hours))
                .collect(),
        ));
        let usecase = usecase(&repository, vec![user]);

        let capped = usecase
            .handle(&anonymous(), request("ana@example.com"))
            .await
            .unwrap();
        let unknown = usecase
            .handle(&anonymous(), request("ninguem@example.com"))
            .await
            .unwrap();

        assert!(capped.data.is_none());
        assert!(unknown.data.is_none());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn a_user_at_the_failed_try_cap_is_sent_no_code() {
        let user = ana();
        let repository = Arc::new(FakeLoginCodeRepository::default());
        repository.add_failed_tries(user.id, 20, Utc::now() - TimeDelta::hours(1));

        let response = usecase(&repository, vec![user])
            .handle(&anonymous(), request("ana@example.com"))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.all().is_empty());
        assert!(repository.actions().is_empty());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn the_user_limit_has_room_again_once_a_code_is_older_than_24_hours() {
        let user = ana();
        let mut sent: Vec<LoginCode> = (1..=19)
            .map(|hours| sent_hours_ago(user.id, hours))
            .collect();
        sent.push(sent_hours_ago(user.id, 25));
        let repository = Arc::new(FakeLoginCodeRepository::with(sent));

        let response = usecase(&repository, vec![user])
            .handle(&anonymous(), request("ana@example.com"))
            .await
            .unwrap();

        assert!(response.data.is_some());
    }

    #[tokio::test]
    async fn sends_again_once_the_hour_has_room() {
        let user = ana();
        let repository = Arc::new(FakeLoginCodeRepository::with(
            [5, 15, 25, 35, 65]
                .into_iter()
                .map(|minutes| sent_minutes_ago(user.id, minutes))
                .collect(),
        ));

        let response = usecase(&repository, vec![user])
            .handle(&anonymous(), request("ana@example.com"))
            .await
            .unwrap();

        assert!(response.data.is_some());
    }

    fn jose(confirmed: bool, email_proven: bool, channel: Channel) -> DirectoryUser {
        DirectoryUser {
            email_proven,
            confirmation_channel: Some(channel),
            ..directory_user("jose@exemplo.com", "+5514999999999", confirmed)
        }
    }

    #[tokio::test]
    async fn ac12_an_unproven_email_gets_the_answer_of_an_unknown_contact_and_nothing_is_sent() {
        let repository = Arc::new(FakeLoginCodeRepository::default());

        let response = usecase(&repository, vec![jose(true, false, Channel::WhatsApp)])
            .handle(&anonymous(), request("jose@exemplo.com"))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.all().is_empty());
        assert!(repository.actions().is_empty());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn ac12_the_phone_of_a_user_with_an_unproven_email_still_gets_a_login_code() {
        let repository = Arc::new(FakeLoginCodeRepository::default());

        let issued = usecase(&repository, vec![jose(true, false, Channel::WhatsApp)])
            .handle(&anonymous(), request("(14) 99999-9999"))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(issued.login_code.purpose(), LoginCodePurpose::Login);
        assert_eq!(issued.login_code.channel(), Channel::WhatsApp);
    }

    #[tokio::test]
    async fn ac19_an_unproven_phone_gets_the_answer_of_an_unknown_contact_and_nothing_is_sent() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let maria = DirectoryUser {
            phone_proven: false,
            ..jose(true, true, Channel::Email)
        };

        let response = usecase(&repository, vec![maria])
            .handle(&anonymous(), request("(14) 99999-9999"))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.all().is_empty());
        assert!(repository.actions().is_empty());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn ac19_the_email_of_a_user_with_an_unproven_phone_still_gets_a_login_code() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let maria = DirectoryUser {
            phone_proven: false,
            ..jose(true, true, Channel::Email)
        };

        let issued = usecase(&repository, vec![maria])
            .handle(&anonymous(), request("jose@exemplo.com"))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(issued.login_code.channel(), Channel::Email);
    }

    #[tokio::test]
    async fn ac14_a_proven_email_gets_a_login_code() {
        let repository = Arc::new(FakeLoginCodeRepository::default());

        let issued = usecase(&repository, vec![jose(true, true, Channel::WhatsApp)])
            .handle(&anonymous(), request("jose@exemplo.com"))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(issued.login_code.channel(), Channel::Email);
    }

    #[tokio::test]
    async fn ac16_m1_a_sign_up_chosen_by_whatsapp_gets_no_code_by_its_email() {
        let repository = Arc::new(FakeLoginCodeRepository::default());

        let response = usecase(&repository, vec![jose(false, false, Channel::WhatsApp)])
            .handle(&anonymous(), request("jose@exemplo.com"))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.all().is_empty());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn ac16_a_sign_up_chosen_by_whatsapp_gets_a_sign_up_code_by_its_phone() {
        let repository = Arc::new(FakeLoginCodeRepository::default());

        let issued = usecase(&repository, vec![jose(false, false, Channel::WhatsApp)])
            .handle(&anonymous(), request("(14) 99999-9999"))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(issued.login_code.purpose(), LoginCodePurpose::SignUp);
        assert_eq!(issued.login_code.channel(), Channel::WhatsApp);
    }

    #[tokio::test]
    async fn ac16_a_sign_up_chosen_by_email_gets_no_code_by_its_phone() {
        let repository = Arc::new(FakeLoginCodeRepository::default());

        let response = usecase(&repository, vec![jose(false, false, Channel::Email)])
            .handle(&anonymous(), request("(14) 99999-9999"))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.all().is_empty());
    }

    #[tokio::test]
    async fn ac16_a_sign_up_chosen_by_email_gets_a_sign_up_code_by_its_email() {
        let repository = Arc::new(FakeLoginCodeRepository::default());

        let issued = usecase(&repository, vec![jose(false, false, Channel::Email)])
            .handle(&anonymous(), request("jose@exemplo.com"))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(issued.login_code.purpose(), LoginCodePurpose::SignUp);
        assert_eq!(issued.login_code.channel(), Channel::Email);
    }

    #[tokio::test]
    async fn a_sign_up_from_before_the_channel_was_kept_gets_a_code_by_either_contact() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let legacy = DirectoryUser {
            confirmation_channel: None,
            ..jose(false, false, Channel::Email)
        };
        let usecase = usecase(&repository, vec![legacy]);

        for contact in ["jose@exemplo.com", "(14) 99999-9999"] {
            let response = usecase
                .handle(&anonymous(), request(contact))
                .await
                .unwrap();
            assert!(response.data.is_some(), "{contact}");
        }
    }

    async fn answered_after(
        repository: &Arc<FakeLoginCodeRepository>,
        directory: SlowDirectory,
        contact: &str,
    ) -> (Result<RegisterLoginCodeResponse, UseCaseError>, Duration) {
        let usecase =
            RegisterLoginCodeUseCase::new(repository.clone(), Arc::new(directory), code_secret());
        let started = Instant::now();
        let result = usecase.handle(&anonymous(), request(contact)).await;
        (result, started.elapsed())
    }

    fn directory(users: Vec<DirectoryUser>, delay: u64, fails: bool) -> SlowDirectory {
        SlowDirectory {
            users: FakeUserDirectory::with(users),
            delay: Duration::from_millis(delay),
            fails,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn every_answer_comes_at_the_floor() {
        let user = ana();
        let limited = Arc::new(FakeLoginCodeRepository::with(vec![sent_seconds_ago(
            user.id,
            "ana@example.com",
            10,
        )]));
        let capped = Arc::new(FakeLoginCodeRepository::default());
        capped.add_failed_tries(user.id, 20, Utc::now() - TimeDelta::hours(1));
        let empty = Arc::new(FakeLoginCodeRepository::default());
        let unproven = jose(true, false, Channel::WhatsApp);

        for (repository, user, contact, sent) in [
            (&empty, user.clone(), "ninguem@example.com", false),
            (&empty, unproven, "jose@exemplo.com", false),
            (&limited, user.clone(), "ana@example.com", false),
            (&capped, user.clone(), "ana@example.com", false),
            (&empty, user, "ana@example.com", true),
        ] {
            let (result, elapsed) =
                answered_after(repository, directory(vec![user], 0, false), contact).await;

            assert_eq!(result.unwrap().data.is_some(), sent, "{contact}");
            assert_eq!(elapsed, Duration::from_secs(1), "{contact}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_answer_slower_than_the_floor_waits_until_its_next_whole_multiple() {
        for (work, answered) in [(999, 1000), (1000, 1000), (1001, 2000), (2500, 3000)] {
            for contact in ["ana@example.com", "ninguem@example.com"] {
                let repository = Arc::new(FakeLoginCodeRepository::default());
                let (result, elapsed) =
                    answered_after(&repository, directory(vec![ana()], work, false), contact).await;

                assert!(result.is_ok());
                assert_eq!(
                    elapsed,
                    Duration::from_millis(answered),
                    "{contact} {work} ms"
                );
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_repository_error_waits_like_any_answer_and_stays_a_500() {
        use axum::response::IntoResponse;

        let repository = Arc::new(FakeLoginCodeRepository::default());
        let (result, elapsed) = answered_after(
            &repository,
            directory(vec![ana()], 0, true),
            "ana@example.com",
        )
        .await;

        assert_eq!(
            result.err().unwrap().into_response().status(),
            axum::http::StatusCode::INTERNAL_SERVER_ERROR
        );
        assert_eq!(elapsed, Duration::from_secs(1));
    }

    #[tokio::test(start_paused = true)]
    async fn an_invalid_contact_is_answered_at_once() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let (result, elapsed) =
            answered_after(&repository, directory(vec![ana()], 0, false), "ana@").await;

        assert!(result.is_err());
        assert_eq!(elapsed, Duration::ZERO);
    }
}
