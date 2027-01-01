//! Paying a balance between two companies of the same owner on both sides at once (SOC-22): the
//! money leaves an account of who owes and enters an account of who receives, and both
//! inter-company titles are settled by the same amount, in one commit or not at all. Only by who
//! may do it in both companies.
use std::collections::HashMap;
use std::sync::Arc;

use chrono::{NaiveDate, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, PageRequest, UseCaseError};
use uuid::Uuid;

use super::not_charged::{NOT_INTERCOMPANY, PaidSide, check_months, commit, sides_of};
use crate::application::ports::owner_directory::OwnerDirectory;
use crate::application::repositories::traits::account_repository::AccountView;
use crate::application::repositories::traits::sharing_repository::DifferingBalance;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::bank_statement::ACCOUNT_READ;
use crate::application::usecases::period_lock::{first_closed, intercompany_closed};
use crate::application::usecases::settlement::settlement_json;
use crate::application::usecases::sharing::both_companies;
use crate::application::usecases::title::check_version;
use crate::application::usecases::{
    Repositories, attempt_of, hides_pay, invalid, record_removed, refuse_hidden_pay, rule,
};
use crate::enterprise::entities::intercompany_settlement::{
    IntercompanySettlement, PairKind, PairSide,
};
use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};
use crate::enterprise::entities::title::{Installment, Title};
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

const REASON: &str = "Acerto pago nas duas companhias.";
const SIDE_PURGED: &str =
    "A outra companhia foi excluída; este acerto não pode mais ser baixado nas duas.";
const SIDES_DIFFER: &str = "O valor em aberto deste acerto é diferente nas duas companhias, então ele não pode ser baixado nas duas de uma vez. Nada foi lançado.";
const NOT_ALLOWED_THERE: &str =
    "Para baixar o acerto nas duas companhias, você precisa poder dar baixa nas duas.";
const ACCOUNTS_THERE: &str =
    "Para baixar o acerto nas duas companhias, você precisa poder ver as contas da outra.";
const PER_PAGE: u32 = 100;
const CREDIT_CARD: &str = "Escolha uma conta que não seja de cartão de crédito.";
const PAY_BOTH: &str = "Esta conta também existe na outra companhia. Use \"Baixar nas duas companhias\" para as duas ficarem iguais.";
const ONE_SIDE_ON_SCREEN: &str = "Esta conta é entre duas companhias. A baixa dela só pode ser feita por uma pessoa na tela do sistema.";
const REVERSE_BOTH: &str =
    "Esta baixa vale nas duas companhias. O estorno precisa ser feito nas duas ao mesmo tempo.";

/// On only while the version before it refuses to undo one side of the pair alone.
pub const BOTH_SIDES_PAYMENT_ACTIVE: bool = true;

/// On, the ordinary payment refuses to leave one side alone when the person can pay both.
pub const ONE_SIDE_REFUSED_ACTIVE: bool = false;

pub fn both_sides_payment_off() -> UseCaseError {
    rule(
        "both_sides_payment_off",
        "A baixa nas duas companhias ainda não está disponível. Dê baixa em cada companhia.",
    )
}

pub fn settled_on_both_sides() -> UseCaseError {
    rule("settlement_on_both_sides", REVERSE_BOTH)
}

/// An inter-company title of the active company and the two sides of its live payment.
struct Balance {
    title: Title,
    payment_id: Uuid,
    link_id: Option<Uuid>,
    own: PaidSide,
    other: PaidSide,
}

async fn balance_of(
    repositories: &Repositories,
    company_id: Uuid,
    title_id: Uuid,
) -> Result<Balance, UseCaseError> {
    let title = title_of(repositories, company_id, title_id).await?;
    let payment_id = title
        .origin()
        .intercompany_payment_id()
        .ok_or_else(|| rule("intercompany_settlement_titles", NOT_INTERCOMPANY))?;
    let payment = repositories
        .sharing
        .intercompany_payment(company_id, payment_id)
        .await?
        .filter(|payment| !payment.is_reversed())
        .ok_or(UseCaseError::NotFound("title"))?;
    let (own, other) = sides_of(&payment, company_id)
        .ok_or_else(|| rule("intercompany_payment_side_purged", SIDE_PURGED))?;
    Ok(Balance {
        title,
        payment_id,
        link_id: payment.link_id(),
        own,
        other,
    })
}

async fn title_of(
    repositories: &Repositories,
    company_id: Uuid,
    id: Uuid,
) -> Result<Title, UseCaseError> {
    repositories
        .titles
        .find(company_id, id)
        .await?
        .ok_or(UseCaseError::NotFound("title"))
}

/// The user's permission in the other company, read live.
pub(super) async fn require_there(
    owners: &dyn OwnerDirectory,
    other_company_id: Uuid,
    user_id: Uuid,
    permission: &'static str,
    message: &str,
) -> Result<(), UseCaseError> {
    if owners.allows(other_company_id, user_id, permission).await? {
        return Ok(());
    }
    Err(UseCaseError::ForbiddenBecause {
        permission,
        message: message.to_string(),
    })
}

async fn may_settle_there(
    owners: &dyn OwnerDirectory,
    other_company_id: Uuid,
    user_id: Uuid,
) -> Result<(), UseCaseError> {
    for (permission, message) in [
        ("settlement:create", NOT_ALLOWED_THERE),
        (ACCOUNT_READ, ACCOUNTS_THERE),
    ] {
        require_there(owners, other_company_id, user_id, permission, message).await?;
    }
    Ok(())
}

fn oldest_open(title: &Title) -> Option<&Installment> {
    title
        .installments()
        .iter()
        .filter(|installment| installment.open() > 0)
        .min_by_key(|installment| (installment.due_on(), installment.number()))
}

/// Saves both companies' rows, or none: the month and the accounts open in both.
pub(super) async fn save_both(
    repositories: &Repositories,
    companies: [(Uuid, &str); 2],
    date: NaiveDate,
    changes: Changes,
) -> Result<(), UseCaseError> {
    check_months(repositories, companies, date).await?;
    if let Some((closed_in, closed)) = first_closed(repositories, &changes).await? {
        let name = companies
            .iter()
            .find(|(company_id, _)| *company_id == closed_in)
            .map_or(companies[0].1, |(_, name)| *name);
        return Err(intercompany_closed(name, closed.month()));
    }
    commit(repositories, companies, date, changes).await
}

/// Whether the actor may pay this inter-company title in both companies now, the other one with an
/// account to use: the screen hides the action otherwise; the register still checks everything.
pub async fn can_settle_both_sides(
    repositories: &Repositories,
    owners: &dyn OwnerDirectory,
    actor: &Actor,
    title: &Title,
) -> Result<bool, UseCaseError> {
    let Some((_, other)) = payable_in_both(repositories, owners, actor, title).await? else {
        return Ok(false);
    };
    Ok(!usable_accounts(repositories, other.company_id)
        .await?
        .is_empty())
}

/// The two sides of this inter-company title, when the actor may pay it in both.
async fn payable_in_both(
    repositories: &Repositories,
    owners: &dyn OwnerDirectory,
    actor: &Actor,
    title: &Title,
) -> Result<Option<(PaidSide, PaidSide)>, UseCaseError> {
    let (Ok(user_id), Some(payment_id)) = (
        actor.caller().require_user(),
        title.origin().intercompany_payment_id(),
    ) else {
        return Ok(None);
    };
    if title.open_amount() <= 0 || !actor.has("settlement:create") || !actor.has(ACCOUNT_READ) {
        return Ok(None);
    }
    let Some((own, other)) = repositories
        .sharing
        .intercompany_payment(actor.company_id(), payment_id)
        .await?
        .filter(|payment| !payment.is_reversed())
        .and_then(|payment| sides_of(&payment, actor.company_id()))
    else {
        return Ok(None);
    };
    for permission in ["settlement:create", ACCOUNT_READ] {
        if !owners.allows(other.company_id, user_id, permission).await? {
            return Ok(None);
        }
    }
    Ok(Some((own, other)))
}

/// What the ordinary payment of an open inter-company title does with [`ONE_SIDE_REFUSED_ACTIVE`].
pub enum OneSidePayment {
    /// It goes through, and the other company's side doesn't change. The same answer for who may not
    /// pay in both, for different amounts, for a purged company and for one with no account to use:
    /// which one it is isn't told.
    Alone,
    /// The person pays both sides at once.
    Both(BothCompanies),
    /// Only a person on the screen pays it.
    OnScreen,
}

pub struct BothCompanies {
    own: PaidSide,
    other: PaidSide,
}

/// The company's accounts that pay a balance on both sides: any but a credit card's.
async fn usable_accounts(
    repositories: &Repositories,
    company_id: Uuid,
) -> Result<Vec<AccountView>, UseCaseError> {
    let mut accounts = Vec::new();
    let mut read = 0;
    for number in 1.. {
        let page = PageRequest::new(Some(number), Some(PER_PAGE))?;
        let found = repositories.accounts.list(company_id, None, &page).await?;
        let last = found.items.is_empty();
        read += found.items.len();
        accounts.extend(found.items.into_iter().filter(|view| !view.has_bills));
        if last || read as i64 >= found.total {
            break;
        }
    }
    Ok(accounts)
}

/// `None` for any other title, a refund's balance included, and with nothing open. Without the date
/// of a payment only the other company's accounts are looked at, whatever their openings.
pub async fn one_side_payment(
    repositories: &Repositories,
    owners: &dyn OwnerDirectory,
    actor: &Actor,
    title: &Title,
    settled_on: Option<NaiveDate>,
) -> Result<Option<OneSidePayment>, UseCaseError> {
    if title.origin().intercompany_payment_id().is_none()
        || title.open_amount() <= 0
        || !actor.has("settlement:create")
    {
        return Ok(None);
    }
    let caller = actor.caller();
    if caller.require_user().is_err() || caller.assistant_connection_id().is_some() {
        return Ok(Some(OneSidePayment::OnScreen));
    }
    let Some((own, other)) = payable_in_both(repositories, owners, actor, title).await? else {
        return Ok(Some(OneSidePayment::Alone));
    };
    let mirror = repositories
        .titles
        .find(other.company_id, other.title_id)
        .await?;
    if mirror.is_none_or(|mirror| mirror.open_amount() != title.open_amount()) {
        return Ok(Some(OneSidePayment::Alone));
    }
    let paying = settled_on.map(|_| own.company_id);
    for company_id in paying.into_iter().chain([other.company_id]) {
        let usable = usable_accounts(repositories, company_id)
            .await?
            .iter()
            .any(|view| settled_on.is_none_or(|date| view.account.opening_on() <= date));
        if !usable {
            return Ok(Some(OneSidePayment::Alone));
        }
    }
    Ok(Some(OneSidePayment::Both(BothCompanies { own, other })))
}

pub fn one_side_off_screen() -> UseCaseError {
    rule("settlement_one_side_only", ONE_SIDE_ON_SCREEN)
}

/// Why one side isn't paid alone: a month to reopen first, or the payment of both.
pub async fn one_side_refused(
    repositories: &Repositories,
    BothCompanies { own, other }: &BothCompanies,
    settled_on: NaiveDate,
) -> UseCaseError {
    let companies = [own, other].map(|side| (side.company_id, side.company_name.as_str()));
    match check_months(repositories, companies, settled_on).await {
        Ok(()) => rule("settlement_one_side_only", PAY_BOTH),
        Err(closed) => closed,
    }
}

pub struct SettleBothSidesRequest {
    /// An inter-company title of the active company.
    pub title_id: Uuid,
    pub version: i64,
    pub account_id: Uuid,
    /// An account of the other company.
    pub other_account_id: Uuid,
    pub amount: i64,
    pub settled_on: NaiveDate,
    pub retry: Option<RequestKey>,
}

pub struct SettleBothSidesResponse {
    pub data: IntercompanySettlement,
    /// An earlier request with the same key saved it; this one saved nothing.
    pub replayed: bool,
}

pub struct SettleBothSidesUseCase {
    repositories: Repositories,
    owners: Arc<dyn OwnerDirectory>,
}

/// One company of the pair, its title already settled.
struct SettledSide {
    company_id: Uuid,
    company_name: String,
    title: Title,
    settlement: Settlement,
    transaction: Transaction,
}

impl SettleBothSidesUseCase {
    pub fn new(repositories: Repositories, owners: Arc<dyn OwnerDirectory>) -> Self {
        Self {
            repositories,
            owners,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SettleBothSidesRequest,
    ) -> Result<SettleBothSidesResponse, UseCaseError> {
        let user_id = actor.caller().require_user()?;
        actor.require("settlement:create")?;
        actor.require(ACCOUNT_READ)?;
        refuse_hidden_pay(&self.repositories, actor, request.title_id, "title").await?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;
        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, user_id, &request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(data) => Ok(SettleBothSidesResponse {
                data,
                replayed: false,
            }),
            Outcome::Replayed(id) => Ok(SettleBothSidesResponse {
                data: self
                    .repositories
                    .sharing
                    .intercompany_settlement(actor.company_id(), id, PairKind::Payment)
                    .await?
                    .filter(|pair| !pair.is_reversed())
                    .ok_or_else(record_removed)?,
                replayed: true,
            }),
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        user_id: Uuid,
        request: &SettleBothSidesRequest,
        attempt: Option<&Attempt>,
    ) -> Result<IntercompanySettlement, UseCaseError> {
        if request.amount <= 0 {
            return Err(invalid("amount", "Informe um valor maior que zero."));
        }
        capped_money("amount", request.amount)?;
        let Balance {
            title,
            payment_id,
            link_id,
            own,
            other,
        } = balance_of(&self.repositories, actor.company_id(), request.title_id).await?;
        may_settle_there(self.owners.as_ref(), other.company_id, user_id).await?;
        check_version(&title, Some(request.version))?;
        let mirror = title_of(&self.repositories, other.company_id, other.title_id).await?;
        if title.open_amount() != mirror.open_amount() {
            return Err(rule("intercompany_sides_differ", SIDES_DIFFER));
        }

        let own = self
            .settled(own, title, ("account_id", request.account_id), request)
            .await?;
        let other = self
            .settled(
                other,
                mirror,
                ("other_account_id", request.other_account_id),
                request,
            )
            .await?;
        let pair_side = |side: &SettledSide| PairSide {
            company_id: side.company_id,
            record_id: side.settlement.id(),
        };
        let pair = IntercompanySettlement {
            id: Uuid::now_v7(),
            kind: PairKind::Payment,
            link_id,
            initiator: Some(pair_side(&own)),
            initiator_company_name: own.company_name.clone(),
            counterpart: Some(pair_side(&other)),
            counterpart_company_name: other.company_name.clone(),
            amount: request.amount,
            settled_on: request.settled_on,
            reason: REASON.to_string(),
            created_by: user_id,
            created_at: Utc::now(),
            reversal: None,
        };
        let copy = |side: &SettledSide, other_company_name: &str| {
            ActionPerformed::new(
                actor,
                "finance.settlement.register",
                "settlement",
                side.settlement.id(),
            )
            .after(json!({
                "settlement": settlement_json(&side.settlement),
                "transaction_id": side.transaction.id(),
                "intercompany_settlement_id": pair.id,
                "other_company_name": other_company_name,
            }))
        };
        let companies = [
            (own.company_id, own.company_name.clone()),
            (other.company_id, other.company_name.clone()),
        ];
        let mut changes = Changes {
            idempotency: attempt.map(|attempt| (attempt.clone(), pair.id)),
            periods: companies
                .iter()
                .map(|(company_id, _)| PeriodTouch::month(*company_id, request.settled_on))
                .collect(),
            held_payments: vec![payment_id],
            intercompany_settlements: vec![Stored::New(pair.clone())],
            actions: both_companies(
                actor,
                other.company_id,
                copy(&own, &other.company_name),
                copy(&other, &own.company_name),
            ),
            ..Changes::default()
        };
        for side in [own, other] {
            changes.titles.push(Stored::Changed(side.title));
            changes.settlements.push(Stored::New(side.settlement));
            changes.transactions.push(Stored::New(side.transaction));
        }

        let companies = companies
            .each_ref()
            .map(|(company_id, name)| (*company_id, name.as_str()));
        save_both(&self.repositories, companies, request.settled_on, changes).await?;
        Ok(pair)
    }

    /// The amount goes to the oldest open installment, and has to fit in it.
    async fn settled(
        &self,
        side: PaidSide,
        mut title: Title,
        (field, account_id): (&'static str, Uuid),
        request: &SettleBothSidesRequest,
    ) -> Result<SettledSide, UseCaseError> {
        let account = self
            .repositories
            .accounts
            .find(side.company_id, account_id)
            .await?
            .filter(|account| !account.is_removed())
            .ok_or(UseCaseError::NotFound("account"))?;
        if !self
            .repositories
            .credit_cards
            .of_accounts(side.company_id, &[account_id])
            .await?
            .is_empty()
        {
            return Err(invalid(field, CREDIT_CARD));
        }
        account.check_date(request.settled_on, "settled_on")?;
        let installment_number = oldest_open(&title).map_or(1, Installment::number);
        title.settle(installment_number, request.amount)?;
        let settlement = Settlement::new(SettlementDraft {
            company_id: side.company_id,
            title_id: title.id(),
            installment_number,
            account_id,
            amount: request.amount,
            interest: 0,
            discount: 0,
            settled_on: request.settled_on,
        })?;
        let transaction = Transaction::new(TransactionDraft {
            company_id: side.company_id,
            account_id,
            direction: title.kind().direction(),
            amount: settlement.net(),
            occurred_on: request.settled_on,
            description: title.description(),
            origin: TransactionOrigin::Settlement(settlement.id()),
        })?;
        Ok(SettledSide {
            company_id: side.company_id,
            company_name: side.company_name,
            title,
            settlement,
            transaction,
        })
    }
}

/// What the screen needs to pay a balance in both companies.
pub struct BothSidesTerms {
    pub other_company_name: String,
    pub version: i64,
    /// Open in the oldest open installment: the most one payment takes.
    pub open_amount: i64,
    /// What is open differs between the companies, so it can't be paid in both.
    pub differs: bool,
    /// The other company's live accounts, without the credit cards'.
    pub other_accounts: Vec<(Uuid, String)>,
}

pub struct GetBothSidesTermsUseCase {
    repositories: Repositories,
    owners: Arc<dyn OwnerDirectory>,
}

impl GetBothSidesTermsUseCase {
    pub fn new(repositories: Repositories, owners: Arc<dyn OwnerDirectory>) -> Self {
        Self {
            repositories,
            owners,
        }
    }

    /// Only for who may settle and see the accounts in both companies. Changes nothing.
    pub async fn handle(
        &self,
        actor: &Actor,
        title_id: Uuid,
    ) -> Result<BothSidesTerms, UseCaseError> {
        let user_id = actor.caller().require_user()?;
        actor.require("settlement:create")?;
        actor.require(ACCOUNT_READ)?;
        refuse_hidden_pay(&self.repositories, actor, title_id, "title").await?;
        let Balance { title, other, .. } =
            balance_of(&self.repositories, actor.company_id(), title_id).await?;
        may_settle_there(self.owners.as_ref(), other.company_id, user_id).await?;
        let mirror = title_of(&self.repositories, other.company_id, other.title_id).await?;
        Ok(BothSidesTerms {
            version: title.version(),
            open_amount: oldest_open(&title).map_or(0, Installment::open),
            differs: title.open_amount() != mirror.open_amount(),
            other_accounts: usable_accounts(&self.repositories, other.company_id)
                .await?
                .iter()
                .map(|view| (view.account.id(), view.account.name().to_string()))
                .collect(),
            other_company_name: other.company_name,
        })
    }
}

pub struct ListDifferingBalancesUseCase {
    repositories: Repositories,
    owners: Arc<dyn OwnerDirectory>,
}

impl ListDifferingBalancesUseCase {
    pub fn new(repositories: Repositories, owners: Arc<dyn OwnerDirectory>) -> Self {
        Self {
            repositories,
            owners,
        }
    }

    /// Only the balances with companies whose titles the user may read too, and whose pay, when it
    /// is one of a payroll payment. Changes nothing.
    pub async fn handle(&self, actor: &Actor) -> Result<Vec<DifferingBalance>, UseCaseError> {
        let user_id = actor.caller().require_user()?;
        actor.require("title:read")?;
        let balances = self
            .repositories
            .sharing
            .differing_balances(actor.company_id())
            .await?;
        let ids: Vec<Uuid> = balances.iter().map(|balance| balance.title_id).collect();
        let payroll = self
            .repositories
            .titles
            .payroll_among(actor.company_id(), &ids)
            .await?;
        let mut allowed: HashMap<(Uuid, bool), bool> = HashMap::new();
        let mut shown = Vec::new();
        for balance in balances {
            let of_pay = payroll.contains(&balance.title_id);
            if of_pay && hides_pay(actor) {
                continue;
            }
            let other = balance.other_company_id;
            let may_read = match allowed.get(&(other, of_pay)) {
                Some(known) => *known,
                None => {
                    let known = self.owners.allows(other, user_id, "title:read").await?
                        && (!of_pay || self.owners.allows(other, user_id, "salary:read").await?);
                    allowed.insert((other, of_pay), known);
                    known
                }
            };
            if may_read {
                shown.push(balance);
            }
        }
        Ok(shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::owner_directory::FakeOwnerDirectory;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
    use crate::enterprise::value_objects::title_kind::TitleKind;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    #[tokio::test]
    async fn the_balance_of_a_refund_is_paid_alone_and_without_a_warning() {
        let kit = Kit::new();
        let owners = FakeOwnerDirectory::default();
        let mut found = Vec::new();
        for origin in [
            TitleOrigin::IntercompanyRefundPayable(Uuid::now_v7()),
            TitleOrigin::IntercompanyPayable(Uuid::now_v7()),
        ] {
            let title = Title::new(TitleDraft {
                company_id: kit.company_id,
                kind: TitleKind::Payable,
                partner_id: None,
                description: "Acerto",
                category_id: kit.expense().id(),
                origin,
                installments: vec![InstallmentDraft {
                    due_on: date("2026-04-10"),
                    amount: 1_000,
                }],
            })
            .unwrap();
            let answer = one_side_payment(&kit.repositories, &owners, &kit.owner(), &title, None)
                .await
                .unwrap();
            found.push(answer.is_some());
        }

        assert_eq!(found, [false, true]);
    }
}
