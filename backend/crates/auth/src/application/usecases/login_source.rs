use std::net::IpAddr;

use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::application::repositories::traits::session_repository::SessionRepository;
use crate::enterprise::entities::login_activity::Source;
use crate::enterprise::value_objects::secret::SecretHash;

/// Who sends a try on the account of `user_id`, which is empty when the contact has no account.
pub async fn source_of(
    sessions: &dyn SessionRepository,
    user_id: Option<Uuid>,
    browser: Option<SecretHash>,
    ip: Option<IpAddr>,
) -> Result<Option<Source>, RepositoryError> {
    if let (Some(user_id), Some(browser)) = (user_id, browser)
        && sessions.knows_device(user_id, &browser).await?
    {
        return Ok(Some(Source::Browser(browser)));
    }

    let source = ip.and_then(Source::address);
    if source.is_none() && !ip.is_some_and(|ip| ip.to_canonical().is_loopback()) {
        tracing::warn!(
            "no client address on this request, so the login limits per address don't apply: check TRUSTED_PROXY_HOPS"
        );
    }
    Ok(source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::application::usecases::session::list::tests::session_of;

    #[tokio::test]
    async fn a_browser_is_the_source_only_on_an_account_it_signed_in_to() {
        let (ana, bruno) = (Uuid::now_v7(), Uuid::now_v7());
        let browser = SecretHash::of("browser");
        let sessions = FakeSessionRepository::with(vec![
            session_of(ana).with_device(browser.clone()),
            session_of(bruno),
        ]);
        let ip: IpAddr = "203.0.113.7".parse().unwrap();

        for (user_id, brought, expected) in [
            (
                Some(ana),
                Some(browser.clone()),
                Source::Browser(browser.clone()),
            ),
            (Some(ana), None, Source::Address(ip)),
            (
                Some(ana),
                Some(SecretHash::of("made up")),
                Source::Address(ip),
            ),
            (Some(bruno), Some(browser.clone()), Source::Address(ip)),
            (None, Some(browser.clone()), Source::Address(ip)),
        ] {
            let source = source_of(&sessions, user_id, brought, Some(ip)).await;

            assert_eq!(source.unwrap(), Some(expected));
        }
    }

    #[tokio::test]
    async fn without_a_clients_address_only_a_known_browser_is_a_source() {
        let ana = Uuid::now_v7();
        let browser = SecretHash::of("browser");
        let sessions =
            FakeSessionRepository::with(vec![session_of(ana).with_device(browser.clone())]);

        let not_clients: [Option<IpAddr>; 3] = [
            None,
            Some("127.0.0.1".parse().unwrap()),
            Some("10.0.1.2".parse().unwrap()),
        ];

        for ip in not_clients {
            let unknown = source_of(&sessions, Some(ana), None, ip).await.unwrap();
            let known = source_of(&sessions, Some(ana), Some(browser.clone()), ip)
                .await
                .unwrap();

            assert_eq!(unknown, None, "{ip:?}");
            assert_eq!(known, Some(Source::Browser(browser.clone())), "{ip:?}");
        }
    }
}
