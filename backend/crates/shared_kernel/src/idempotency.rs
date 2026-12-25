use std::future::Future;

use uuid::Uuid;

use crate::actor::{Actor, CallerKind};
use crate::error::{DomainError, RepositoryError, UseCaseError};
#[cfg(feature = "postgres")]
pub use crate::postgres::idempotency::{claim, find, sweep};

/// The `RepositoryError::Conflict` of a `claim` whose key is already saved.
pub const CLAIMED: &str = "idempotency_key_claimed";

/// The `Idempotency-Key` of a request and the SHA-256 of what it asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestKey {
    pub key: Uuid,
    pub request_hash: String,
}

/// A `RequestKey` within its company and caller: two callers never share a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    pub company_id: Uuid,
    pub caller_kind: &'static str,
    pub caller_id: Uuid,
    pub key: Uuid,
    pub request_hash: String,
}

impl Attempt {
    pub fn new(actor: &Actor, request: RequestKey) -> Result<Self, UseCaseError> {
        let (caller_kind, caller_id) = match *actor.caller().kind() {
            CallerKind::User(id) => ("user", id),
            CallerKind::Integration(id) => ("integration", id),
            CallerKind::Anonymous => return Err(UseCaseError::Unauthenticated),
            CallerKind::System => return Err(UseCaseError::Forbidden("user")),
        };
        Ok(Self {
            company_id: actor.company_id(),
            caller_kind,
            caller_id,
            key: request.key,
            request_hash: request.request_hash,
        })
    }

    fn replay<T>(&self, stored: Stored) -> Result<Outcome<T>, UseCaseError> {
        if stored.request_hash == self.request_hash {
            Ok(Outcome::Replayed(stored.record_id))
        } else {
            Err(key_reused())
        }
    }
}

/// The answer of a key whose record can't be shown for this request: another body was sent, or
/// the record was corrected since and the caller can't read it.
pub fn key_reused() -> UseCaseError {
    DomainError::Rule {
        code: "idempotency_key_reused",
        message: "O registro anterior já foi salvo. \
                  Confira na lista antes de registrar outro."
            .to_string(),
    }
    .into()
}

/// The answer of a key whose record was removed since.
pub fn record_removed() -> UseCaseError {
    DomainError::Rule {
        code: "idempotency_record_removed",
        message: "Este registro já tinha sido salvo e depois foi removido. \
                  Para registrar outra vez, toque em Registrar outro."
            .to_string(),
    }
    .into()
}

/// What a key already saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub request_hash: String,
    pub record_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome<T> {
    Saved(T),
    Replayed(Uuid),
}

/// Runs `write` once per attempt. Call it only after every permission check: a replay
/// answers without running `write`. `write` must `claim` the attempt in its transaction.
pub async fn once<'a, T, Found>(
    attempt: Option<&'a Attempt>,
    find: impl Fn(&'a Attempt) -> Found,
    write: impl Future<Output = Result<T, UseCaseError>>,
) -> Result<Outcome<T>, UseCaseError>
where
    Found: Future<Output = Result<Option<Stored>, RepositoryError>>,
{
    let Some(attempt) = attempt else {
        return write.await.map(Outcome::Saved);
    };
    if let Some(stored) = find(attempt).await? {
        return attempt.replay(stored);
    }
    match write.await {
        Ok(saved) => Ok(Outcome::Saved(saved)),
        Err(error) => match find(attempt).await {
            Ok(Some(stored)) => attempt.replay(stored),
            Ok(None) | Err(_) => Err(error),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::{BTreeSet, VecDeque};

    use super::*;

    type Lookup = Result<Option<Stored>, RepositoryError>;

    fn attempt() -> Attempt {
        let actor = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), false, BTreeSet::new());
        Attempt::new(
            &actor,
            RequestKey {
                key: Uuid::now_v7(),
                request_hash: "same".to_string(),
            },
        )
        .unwrap()
    }

    fn stored(request_hash: &str, record_id: Uuid) -> Lookup {
        Ok(Some(Stored {
            request_hash: request_hash.to_string(),
            record_id,
        }))
    }

    fn unavailable() -> Lookup {
        Err(RepositoryError::Unexpected("lookup failed".into()))
    }

    async fn run(
        lookups: impl IntoIterator<Item = Lookup>,
        written: Result<Uuid, UseCaseError>,
    ) -> (Result<Outcome<Uuid>, UseCaseError>, bool) {
        let lookups = RefCell::new(VecDeque::from_iter(lookups));
        let wrote = Cell::new(false);
        let attempt = attempt();
        let result = once(
            Some(&attempt),
            |_| std::future::ready(lookups.borrow_mut().pop_front().unwrap()),
            async {
                wrote.set(true);
                written
            },
        )
        .await;
        assert!(lookups.borrow().is_empty());
        (result, wrote.get())
    }

    fn refused() -> Result<Uuid, UseCaseError> {
        Err(UseCaseError::NotFound("record"))
    }

    fn is_reused(result: &Result<Outcome<Uuid>, UseCaseError>) -> bool {
        matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule { code: "idempotency_key_reused", message }))
                if message == "O registro anterior já foi salvo. Confira na lista antes de registrar outro."
        )
    }

    #[tokio::test]
    async fn without_a_key_it_writes_and_looks_nothing_up() {
        let id = Uuid::now_v7();

        let result = once(None, |_| std::future::ready(unavailable()), async {
            Ok(id)
        })
        .await;

        assert_eq!(result.unwrap(), Outcome::Saved(id));
    }

    #[tokio::test]
    async fn a_new_key_writes() {
        let id = Uuid::now_v7();

        let (result, wrote) = run([Ok(None)], Ok(id)).await;

        assert_eq!(result.unwrap(), Outcome::Saved(id));
        assert!(wrote);
    }

    #[tokio::test]
    async fn a_saved_key_replays_its_record_without_writing() {
        let id = Uuid::now_v7();

        let (result, wrote) = run([stored("same", id)], refused()).await;

        assert_eq!(result.unwrap(), Outcome::Replayed(id));
        assert!(!wrote);
    }

    #[tokio::test]
    async fn a_saved_key_with_another_body_is_refused_without_writing() {
        let (result, wrote) = run([stored("other", Uuid::now_v7())], refused()).await;

        assert!(is_reused(&result));
        assert!(!wrote);
    }

    #[tokio::test]
    async fn a_failed_first_lookup_writes_nothing() {
        let (result, wrote) = run([unavailable()], Ok(Uuid::now_v7())).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Unexpected(_)))
        ));
        assert!(!wrote);
    }

    #[tokio::test]
    async fn any_error_replays_what_the_key_saved_meanwhile() {
        let id = Uuid::now_v7();

        let (result, _) = run([Ok(None), stored("same", id)], refused()).await;

        assert_eq!(result.unwrap(), Outcome::Replayed(id));
    }

    #[tokio::test]
    async fn a_lost_claim_to_another_body_is_a_reused_key_and_never_the_conflict() {
        let claimed = Err(RepositoryError::Conflict(CLAIMED.to_string()).into());

        let (result, _) = run([Ok(None), stored("other", Uuid::now_v7())], claimed).await;

        assert!(is_reused(&result));
    }

    #[tokio::test]
    async fn an_error_with_nothing_saved_is_returned_as_it_is() {
        let (result, _) = run([Ok(None), Ok(None)], refused()).await;

        assert!(matches!(result, Err(UseCaseError::NotFound("record"))));
    }

    #[tokio::test]
    async fn a_failed_second_lookup_returns_the_original_error() {
        let (result, _) = run([Ok(None), unavailable()], refused()).await;

        assert!(matches!(result, Err(UseCaseError::NotFound("record"))));
    }

    #[test]
    fn the_system_has_no_attempts() {
        let actor = Actor::system(None, Uuid::now_v7());
        let request = RequestKey {
            key: Uuid::now_v7(),
            request_hash: String::new(),
        };

        assert!(matches!(
            Attempt::new(&actor, request),
            Err(UseCaseError::Forbidden("user"))
        ));
    }
}
