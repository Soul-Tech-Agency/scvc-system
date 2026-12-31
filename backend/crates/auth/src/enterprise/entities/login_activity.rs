use std::net::IpAddr;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use shared_kernel::client_key;
use uuid::Uuid;

use crate::enterprise::value_objects::contact::Contact;
use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;
use crate::enterprise::value_objects::secret::SecretHash;

/// How long a try counts, and how long a source stays locked after the try that locked it.
pub const TRY_WINDOW: TimeDelta = TimeDelta::hours(1);
pub const MAX_DELAY: Duration = Duration::from_secs(30);
pub const CODE_REQUEST_WINDOW: TimeDelta = TimeDelta::hours(24);
/// How many times a source asks for a code in `CODE_REQUEST_WINDOW`.
pub const SOURCE_CODE_REQUESTS: i64 = 20;
const SOURCE_TRIES: usize = 30;
const FREE_ACCOUNT_TRIES: i64 = 5;
const FREE_SOURCE_TRIES: i64 = 10;

/// Who sends a try (ADR 0014, Amendment 1, A4): the browser, when it has already signed in to the
/// account being tried, otherwise the internet address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Browser(SecretHash),
    Address(IpAddr),
}

impl Source {
    /// `None` for an address that isn't a client's: behind the proxy it is the proxy's own, and
    /// counting on it would lock everyone out.
    pub fn address(ip: IpAddr) -> Option<Self> {
        let inside = match ip.to_canonical() {
            IpAddr::V4(ip) => {
                ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_unspecified()
            }
            IpAddr::V6(ip) => {
                ip.is_loopback()
                    || ip.is_unique_local()
                    || ip.is_unicast_link_local()
                    || ip.is_unspecified()
            }
        };
        (!inside).then(|| Self::Address(client_key(ip)))
    }

    fn key(&self, secret: &CodeSecret) -> String {
        match self {
            Self::Browser(browser) => secret.key("browser", browser.as_str()),
            Self::Address(ip) => secret.key("address", &ip.to_string()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityKind {
    LoginTry,
    ConfirmationTry,
}

impl ActivityKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LoginTry => "login_try",
            Self::ConfirmationTry => "confirmation_try",
        }
    }
}

/// A request to confirm a code, right or wrong. It keeps keyed hashes, never the contact, the
/// browser, or the address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginActivity {
    id: Uuid,
    kind: ActivityKind,
    account_key: String,
    source_key: Option<String>,
    user_id: Option<Uuid>,
    known_browser: bool,
    occurred_at: DateTime<Utc>,
}

impl LoginActivity {
    /// The account is the contact typed, whether it has an account or not. A browser that already
    /// signed in to it counts only its own tries there.
    pub fn login_try(
        secret: &CodeSecret,
        contact: &Contact,
        user_id: Option<Uuid>,
        source: Option<&Source>,
        now: DateTime<Utc>,
    ) -> Self {
        let contact = contact.as_str();
        let account_key = match source {
            Some(Source::Browser(browser)) => secret.key(
                "account-browser",
                &format!("{contact}\n{}", browser.as_str()),
            ),
            _ => secret.key("account", contact),
        };
        Self::new(
            ActivityKind::LoginTry,
            account_key,
            source.map(|source| source.key(secret)),
            user_id,
            matches!(source, Some(Source::Browser(_))),
            now,
        )
    }

    pub fn confirmation_try(
        secret: &CodeSecret,
        user_id: Uuid,
        source: Option<&Source>,
        now: DateTime<Utc>,
    ) -> Self {
        Self::new(
            ActivityKind::ConfirmationTry,
            secret.key("confirmation", &user_id.to_string()),
            source.map(|source| source.key(secret)),
            Some(user_id),
            matches!(source, Some(Source::Browser(_))),
            now,
        )
    }

    fn new(
        kind: ActivityKind,
        account_key: String,
        source_key: Option<String>,
        user_id: Option<Uuid>,
        known_browser: bool,
        occurred_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            kind,
            account_key,
            source_key,
            user_id,
            known_browser,
            occurred_at,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn kind(&self) -> ActivityKind {
        self.kind
    }

    pub fn account_key(&self) -> &str {
        &self.account_key
    }

    pub fn source_key(&self) -> Option<&str> {
        self.source_key.as_deref()
    }

    pub fn user_id(&self) -> Option<Uuid> {
        self.user_id
    }

    pub fn occurred_at(&self) -> DateTime<Utc> {
        self.occurred_at
    }

    /// Whether its right code also forgets the earlier tries of this account key: the login of a
    /// browser that already signed in to the account starts its count again.
    pub fn clears_account(&self) -> bool {
        self.kind == ActivityKind::LoginTry && self.known_browser
    }
}

/// A request for a code, sent or not. It keeps who asked, never for which contact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeRequest {
    id: Uuid,
    source_key: String,
    occurred_at: DateTime<Utc>,
}

impl CodeRequest {
    pub fn new(secret: &CodeSecret, source: &Source, now: DateTime<Utc>) -> Self {
        Self {
            id: Uuid::now_v7(),
            source_key: source.key(secret),
            occurred_at: now,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn source_key(&self) -> &str {
        &self.source_key
    }

    pub fn occurred_at(&self) -> DateTime<Utc> {
        self.occurred_at
    }
}

/// Whether a source is locked: one of its tries of the last hour was the 30th or later within the
/// hour before it. `tries` come oldest first.
pub fn is_locked(tries: &[DateTime<Utc>], now: DateTime<Utc>) -> bool {
    tries.windows(SOURCE_TRIES).any(|run| match run {
        [first, .., last] => *last - *first < TRY_WINDOW && now - *last < TRY_WINDOW,
        _ => false,
    })
}

/// What a try finds once it is recorded and counted, itself included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tried {
    /// Its source is locked: the code is not compared.
    Locked,
    /// The code is compared, and a refusal is answered this long after the request arrived.
    Counted { delay: Duration },
}

impl Tried {
    pub fn of(account_tries: i64, source_tries: i64) -> Self {
        if source_tries > SOURCE_TRIES as i64 {
            return Self::Locked;
        }
        Self::Counted {
            delay: delay(account_tries, FREE_ACCOUNT_TRIES)
                .max(delay(source_tries, FREE_SOURCE_TRIES)),
        }
    }
}

fn delay(tries: i64, free: i64) -> Duration {
    match tries - free {
        ..=0 => Duration::ZERO,
        late @ 1..=4 => Duration::from_secs(1u64 << late),
        _ => MAX_DELAY,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret() -> CodeSecret {
        CodeSecret::new(&[7; 32]).unwrap()
    }

    fn from(ip: &str) -> Option<Source> {
        Source::address(ip.parse().unwrap())
    }

    fn browser(value: &str) -> Source {
        Source::Browser(SecretHash::of(value))
    }

    fn login(contact: &str, source: Option<&Source>) -> LoginActivity {
        LoginActivity::login_try(
            &secret(),
            &Contact::parse(contact).unwrap(),
            None,
            source,
            shared_kernel::now(),
        )
    }

    fn counted(seconds: u64) -> Tried {
        Tried::Counted {
            delay: Duration::from_secs(seconds),
        }
    }

    #[test]
    fn five_tries_on_an_account_are_free_and_the_next_ones_wait_up_to_30_seconds() {
        for (tries, seconds) in [
            (1, 0),
            (5, 0),
            (6, 2),
            (7, 4),
            (8, 8),
            (9, 16),
            (10, 30),
            (50, 30),
        ] {
            assert_eq!(Tried::of(tries, 0), counted(seconds), "try {tries}");
        }
    }

    #[test]
    fn ten_tries_of_a_source_are_free_and_the_longer_wait_is_used() {
        for (account, source, seconds) in [
            (1, 10, 0),
            (1, 11, 2),
            (1, 14, 16),
            (1, 15, 30),
            (7, 11, 4),
            (6, 13, 8),
        ] {
            assert_eq!(
                Tried::of(account, source),
                counted(seconds),
                "{account} on the account, {source} of the source"
            );
        }
    }

    #[test]
    fn the_thirtieth_try_of_a_source_is_compared_and_one_that_counts_more_is_not() {
        assert_eq!(Tried::of(1, 30), counted(30));
        assert_eq!(Tried::of(1, 31), Tried::Locked);
    }

    #[test]
    fn a_source_stays_locked_for_one_hour_after_its_thirtieth_try() {
        let start = shared_kernel::now();
        let tries: Vec<DateTime<Utc>> = (0..30)
            .map(|minute| start + TimeDelta::minutes(minute))
            .collect();
        let last = start + TimeDelta::minutes(29);

        assert!(is_locked(&tries, last));
        assert!(is_locked(&tries, last + TimeDelta::minutes(59)));
        assert!(!is_locked(&tries, last + TimeDelta::minutes(61)));
        assert!(!is_locked(&tries[1..], last));
    }

    #[test]
    fn thirty_tries_spread_over_more_than_an_hour_lock_nothing() {
        let start = shared_kernel::now();
        let tries: Vec<DateTime<Utc>> = (0..40)
            .map(|index| start + TimeDelta::minutes(3 * index))
            .collect();

        assert!(!is_locked(&tries, start + TimeDelta::minutes(117)));
    }

    #[test]
    fn one_contact_typed_in_two_ways_is_one_account() {
        for (one, other) in [
            ("(14) 99999-9999", "+55 14 99999-9999"),
            ("Ana@Example.com", " ana@example.com "),
        ] {
            assert_eq!(
                login(one, None).account_key(),
                login(other, None).account_key()
            );
        }
        assert_ne!(
            login("ana@example.com", None).account_key(),
            login("bia@example.com", None).account_key()
        );
    }

    #[test]
    fn a_browser_that_signed_in_counts_alone_on_each_account_and_as_one_source() {
        let office = from("203.0.113.7");
        let known = browser("known");

        let ana = login("ana@example.com", Some(&known));
        let bia = login("bia@example.com", Some(&known));

        assert_ne!(
            ana.account_key(),
            login("ana@example.com", None).account_key()
        );
        assert_ne!(
            ana.account_key(),
            login("ana@example.com", Some(&browser("another"))).account_key()
        );
        assert_ne!(ana.account_key(), bia.account_key());
        assert_eq!(ana.source_key(), bia.source_key());
        assert_ne!(
            ana.source_key(),
            login("ana@example.com", office.as_ref()).source_key()
        );
    }

    #[test]
    fn the_addresses_of_one_ipv6_network_are_one_source() {
        let key = |ip: &str| {
            login("ana@example.com", from(ip).as_ref())
                .source_key()
                .map(str::to_string)
        };

        assert!(key("2001:db8:aa:bb::1").is_some());
        assert_eq!(key("2001:db8:aa:bb::1"), key("2001:db8:aa:bb:9:8:7:6"));
        assert_ne!(key("2001:db8:aa:bb::1"), key("2001:db8:aa:bc::1"));
        assert_eq!(key("203.0.113.7"), key("::ffff:203.0.113.7"));
        assert_ne!(key("203.0.113.7"), key("203.0.113.8"));
    }

    #[test]
    fn an_address_that_is_not_a_clients_is_no_source() {
        for ip in [
            "127.0.0.1",
            "::1",
            "::ffff:127.0.0.1",
            "10.0.1.2",
            "172.16.0.9",
            "192.168.0.10",
            "::ffff:10.0.1.2",
            "169.254.10.1",
            "fe80::1",
            "fd00::1",
            "0.0.0.0",
            "::",
        ] {
            assert_eq!(from(ip), None, "{ip}");
        }
        assert_eq!(login("ana@example.com", None).source_key(), None);
    }

    #[test]
    fn a_request_for_a_code_has_the_source_of_the_tries_sent_from_the_same_place() {
        let office = from("203.0.113.7").unwrap();
        let known = browser("known");

        for source in [office, known] {
            let request = CodeRequest::new(&secret(), &source, shared_kernel::now());
            let tried = login("ana@example.com", Some(&source));

            assert_eq!(Some(request.source_key()), tried.source_key());
        }
    }

    #[test]
    fn a_confirmation_counts_by_the_user_wherever_it_comes_from() {
        let (ana, bia) = (Uuid::now_v7(), Uuid::now_v7());
        let confirmation = |user_id: Uuid, source: Option<Source>| {
            LoginActivity::confirmation_try(
                &secret(),
                user_id,
                source.as_ref(),
                shared_kernel::now(),
            )
        };

        let at_home = confirmation(ana, Some(browser("known")));
        let outside = confirmation(ana, from("203.0.113.7"));

        assert_eq!(at_home.account_key(), outside.account_key());
        assert_ne!(at_home.account_key(), confirmation(bia, None).account_key());
        assert_eq!(at_home.user_id(), Some(ana));
        assert!(!at_home.clears_account());
    }

    #[test]
    fn only_the_login_of_a_known_browser_clears_the_account() {
        assert!(login("ana@example.com", Some(&browser("known"))).clears_account());
        assert!(!login("ana@example.com", from("203.0.113.7").as_ref()).clears_account());
        assert!(!login("ana@example.com", None).clears_account());
    }

    #[test]
    fn the_keys_are_hashes_that_change_with_the_secret() {
        let source = from("203.0.113.7");
        let activity = login("ana@example.com", source.as_ref());
        let other_secret = LoginActivity::login_try(
            &CodeSecret::new(&[8; 32]).unwrap(),
            &Contact::parse("ana@example.com").unwrap(),
            None,
            source.as_ref(),
            shared_kernel::now(),
        );

        for key in [activity.account_key(), activity.source_key().unwrap()] {
            assert!(SecretHash::restore(key).is_ok(), "{key}");
        }
        assert_ne!(activity.account_key(), other_secret.account_key());
        assert_ne!(activity.source_key(), other_secret.source_key());
    }
}
