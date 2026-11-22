mod contact_verified;
mod user_confirmed;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;

use crate::application::usecases::user::confirm::ConfirmUserUseCase;
use crate::application::usecases::user::verify_contact::VerifyContactUseCase;
use crate::infra::database::PgUserRepository;

pub(crate) fn subscribers(pool: PgPool) -> Vec<Arc<dyn EventSubscriber>> {
    let users = Arc::new(PgUserRepository::new(pool, Arc::new([])));
    vec![
        Arc::new(user_confirmed::UserConfirmedSubscriber::new(
            ConfirmUserUseCase::new(users.clone()),
        )),
        Arc::new(contact_verified::ContactVerifiedSubscriber::new(
            VerifyContactUseCase::new(users),
        )),
    ]
}
