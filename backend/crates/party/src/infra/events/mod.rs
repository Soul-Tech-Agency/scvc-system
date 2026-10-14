mod user_confirmed;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;

use crate::application::usecases::user::confirm::ConfirmUserUseCase;
use crate::infra::database::user_repository::PgUserRepository;
use user_confirmed::UserConfirmedSubscriber;

pub fn subscribers(pool: PgPool) -> Vec<Arc<dyn EventSubscriber>> {
    let users = Arc::new(PgUserRepository::new(pool));
    vec![Arc::new(UserConfirmedSubscriber::new(
        ConfirmUserUseCase::new(users),
    ))]
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;

    #[tokio::test]
    async fn registers_one_subscriber_per_event_party_consumes_in_this_release() {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();

        let registered: Vec<(&str, &str)> = subscribers(pool)
            .iter()
            .map(|subscriber| (subscriber.name(), subscriber.event_type()))
            .collect();

        assert_eq!(registered, [("party.UserConfirmed", "UserConfirmed")]);
    }

    #[tokio::test]
    async fn every_subscriber_is_named_after_the_module_and_its_event() {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();

        for subscriber in subscribers(pool) {
            assert_eq!(
                subscriber.name(),
                format!("party.{}", subscriber.event_type())
            );
        }
    }
}
