use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::payment_account_repository::PaymentAccountRepository;
use crate::enterprise::entities::partner_payment_account::{
    PartnerPaymentAccount, PartnerPaymentAccountRecord,
};
use crate::enterprise::value_objects::payment_account::bank_account::{
    BankAccount, BankAccountKind,
};
use crate::enterprise::value_objects::payment_account::holder::AccountHolder;
use crate::enterprise::value_objects::payment_account::method::{PaymentDetails, PaymentMethod};
use crate::enterprise::value_objects::payment_account::pix_key::{PixKey, PixKeyType};

const TABLE: &str = "party.partner_payment_accounts";

macro_rules! select_accounts {
    () => {
        "SELECT id, company_id, partner_id, method, pix_key_type, pix_key, bank_code, branch,
                number, account_kind, holder_name, holder_document, notes, is_primary,
                created_at, deleted_at
         FROM party.partner_payment_accounts"
    };
}

#[derive(sqlx::FromRow)]
pub(super) struct AccountRow {
    id: Uuid,
    company_id: Uuid,
    partner_id: Uuid,
    method: String,
    pix_key_type: Option<String>,
    pix_key: Option<String>,
    bank_code: Option<String>,
    branch: Option<String>,
    number: Option<String>,
    account_kind: Option<String>,
    holder_name: Option<String>,
    holder_document: Option<String>,
    notes: Option<String>,
    is_primary: bool,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl AccountRow {
    pub(super) fn into_account(self) -> Result<PartnerPaymentAccount, RepositoryError> {
        let text = |value: &Option<String>| value.as_deref().unwrap_or_default().to_string();
        let details = match self.method.parse::<PaymentMethod>().map_err(corrupt)? {
            PaymentMethod::Pix => PaymentDetails::Pix(
                PixKey::new(
                    text(&self.pix_key_type)
                        .parse::<PixKeyType>()
                        .map_err(corrupt)?,
                    &text(&self.pix_key),
                )
                .map_err(corrupt)?,
            ),
            PaymentMethod::BankAccount => PaymentDetails::BankAccount(
                BankAccount::new(
                    &text(&self.bank_code),
                    &text(&self.branch),
                    &text(&self.number),
                    text(&self.account_kind)
                        .parse::<BankAccountKind>()
                        .map_err(corrupt)?,
                )
                .map_err(corrupt)?,
            ),
            PaymentMethod::Boleto => PaymentDetails::Boleto,
            PaymentMethod::Check => PaymentDetails::Check,
            PaymentMethod::Cash => PaymentDetails::Cash,
        };
        let holder = match (&self.holder_name, &self.holder_document) {
            (None, None) => None,
            _ => Some(
                AccountHolder::new(&text(&self.holder_name), &text(&self.holder_document))
                    .map_err(corrupt)?,
            ),
        };

        PartnerPaymentAccount::restore(PartnerPaymentAccountRecord {
            id: self.id,
            company_id: self.company_id,
            partner_id: self.partner_id,
            details,
            holder,
            notes: self.notes,
            primary: self.is_primary,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

struct Columns<'a> {
    pix_key_type: Option<&'static str>,
    pix_key: Option<&'a str>,
    bank_code: Option<&'a str>,
    branch: Option<&'a str>,
    number: Option<&'a str>,
    account_kind: Option<&'static str>,
    holder_name: Option<&'a str>,
    holder_document: Option<&'a str>,
}

impl<'a> Columns<'a> {
    fn of(account: &'a PartnerPaymentAccount) -> Self {
        let pix = account.details().pix_key();
        let bank = account.details().bank_account();
        Self {
            pix_key_type: pix.map(|key| key.key_type().as_str()),
            pix_key: pix.map(PixKey::as_str),
            bank_code: bank.map(BankAccount::bank_code),
            branch: bank.map(BankAccount::branch),
            number: bank.map(BankAccount::number),
            account_kind: bank.map(|bank| bank.kind().as_str()),
            holder_name: account.holder().map(AccountHolder::name),
            holder_document: account.holder().map(|holder| holder.document().as_str()),
        }
    }
}

fn conflict() -> RepositoryError {
    RepositoryError::Conflict(TABLE.to_string())
}

async fn insert(
    conn: &mut PgConnection,
    account: &PartnerPaymentAccount,
) -> Result<(), RepositoryError> {
    let columns = Columns::of(account);
    sqlx::query(
        "INSERT INTO party.partner_payment_accounts
           (id, company_id, partner_id, method, pix_key_type, pix_key, bank_code, branch, number,
            account_kind, holder_name, holder_document, notes, is_primary, created_at, deleted_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
    )
    .bind(account.id())
    .bind(account.company_id())
    .bind(account.partner_id())
    .bind(account.method().as_str())
    .bind(columns.pix_key_type)
    .bind(columns.pix_key)
    .bind(columns.bank_code)
    .bind(columns.branch)
    .bind(columns.number)
    .bind(columns.account_kind)
    .bind(columns.holder_name)
    .bind(columns.holder_document)
    .bind(account.notes())
    .bind(account.is_primary())
    .bind(account.created_at())
    .bind(account.deleted_at())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn update(
    conn: &mut PgConnection,
    account: &PartnerPaymentAccount,
) -> Result<(), RepositoryError> {
    let columns = Columns::of(account);
    let updated = sqlx::query(
        "UPDATE party.partner_payment_accounts SET
           pix_key_type = $5, pix_key = $6, bank_code = $7, branch = $8, number = $9,
           account_kind = $10, holder_name = $11, holder_document = $12, notes = $13,
           is_primary = $14, deleted_at = $15
         WHERE id = $1 AND company_id = $2 AND partner_id = $3 AND method = $4
           AND deleted_at IS NULL",
    )
    .bind(account.id())
    .bind(account.company_id())
    .bind(account.partner_id())
    .bind(account.method().as_str())
    .bind(columns.pix_key_type)
    .bind(columns.pix_key)
    .bind(columns.bank_code)
    .bind(columns.branch)
    .bind(columns.number)
    .bind(columns.account_kind)
    .bind(columns.holder_name)
    .bind(columns.holder_document)
    .bind(account.notes())
    .bind(account.is_primary())
    .bind(account.deleted_at())
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() != 1 {
        return Err(conflict());
    }
    Ok(())
}

pub struct PgPaymentAccountRepository {
    pool: PgPool,
}

impl PgPaymentAccountRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn write(
        &self,
        account: &PartnerPaymentAccount,
        unmark: Option<Uuid>,
        actions: &[ActionPerformed],
        events: &[EventEnvelope],
        is_new: bool,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let partner: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM party.partners
             WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL
             FOR UPDATE",
        )
        .bind(account.partner_id())
        .bind(account.company_id())
        .fetch_optional(&mut *tx)
        .await?;
        if partner.is_none() {
            return Err(conflict());
        }

        if let Some(previous) = unmark {
            let unmarked = sqlx::query(
                "UPDATE party.partner_payment_accounts SET is_primary = false
                 WHERE id = $1 AND partner_id = $2 AND is_primary AND deleted_at IS NULL",
            )
            .bind(previous)
            .bind(account.partner_id())
            .execute(&mut *tx)
            .await?;
            if unmarked.rows_affected() != 1 {
                return Err(conflict());
            }
        }

        if is_new {
            insert(&mut tx, account).await?;
        } else {
            update(&mut tx, account).await?;
        }

        let without_primary: bool = sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM party.partner_payment_accounts
               WHERE partner_id = $1 AND deleted_at IS NULL)
             AND NOT EXISTS (
               SELECT 1 FROM party.partner_payment_accounts
               WHERE partner_id = $1 AND deleted_at IS NULL AND is_primary)",
        )
        .bind(account.partner_id())
        .fetch_one(&mut *tx)
        .await?;
        if without_primary {
            return Err(conflict());
        }

        for action in actions {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        outbox::enqueue_events(&mut tx, events).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[async_trait]
impl PaymentAccountRepository for PgPaymentAccountRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PartnerPaymentAccount>, RepositoryError> {
        sqlx::query_as::<_, AccountRow>(concat!(
            select_accounts!(),
            " WHERE company_id = $1 AND partner_id = $2 AND id = $3 AND deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(partner_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(AccountRow::into_account)
        .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<PartnerPaymentAccount>, RepositoryError> {
        let items = sqlx::query_as::<_, AccountRow>(concat!(
            select_accounts!(),
            " WHERE company_id = $1 AND partner_id = $2 AND deleted_at IS NULL
              ORDER BY is_primary DESC, created_at, id LIMIT $3 OFFSET $4"
        ))
        .bind(company_id)
        .bind(partner_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(AccountRow::into_account)
        .collect::<Result<_, _>>()?;

        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM party.partner_payment_accounts
             WHERE company_id = $1 AND partner_id = $2 AND deleted_at IS NULL",
        )
        .bind(company_id)
        .bind(partner_id)
        .fetch_one(&self.pool)
        .await?;

        Ok(Page { items, total })
    }

    async fn list_all(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<Vec<PartnerPaymentAccount>, RepositoryError> {
        sqlx::query_as::<_, AccountRow>(concat!(
            select_accounts!(),
            " WHERE company_id = $1 AND partner_id = $2 AND deleted_at IS NULL
              ORDER BY is_primary DESC, created_at, id"
        ))
        .bind(company_id)
        .bind(partner_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(AccountRow::into_account)
        .collect()
    }

    async fn register(
        &self,
        account: &PartnerPaymentAccount,
        unmark: Option<Uuid>,
        actions: &[ActionPerformed],
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        self.write(account, unmark, actions, events, true).await
    }

    async fn save(
        &self,
        account: &PartnerPaymentAccount,
        unmark: Option<Uuid>,
        actions: &[ActionPerformed],
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        self.write(account, unmark, actions, events, false).await
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::{InboxEntry, PartnerPaymentAccountChanged, PartnerPurged};

    use super::*;
    use crate::application::repositories::traits::company_repository::CompanyRepository;
    use crate::application::repositories::traits::partner_repository::PartnerRepository;
    use crate::application::repositories::traits::user_repository::UserRepository;
    use crate::application::usecases::fixtures::{
        anonymous, bank, bruno, company_owned_by, nothing_open, partner, payment_account, pix,
    };
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::entities::partner::Partner;
    use crate::infra::database::company_repository::PgCompanyRepository;
    use crate::infra::database::partner_repository::PgPartnerRepository;
    use crate::infra::database::queries::find_primary_payment_accounts;
    use crate::infra::database::testing::{migrate, outbox_types};
    use crate::infra::database::user_repository::PgUserRepository;

    fn action(id: Uuid) -> ActionPerformed {
        ActionPerformed::new(
            &anonymous(),
            "party.partner_payment_account.test",
            "test",
            id,
        )
    }

    fn page() -> PageRequest {
        PageRequest::new(None, None).unwrap()
    }

    async fn seed(pool: &PgPool) -> (Company, Partner) {
        let owner = bruno();
        PgUserRepository::new(pool.clone())
            .register(&owner, &action(owner.id()), &[])
            .await
            .unwrap();
        let company = company_owned_by(owner.id());
        PgCompanyRepository::new(pool.clone())
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        let joao = partner(company.id(), "João", "52998224725");
        PgPartnerRepository::new(pool.clone())
            .register(&joao, &action(joao.id()))
            .await
            .unwrap();
        (company, joao)
    }

    async fn register(repository: &PgPaymentAccountRepository, account: &PartnerPaymentAccount) {
        repository
            .register(account, None, &[action(account.id())], &[])
            .await
            .unwrap();
    }

    async fn rows(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM party.partner_payment_accounts")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    fn changed(account: &PartnerPaymentAccount) -> EventEnvelope {
        EventEnvelope::new(
            &anonymous(),
            &PartnerPaymentAccountChanged {
                company_id: account.company_id(),
                company_name: "Cerealista Boa Safra".to_string(),
                partner_id: account.partner_id(),
                partner_name: "João".to_string(),
                account_id: account.id(),
                method: account.method().as_str().to_string(),
                change: "added".to_string(),
                primary: account.is_primary(),
                changed_by: None,
            },
        )
    }

    #[sqlx::test(migrations = false)]
    async fn registers_and_loads_every_method_with_its_holder_and_notes(pool: PgPool) {
        migrate(&pool).await;
        let (company, joao) = seed(&pool).await;
        let repository = PgPaymentAccountRepository::new(pool.clone());
        let pix_account = PartnerPaymentAccount::new(
            company.id(),
            joao.id(),
            pix(PixKeyType::Phone, "(14) 99999-1111"),
            Some(AccountHolder::new("Maria", "11144477735").unwrap()),
            Some("conta da esposa"),
            true,
        )
        .unwrap();
        let mut stored = vec![pix_account];
        for details in [
            bank("12345-6"),
            PaymentDetails::Boleto,
            PaymentDetails::Check,
            PaymentDetails::Cash,
        ] {
            stored.push(payment_account(&joao, details, false));
        }
        for account in &stored {
            register(&repository, account).await;
        }

        for account in &stored {
            assert_eq!(
                repository
                    .find_by_id(company.id(), joao.id(), account.id())
                    .await
                    .unwrap()
                    .as_ref(),
                Some(account)
            );
        }
        assert!(
            repository
                .find_by_id(Uuid::now_v7(), joao.id(), stored[0].id())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            repository
                .find_by_id(company.id(), Uuid::now_v7(), stored[0].id())
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_primary_first_then_by_creation_without_the_removed_ones(pool: PgPool) {
        migrate(&pool).await;
        let (company, joao) = seed(&pool).await;
        let repository = PgPaymentAccountRepository::new(pool.clone());
        let cash = payment_account(&joao, PaymentDetails::Cash, true);
        let check = payment_account(&joao, PaymentDetails::Check, false);
        let mut boleto = payment_account(&joao, PaymentDetails::Boleto, false);
        for account in [&cash, &check, &boleto] {
            register(&repository, account).await;
        }
        let mut bank_account = payment_account(&joao, bank("1-0"), false);
        register(&repository, &bank_account).await;
        bank_account.make_primary();
        repository
            .save(
                &bank_account,
                Some(cash.id()),
                &[action(bank_account.id())],
                &[],
            )
            .await
            .unwrap();
        boleto.remove();
        repository
            .save(&boleto, None, &[action(boleto.id())], &[])
            .await
            .unwrap();

        let listed = repository
            .list(company.id(), joao.id(), &page())
            .await
            .unwrap();
        let second = repository
            .list(
                company.id(),
                joao.id(),
                &PageRequest::new(Some(2), Some(2)).unwrap(),
            )
            .await
            .unwrap();

        let ids: Vec<Uuid> = listed.items.iter().map(PartnerPaymentAccount::id).collect();
        assert_eq!(ids, [bank_account.id(), cash.id(), check.id()]);
        assert!(!listed.items[1].is_primary());
        assert_eq!(listed.total, 3);
        assert_eq!(second.items.len(), 1);
        assert_eq!(second.total, 3);
        assert_eq!(
            repository.list_all(company.id(), joao.id()).await.unwrap(),
            listed.items
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_schema_keeps_one_primary_and_no_repeated_destination_among_active_accounts(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (_, joao) = seed(&pool).await;
        let repository = PgPaymentAccountRepository::new(pool.clone());
        let first = payment_account(&joao, pix(PixKeyType::Email, "joao@example.com"), true);
        let bank_account = payment_account(&joao, bank("1-0"), false);
        let mut boleto = payment_account(&joao, PaymentDetails::Boleto, false);
        for account in [&first, &bank_account, &boleto] {
            register(&repository, account).await;
        }

        for twin in [
            payment_account(&joao, PaymentDetails::Cash, true),
            payment_account(&joao, pix(PixKeyType::Email, "JOAO@example.com"), false),
            payment_account(&joao, bank("1-0"), false),
            payment_account(&joao, PaymentDetails::Boleto, false),
        ] {
            assert!(matches!(
                repository
                    .register(&twin, None, &[action(twin.id())], &[])
                    .await,
                Err(RepositoryError::Conflict(_))
            ));
        }
        boleto.remove();
        repository
            .save(&boleto, None, &[action(boleto.id())], &[])
            .await
            .unwrap();

        register(
            &repository,
            &payment_account(&joao, PaymentDetails::Boleto, false),
        )
        .await;
        assert_eq!(rows(&pool).await, 4);
    }

    #[sqlx::test(migrations = false)]
    async fn a_write_that_leaves_the_partner_without_a_primary_changes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let (company, joao) = seed(&pool).await;
        let repository = PgPaymentAccountRepository::new(pool.clone());
        let mut primary = payment_account(&joao, PaymentDetails::Cash, true);
        register(&repository, &primary).await;
        register(
            &repository,
            &payment_account(&joao, PaymentDetails::Check, false),
        )
        .await;
        let before = outbox_types(&pool).await.len();
        primary.remove();

        let result = repository
            .save(&primary, None, &[action(primary.id())], &[])
            .await;

        assert!(matches!(result, Err(RepositoryError::Conflict(_))));
        assert!(
            repository
                .find_by_id(company.id(), joao.id(), primary.id())
                .await
                .unwrap()
                .is_some()
        );
        assert_eq!(outbox_types(&pool).await.len(), before);
    }

    #[sqlx::test(migrations = false)]
    async fn a_non_primary_account_registered_while_the_partner_has_none_is_refused(pool: PgPool) {
        migrate(&pool).await;
        let (_, joao) = seed(&pool).await;
        let repository = PgPaymentAccountRepository::new(pool.clone());
        let late = payment_account(&joao, PaymentDetails::Cash, false);

        assert!(matches!(
            repository
                .register(&late, None, &[action(late.id())], &[])
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        assert_eq!(rows(&pool).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn the_primary_change_unmarks_the_previous_one_and_writes_every_action_and_event(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (company, joao) = seed(&pool).await;
        let repository = PgPaymentAccountRepository::new(pool.clone());
        let previous = payment_account(&joao, PaymentDetails::Cash, true);
        register(&repository, &previous).await;
        let before = outbox_types(&pool).await.len();
        let next = payment_account(&joao, bank("1-0"), true);

        repository
            .register(
                &next,
                Some(previous.id()),
                &[action(next.id()), action(previous.id())],
                &[changed(&next)],
            )
            .await
            .unwrap();

        let loaded = repository
            .find_by_id(company.id(), joao.id(), previous.id())
            .await
            .unwrap()
            .unwrap();
        assert!(!loaded.is_primary());
        let types = outbox_types(&pool).await;
        assert_eq!(types.len(), before + 3);
        assert!(types.contains(&"PartnerPaymentAccountChanged".to_string()));
    }

    #[sqlx::test(migrations = false)]
    async fn two_primary_changes_at_the_same_time_leave_exactly_one_primary(pool: PgPool) {
        migrate(&pool).await;
        let (company, joao) = seed(&pool).await;
        let repository = PgPaymentAccountRepository::new(pool.clone());
        let previous = payment_account(&joao, PaymentDetails::Cash, true);
        register(&repository, &previous).await;
        let first = payment_account(&joao, bank("1-0"), true);
        let second = payment_account(&joao, PaymentDetails::Check, true);

        let first_actions = [action(first.id())];
        let second_actions = [action(second.id())];

        let results = tokio::join!(
            repository.register(&first, Some(previous.id()), &first_actions, &[]),
            repository.register(&second, Some(previous.id()), &second_actions, &[]),
        );

        let results = [results.0, results.1];
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        assert!(
            results
                .iter()
                .any(|result| matches!(result, Err(RepositoryError::Conflict(_))))
        );
        let stored = repository.list_all(company.id(), joao.id()).await.unwrap();
        assert_eq!(stored.len(), 2);
        assert_eq!(
            stored.iter().filter(|account| account.is_primary()).count(),
            1
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_destination_registered_at_the_same_time_is_kept_once(pool: PgPool) {
        migrate(&pool).await;
        let (company, joao) = seed(&pool).await;
        let repository = PgPaymentAccountRepository::new(pool.clone());
        register(
            &repository,
            &payment_account(&joao, PaymentDetails::Cash, true),
        )
        .await;
        let first = payment_account(&joao, pix(PixKeyType::Email, "joao@example.com"), false);
        let second = payment_account(&joao, pix(PixKeyType::Email, "JOAO@example.com"), false);

        let first_actions = [action(first.id())];
        let second_actions = [action(second.id())];

        let results = tokio::join!(
            repository.register(&first, None, &first_actions, &[]),
            repository.register(&second, None, &second_actions, &[]),
        );

        let results = [results.0, results.1];
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        assert!(
            results
                .iter()
                .any(|result| matches!(result, Err(RepositoryError::Conflict(_))))
        );
        assert_eq!(
            repository
                .list_all(company.id(), joao.id())
                .await
                .unwrap()
                .len(),
            2
        );
    }

    #[sqlx::test(migrations = false)]
    async fn unmarking_an_account_that_is_no_longer_the_primary_is_a_conflict(pool: PgPool) {
        migrate(&pool).await;
        let (_, joao) = seed(&pool).await;
        let repository = PgPaymentAccountRepository::new(pool.clone());
        let previous = payment_account(&joao, PaymentDetails::Cash, true);
        register(&repository, &previous).await;
        let other = payment_account(&joao, PaymentDetails::Check, false);
        register(&repository, &other).await;
        let next = payment_account(&joao, bank("1-0"), true);

        assert!(matches!(
            repository
                .register(&next, Some(other.id()), &[action(next.id())], &[])
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        assert_eq!(rows(&pool).await, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn an_account_of_a_removed_partner_is_not_written(pool: PgPool) {
        migrate(&pool).await;
        let (_, mut joao) = seed(&pool).await;
        joao.remove();
        PgPartnerRepository::new(pool.clone())
            .save(&joao, joao.document(), &action(joao.id()))
            .await
            .unwrap();
        let repository = PgPaymentAccountRepository::new(pool.clone());
        let account = payment_account(&joao, PaymentDetails::Cash, true);

        assert!(matches!(
            repository
                .register(&account, None, &[action(account.id())], &[])
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        assert_eq!(rows(&pool).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn removing_the_partner_keeps_his_accounts_and_purging_him_deletes_them(pool: PgPool) {
        migrate(&pool).await;
        let (company, mut joao) = seed(&pool).await;
        let repository = PgPaymentAccountRepository::new(pool.clone());
        register(
            &repository,
            &payment_account(&joao, PaymentDetails::Cash, true),
        )
        .await;
        register(&repository, &payment_account(&joao, bank("1-0"), false)).await;
        let partners = PgPartnerRepository::new(pool.clone());
        joao.remove();
        partners
            .save(&joao, joao.document(), &action(joao.id()))
            .await
            .unwrap();
        let kept = rows(&pool).await;

        partners
            .purge(
                &joao,
                &action(joao.id()),
                &[EventEnvelope::new(
                    &anonymous(),
                    &PartnerPurged {
                        partner_id: joao.id(),
                        company_id: company.id(),
                    },
                )],
                &nothing_open(),
            )
            .await
            .unwrap();

        assert_eq!(kept, 2);
        assert_eq!(rows(&pool).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn purging_the_company_deletes_its_partners_accounts(pool: PgPool) {
        migrate(&pool).await;
        let (company, joao) = seed(&pool).await;
        let repository = PgPaymentAccountRepository::new(pool.clone());
        register(
            &repository,
            &payment_account(&joao, PaymentDetails::Cash, true),
        )
        .await;
        let companies = PgCompanyRepository::new(pool.clone());
        let stored = companies.find_any(company.id()).await.unwrap().unwrap();

        companies
            .purge(
                &stored,
                &action(company.id()),
                &[],
                &InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "party.CompanyExportReady",
                },
            )
            .await
            .unwrap();

        assert_eq!(rows(&pool).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn the_public_query_returns_the_primary_of_each_active_partner_of_the_company(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (company, joao) = seed(&pool).await;
        let partners = PgPartnerRepository::new(pool.clone());
        let mut maria = partner(company.id(), "Maria", "11144477735");
        let pedro = partner(company.id(), "Pedro", "12345678909");
        for partner in [&maria, &pedro] {
            partners
                .register(partner, &action(partner.id()))
                .await
                .unwrap();
        }
        let repository = PgPaymentAccountRepository::new(pool.clone());
        let primary = PartnerPaymentAccount::new(
            company.id(),
            joao.id(),
            bank("12345-6"),
            Some(AccountHolder::new("Ana", "390.533.447-05").unwrap()),
            Some("conta da esposa"),
            true,
        )
        .unwrap();
        register(&repository, &primary).await;
        register(
            &repository,
            &payment_account(&joao, PaymentDetails::Cash, false),
        )
        .await;
        register(
            &repository,
            &payment_account(&maria, PaymentDetails::Cash, true),
        )
        .await;
        maria.remove();
        partners
            .save(&maria, maria.document(), &action(maria.id()))
            .await
            .unwrap();

        let found = find_primary_payment_accounts(
            &pool,
            company.id(),
            &[joao.id(), maria.id(), pedro.id(), Uuid::now_v7()],
        )
        .await
        .unwrap();
        let elsewhere = find_primary_payment_accounts(&pool, Uuid::now_v7(), &[joao.id()])
            .await
            .unwrap();

        assert_eq!(
            found,
            [
                crate::application::queries::payment_account::PaymentAccountSummary {
                    partner_id: joao.id(),
                    account_id: primary.id(),
                    method: "bank_account".to_string(),
                    pix_key_type: None,
                    pix_key: None,
                    bank_code: Some("001".to_string()),
                    branch: Some("1234-5".to_string()),
                    number: Some("12345-6".to_string()),
                    account_kind: Some("checking".to_string()),
                    holder_name: Some("Ana".to_string()),
                    holder_document: Some(
                        shared_kernel::value_objects::Document::new("39053344705").unwrap()
                    ),
                    notes: Some("conta da esposa".to_string()),
                }
            ]
        );
        assert!(elsewhere.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn the_public_query_ignores_a_removed_primary_and_an_empty_list_of_partners(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (company, joao) = seed(&pool).await;
        let repository = PgPaymentAccountRepository::new(pool.clone());
        let mut only = payment_account(&joao, PaymentDetails::Cash, true);
        register(&repository, &only).await;
        only.remove();
        repository
            .save(&only, None, &[action(only.id())], &[])
            .await
            .unwrap();

        let after_removal = find_primary_payment_accounts(&pool, company.id(), &[joao.id()])
            .await
            .unwrap();
        let nobody = find_primary_payment_accounts(&pool, company.id(), &[])
            .await
            .unwrap();

        assert!(after_removal.is_empty());
        assert!(nobody.is_empty());
        assert!(
            repository
                .list_all(company.id(), joao.id())
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_public_query_returns_a_pix_key_with_its_type(pool: PgPool) {
        migrate(&pool).await;
        let (company, joao) = seed(&pool).await;
        let repository = PgPaymentAccountRepository::new(pool.clone());
        let account = payment_account(&joao, pix(PixKeyType::Document, "529.982.247-25"), true);
        register(&repository, &account).await;

        let found = find_primary_payment_accounts(&pool, company.id(), &[joao.id()])
            .await
            .unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].method, "pix");
        assert_eq!(found[0].pix_key_type.as_deref(), Some("document"));
        assert_eq!(found[0].pix_key.as_deref(), Some("52998224725"));
        assert_eq!(found[0].holder_document, None);
    }

    async fn insert_error(pool: &PgPool, partner: &Partner, columns: &str, values: &str) -> String {
        let sql = format!(
            "INSERT INTO party.partner_payment_accounts
               (id, company_id, partner_id, is_primary, created_at, {columns})
             VALUES (gen_random_uuid(), $1, $2, true, now(), {values})"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(partner.company_id())
            .bind(partner.id())
            .execute(pool)
            .await
            .unwrap_err()
            .to_string()
    }

    #[sqlx::test(migrations = false)]
    async fn the_schema_ties_each_methods_columns_to_it(pool: PgPool) {
        migrate(&pool).await;
        let (_, joao) = seed(&pool).await;

        let cases = [
            ("method", "'ted'", "partner_payment_accounts_method_check"),
            (
                "method, pix_key",
                "'pix', 'a@b.com'",
                "partner_payment_accounts_pix_check",
            ),
            (
                "method, pix_key_type, pix_key",
                "'cash', 'email', 'a@b.com'",
                "partner_payment_accounts_pix_check",
            ),
            (
                "method, pix_key_type, pix_key",
                "'pix', 'cpf', '52998224725'",
                "partner_payment_accounts_pix_key_type_check",
            ),
            (
                "method, bank_code, branch, number",
                "'bank_account', '001', '1', '1'",
                "partner_payment_accounts_bank_check",
            ),
            (
                "method, bank_code",
                "'boleto', '001'",
                "partner_payment_accounts_bank_check",
            ),
            (
                "method, bank_code, branch, number, account_kind",
                "'bank_account', '001', '1', '1', 'current'",
                "partner_payment_accounts_account_kind_check",
            ),
            (
                "method, holder_name",
                "'cash', 'Maria'",
                "partner_payment_accounts_holder_check",
            ),
        ];
        for (columns, values, constraint) in cases {
            let error = insert_error(&pool, &joao, columns, values).await;
            assert!(error.contains(constraint), "{columns}: {error}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_account_needs_a_partner_of_the_module(pool: PgPool) {
        migrate(&pool).await;

        let error = sqlx::query(
            "INSERT INTO party.partner_payment_accounts
               (id, company_id, partner_id, method, is_primary, created_at)
             VALUES (gen_random_uuid(), gen_random_uuid(), gen_random_uuid(), 'cash', true, now())",
        )
        .execute(&pool)
        .await
        .unwrap_err()
        .to_string();

        assert!(error.contains("foreign key"), "{error}");
    }
}
