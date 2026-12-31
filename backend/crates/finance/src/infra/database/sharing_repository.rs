use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{conflict, intercompany_repository as payments, write_error};
use crate::application::repositories::traits::sharing_repository::{
    BothSidesLabel, DifferingBalance, NamedOffer, OFFER_TARGET_GONE, OfferState, PaymentFilter,
    PaymentView, SharingRepository,
};
use crate::application::repositories::traits::unit_of_work::Stored;
use crate::enterprise::entities::account_offer::{AccountOffer, AccountOfferData, OfferWithdrawal};
use crate::enterprise::entities::intercompany_payment::IntercompanyPayment;
use crate::enterprise::entities::intercompany_refund::IntercompanyRefund;
use crate::enterprise::entities::intercompany_settlement::{IntercompanySettlement, PairKind};
use crate::enterprise::entities::sharing_link::{LinkRemoval, SharingLink, SharingLinkData, pair};

const SELECT_LINKS: &str = "SELECT id, low_company_id, high_company_id, created_by, created_at,
        removed_at, removed_by
 FROM finance.sharing_links";

const SELECT_OFFERS: &str = "SELECT o.id, o.link_id, o.account_id, o.account_company_id,
        o.offered_to_company_id, o.created_by, o.created_at, o.withdrawn_at, o.withdrawn_by, a.name,
        EXISTS (SELECT 1 FROM finance.credit_cards k WHERE k.account_id = o.account_id)
 FROM finance.account_offers o
 JOIN finance.accounts a ON a.id = o.account_id AND a.company_id = o.account_company_id";

type LinkRow = (
    Uuid,
    Uuid,
    Uuid,
    Uuid,
    DateTime<Utc>,
    Option<DateTime<Utc>>,
    Option<Uuid>,
);

type OfferRow = (
    Uuid,
    Uuid,
    Uuid,
    Uuid,
    Uuid,
    Uuid,
    DateTime<Utc>,
    Option<DateTime<Utc>>,
    Option<Uuid>,
    String,
    bool,
);

fn link_of(row: LinkRow) -> SharingLink {
    let (id, low_company_id, high_company_id, created_by, created_at, removed_at, removed_by) = row;
    SharingLink::restore(SharingLinkData {
        id,
        low_company_id,
        high_company_id,
        created_by,
        created_at,
        removal: removed_at
            .zip(removed_by)
            .map(|(removed_at, removed_by)| LinkRemoval {
                removed_by,
                removed_at,
            }),
    })
}

fn offer_of(row: OfferRow) -> NamedOffer {
    let (
        id,
        link_id,
        account_id,
        account_company_id,
        offered_to_company_id,
        created_by,
        created_at,
        withdrawn_at,
        withdrawn_by,
        account_name,
        credit_card,
    ) = row;
    NamedOffer {
        offer: AccountOffer::restore(AccountOfferData {
            id,
            link_id,
            account_id,
            account_company_id,
            offered_to_company_id,
            created_by,
            created_at,
            withdrawal: withdrawn_at
                .zip(withdrawn_by)
                .map(|(withdrawn_at, withdrawn_by)| OfferWithdrawal {
                    withdrawn_by,
                    withdrawn_at,
                }),
        }),
        account_name,
        credit_card,
    }
}

pub struct PgSharingRepository {
    pool: PgPool,
}

impl PgSharingRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SharingRepository for PgSharingRepository {
    async fn find_link(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<SharingLink>, RepositoryError> {
        let row: Option<LinkRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT_LINKS} WHERE id = $1 AND removed_at IS NULL
               AND (low_company_id = $2 OR high_company_id = $2)"
        )))
        .bind(id)
        .bind(company_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(link_of))
    }

    async fn live_link_between(&self, one: Uuid, other: Uuid) -> Result<bool, RepositoryError> {
        let (low, high) = pair(one, other);
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM finance.sharing_links
                            WHERE low_company_id = $1 AND high_company_id = $2
                              AND removed_at IS NULL)",
        )
        .bind(low)
        .bind(high)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn links(&self, company_id: Uuid) -> Result<Vec<SharingLink>, RepositoryError> {
        let rows: Vec<LinkRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT_LINKS} WHERE removed_at IS NULL
               AND (low_company_id = $1 OR high_company_id = $1)
             ORDER BY created_at DESC, id DESC"
        )))
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(link_of).collect())
    }

    async fn offers_on(
        &self,
        company_id: Uuid,
        link_ids: &[Uuid],
    ) -> Result<Vec<NamedOffer>, RepositoryError> {
        if link_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows: Vec<OfferRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT_OFFERS} WHERE o.link_id = ANY($1) AND o.withdrawn_at IS NULL
               AND a.deleted_at IS NULL
               AND (o.account_company_id = $2 OR o.offered_to_company_id = $2)
             ORDER BY a.name, o.id"
        )))
        .bind(link_ids)
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(offer_of).collect())
    }

    async fn offers_to(&self, company_id: Uuid) -> Result<Vec<NamedOffer>, RepositoryError> {
        let rows: Vec<OfferRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT_OFFERS}
             JOIN finance.sharing_links l ON l.id = o.link_id AND l.removed_at IS NULL
             WHERE o.offered_to_company_id = $1 AND o.withdrawn_at IS NULL
               AND a.deleted_at IS NULL
             ORDER BY a.name, o.id"
        )))
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(offer_of).collect())
    }

    async fn live_offer(
        &self,
        account_company_id: Uuid,
        link_id: Uuid,
        account_id: Uuid,
    ) -> Result<Option<AccountOffer>, RepositoryError> {
        let row: Option<OfferRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT_OFFERS} WHERE o.account_company_id = $1 AND o.link_id = $2
               AND o.account_id = $3 AND o.withdrawn_at IS NULL"
        )))
        .bind(account_company_id)
        .bind(link_id)
        .bind(account_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| offer_of(row).offer))
    }

    async fn live_offers_of_link(
        &self,
        link_id: Uuid,
    ) -> Result<Vec<AccountOffer>, RepositoryError> {
        let rows: Vec<OfferRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT_OFFERS} WHERE o.link_id = $1 AND o.withdrawn_at IS NULL ORDER BY o.id"
        )))
        .bind(link_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|row| offer_of(row).offer).collect())
    }

    async fn live_offers_of_account(
        &self,
        account_company_id: Uuid,
        account_id: Uuid,
    ) -> Result<Vec<AccountOffer>, RepositoryError> {
        let rows: Vec<OfferRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT_OFFERS} WHERE o.account_company_id = $1 AND o.account_id = $2
               AND o.withdrawn_at IS NULL ORDER BY o.link_id, o.id"
        )))
        .bind(account_company_id)
        .bind(account_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|row| offer_of(row).offer).collect())
    }

    async fn offer_state(
        &self,
        offered_to_company_id: Uuid,
        account_id: Uuid,
    ) -> Result<OfferState, RepositoryError> {
        payments::offer_state(&self.pool, offered_to_company_id, account_id).await
    }

    async fn intercompany_payment(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<IntercompanyPayment>, RepositoryError> {
        payments::find_payment(&self.pool, company_id, id).await
    }

    async fn intercompany_view(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PaymentView>, RepositoryError> {
        payments::view(&self.pool, company_id, id).await
    }

    async fn intercompany_payroll(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError> {
        payments::payroll_of(&self.pool, company_id, ids).await
    }

    async fn intercompany_views(
        &self,
        company_id: Uuid,
        filter: &PaymentFilter,
        page: &PageRequest,
    ) -> Result<Page<PaymentView>, RepositoryError> {
        payments::views(&self.pool, company_id, filter, page).await
    }

    async fn intercompany_views_of(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<PaymentView>, RepositoryError> {
        payments::views_of(&self.pool, company_id, ids).await
    }

    async fn intercompany_refund(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<IntercompanyRefund>, RepositoryError> {
        payments::find_refund(&self.pool, company_id, id).await
    }

    async fn intercompany_settlement(
        &self,
        company_id: Uuid,
        id: Uuid,
        kind: PairKind,
    ) -> Result<Option<IntercompanySettlement>, RepositoryError> {
        payments::find_intercompany_settlement(&self.pool, company_id, id, kind).await
    }

    async fn paid_on_both_sides(
        &self,
        company_id: Uuid,
        settlement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, BothSidesLabel>, RepositoryError> {
        payments::paid_on_both_sides(&self.pool, company_id, settlement_ids).await
    }

    async fn differing_balances(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<DifferingBalance>, RepositoryError> {
        payments::differing_balances(&self.pool, company_id).await
    }

    async fn intercompany_refunds_of(
        &self,
        company_id: Uuid,
        payment_ids: &[Uuid],
    ) -> Result<Vec<IntercompanyRefund>, RepositoryError> {
        payments::refunds_of(&self.pool, company_id, payment_ids).await
    }

    async fn intercompany_refund_payments(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, (Uuid, String)>, RepositoryError> {
        payments::refund_payments(&self.pool, company_id, ids).await
    }
}

/// Writes a link (ADR 0025 Delta 3a). A removal locks the link (`UPDATE ... WHERE removed_at IS
/// NULL`), then withdraws its live offers: link, then offers, the global order.
pub(super) async fn write_sharing_link(
    conn: &mut PgConnection,
    change: &Stored<SharingLink>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(link) => {
            sqlx::query(
                "INSERT INTO finance.sharing_links
                   (id, low_company_id, high_company_id, created_by, created_at)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(link.id())
            .bind(link.low_company_id())
            .bind(link.high_company_id())
            .bind(link.created_by())
            .bind(link.created_at())
            .execute(&mut *conn)
            .await?;
            Ok(())
        }
        Stored::Changed(link) => {
            let Some(removal) = link.removal() else {
                return Ok(());
            };
            let updated = sqlx::query(
                "UPDATE finance.sharing_links SET removed_at = $2, removed_by = $3
                 WHERE id = $1 AND removed_at IS NULL",
            )
            .bind(link.id())
            .bind(removal.removed_at)
            .bind(removal.removed_by)
            .execute(&mut *conn)
            .await?;
            if updated.rows_affected() != 1 {
                return Err(conflict("sharing_links"));
            }
            sqlx::query(
                "UPDATE finance.account_offers SET withdrawn_at = $2, withdrawn_by = $3
                 WHERE id IN (SELECT id FROM finance.account_offers
                              WHERE link_id = $1 AND withdrawn_at IS NULL
                              ORDER BY id FOR UPDATE)",
            )
            .bind(link.id())
            .bind(removal.removed_at)
            .bind(removal.removed_by)
            .execute(&mut *conn)
            .await?;
            Ok(())
        }
    }
}

/// Writes an offer (ADR 0025 Delta 3a T6, DBA Addendum 2 A/A2). A new offer is one statement: the
/// target is the link's other side, computed here; the link and the account are locked `FOR SHARE`
/// (link first), so a link removal waits for it and withdraws it. No row, or the account FK refusing
/// it, answers `OFFER_TARGET_GONE` (404 for the use case).
pub(super) async fn write_account_offer(
    conn: &mut PgConnection,
    change: &Stored<AccountOffer>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(offer) => {
            let inserted = sqlx::query(
                "INSERT INTO finance.account_offers
                   (id, link_id, account_id, account_company_id, offered_to_company_id,
                    created_by, created_at)
                 SELECT $1, l.id, a.id, a.company_id,
                        CASE WHEN l.low_company_id = $4 THEN l.high_company_id
                             ELSE l.low_company_id END,
                        $5, $6
                 FROM finance.sharing_links l
                 JOIN finance.accounts a ON a.id = $3 AND a.company_id = $4
                                        AND a.deleted_at IS NULL
                 WHERE l.id = $2 AND l.removed_at IS NULL
                   AND $4 IN (l.low_company_id, l.high_company_id)
                 FOR SHARE OF l, a",
            )
            .bind(offer.id())
            .bind(offer.link_id())
            .bind(offer.account_id())
            .bind(offer.account_company_id())
            .bind(offer.created_by())
            .bind(offer.created_at())
            .execute(&mut *conn)
            .await
            .map_err(|error| match write_error(error) {
                RepositoryError::Conflict(name) if name == "account_offers_account" => {
                    RepositoryError::Conflict(OFFER_TARGET_GONE.to_string())
                }
                other => other,
            })?;
            if inserted.rows_affected() == 1 {
                Ok(())
            } else {
                Err(RepositoryError::Conflict(OFFER_TARGET_GONE.to_string()))
            }
        }
        Stored::Changed(offer) => {
            let Some(withdrawal) = offer.withdrawal() else {
                return Ok(());
            };
            sqlx::query("SELECT 1 FROM finance.sharing_links WHERE id = $1 FOR SHARE")
                .bind(offer.link_id())
                .fetch_optional(&mut *conn)
                .await?;
            let updated = sqlx::query(
                "UPDATE finance.account_offers SET withdrawn_at = $3, withdrawn_by = $4
                 WHERE id = $1 AND account_company_id = $2 AND withdrawn_at IS NULL",
            )
            .bind(offer.id())
            .bind(offer.account_company_id())
            .bind(withdrawal.withdrawn_at)
            .bind(withdrawal.withdrawn_by)
            .execute(&mut *conn)
            .await?;
            if updated.rows_affected() == 1 {
                Ok(())
            } else {
                Err(conflict("account_offers"))
            }
        }
    }
}

/// The account purge deletes the account's offers (withdrawn included) at the top of the commit,
/// before any account write (DBA Addendum 2 Q-D1: plain FK; offer, then account).
pub(super) async fn delete_offers_of_account(
    conn: &mut PgConnection,
    account_id: Uuid,
    company_id: Uuid,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "DELETE FROM finance.account_offers
         WHERE id IN (SELECT id FROM finance.account_offers
                      WHERE account_id = $1 AND account_company_id = $2
                      ORDER BY id FOR UPDATE)",
    )
    .bind(account_id)
    .bind(company_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}
