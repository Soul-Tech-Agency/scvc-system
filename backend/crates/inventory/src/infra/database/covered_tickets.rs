use async_trait::async_trait;
use shared_kernel::RepositoryError;
use sqlx::PgConnection;
use uuid::Uuid;

/// #150 AC-10: weighing's tickets marked "Não lançar", read by inventory
/// through the composition root. The answer comes on the connection that holds
/// the lock of the exit, so it sees every mark committed before the lock and a
/// reversal never waits for a second connection of the pool.
#[async_trait]
pub trait CoveredTickets: Send + Sync {
    /// The id and the code of a ticket the manual exit covers, if any.
    async fn covered_by(
        &self,
        conn: &mut PgConnection,
        company_id: Uuid,
        exit_id: Uuid,
    ) -> Result<Option<(Uuid, String)>, RepositoryError>;
}

#[cfg(test)]
pub mod fakes {
    use super::*;

    #[derive(Default)]
    pub struct FakeCoveredTickets {
        /// The exit, then the ticket it covers.
        pub covered: Option<(Uuid, (Uuid, String))>,
    }

    #[async_trait]
    impl CoveredTickets for FakeCoveredTickets {
        async fn covered_by(
            &self,
            _: &mut PgConnection,
            _: Uuid,
            exit_id: Uuid,
        ) -> Result<Option<(Uuid, String)>, RepositoryError> {
            Ok(self
                .covered
                .as_ref()
                .filter(|(covering, _)| *covering == exit_id)
                .map(|(_, ticket)| ticket.clone()))
        }
    }
}
