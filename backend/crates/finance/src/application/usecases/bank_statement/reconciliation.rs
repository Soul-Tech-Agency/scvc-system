use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::read_gate::{ReadGate, is_busy};
use super::{ACCOUNT_READ, RECONCILE, TRANSACTION_READ, UPLOAD, require_person};
use crate::application::ports::member_directory::MemberDirectory;
use crate::application::ports::owner_count::OwnerCount;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::bank_statement_repository::{
    BankStatementRepository, CloseRecord, PeriodRecord, StatementAccount, SystemEntry,
};
use crate::application::repositories::traits::sharing_repository::SharingRepository;
use crate::application::repositories::traits::title_repository::TitleRepository;
use crate::application::usecases::document::PAYROLL_LINE;
use crate::application::usecases::intercompany::hidden_payroll;
use crate::application::usecases::{hidden_pay, rule};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::bank_statement::{
    BalanceSource, BankStatement, StatementLine, first_day, last_day,
};
use crate::enterprise::statement::close_check::{AccountState, CloseBlock, CloseFacts};
use crate::enterprise::statement::month_close::MonthCloseCause;
use crate::enterprise::statement::reconcile::{
    Exclusion, ListTotal, MAX_SYSTEM_ROWS, ManualMatch, MatchKind, PoolLine, PoolTransaction,
    Reconciliation, count_differences, reconcile,
};
use crate::enterprise::value_objects::calendar::{format_month, today};
use crate::enterprise::value_objects::statement_mode::StatementMode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineRow {
    pub line: StatementLine,
    pub suggestions: Vec<Uuid>,
    pub suggestions_truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemRow {
    pub entry: SystemEntry,
    pub partner_name: Option<String>,
    /// Of a person's pay, for who may not see it.
    pub payroll_hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchRow {
    pub id: Uuid,
    pub kind: MatchKind,
    pub created_by_name: Option<String>,
    pub lines: Vec<LineRow>,
    pub transactions: Vec<SystemRow>,
}

impl MatchRow {
    pub fn created_at(&self) -> Option<DateTime<Utc>> {
        match self.kind {
            MatchKind::Manual { created_at, .. } => Some(created_at),
            MatchKind::Automatic => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementSummary {
    pub statement: BankStatement,
    pub uploaded_by_name: Option<String>,
    pub balance_typed_by_name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Balances {
    pub as_of: NaiveDate,
    pub statement: Option<i64>,
    pub system: i64,
    pub difference: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveClose {
    pub record: CloseRecord,
    pub closed_by_name: Option<String>,
    pub month_closed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReopenPreview {
    pub account_months: Vec<NaiveDate>,
    pub company_months: Vec<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconciliationView {
    pub account: Account,
    pub month: NaiveDate,
    pub state: AccountState,
    pub statement_mode: StatementMode,
    pub statement: Option<StatementSummary>,
    pub balances: Balances,
    pub matched: Vec<MatchRow>,
    pub matched_total: ListTotal,
    pub missing_in_system: Vec<LineRow>,
    pub missing_in_system_total: ListTotal,
    pub missing_in_statement: Vec<SystemRow>,
    pub missing_in_statement_total: ListTotal,
    pub close: Option<LiveClose>,
    pub can_close: Result<(), CloseBlock>,
    pub reopen_preview: Option<ReopenPreview>,
    pub owner_count: u32,
    pub automatic_matches: usize,
}

pub const MONTH_RECONCILIATIONS: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonthAccountInput {
    pub id: Uuid,
    pub mode: StatementMode,
    pub first_close_month: Option<NaiveDate>,
    pub live_close: bool,
    pub previous_closed: bool,
    pub next_to_close: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountMonthRead {
    pub statement: Option<BankStatement>,
    pub balances: Balances,
    pub facts: Option<CloseFacts>,
}

impl PeriodRecord {
    pub fn reopen_preview(&self, month: NaiveDate) -> ReopenPreview {
        let account_months: Vec<NaiveDate> = self
            .closes
            .iter()
            .filter(|close| close.month >= month && !close.reopened)
            .map(|close| close.month)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let company_months = self
            .month_closes
            .iter()
            .map(|close| close.month)
            .filter(|closed| account_months.contains(closed))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        ReopenPreview {
            account_months,
            company_months,
        }
    }

    pub fn closed_the_month(&self, close: &CloseRecord) -> bool {
        self.month_closes.iter().any(|month_close| {
            month_close.month == close.month
                && month_close.cause == MonthCloseCause::LastAccount
                && month_close.closed_at == close.closed_at
        })
    }
}

pub struct Loaded {
    pub statement: Option<BankStatement>,
    pub entries: Vec<SystemEntry>,
    pub manual: Vec<ManualMatch>,
    pub exclusions: Vec<Exclusion>,
    pub reconciliation: Reconciliation,
    pub period: PeriodRecord,
}

impl Loaded {
    pub fn closed(&self, month: NaiveDate) -> bool {
        self.period
            .closes
            .iter()
            .any(|close| !close.reopened && close.month >= month)
    }

    pub fn statement_balance(&self, mode: StatementMode) -> Option<i64> {
        match mode {
            StatementMode::WithStatement => self
                .statement
                .as_ref()
                .and_then(|statement| statement.compared_balance())
                .map(|(amount, _)| amount),
            StatementMode::WithoutStatement => None,
        }
    }

    pub fn previous_closed(&self, month: NaiveDate) -> bool {
        let previous = month.checked_sub_months(chrono::Months::new(1));
        self.period
            .closes
            .iter()
            .any(|close| Some(close.month) == previous && !close.reopened)
    }

    pub fn facts(&self, mode: StatementMode, month: NaiveDate, system_balance: i64) -> CloseFacts {
        CloseFacts {
            month,
            current_month: first_day(today()),
            mode,
            first_close_month: self.period.first_close_month,
            live_close: self
                .period
                .closes
                .iter()
                .any(|close| close.month == month && !close.reopened),
            previous_closed: self.previous_closed(month),
            next_to_close: self
                .period
                .last_live_close
                .and_then(|last| last.checked_add_months(chrono::Months::new(1))),
            has_statement: self.statement.is_some(),
            statement_balance: self.statement_balance(mode),
            system_balance,
            differences: self.reconciliation.differences(),
        }
    }
}

pub(crate) fn too_large() -> UseCaseError {
    rule(
        "reconciliation_too_large",
        "Este mês tem lançamentos demais para conciliar de uma vez.",
    )
}

pub(crate) fn not_ended(month: NaiveDate) -> UseCaseError {
    rule(
        "period_not_ended",
        &format!("O mês {} ainda não terminou.", format_month(month)),
    )
}

pub(crate) fn sees_reconciliation(actor: &Actor) -> bool {
    actor.has(TRANSACTION_READ) && actor.has(ACCOUNT_READ)
}

pub struct ReconciliationReader {
    statements: Arc<dyn BankStatementRepository>,
    partners: Arc<dyn PartnerDirectory>,
    members: Arc<dyn MemberDirectory>,
    owners: Arc<dyn OwnerCount>,
    sharing: Arc<dyn SharingRepository>,
    titles: Arc<dyn TitleRepository>,
    gate: Arc<ReadGate>,
}

impl ReconciliationReader {
    pub fn new(
        statements: Arc<dyn BankStatementRepository>,
        partners: Arc<dyn PartnerDirectory>,
        members: Arc<dyn MemberDirectory>,
        owners: Arc<dyn OwnerCount>,
        sharing: Arc<dyn SharingRepository>,
        titles: Arc<dyn TitleRepository>,
    ) -> Self {
        Self {
            statements,
            partners,
            members,
            owners,
            sharing,
            titles,
            gate: Arc::new(ReadGate::default()),
        }
    }

    pub fn statements(&self) -> &Arc<dyn BankStatementRepository> {
        &self.statements
    }

    pub fn members(&self) -> &Arc<dyn MemberDirectory> {
        &self.members
    }

    pub fn owners(&self) -> &Arc<dyn OwnerCount> {
        &self.owners
    }

    pub async fn month_accounts(
        &self,
        company_id: Uuid,
        month: NaiveDate,
        accounts: &[MonthAccountInput],
    ) -> Result<Vec<AccountMonthRead>, UseCaseError> {
        let month = first_day(month);
        let as_of = last_day(month);
        let over_cap = accounts
            .iter()
            .filter(|account| account.mode == StatementMode::WithStatement)
            .count()
            > MONTH_RECONCILIATIONS;
        let _permit = self.gate.enter(company_id).await?;
        let mut reads = Vec::with_capacity(accounts.len());
        for account in accounts {
            let system = self
                .statements
                .system_balance(company_id, account.id, as_of)
                .await?;
            let facts =
                |has_statement: bool, statement_balance: Option<i64>, differences| CloseFacts {
                    month,
                    current_month: first_day(today()),
                    mode: account.mode,
                    first_close_month: account.first_close_month,
                    live_close: account.live_close,
                    previous_closed: account.previous_closed,
                    next_to_close: account.next_to_close,
                    has_statement,
                    statement_balance,
                    system_balance: system,
                    differences,
                };
            if account.mode == StatementMode::WithoutStatement {
                reads.push(AccountMonthRead {
                    statement: None,
                    balances: Balances {
                        as_of,
                        statement: None,
                        system,
                        difference: None,
                    },
                    facts: Some(facts(false, None, 0)),
                });
                continue;
            }
            let statement = if over_cap {
                self.statements
                    .find_header(company_id, account.id, month)
                    .await?
            } else {
                self.statements.find(company_id, account.id, month).await?
            };
            let balance = statement
                .as_ref()
                .and_then(|statement| statement.compared_balance())
                .map(|(amount, _)| amount);
            let differences = if over_cap {
                None
            } else {
                self.count_differences(company_id, account.id, month, statement.as_ref())
                    .await?
            };
            reads.push(AccountMonthRead {
                balances: Balances {
                    as_of,
                    statement: balance,
                    system,
                    difference: balance.map(|balance| balance - system),
                },
                facts: differences
                    .map(|differences| facts(statement.is_some(), balance, differences)),
                statement,
            });
        }
        Ok(reads)
    }

    async fn count_differences(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
        statement: Option<&BankStatement>,
    ) -> Result<Option<usize>, UseCaseError> {
        let entries = self
            .statements
            .system_side(company_id, account_id, month, MAX_SYSTEM_ROWS + 1)
            .await?;
        if entries.len() > MAX_SYSTEM_ROWS {
            return Ok(None);
        }
        let (manual, exclusions) = match statement {
            Some(statement) => (
                self.statements
                    .manual_matches(company_id, statement.id())
                    .await?,
                self.statements
                    .exclusions(company_id, statement.id())
                    .await?,
            ),
            None => (Vec::new(), Vec::new()),
        };
        let lines: Vec<PoolLine> = statement
            .iter()
            .flat_map(|statement| statement.lines())
            .map(|line| PoolLine {
                id: line.id,
                posted_on: line.posted_on,
                amount: line.amount,
            })
            .collect();
        let transactions: Vec<PoolTransaction> = entries
            .iter()
            .map(|entry| PoolTransaction {
                id: entry.id,
                occurred_on: entry.occurred_on,
                amount: entry.amount,
            })
            .collect();
        Ok(count_differences(&lines, &transactions, &manual, &exclusions).ok())
    }

    #[cfg(test)]
    pub fn gate(&self) -> &Arc<ReadGate> {
        &self.gate
    }

    pub async fn read_after_write(
        &self,
        actor: &Actor,
        found: &StatementAccount,
        month: NaiveDate,
    ) -> Option<ReconciliationView> {
        match self.read(actor, found, month).await {
            Ok(view) => Some(view),
            Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
                code: "reconciliation_too_large",
                ..
            })) => None,
            Err(error) if is_busy(&error) => {
                tracing::debug!("the reconciliation after a statement write waited too long");
                None
            }
            Err(error) => {
                tracing::warn!(error = %error, "the reconciliation after a statement write failed");
                None
            }
        }
    }

    pub async fn load(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
    ) -> Result<Loaded, UseCaseError> {
        let _permit = self.gate.enter(company_id).await?;
        self.load_inside(company_id, account_id, month).await
    }

    async fn load_inside(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
    ) -> Result<Loaded, UseCaseError> {
        let statement = self.statements.find(company_id, account_id, month).await?;
        let entries = self
            .statements
            .system_side(company_id, account_id, month, MAX_SYSTEM_ROWS + 1)
            .await?;
        if entries.len() > MAX_SYSTEM_ROWS {
            return Err(too_large());
        }
        let (manual, exclusions) = match &statement {
            Some(statement) => (
                self.statements
                    .manual_matches(company_id, statement.id())
                    .await?,
                self.statements
                    .exclusions(company_id, statement.id())
                    .await?,
            ),
            None => (Vec::new(), Vec::new()),
        };
        let lines: Vec<PoolLine> = statement
            .iter()
            .flat_map(|statement| statement.lines())
            .map(|line| PoolLine {
                id: line.id,
                posted_on: line.posted_on,
                amount: line.amount,
            })
            .collect();
        let transactions: Vec<PoolTransaction> = entries
            .iter()
            .map(|entry| PoolTransaction {
                id: entry.id,
                occurred_on: entry.occurred_on,
                amount: entry.amount,
            })
            .collect();
        let reconciliation =
            reconcile(&lines, &transactions, &manual, &exclusions).map_err(|_| too_large())?;
        let period = self
            .statements
            .period_record(company_id, account_id, month)
            .await?;
        Ok(Loaded {
            statement,
            entries,
            manual,
            exclusions,
            reconciliation,
            period,
        })
    }

    pub async fn read(
        &self,
        actor: &Actor,
        found: &StatementAccount,
        month: NaiveDate,
    ) -> Result<ReconciliationView, UseCaseError> {
        let company_id = actor.company_id();
        let month = first_day(month);
        let account = &found.account;
        let _permit = self.gate.enter(company_id).await?;
        let loaded = self.load_inside(company_id, account.id(), month).await?;
        let as_of = last_day(month);
        let system = self
            .statements
            .system_balance(company_id, account.id(), as_of)
            .await?;
        let live = loaded
            .period
            .closes
            .iter()
            .find(|close| close.month == month && !close.reopened)
            .cloned();
        let reopened = live.is_none()
            && loaded
                .period
                .closes
                .iter()
                .rfind(|close| close.month == month)
                .is_some_and(|close| close.reopened);
        let statement_balance = loaded.statement_balance(found.mode);
        let facts = loaded.facts(found.mode, month, system);
        let reopen_preview = live.as_ref().map(|_| loaded.period.reopen_preview(month));
        let month_closed = live
            .as_ref()
            .is_some_and(|close| loaded.period.closed_the_month(close));

        let users: Vec<Uuid> = loaded
            .statement
            .iter()
            .flat_map(|statement| {
                std::iter::once(statement.uploaded_by())
                    .chain(statement.typed().map(|typed| typed.by))
            })
            .chain(loaded.manual.iter().map(|found| found.created_by))
            .chain(live.iter().map(|close| close.closed_by))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let names = if users.is_empty() {
            HashMap::new()
        } else {
            self.members.names(company_id, &users).await?
        };
        let partner_ids: Vec<Uuid> = loaded
            .entries
            .iter()
            .filter_map(|entry| entry.partner_id)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let partners = if partner_ids.is_empty() {
            HashMap::new()
        } else {
            self.partners.names(company_id, &partner_ids).await?
        };
        let owner_count = self.owners.owner_count(company_id).await?.max(1);
        let entry_ids: Vec<Uuid> = loaded.entries.iter().map(|entry| entry.id).collect();
        let hidden = hidden_payroll(self.sharing.as_ref(), actor, &entry_ids).await?;
        let pay = hidden_pay(self.titles.as_ref(), actor, &entry_ids).await?;

        let lines: HashMap<Uuid, &StatementLine> = loaded
            .statement
            .iter()
            .flat_map(|statement| statement.lines())
            .map(|line| (line.id, line))
            .collect();
        let entries: HashMap<Uuid, &SystemEntry> = loaded
            .entries
            .iter()
            .map(|entry| (entry.id, entry))
            .collect();
        let line_row = |id: &Uuid, suggestions: Vec<Uuid>, truncated: bool| {
            lines.get(id).map(|line| LineRow {
                line: (*line).clone(),
                suggestions,
                suggestions_truncated: truncated,
            })
        };
        let system_row = |id: &Uuid| {
            entries.get(id).map(|entry| {
                let mut row = SystemRow {
                    entry: (*entry).clone(),
                    partner_name: entry
                        .partner_id
                        .and_then(|partner_id| partners.get(&partner_id).cloned()),
                    payroll_hidden: pay.contains(id),
                };
                if row.payroll_hidden {
                    row.partner_name = None;
                    row.entry.partner_id = None;
                    row.entry.category_name = None;
                    row.entry.title_id = None;
                }
                if row.payroll_hidden || hidden.contains(id) {
                    row.entry.description = PAYROLL_LINE.to_string();
                }
                row
            })
        };
        let reconciliation = &loaded.reconciliation;
        let matched = reconciliation
            .matched
            .iter()
            .map(|found| MatchRow {
                id: found.id,
                kind: found.kind,
                created_by_name: match found.kind {
                    MatchKind::Manual { created_by, .. } => names.get(&created_by).cloned(),
                    MatchKind::Automatic => None,
                },
                lines: found
                    .line_ids
                    .iter()
                    .filter_map(|id| line_row(id, Vec::new(), false))
                    .collect(),
                transactions: found
                    .transaction_ids
                    .iter()
                    .filter_map(system_row)
                    .collect(),
            })
            .collect();
        let missing_in_system = reconciliation
            .missing_in_system
            .iter()
            .filter_map(|unmatched| {
                line_row(
                    &unmatched.line_id,
                    unmatched.suggestions.clone(),
                    unmatched.suggestions_truncated,
                )
            })
            .collect();
        let missing_in_statement = reconciliation
            .missing_in_statement
            .iter()
            .filter_map(system_row)
            .collect();
        let state = facts.state(reopened);
        Ok(ReconciliationView {
            account: account.clone(),
            month,
            state,
            statement_mode: found.mode,
            statement: loaded.statement.as_ref().map(|statement| StatementSummary {
                statement: statement.clone(),
                uploaded_by_name: names.get(&statement.uploaded_by()).cloned(),
                balance_typed_by_name: match statement.compared_balance() {
                    Some((_, BalanceSource::Typed)) => statement
                        .typed()
                        .and_then(|typed| names.get(&typed.by).cloned()),
                    _ => None,
                },
            }),
            balances: Balances {
                as_of,
                statement: statement_balance,
                system,
                difference: facts.difference(),
            },
            matched,
            matched_total: reconciliation.matched_total,
            missing_in_system,
            missing_in_system_total: reconciliation.missing_in_system_total,
            missing_in_statement,
            missing_in_statement_total: reconciliation.missing_in_statement_total,
            close: live.map(|record| LiveClose {
                closed_by_name: names.get(&record.closed_by).cloned(),
                record,
                month_closed,
            }),
            can_close: facts.check(),
            reopen_preview,
            owner_count,
            automatic_matches: reconciliation.automatic_matches(),
        })
    }
}

pub struct GetReconciliationRequest {
    pub account_id: Uuid,
    pub month: NaiveDate,
}

#[derive(Debug)]
pub struct GetReconciliationResponse {
    pub data: ReconciliationView,
}

pub struct GetReconciliationUseCase {
    reader: Arc<ReconciliationReader>,
}

impl GetReconciliationUseCase {
    pub fn new(reader: Arc<ReconciliationReader>) -> Self {
        Self { reader }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetReconciliationRequest,
    ) -> Result<GetReconciliationResponse, UseCaseError> {
        require_person(actor)?;
        if !actor.has(RECONCILE) && !actor.has(UPLOAD) {
            return Err(UseCaseError::Forbidden(RECONCILE));
        }
        actor.require(TRANSACTION_READ)?;
        actor.require(ACCOUNT_READ)?;
        let month = first_day(request.month);
        if month >= first_day(today()) {
            return Err(not_ended(month));
        }
        let found = self
            .reader
            .statements()
            .account(actor.company_id(), request.account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        let data = self.reader.read(actor, &found, month).await?;
        Ok(GetReconciliationResponse { data })
    }
}
