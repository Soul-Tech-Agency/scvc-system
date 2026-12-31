use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once, record_removed};
use shared_kernel::value_objects::{CompanyKind, MovementKind, TransferPurpose, capped_money};
use shared_kernel::{
    Actor, CallerKind, DomainError, RepositoryError, StockShortfall, UseCaseError,
};
use uuid::Uuid;

use super::reverse::honours_confirmation;
use super::{
    APPLICATION_REQUIRED, INSUFFICIENT_STOCK, NEGATIVE_BALANCE_UNCONFIRMED, balance_overflow,
    movement_action, movement_batch_action, movement_labels, movement_registered_with_coverage,
    period_closed, refuse_a_closed_harvest, registered, single,
};
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::harvest_closing_directory::HarvestClosingDirectory;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
pub use crate::application::repositories::traits::movement_repository::BatchLimits;
use crate::application::repositories::traits::movement_repository::{
    Checked, MovementRecords, MovementRepository, NegativeBalance, PARTNER_DEBT, Registration,
    Shortfall,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::{Labels, rule};
use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
use crate::enterprise::entities::product::Product;
use crate::enterprise::value_objects::movement::adjustment_direction::AdjustmentDirection;
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

pub struct MovementLineInput {
    pub company_id: Option<Uuid>,
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
    pub cost: Option<i64>,
}

pub struct RegisterMovementRequest {
    pub kind: MovementKind,
    pub transfer_purpose: Option<TransferPurpose>,
    pub direction: Option<AdjustmentDirection>,
    pub reason: Option<String>,
    pub counterparty_id: Option<Uuid>,
    pub used_in_harvest_id: Option<Uuid>,
    pub occurred_at: Option<DateTime<Utc>>,
    pub lines: Vec<MovementLineInput>,
    pub confirm_negative_balance: bool,
    /// The price typed for a sale of grain by transfer, in cents per saca.
    pub price_per_sack: Option<i64>,
    /// Grain given from one partner to another without money.
    pub without_charge: bool,
    pub retry: Option<RequestKey>,
}

pub struct RegisterMovementResponse {
    pub data: Movement,
    pub labels: Labels,
    pub negative_balances: Vec<NegativeBalance>,
    /// Whether the actor may read the quantities in `negative_balances`: the
    /// owner or a member with `stock_balance:read`, as for any balance
    /// (ADR 0013 D9). Without it the answer only says which balances went
    /// below zero.
    pub shows_balances: bool,
    /// The movement an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterMovementUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    membership_directory: Arc<dyn MembershipDirectory>,
    company_directory: Arc<dyn CompanyDirectory>,
    harvest_closings: Arc<dyn HarvestClosingDirectory>,
    limits: BatchLimits,
}

#[derive(Clone, Copy)]
enum Field {
    Company,
    Product,
    Harvest,
    Quantity,
    Cost,
}

fn field(index: usize, field: Field) -> &'static str {
    match (index, field) {
        (0, Field::Company) => "lines.0.company_id",
        (0, Field::Product) => "lines.0.product_id",
        (0, Field::Harvest) => "lines.0.harvest_id",
        (0, Field::Quantity) => "lines.0.quantity",
        (0, Field::Cost) => "lines.0.cost",
        (_, Field::Company) => "lines.1.company_id",
        (_, Field::Product) => "lines.1.product_id",
        (_, Field::Harvest) => "lines.1.harvest_id",
        (_, Field::Quantity) => "lines.1.quantity",
        (_, Field::Cost) => "lines.1.cost",
    }
}

/// Entries, exits, sales by transfer and transfers to another company; `movement:create` implies it.
const ENTRY_EXIT: &str = "stock_entry_exit:create";

const EXIT_NEEDS_APPLICATION: &str = "Defensivo e fertilizante só saem do estoque por uma aplicação no talhão. Registre a aplicação; em venda ou devolução ao fornecedor, informe o comprador, sem a safra em que foi usado.";
const LOSS_NEEDS_APPLICATION: &str = "Defensivo e fertilizante só entram no custo da safra por uma aplicação no talhão. Registre a aplicação; em perda, não informe a safra em que foi usado.";
/// Also losses, adjustments and corrections.
const EVERY_MOVEMENT: &str = "movement:create";

/// A correction between a partner and the company's own stock.
fn crosses_company_stock(company_id: Uuid, request: &RegisterMovementRequest) -> bool {
    request.transfer_purpose == Some(TransferPurpose::Correction)
        && matches!(
            request.lines.as_slice(),
            [from, to] if to.company_id.is_none_or(|id| id == company_id)
                && from.owner_id.is_none() != to.owner_id.is_none()
        )
}

fn authorize(actor: &Actor, request: &RegisterMovementRequest) -> Result<(), UseCaseError> {
    actor.require(ENTRY_EXIT)?;
    if matches!(request.kind, MovementKind::Loss | MovementKind::Adjustment)
        || request.transfer_purpose == Some(TransferPurpose::Correction)
        || request.without_charge
    {
        actor.require(EVERY_MOVEMENT)?;
    }
    if crosses_company_stock(actor.company_id(), request) {
        actor.require_owner()?;
    }
    Ok(())
}

fn invalid(field: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Domain(DomainError::Invalid {
        field,
        message: message.to_string(),
    })
}

fn origin_cost(product: &Product, adds: bool, cost: Option<i64>) -> Result<LineCost, UseCaseError> {
    let field = field(0, Field::Cost);
    if !adds {
        if cost.is_some() {
            return Err(invalid(
                field,
                "O custo do que sai do estoque é calculado pelo custo médio.",
            ));
        }
        return Ok(if product.is_grain() {
            LineCost::Known(0)
        } else {
            LineCost::Average
        });
    }
    match (product.is_grain(), cost) {
        (true, None | Some(0)) => Ok(LineCost::Known(0)),
        (true, Some(_)) => Err(invalid(field, "Grãos não têm custo no estoque.")),
        (false, None) => Err(invalid(field, "Informe o custo. Use 0 se não houver.")),
        (false, Some(cost)) if cost < 0 => Err(invalid(field, "O custo não pode ser negativo.")),
        (false, Some(cost)) => Ok(LineCost::Known(cost)),
    }
}

fn own_stock_message(error: UseCaseError, own_stock: bool) -> UseCaseError {
    match error {
        UseCaseError::Domain(DomainError::Rule { code, .. })
            if own_stock && code == INSUFFICIENT_STOCK =>
        {
            rule(
                INSUFFICIENT_STOCK,
                "Saldo insuficiente no estoque da companhia.",
            )
        }
        other => other,
    }
}

/// ADR 0031 D2: on this route an integration key (L-2, pending the user,
/// written on "refuse") and an assistant connection (Ferrolho S1 M-1: its
/// preview shows no balance line) cannot confirm a negative balance on a
/// `Correction` transfer or a decrease adjustment; a manual exit keeps
/// today's confirmation.
fn may_confirm(actor: &Actor, kind: MovementKind) -> bool {
    honours_confirmation(actor)
        || !matches!(kind, MovementKind::Transfer | MovementKind::Adjustment)
}

pub const MAX_BATCH: usize = 50;
const CONTENTION: &str = "contention";

pub struct RegisterMovementsResponse {
    pub data: Vec<Movement>,
    pub labels: Labels,
    pub negative_balances: Vec<(usize, NegativeBalance)>,
    pub shows_balances: bool,
}

pub struct CheckedBalance {
    pub balance: StockShortfall,
    pub confirmation_required: bool,
}

/// ADR 0031 D5 and D5.1: every line that takes from a balance, in batch order
/// (`balances`); the ones below zero are those with `resulting` < 0.
pub struct CheckedMovements {
    pub balance_checked: bool,
    pub balances: Vec<CheckedBalance>,
}

impl CheckedBalance {
    pub fn below_zero(&self) -> bool {
        self.balance.resulting < 0
    }
}

fn contended() -> UseCaseError {
    UseCaseError::Conflict {
        code: CONTENTION,
        message: "Outra operação está usando estes saldos agora. Tente de novo em instantes."
            .to_string(),
    }
}

const PARTNER_DEBT_REFUSAL: &str = "Só o dono pode lançar entrada em saldo negativo de parceiro. Use Cobrar, Abater com o saldo ou Deixar de cobrar.";

/// AC-14a, checked by the repository under the balance's lock.
fn partner_debt(error: RepositoryError, batch: bool) -> UseCaseError {
    let index = match &error {
        RepositoryError::Conflict(code) => code
            .strip_prefix(PARTNER_DEBT)
            .and_then(|index| index.parse().ok()),
        _ => None,
    };
    let Some(index) = index else {
        return error.into();
    };
    let refusal = UseCaseError::ForbiddenBecause {
        permission: "owner",
        message: PARTNER_DEBT_REFUSAL.to_string(),
    };
    if batch {
        refusal.at_index(index)
    } else {
        refusal
    }
}

fn contention(error: RepositoryError) -> UseCaseError {
    match error {
        RepositoryError::Conflict(code) if code == CONTENTION => contended(),
        other => partner_debt(other, true),
    }
}

/// A registration refused: a balance refusal carries its balance, and every
/// refusal of a batch of more than one item carries the item's index.
pub(super) fn refusal(
    actor: &Actor,
    products: &[Product],
    registration: Registration,
    batch: bool,
) -> UseCaseError {
    let at = |error: UseCaseError, index: usize| {
        if batch { error.at_index(index) } else { error }
    };
    match registration {
        Registration::NegativeUnconfirmed(shortfall) => {
            let grain = products.get(shortfall.index).is_none_or(Product::is_grain);
            at(
                stock_shortfall(
                    actor,
                    products.get(shortfall.index),
                    NEGATIVE_BALANCE_UNCONFIRMED,
                    if shortfall.owner_id.is_none() {
                        "O estoque da companhia não tem essa quantidade nesse saldo. Se lançar assim, ele fica negativo."
                    } else if grain {
                        "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo."
                    } else {
                        "O produtor não tem essa quantidade deste produto no estoque. Se lançar assim, o saldo dele fica negativo."
                    },
                    shortfall,
                ),
                shortfall.index,
            )
        }
        Registration::InsufficientStock(shortfall) => at(
            stock_shortfall(
                actor,
                products.get(shortfall.index),
                INSUFFICIENT_STOCK,
                if shortfall.owner_id.is_none() {
                    "Saldo insuficiente no estoque da companhia."
                } else {
                    "Saldo insuficiente."
                },
                shortfall,
            ),
            shortfall.index,
        ),
        Registration::Overflow(index, line) => at(balance_overflow(line), index),
        other => match registered(other) {
            Err(error) => error,
            Ok(_) => UseCaseError::Repository(RepositoryError::Unexpected(
                "a registered batch was reported as refused".into(),
            )),
        },
    }
}

fn quantity_field(line: usize) -> &'static str {
    field(line, Field::Quantity)
}

fn stock_shortfall(
    actor: &Actor,
    product: Option<&Product>,
    code: &'static str,
    message: &str,
    shortfall: Shortfall,
) -> UseCaseError {
    UseCaseError::StockShortfall {
        code,
        message: message.to_string(),
        field: quantity_field(shortfall.line),
        shortfall: Box::new(StockShortfall {
            index: shortfall.index,
            line: shortfall.line,
            product_id: shortfall.product_id,
            owner_id: shortfall.owner_id,
            harvest_id: shortfall.harvest_id,
            unit: product.map_or(String::new(), |product| product.unit().as_str().to_string()),
            current: shortfall.current,
            resulting: shortfall.resulting,
        }),
        shows_balances: actor.has("stock_balance:read"),
    }
}

fn unique(mut ids: Vec<Uuid>) -> Vec<Uuid> {
    ids.sort();
    ids.dedup();
    ids
}

impl RegisterMovementUseCase {
    pub fn new(
        movement_repository: Arc<dyn MovementRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        membership_directory: Arc<dyn MembershipDirectory>,
        company_directory: Arc<dyn CompanyDirectory>,
        harvest_closings: Arc<dyn HarvestClosingDirectory>,
    ) -> Self {
        Self {
            movement_repository,
            product_repository,
            harvest_repository,
            partner_directory,
            membership_directory,
            company_directory,
            harvest_closings,
            limits: BatchLimits::default(),
        }
    }

    pub fn with_limits(mut self, limits: BatchLimits) -> Self {
        self.limits = limits;
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterMovementRequest,
    ) -> Result<RegisterMovementResponse, UseCaseError> {
        authorize(actor, &request)?;
        let attempt = request
            .retry
            .clone()
            .map(|retry| Attempt::new(actor, retry))
            .transpose()?;
        if attempt.is_some() {
            let destination = request.lines.get(1).and_then(|line| line.company_id);
            if let Some(destination) = destination.filter(|id| *id != actor.company_id()) {
                self.require_destination(actor, destination).await?;
            }
        }

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.movement_repository.find_attempt(attempt),
            self.save(actor, request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(response) => Ok(response),
            Outcome::Replayed(id) => {
                let movement = self
                    .movement_repository
                    .find_by_id(actor.company_id(), id)
                    .await?
                    .filter(|movement| movement.reversed_by_id().is_none())
                    .ok_or_else(record_removed)?;
                self.respond(actor, movement, Vec::new(), true).await
            }
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        request: RegisterMovementRequest,
        attempt: Option<&Attempt>,
    ) -> Result<RegisterMovementResponse, UseCaseError> {
        let confirm = request.confirm_negative_balance && may_confirm(actor, request.kind);
        let (movement, product) = self.prepare(actor, request, confirm).await?;
        let category = product.category().category();
        let records = |saved: &[Movement], negatives: &[NegativeBalance]| MovementRecords {
            actions: saved
                .iter()
                .map(|movement| movement_action(actor, "register", movement, negatives))
                .collect(),
            events: saved
                .iter()
                .map(|movement| {
                    movement_registered_with_coverage(actor, movement, category, negatives)
                })
                .collect(),
        };
        let own_stock = movement.first_line().owner_id().is_none();
        let registration = match attempt {
            Some(attempt) => {
                self.movement_repository
                    .register_attempt(&movement, attempt, &records)
                    .await
            }
            None => {
                self.movement_repository
                    .register(std::slice::from_ref(&movement), None, &records)
                    .await
            }
        }
        .map_err(|error| partner_debt(error, false))?;
        let (saved, negative_balances) = match registration {
            Registration::NegativeUnconfirmed(_)
            | Registration::InsufficientStock(_)
            | Registration::PeriodClosed(_) => {
                return Err(self
                    .refused(actor, std::slice::from_ref(&product), registration, false)
                    .await);
            }
            other => registered(other).map_err(|error| own_stock_message(error, own_stock))?,
        };
        self.respond(actor, single(saved)?, negative_balances, false)
            .await
    }

    async fn respond(
        &self,
        actor: &Actor,
        movement: Movement,
        negative_balances: Vec<NegativeBalance>,
        replayed: bool,
    ) -> Result<RegisterMovementResponse, UseCaseError> {
        let labels = movement_labels(
            self.product_repository.as_ref(),
            self.harvest_repository.as_ref(),
            self.partner_directory.as_ref(),
            Some(self.company_directory.as_ref()),
            actor.company_id(),
            std::slice::from_ref(&movement),
        )
        .await?;

        Ok(RegisterMovementResponse {
            data: movement,
            labels,
            negative_balances,
            shows_balances: actor.has("stock_balance:read"),
            replayed,
        })
    }

    /// ADR 0031 D4: registers 1 to 50 movements in one transaction, all or
    /// nothing; each item's error carries its index.
    pub async fn handle_batch(
        &self,
        actor: &Actor,
        requests: Vec<RegisterMovementRequest>,
        batch_id: Option<Uuid>,
    ) -> Result<RegisterMovementsResponse, UseCaseError> {
        let (movements, products) = self.prepare_batch(actor, requests).await?;
        let company_id = actor.company_id();
        let categories: Vec<&'static str> = products
            .iter()
            .map(|product| product.category().category())
            .collect();
        let records = |saved: &[Movement], negatives: &[NegativeBalance]| MovementRecords {
            actions: saved
                .iter()
                .map(|movement| {
                    movement_batch_action(actor, "register_batch", movement, negatives, batch_id)
                })
                .collect(),
            events: saved
                .iter()
                .zip(&categories)
                .map(|(movement, category)| {
                    movement_registered_with_coverage(actor, movement, category, negatives)
                })
                .collect(),
        };
        let registration = self
            .movement_repository
            .register_batch(&movements, &records, self.limits)
            .await
            .map_err(contention)?;
        let (saved, negatives) = match registration {
            Registration::Registered(saved, negatives) => (saved, negatives),
            refused => return Err(self.refused(actor, &products, refused, true).await),
        };
        let labels = movement_labels(
            self.product_repository.as_ref(),
            self.harvest_repository.as_ref(),
            self.partner_directory.as_ref(),
            Some(self.company_directory.as_ref()),
            company_id,
            &saved,
        )
        .await
        .unwrap_or_else(|error| {
            tracing::warn!(error = %error, "labels of a committed stock batch not read");
            Labels::default()
        });
        let negative_balances = negatives
            .iter()
            .filter_map(|negative| {
                saved
                    .iter()
                    .position(|movement| movement.id() == negative.movement_id)
                    .map(|index| (index, *negative))
            })
            .collect();
        Ok(RegisterMovementsResponse {
            data: saved,
            labels,
            negative_balances,
            shows_balances: actor.has("stock_balance:read"),
        })
    }

    /// ADR 0031 D5: the batch's every check, with each line that may go
    /// negative on a confirmation assumed confirmed, rolled back. Without
    /// `stock_balance:read` a balance outcome is not reported (AC-24a).
    pub async fn check_batch(
        &self,
        actor: &Actor,
        requests: Vec<RegisterMovementRequest>,
    ) -> Result<CheckedMovements, UseCaseError> {
        let (movements, products) = self.prepare_batch(actor, requests).await?;
        let categories: Vec<&'static str> = products
            .iter()
            .map(|product| product.category().category())
            .collect();
        let records = |saved: &[Movement], negatives: &[NegativeBalance]| MovementRecords {
            actions: saved
                .iter()
                .map(|movement| {
                    movement_batch_action(actor, "register_batch", movement, negatives, None)
                })
                .collect(),
            events: saved
                .iter()
                .zip(&categories)
                .map(|(movement, category)| {
                    movement_registered_with_coverage(actor, movement, category, negatives)
                })
                .collect(),
        };
        let checked = self
            .movement_repository
            .check_register(&movements, &records, self.limits)
            .await
            .map_err(contention)?;
        let shows = actor.has("stock_balance:read");
        match checked {
            Checked::Passed(lines) if shows => Ok(CheckedMovements {
                balance_checked: true,
                balances: lines
                    .into_iter()
                    .map(|line| CheckedBalance {
                        balance: StockShortfall {
                            index: line.index,
                            line: line.line,
                            product_id: line.product_id,
                            owner_id: line.owner_id,
                            harvest_id: line.harvest_id,
                            unit: products.get(line.index).map_or(String::new(), |product| {
                                product.unit().as_str().to_string()
                            }),
                            current: line.current,
                            resulting: line.resulting,
                        },
                        confirmation_required: line.confirmation_required,
                    })
                    .collect(),
            }),
            Checked::Passed(_) => Ok(CheckedMovements {
                balance_checked: false,
                balances: Vec::new(),
            }),
            Checked::Refused(
                Registration::InsufficientStock(_)
                | Registration::NegativeUnconfirmed(_)
                | Registration::Overflow(..),
            ) if !shows => Ok(CheckedMovements {
                balance_checked: false,
                balances: Vec::new(),
            }),
            Checked::Refused(refused) => Err(self.refused(actor, &products, refused, true).await),
        }
    }

    /// `refusal`, naming the other company of a transfer when its month is the closed one.
    async fn refused(
        &self,
        actor: &Actor,
        products: &[Product],
        registration: Registration,
        batch: bool,
    ) -> UseCaseError {
        let Registration::PeriodClosed(closed) = registration else {
            return refusal(actor, products, registration, batch);
        };
        let error = if closed.company_id == actor.company_id() {
            period_closed(closed, None)
        } else {
            match self.company_directory.name(closed.company_id).await {
                Ok(Some(name)) => period_closed(closed, Some(&name)),
                Ok(None) => UseCaseError::NotFound("company"),
                Err(error) => error,
            }
        };
        if batch {
            error.at_index(closed.index)
        } else {
            error
        }
    }

    async fn prepare_batch(
        &self,
        actor: &Actor,
        requests: Vec<RegisterMovementRequest>,
    ) -> Result<(Vec<Movement>, Vec<Product>), UseCaseError> {
        actor.require(ENTRY_EXIT)?;
        if matches!(actor.caller().kind(), CallerKind::Integration(_)) {
            return Err(UseCaseError::Forbidden(ENTRY_EXIT));
        }
        if requests.is_empty() || requests.len() > MAX_BATCH {
            return Err(invalid("movements", "Um lote tem de 1 a 50 movimentos."));
        }
        let mut movements = Vec::with_capacity(requests.len());
        let mut products = Vec::with_capacity(requests.len());
        for (index, request) in requests.into_iter().enumerate() {
            let confirm = request.confirm_negative_balance;
            let (movement, product) = self
                .prepare(actor, request, confirm)
                .await
                .map_err(|error| error.at_index(index))?;
            movements.push(movement);
            products.push(product);
        }
        Ok((movements, products))
    }

    async fn prepare(
        &self,
        actor: &Actor,
        request: RegisterMovementRequest,
        confirm: bool,
    ) -> Result<(Movement, Product), UseCaseError> {
        authorize(actor, &request)?;
        if request.price_per_sack.is_some() {
            actor.require("sale:update")?;
        }
        let company_id = actor.company_id();
        let kind = request.kind;
        // EST-10: only a person may take the company's own stock below zero, on every route.
        let within_balance = !honours_confirmation(actor)
            && request
                .lines
                .first()
                .is_some_and(|line| line.owner_id.is_none());
        let needs_reason = request.without_charge || crosses_company_stock(company_id, &request);

        if kind == MovementKind::Reversal {
            return Err(invalid(
                "kind",
                "Um estorno não é registrado por aqui: use o estorno do movimento.",
            ));
        }
        let transfer = kind == MovementKind::Transfer;
        if request.lines.len() != if transfer { 2 } else { 1 } {
            return Err(invalid(
                "lines",
                if transfer {
                    "Uma transferência tem duas linhas: a origem e o destino."
                } else {
                    "Este movimento tem uma linha."
                },
            ));
        }
        for (index, line) in request.lines.iter().enumerate() {
            if line.quantity <= 0 {
                return Err(invalid(
                    field(index, Field::Quantity),
                    "A quantidade deve ser maior que zero.",
                ));
            }
            if let Some(cost) = line.cost {
                capped_money(field(index, Field::Cost), cost)?;
            }
        }
        let origin = &request.lines[0];
        let destination = request.lines.get(1);
        if origin.company_id.is_some_and(|id| id != company_id) {
            return Err(invalid(
                field(0, Field::Company),
                "A origem do movimento é sempre a companhia ativa.",
            ));
        }
        if destination.is_some_and(|line| line.quantity != origin.quantity) {
            return Err(invalid(
                field(1, Field::Quantity),
                "A quantidade do destino deve ser igual à da origem.",
            ));
        }
        let direction = match (kind, request.direction) {
            (MovementKind::Adjustment, Some(direction)) => Some(direction),
            (MovementKind::Adjustment, None) => {
                return Err(invalid(
                    "direction",
                    "Escolha se o saldo aumenta ou diminui.",
                ));
            }
            (_, Some(_)) => return Err(invalid("direction", "Só um ajuste tem direção.")),
            (_, None) => None,
        };
        if request.transfer_purpose == Some(TransferPurpose::Purchase) {
            return Err(invalid(
                "transfer_purpose",
                "Uma compra só vem do financeiro.",
            ));
        }

        let destination_company = destination
            .and_then(|line| line.company_id)
            .unwrap_or(company_id);
        if destination_company != company_id {
            self.check_destination_company(actor, destination_company)
                .await?;
        }

        let product = self
            .product_repository
            .find_by_id(company_id, origin.product_id)
            .await?
            .ok_or(UseCaseError::NotFound("product"))?;
        let destination_product = match destination {
            None => None,
            Some(line) if destination_company == company_id => {
                if line.product_id != product.id() {
                    return Err(invalid(
                        field(1, Field::Product),
                        "Uma transferência na companhia não muda o produto.",
                    ));
                }
                Some(product.clone())
            }
            Some(line) => {
                let other = self
                    .product_repository
                    .find_by_id(destination_company, line.product_id)
                    .await?
                    .ok_or(UseCaseError::NotFound("product"))?;
                if other.category() != product.category() || other.unit() != product.unit() {
                    return Err(invalid(
                        field(1, Field::Product),
                        "O produto de destino precisa ter a mesma categoria, tipo e unidade do produto de origem.",
                    ));
                }
                Some(other)
            }
        };

        let used_in_harvest = request.used_in_harvest_id.is_some();
        let skips_application = match kind {
            MovementKind::Exit if request.counterparty_id.is_none() || used_in_harvest => {
                Some(EXIT_NEEDS_APPLICATION)
            }
            MovementKind::Loss if used_in_harvest => Some(LOSS_NEEDS_APPLICATION),
            _ => None,
        };
        if let Some(message) = skips_application
            && origin.owner_id.is_none()
            && matches!(product.category().category(), "agrochemical" | "fertilizer")
            && self.company_directory.kind(company_id).await? == Some(CompanyKind::Farm)
        {
            return Err(rule(APPLICATION_REQUIRED, message));
        }

        self.check_harvest(company_id, &product, origin.harvest_id, 0)
            .await?;
        if let (Some(line), Some(other)) = (destination, &destination_product) {
            self.check_harvest(destination_company, other, line.harvest_id, 1)
                .await?;
        }
        if let Some(harvest_id) = request.used_in_harvest_id {
            if !matches!(kind, MovementKind::Exit | MovementKind::Loss) {
                return Err(invalid(
                    "used_in_harvest_id",
                    "Só uma saída ou uma perda diz em que safra o item foi usado.",
                ));
            }
            if product.is_grain() {
                return Err(invalid(
                    "used_in_harvest_id",
                    "Grãos não são usados em uma safra: escolha a safra do saldo.",
                ));
            }
            self.harvest_repository
                .find_by_id(company_id, harvest_id)
                .await?
                .ok_or(UseCaseError::NotFound("harvest"))?;
        }
        if request.counterparty_id.is_some() && kind != MovementKind::Exit {
            return Err(invalid("counterparty_id", "Só uma saída tem comprador."));
        }

        let mut here: Vec<Uuid> = origin.owner_id.into_iter().collect();
        here.extend(request.counterparty_id);
        let mut there = Vec::new();
        if let Some(line) = destination {
            if destination_company == company_id {
                here.extend(line.owner_id);
            } else {
                there.extend(line.owner_id);
            }
        }
        self.check_partners(company_id, here).await?;
        self.check_partners(destination_company, there).await?;

        let adds = match kind {
            MovementKind::Entry => true,
            MovementKind::Adjustment => direction == Some(AdjustmentDirection::Increase),
            _ => false,
        };
        let sign = if adds { 1 } else { -1 };
        let mut lines = vec![MovementLine::new(
            company_id,
            product.id(),
            origin.owner_id,
            origin.harvest_id,
            sign * origin.quantity,
            origin_cost(&product, adds, origin.cost)?,
        )];
        if let (Some(line), Some(other)) = (destination, &destination_product) {
            if line.cost.is_some() {
                return Err(invalid(
                    field(1, Field::Cost),
                    "O destino recebe o custo médio que sai da origem.",
                ));
            }
            lines.push(MovementLine::new(
                destination_company,
                other.id(),
                line.owner_id,
                line.harvest_id,
                line.quantity,
                if other.is_grain() {
                    LineCost::Known(0)
                } else {
                    LineCost::FromOrigin
                },
            ));
        }

        let mut movement = Movement::new(MovementDraft {
            company_id,
            kind,
            origin: MovementOrigin::Manual,
            transfer_purpose: request.transfer_purpose,
            reason: request.reason,
            counterparty_id: request.counterparty_id,
            used_in_harvest_id: request.used_in_harvest_id,
            occurred_at: request.occurred_at.unwrap_or_else(Utc::now),
            lines,
        })?
        .confirming_negative_balance(confirm)
        .keeping_within_balance(within_balance)
        .keeping_partner_debt(
            !actor.is_owner() && request.transfer_purpose != Some(TransferPurpose::Sale),
        );
        if let Some(price) = request.price_per_sack {
            if !product.is_grain() {
                return Err(invalid(
                    "price_per_sack",
                    "Só a venda de grão tem preço por saca.",
                ));
            }
            movement = movement.selling_at(price)?;
        }
        if request.without_charge {
            movement = movement.giving_without_charge()?;
        }
        if needs_reason && movement.reason().is_none() {
            return Err(invalid("reason", "Informe o motivo."));
        }
        if kind == MovementKind::Exit && origin.owner_id.is_some() && product.is_grain() {
            refuse_a_closed_harvest(
                self.harvest_closings.as_ref(),
                self.harvest_repository.as_ref(),
                company_id,
                &movement,
                "registrar este movimento",
            )
            .await?;
        }
        Ok((movement, product))
    }

    async fn require_destination(
        &self,
        actor: &Actor,
        destination: Uuid,
    ) -> Result<(), UseCaseError> {
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;
        if !self
            .membership_directory
            .allows(destination, user_id, ENTRY_EXIT)
            .await?
        {
            return Err(UseCaseError::Forbidden(ENTRY_EXIT));
        }
        Ok(())
    }

    async fn check_destination_company(
        &self,
        actor: &Actor,
        destination: Uuid,
    ) -> Result<(), UseCaseError> {
        self.require_destination(actor, destination).await?;
        let documents = self
            .company_directory
            .documents(&[actor.company_id(), destination])
            .await?;
        match (
            documents.get(&actor.company_id()),
            documents.get(&destination),
        ) {
            (Some(origin), Some(target)) if origin.root() == target.root() => Ok(()),
            (Some(_), Some(_)) => Err(rule(
                "companies_not_same_owner",
                "A companhia de destino não é do mesmo dono. Entre donos diferentes, o grão vai como venda.",
            )),
            _ => Err(UseCaseError::Forbidden(ENTRY_EXIT)),
        }
    }

    async fn check_harvest(
        &self,
        company_id: Uuid,
        product: &Product,
        harvest_id: Option<Uuid>,
        index: usize,
    ) -> Result<(), UseCaseError> {
        let Some(harvest_id) = harvest_id else {
            return Ok(());
        };
        let Some(crop) = product.category().grain_crop() else {
            return Err(invalid(
                field(index, Field::Harvest),
                "Só grãos são guardados por safra.",
            ));
        };
        let harvest = self
            .harvest_repository
            .find_by_id(company_id, harvest_id)
            .await?
            .ok_or(UseCaseError::NotFound("harvest"))?;
        if harvest.crop() != crop {
            return Err(invalid(
                field(index, Field::Harvest),
                "A safra não é da cultura do produto.",
            ));
        }
        Ok(())
    }

    async fn check_partners(&self, company_id: Uuid, ids: Vec<Uuid>) -> Result<(), UseCaseError> {
        let ids = unique(ids);
        if ids.is_empty() {
            return Ok(());
        }
        let names = self.partner_directory.names(company_id, &ids).await?;
        if ids.iter().all(|id| names.contains_key(id)) {
            Ok(())
        } else {
            Err(UseCaseError::NotFound("partner"))
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::AssistantReach;
    use shared_kernel::events::MovementRegistered;

    use super::*;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::harvest_closing_directory::FakeHarvestClosingDirectory;
    use crate::application::ports::fakes::membership_directory::FakeMembershipDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{
        decode, diesel, integration, member, owner, soybean, soybean_harvest,
    };
    use crate::enterprise::entities::harvest::Harvest;
    use crate::enterprise::value_objects::crop::Crop;
    use crate::enterprise::value_objects::movement::entry_reversal_acceptance::EntryReversalAcceptance;

    struct World {
        company_id: Uuid,
        other_company: Uuid,
        actor: Actor,
        soybean: Product,
        diesel: Product,
        other_soybean: Product,
        other_diesel: Product,
        harvest: Harvest,
        corn_harvest: Harvest,
        joao: Uuid,
        maria: Uuid,
        movements: Arc<FakeMovementRepository>,
        usecase: RegisterMovementUseCase,
    }

    fn world_with(same_owner: bool, member_of_other: bool) -> World {
        let company_id = Uuid::now_v7();
        let other_company = Uuid::now_v7();
        let actor = member(company_id, &["movement:create"]);
        let soybean = soybean(company_id);
        let diesel = diesel(company_id);
        let other_soybean = crate::application::usecases::fixtures::soybean(other_company);
        let other_diesel = crate::application::usecases::fixtures::diesel(other_company);
        let harvest = soybean_harvest(company_id);
        let corn_harvest = crate::application::usecases::fixtures::harvest(
            company_id,
            "Milho 2026",
            Crop::Corn,
            "2026-01-01",
            "2026-07-31",
        );
        let joao = Uuid::now_v7();
        let maria = Uuid::now_v7();
        let movements = Arc::new(FakeMovementRepository::default().with_products(&[
            soybean.clone(),
            diesel.clone(),
            other_soybean.clone(),
            other_diesel.clone(),
        ]));
        let mut memberships = FakeMembershipDirectory::default();
        if member_of_other {
            memberships = memberships.allowing(other_company, actor.user_id().unwrap(), ENTRY_EXIT);
        }
        let companies = FakeCompanyDirectory::default()
            .with(company_id, "11222333000181")
            .with(
                other_company,
                if same_owner {
                    "11222333000262"
                } else {
                    "52998224725"
                },
            );
        let usecase = RegisterMovementUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![
                soybean.clone(),
                diesel.clone(),
                other_soybean.clone(),
                other_diesel.clone(),
            ])),
            Arc::new(FakeHarvestRepository::with(vec![
                harvest.clone(),
                corn_harvest.clone(),
            ])),
            Arc::new(
                FakePartnerDirectory::default()
                    .with(company_id, joao, "João")
                    .with(other_company, maria, "Maria"),
            ),
            Arc::new(memberships),
            Arc::new(companies),
            Arc::new(FakeHarvestClosingDirectory::default()),
        );
        World {
            company_id,
            other_company,
            actor,
            soybean,
            diesel,
            other_soybean,
            other_diesel,
            harvest,
            corn_harvest,
            joao,
            maria,
            movements,
            usecase,
        }
    }

    fn world() -> World {
        world_with(true, true)
    }

    fn line(product: &Product, quantity: i64) -> MovementLineInput {
        MovementLineInput {
            company_id: None,
            product_id: product.id(),
            owner_id: None,
            harvest_id: None,
            quantity,
            cost: None,
        }
    }

    fn request(kind: MovementKind, lines: Vec<MovementLineInput>) -> RegisterMovementRequest {
        RegisterMovementRequest {
            retry: None,
            kind,
            transfer_purpose: None,
            direction: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: None,
            lines,
            confirm_negative_balance: false,
            price_per_sack: None,
            without_charge: false,
        }
    }

    fn entry_of(product: &Product, quantity: i64, cost: i64) -> RegisterMovementRequest {
        request(
            MovementKind::Entry,
            vec![MovementLineInput {
                cost: Some(cost),
                ..line(product, quantity)
            }],
        )
    }

    async fn register(
        world: &World,
        request: RegisterMovementRequest,
    ) -> Result<Movement, UseCaseError> {
        world
            .usecase
            .handle(&world.actor, request)
            .await
            .map(|response| response.data)
    }

    async fn field_of(world: &World, request: RegisterMovementRequest) -> &'static str {
        match register(world, request).await {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                assert!(world.movements.actions().is_empty());
                field
            }
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    fn own(world: &World, product: &Product) -> (Uuid, Uuid, Option<Uuid>, Option<Uuid>) {
        (world.company_id, product.id(), None, None)
    }

    #[tokio::test]
    async fn a_farm_takes_fertilizer_out_only_by_an_application_or_a_sale() {
        let company_id = Uuid::now_v7();
        let actor = member(company_id, &["movement:create"]);
        let urea = crate::application::usecases::fixtures::urea(company_id);
        let buyer = Uuid::now_v7();
        let movements =
            Arc::new(FakeMovementRepository::default().with_products(std::slice::from_ref(&urea)));
        let usecase = RegisterMovementUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![urea.clone()])),
            Arc::new(FakeHarvestRepository::with(vec![soybean_harvest(
                company_id,
            )])),
            Arc::new(FakePartnerDirectory::default().with(company_id, buyer, "João")),
            Arc::new(FakeMembershipDirectory::default()),
            Arc::new(FakeCompanyDirectory::default().farm(company_id)),
            Arc::new(FakeHarvestClosingDirectory::default()),
        );
        usecase
            .handle(&actor, entry_of(&urea, 100, 500))
            .await
            .unwrap();
        let exit = || request(MovementKind::Exit, vec![line(&urea, 10)]);

        assert!(matches!(
            usecase.handle(&actor, exit()).await,
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) if code == "application_required"
        ));
        assert!(
            usecase
                .handle_batch(&actor, vec![exit()], None)
                .await
                .is_err()
        );
        assert!(usecase.check_batch(&actor, vec![exit()]).await.is_err());
        assert_eq!(movements.actions().len(), 1);

        let sold_but_used = RegisterMovementRequest {
            counterparty_id: Some(buyer),
            used_in_harvest_id: Some(Uuid::now_v7()),
            ..exit()
        };
        assert!(matches!(
            usecase.handle(&actor, sold_but_used).await,
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) if code == "application_required"
        ));

        let sale_or_return_to_the_supplier = RegisterMovementRequest {
            counterparty_id: Some(buyer),
            ..exit()
        };
        usecase
            .handle(&actor, sale_or_return_to_the_supplier)
            .await
            .unwrap();

        let third_party = RegisterMovementRequest {
            confirm_negative_balance: true,
            ..request(
                MovementKind::Exit,
                vec![MovementLineInput {
                    owner_id: Some(buyer),
                    ..line(&urea, 10)
                }],
            )
        };
        usecase.handle(&actor, third_party).await.unwrap();
        let loss = RegisterMovementRequest {
            reason: Some("Vazou".to_string()),
            ..request(MovementKind::Loss, vec![line(&urea, 10)])
        };
        usecase.handle(&actor, loss).await.unwrap();
    }

    #[tokio::test]
    async fn a_farm_loses_fertilizer_only_without_a_harvest_of_use() {
        let company_id = Uuid::now_v7();
        let actor = member(company_id, &["movement:create"]);
        let urea = crate::application::usecases::fixtures::urea(company_id);
        let diesel = diesel(company_id);
        let harvest = soybean_harvest(company_id);
        let neighbour = Uuid::now_v7();
        let products = [urea.clone(), diesel.clone()];
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_products(&products)
                .with_balance((company_id, urea.id(), Some(neighbour), None), 100, 0),
        );
        let usecase = |companies: FakeCompanyDirectory| {
            RegisterMovementUseCase::new(
                movements.clone(),
                Arc::new(FakeProductRepository::with(products.to_vec())),
                Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])),
                Arc::new(FakePartnerDirectory::default().with(company_id, neighbour, "João")),
                Arc::new(FakeMembershipDirectory::default()),
                Arc::new(companies),
                Arc::new(FakeHarvestClosingDirectory::default()),
            )
        };
        let farm = usecase(FakeCompanyDirectory::default().farm(company_id));
        for product in &products {
            farm.handle(&actor, entry_of(product, 100, 500))
                .await
                .unwrap();
        }
        let loss_of = |lost: MovementLineInput| RegisterMovementRequest {
            reason: Some("Vazou".to_string()),
            used_in_harvest_id: Some(harvest.id()),
            ..request(MovementKind::Loss, vec![lost])
        };

        match farm.handle(&actor, loss_of(line(&urea, 10))).await {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "application_required");
                assert_eq!(
                    message,
                    "Defensivo e fertilizante só entram no custo da safra por uma aplicação no talhão. Registre a aplicação; em perda, não informe a safra em que foi usado."
                );
            }
            other => panic!("expected the loss refused, got {:?}", other.err()),
        }
        let batch = || vec![loss_of(line(&urea, 10))];
        assert!(farm.handle_batch(&actor, batch(), None).await.is_err());
        assert!(farm.check_batch(&actor, batch()).await.is_err());
        assert_eq!(movements.actions().len(), 2);

        farm.handle(&actor, loss_of(line(&diesel, 10)))
            .await
            .unwrap();
        let of_the_neighbour = MovementLineInput {
            owner_id: Some(neighbour),
            ..line(&urea, 10)
        };
        farm.handle(&actor, loss_of(of_the_neighbour))
            .await
            .unwrap();
        usecase(FakeCompanyDirectory::default())
            .handle(&actor, loss_of(line(&urea, 10)))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn an_entry_adds_the_quantity_and_the_cost_the_user_types() {
        let world = world();

        let movement = register(&world, entry_of(&world.diesel, 2_000_000, 1_200_000))
            .await
            .unwrap();

        assert_eq!(movement.lines()[0].cost(), LineCost::Known(1_200_000));
        assert_eq!(
            world.movements.balance(own(&world, &world.diesel)),
            (2_000_000, 1_200_000)
        );
        let action = &world.movements.actions()[0];
        assert_eq!(action.action, "inventory.movement.register");
        assert_eq!(action.entity_id, movement.id());
        let event: MovementRegistered = decode(&world.movements.events()[0]);
        assert_eq!(event.movement_id, movement.id());
        assert_eq!(event.category, "fuel");
        assert_eq!(event.kind, MovementKind::Entry);
        assert_eq!(event.changes[0].delta, 2_000_000);
    }

    #[tokio::test]
    async fn an_exit_takes_out_the_average_cost_as_in_the_diesel_example() {
        let world = world();
        register(&world, entry_of(&world.diesel, 2_000_000, 1_200_000))
            .await
            .unwrap();
        register(&world, entry_of(&world.diesel, 1_000_000, 630_000))
            .await
            .unwrap();

        let exit = register(
            &world,
            RegisterMovementRequest {
                used_in_harvest_id: Some(world.harvest.id()),
                ..request(MovementKind::Exit, vec![line(&world.diesel, 1_200_000)])
            },
        )
        .await
        .unwrap();

        assert_eq!(exit.lines()[0].quantity(), -1_200_000);
        assert_eq!(exit.lines()[0].cost(), LineCost::Known(-732_000));
        assert_eq!(exit.used_in_harvest_id(), Some(world.harvest.id()));
        assert_eq!(
            world.movements.balance(own(&world, &world.diesel)),
            (1_800_000, 1_098_000)
        );
    }

    #[tokio::test]
    async fn rejects_an_exit_above_the_balance_and_writes_nothing() {
        let world = world();
        register(&world, entry_of(&world.diesel, 1_000, 100))
            .await
            .unwrap();

        match register(
            &world,
            request(MovementKind::Exit, vec![line(&world.diesel, 1_001)]),
        )
        .await
        {
            Err(UseCaseError::StockShortfall {
                code,
                message,
                shortfall,
                ..
            }) => {
                assert_eq!(code, "insufficient_stock");
                assert_eq!(message, "Saldo insuficiente no estoque da companhia.");
                assert_eq!((shortfall.current, shortfall.resulting), (1_000, -1));
            }
            other => panic!("expected insufficient stock, got {other:?}"),
        }
        assert_eq!(
            world.movements.balance(own(&world, &world.diesel)),
            (1_000, 100)
        );
        assert_eq!(world.movements.actions().len(), 1);
    }

    #[tokio::test]
    async fn an_entry_that_would_overflow_the_balance_is_invalid_on_its_quantity_and_writes_nothing()
     {
        let world = world();
        let entry = || request(MovementKind::Entry, vec![line(&world.soybean, i64::MAX)]);
        register(&world, entry()).await.unwrap();

        let field = field_of_after(&world, entry()).await;

        assert_eq!(field, "lines.0.quantity");
        assert_eq!(
            world.movements.balance(own(&world, &world.soybean)),
            (i64::MAX, 0)
        );
        assert_eq!(world.movements.actions().len(), 1);
    }

    #[tokio::test]
    async fn a_transfer_that_would_overflow_its_destination_is_invalid_on_the_destination_quantity()
    {
        let mut world = world();
        world.actor = owner(world.company_id);
        stock_joao(&world, 10).await;
        register(
            &world,
            request(MovementKind::Entry, vec![line(&world.soybean, i64::MAX)]),
        )
        .await
        .unwrap();

        let field = field_of_after(
            &world,
            transfer(
                &world,
                Some(TransferPurpose::Correction),
                (Some(world.joao), None),
                (None, None),
                10,
            ),
        )
        .await;

        assert_eq!(field, "lines.1.quantity");
        assert_eq!(
            world
                .movements
                .balance((world.company_id, world.soybean.id(), Some(world.joao), None)),
            (10, 0)
        );
        assert_eq!(world.movements.actions().len(), 2);
    }

    #[tokio::test]
    async fn grain_goes_into_a_harvest_of_its_crop_and_has_no_cost() {
        let world = world();

        let movement = register(
            &world,
            request(
                MovementKind::Entry,
                vec![MovementLineInput {
                    owner_id: Some(world.joao),
                    harvest_id: Some(world.harvest.id()),
                    ..line(&world.soybean, 12_500_000)
                }],
            ),
        )
        .await
        .unwrap();

        assert_eq!(movement.lines()[0].cost(), LineCost::Known(0));
        assert_eq!(
            world.movements.balance((
                world.company_id,
                world.soybean.id(),
                Some(world.joao),
                Some(world.harvest.id())
            )),
            (12_500_000, 0)
        );
        assert_eq!(world.movements.actions()[0].subject_ids, [world.joao]);
    }

    #[tokio::test]
    async fn refuses_a_harvest_of_another_crop_or_for_a_product_that_is_not_grain() {
        let world = world();
        let in_corn = MovementLineInput {
            harvest_id: Some(world.corn_harvest.id()),
            ..line(&world.soybean, 10)
        };
        let diesel_in_harvest = MovementLineInput {
            harvest_id: Some(world.harvest.id()),
            cost: Some(0),
            ..line(&world.diesel, 10)
        };

        assert_eq!(
            field_of(&world, request(MovementKind::Entry, vec![in_corn])).await,
            "lines.0.harvest_id"
        );
        assert_eq!(
            field_of(
                &world,
                request(MovementKind::Entry, vec![diesel_in_harvest])
            )
            .await,
            "lines.0.harvest_id"
        );
    }

    #[tokio::test]
    async fn a_missing_harvest_is_not_found() {
        let world = world();

        assert!(matches!(
            register(
                &world,
                request(
                    MovementKind::Entry,
                    vec![MovementLineInput {
                        harvest_id: Some(Uuid::now_v7()),
                        ..line(&world.soybean, 10)
                    }]
                )
            )
            .await,
            Err(UseCaseError::NotFound("harvest"))
        ));
    }

    #[tokio::test]
    async fn the_cost_is_typed_only_for_entries_and_increases_of_products_that_are_not_grain() {
        let world = world();

        assert_eq!(
            field_of(&world, entry_of(&world.soybean, 10, 5)).await,
            "lines.0.cost"
        );
        assert_eq!(
            field_of(
                &world,
                request(MovementKind::Entry, vec![line(&world.diesel, 10)])
            )
            .await,
            "lines.0.cost"
        );
        assert_eq!(
            field_of(&world, entry_of(&world.diesel, 10, -1)).await,
            "lines.0.cost"
        );
        assert_eq!(
            field_of(
                &world,
                request(
                    MovementKind::Exit,
                    vec![MovementLineInput {
                        cost: Some(5),
                        ..line(&world.diesel, 10)
                    }]
                )
            )
            .await,
            "lines.0.cost"
        );
        assert!(
            register(&world, entry_of(&world.diesel, 10, 0))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn an_adjustment_needs_a_direction_and_a_reason() {
        let world = world();
        register(&world, entry_of(&world.diesel, 1_000, 600))
            .await
            .unwrap();
        let decrease = |direction, reason: Option<&str>| RegisterMovementRequest {
            direction,
            reason: reason.map(str::to_string),
            ..request(MovementKind::Adjustment, vec![line(&world.diesel, 250)])
        };

        assert_eq!(
            field_of_after(&world, decrease(None, Some("Contagem"))).await,
            "direction"
        );
        assert_eq!(
            field_of_after(&world, decrease(Some(AdjustmentDirection::Decrease), None)).await,
            "reason"
        );
        let adjustment = register(
            &world,
            decrease(Some(AdjustmentDirection::Decrease), Some("Contagem")),
        )
        .await
        .unwrap();

        assert_eq!(adjustment.lines()[0].quantity(), -250);
        assert_eq!(adjustment.lines()[0].cost(), LineCost::Known(-150));
        assert_eq!(
            world.movements.balance(own(&world, &world.diesel)),
            (750, 450)
        );
    }

    #[tokio::test]
    async fn an_adjustment_increase_carries_the_typed_cost() {
        let world = world();

        let adjustment = register(
            &world,
            RegisterMovementRequest {
                direction: Some(AdjustmentDirection::Increase),
                reason: Some("Sobra na contagem".to_string()),
                ..request(
                    MovementKind::Adjustment,
                    vec![MovementLineInput {
                        cost: Some(90),
                        ..line(&world.diesel, 100)
                    }],
                )
            },
        )
        .await
        .unwrap();

        assert_eq!(adjustment.lines()[0].quantity(), 100);
        assert_eq!(
            world.movements.balance(own(&world, &world.diesel)),
            (100, 90)
        );
    }

    #[tokio::test]
    async fn only_an_adjustment_has_a_direction() {
        let world = world();

        assert_eq!(
            field_of(
                &world,
                RegisterMovementRequest {
                    direction: Some(AdjustmentDirection::Increase),
                    ..entry_of(&world.diesel, 10, 1)
                }
            )
            .await,
            "direction"
        );
    }

    #[tokio::test]
    async fn a_loss_needs_a_reason() {
        let world = world();
        register(&world, entry_of(&world.diesel, 1_000, 600))
            .await
            .unwrap();

        assert_eq!(
            field_of_after(
                &world,
                request(MovementKind::Loss, vec![line(&world.diesel, 10)])
            )
            .await,
            "reason"
        );
        assert!(
            register(
                &world,
                RegisterMovementRequest {
                    reason: Some("Vazamento".to_string()),
                    ..request(MovementKind::Loss, vec![line(&world.diesel, 10)])
                }
            )
            .await
            .is_ok()
        );
    }

    fn transfer(
        world: &World,
        purpose: Option<TransferPurpose>,
        from: (Option<Uuid>, Option<Uuid>),
        to: (Option<Uuid>, Option<Uuid>),
        quantity: i64,
    ) -> RegisterMovementRequest {
        RegisterMovementRequest {
            transfer_purpose: purpose,
            reason: Some("Acerto".to_string()),
            ..request(
                MovementKind::Transfer,
                vec![
                    MovementLineInput {
                        owner_id: from.0,
                        harvest_id: from.1,
                        ..line(&world.soybean, quantity)
                    },
                    MovementLineInput {
                        owner_id: to.0,
                        harvest_id: to.1,
                        ..line(&world.soybean, quantity)
                    },
                ],
            )
        }
    }

    fn stock_joao_request(world: &World, quantity: i64) -> RegisterMovementRequest {
        request(
            MovementKind::Entry,
            vec![MovementLineInput {
                owner_id: Some(world.joao),
                ..line(&world.soybean, quantity)
            }],
        )
    }

    impl World {
        fn actor_reading(&self) -> Actor {
            member(self.company_id, &["movement:create", "stock_balance:read"])
        }
    }

    async fn stock_joao(world: &World, quantity: i64) {
        register(
            world,
            request(
                MovementKind::Entry,
                vec![MovementLineInput {
                    owner_id: Some(world.joao),
                    ..line(&world.soybean, quantity)
                }],
            ),
        )
        .await
        .unwrap();
    }

    fn joao_exit(world: &World, quantity: i64, confirm: bool) -> RegisterMovementRequest {
        RegisterMovementRequest {
            confirm_negative_balance: confirm,
            ..request(
                MovementKind::Exit,
                vec![MovementLineInput {
                    owner_id: Some(world.joao),
                    ..line(&world.soybean, quantity)
                }],
            )
        }
    }

    fn joao_soybean(world: &World) -> (Uuid, Uuid, Option<Uuid>, Option<Uuid>) {
        (world.company_id, world.soybean.id(), Some(world.joao), None)
    }

    fn rule_of(result: Result<Movement, UseCaseError>) -> (&'static str, String) {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, message }))
            | Err(UseCaseError::StockShortfall { code, message, .. }) => (code, message),
            other => panic!("expected a rule, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_withdrawal_beyond_a_producers_grain_balance_asks_for_confirmation_and_writes_nothing()
     {
        let world = world();
        stock_joao(&world, 1_000).await;

        let (code, message) = rule_of(register(&world, joao_exit(&world, 1_500, false)).await);

        assert_eq!(code, "negative_balance_unconfirmed");
        assert_eq!(
            message,
            "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo."
        );
        assert_eq!(world.movements.balance(joao_soybean(&world)), (1_000, 0));
        assert_eq!(world.movements.actions().len(), 1);
    }

    #[tokio::test]
    async fn a_confirmed_withdrawal_leaves_the_producer_negative_and_says_so_in_the_answer_and_the_audit()
     {
        let world = world();
        stock_joao(&world, 1_000).await;

        let response = world
            .usecase
            .handle(&world.actor, joao_exit(&world, 1_500, true))
            .await
            .unwrap();

        assert_eq!(response.data.lines()[0].quantity(), -1_500);
        assert_eq!(
            response.negative_balances,
            [NegativeBalance {
                movement_id: response.data.id(),
                company_id: world.company_id,
                product_id: world.soybean.id(),
                owner_id: Some(world.joao),
                harvest_id: None,
                quantity: -500,
            }]
        );
        assert_eq!(world.movements.balance(joao_soybean(&world)), (-500, 0));
        let after = world.movements.actions()[1].after.clone().unwrap();
        assert_eq!(after["negative_balances"][0]["quantity"], -500);
        assert_eq!(
            after["negative_balances"][0]["owner_id"],
            world.joao.to_string()
        );
    }

    #[tokio::test]
    async fn a_withdrawal_by_hand_says_how_much_of_it_the_balance_covered_alone_and_in_a_batch() {
        let world = world();
        stock_joao(&world, 1_000).await;

        register(&world, joao_exit(&world, 600, false))
            .await
            .unwrap();
        world
            .usecase
            .handle_batch(
                &world.actor,
                vec![joao_exit(&world, 600, true), joao_exit(&world, 600, true)],
                None,
            )
            .await
            .unwrap();

        let covered: Vec<_> = world
            .movements
            .events()
            .iter()
            .map(|event| decode::<MovementRegistered>(event).covered_quantity)
            .collect();
        assert_eq!(covered, [None, Some(600), Some(400), Some(0)]);
    }

    #[tokio::test]
    async fn a_member_without_stock_balance_read_learns_a_balance_went_negative_but_not_the_figure()
    {
        let world = world();
        stock_joao(&world, 1_000).await;
        let clerk = member(world.company_id, &["movement:create"]);
        let reader = member(world.company_id, &["movement:create", "stock_balance:read"]);

        let hidden = world
            .usecase
            .handle(&clerk, joao_exit(&world, 1_500, true))
            .await
            .unwrap();
        let shown = world
            .usecase
            .handle(&reader, joao_exit(&world, 100, true))
            .await
            .unwrap();

        assert_eq!(hidden.negative_balances.len(), 1);
        assert!(!hidden.shows_balances);
        assert_eq!(shown.negative_balances[0].quantity, -600);
        assert!(shown.shows_balances);
        let after = world.movements.actions()[1].after.clone().unwrap();
        assert_eq!(after["negative_balances"][0]["quantity"], -500);
    }

    #[tokio::test]
    async fn a_withdrawal_within_the_balance_needs_no_confirmation_and_reports_nothing() {
        let world = world();
        stock_joao(&world, 1_000).await;

        let response = world
            .usecase
            .handle(&world.actor, joao_exit(&world, 1_000, false))
            .await
            .unwrap();

        assert!(response.negative_balances.is_empty());
        assert_eq!(world.movements.balance(joao_soybean(&world)), (0, 0));
    }

    #[tokio::test]
    async fn an_own_withdrawal_past_the_stock_is_refused_until_the_next_release_asks_a_person() {
        let world = world();
        let own_exit = |confirm| RegisterMovementRequest {
            confirm_negative_balance: confirm,
            ..request(MovementKind::Exit, vec![line(&world.soybean, 10)])
        };
        let refused = (
            "insufficient_stock",
            "Saldo insuficiente no estoque da companhia.".to_string(),
        );
        assert_eq!(rule_of(register(&world, own_exit(true)).await), refused);

        let _next_release = crate::enterprise::stock_policy::company_negative::switch_on();
        assert_eq!(
            rule_of(register(&world, own_exit(false)).await),
            (
                "negative_balance_unconfirmed",
                "O estoque da companhia não tem essa quantidade nesse saldo. Se lançar assim, ele fica negativo."
                    .to_string()
            )
        );
        let key = integration(world.company_id, &["movement:create"]);
        for confirm in [false, true] {
            let answer = world.usecase.handle(&key, own_exit(confirm)).await;
            assert_eq!(rule_of(answer.map(|response| response.data)), refused);
        }
        let assistant = owner(world.company_id).with_assistant_connection(Uuid::now_v7());
        let answer = world.usecase.handle(&assistant, own_exit(true)).await;
        assert_eq!(rule_of(answer.map(|response| response.data)), refused);
        let checked = world
            .usecase
            .check_batch(&assistant, vec![own_exit(true)])
            .await;
        let batch = world
            .usecase
            .handle_batch(&assistant, vec![own_exit(true)], Some(Uuid::now_v7()))
            .await;
        for error in [checked.err(), batch.err()] {
            let Some(UseCaseError::AtIndex { index: 0, error }) = error else {
                panic!("expected the first item refused, got {error:?}");
            };
            assert!(matches!(
                *error,
                UseCaseError::StockShortfall {
                    code: "insufficient_stock",
                    ..
                }
            ));
        }

        let response = world
            .usecase
            .handle(&world.actor, own_exit(true))
            .await
            .unwrap();
        assert_eq!(response.negative_balances[0].owner_id, None);
        assert_eq!(response.negative_balances[0].quantity, -10);
    }

    #[tokio::test]
    async fn an_own_loss_or_sale_past_the_stock_is_refused_until_the_next_release_asks_a_person() {
        let world = world();
        let requests = |confirm| {
            [
                RegisterMovementRequest {
                    reason: Some("Quebra".to_string()),
                    confirm_negative_balance: confirm,
                    ..request(MovementKind::Loss, vec![line(&world.soybean, 10)])
                },
                RegisterMovementRequest {
                    confirm_negative_balance: confirm,
                    ..transfer(
                        &world,
                        Some(TransferPurpose::Sale),
                        (None, None),
                        (Some(world.joao), None),
                        10,
                    )
                },
            ]
        };
        for request in requests(true) {
            let (code, _) = rule_of(register(&world, request).await);
            assert_eq!(code, "insufficient_stock");
        }

        let _next_release = crate::enterprise::stock_policy::company_negative::switch_on();
        for request in requests(false) {
            let (code, _) = rule_of(register(&world, request).await);
            assert_eq!(code, "negative_balance_unconfirmed");
        }
        for actor in [
            integration(world.company_id, &["movement:create"]),
            owner(world.company_id).with_assistant_connection(Uuid::now_v7()),
        ] {
            for request in requests(true) {
                let answer = world.usecase.handle(&actor, request).await;
                let (code, _) = rule_of(answer.map(|response| response.data));
                assert_eq!(code, "insufficient_stock");
            }
        }
        assert!(world.movements.actions().is_empty());

        for (request, left) in requests(true).into_iter().zip([-10, -20]) {
            let response = world.usecase.handle(&world.actor, request).await.unwrap();
            assert_eq!(response.negative_balances[0].owner_id, None);
            assert_eq!(response.negative_balances[0].quantity, left);
        }
        assert_eq!(world.movements.balance(joao_soybean(&world)), (10, 0));
    }

    #[tokio::test]
    async fn a_partners_loss_never_goes_negative_even_confirmed() {
        let world = world();
        stock_joao(&world, 1_000).await;
        let loss = RegisterMovementRequest {
            reason: Some("Quebra".to_string()),
            confirm_negative_balance: true,
            ..request(
                MovementKind::Loss,
                vec![MovementLineInput {
                    owner_id: Some(world.joao),
                    ..line(&world.soybean, 1_500)
                }],
            )
        };

        assert_eq!(
            rule_of(register(&world, loss).await),
            ("insufficient_stock", "Saldo insuficiente.".to_string())
        );
        assert_eq!(world.movements.balance(joao_soybean(&world)), (1_000, 0));
    }

    #[tokio::test]
    async fn a_withdrawal_of_a_product_outside_grain_beyond_the_balance_asks_for_confirmation_then_goes_negative()
     {
        let world = world();
        let diesel_exit = |confirm| RegisterMovementRequest {
            confirm_negative_balance: confirm,
            ..request(
                MovementKind::Exit,
                vec![MovementLineInput {
                    owner_id: Some(world.joao),
                    ..line(&world.diesel, 10)
                }],
            )
        };

        let (code, message) = rule_of(register(&world, diesel_exit(false)).await);
        assert_eq!(code, "negative_balance_unconfirmed");
        assert_eq!(
            message,
            "O produtor não tem essa quantidade deste produto no estoque. Se lançar assim, o saldo dele fica negativo."
        );

        let movement = register(&world, diesel_exit(true)).await.unwrap();
        assert_eq!(movement.lines()[0].quantity(), -10);
    }

    #[tokio::test]
    async fn a_sale_that_covers_a_producer_still_needs_the_company_grain() {
        let world = world();

        let (code, message) = rule_of(
            register(
                &world,
                transfer(
                    &world,
                    Some(TransferPurpose::Sale),
                    (None, None),
                    (Some(world.joao), None),
                    600,
                ),
            )
            .await,
        );

        assert_eq!(code, "insufficient_stock");
        assert_eq!(message, "Saldo insuficiente no estoque da companhia.");
    }

    #[tokio::test]
    async fn a_correction_moves_stock_to_another_owner_or_harvest() {
        let mut world = world();
        world.actor = owner(world.company_id);
        stock_joao(&world, 8_000).await;

        let correction = register(
            &world,
            transfer(
                &world,
                Some(TransferPurpose::Correction),
                (Some(world.joao), None),
                (None, Some(world.harvest.id())),
                8_000,
            ),
        )
        .await
        .unwrap();

        assert_eq!(correction.lines()[0].quantity(), -8_000);
        assert_eq!(correction.lines()[1].quantity(), 8_000);
        assert_eq!(
            world
                .movements
                .balance((world.company_id, world.soybean.id(), Some(world.joao), None)),
            (0, 0)
        );
        assert_eq!(
            world.movements.balance((
                world.company_id,
                world.soybean.id(),
                None,
                Some(world.harvest.id())
            )),
            (8_000, 0)
        );
    }

    #[tokio::test]
    async fn a_sale_goes_from_the_company_to_a_partner_in_the_same_harvest() {
        let world = world();
        register(
            &world,
            request(MovementKind::Entry, vec![line(&world.soybean, 1_000)]),
        )
        .await
        .unwrap();

        let sale = register(
            &world,
            transfer(
                &world,
                Some(TransferPurpose::Sale),
                (None, None),
                (Some(world.joao), None),
                600,
            ),
        )
        .await
        .unwrap();
        let wrong = transfer(
            &world,
            Some(TransferPurpose::Sale),
            (Some(world.joao), None),
            (None, None),
            100,
        );

        assert_eq!(sale.transfer_purpose(), Some(TransferPurpose::Sale));
        let event: MovementRegistered = decode(&world.movements.events()[1]);
        assert_eq!(event.transfer_purpose, Some(TransferPurpose::Sale));
        assert_eq!(field_of_after(&world, wrong).await, "transfer_purpose");
    }

    fn priced_sale(world: &World, price_per_sack: i64) -> RegisterMovementRequest {
        RegisterMovementRequest {
            price_per_sack: Some(price_per_sack),
            ..transfer(
                world,
                Some(TransferPurpose::Sale),
                (None, None),
                (Some(world.joao), None),
                3_000_000,
            )
        }
    }

    fn seller(world: &mut World) {
        world.actor = member(world.company_id, &["movement:create", "sale:update"]);
    }

    #[tokio::test]
    async fn a_sale_by_transfer_carries_the_typed_price_to_finance_and_to_the_audit() {
        let mut world = world();
        seller(&mut world);
        register(
            &world,
            request(MovementKind::Entry, vec![line(&world.soybean, 3_000_000)]),
        )
        .await
        .unwrap();

        register(&world, priced_sale(&world, 6_500)).await.unwrap();

        let events = world.movements.events();
        let entry: MovementRegistered = decode(&events[0]);
        let sale: MovementRegistered = decode(&events[1]);
        assert_eq!(entry.price_per_sack, None);
        assert_eq!(sale.price_per_sack, Some(6_500));
        assert_eq!(sale.origin, None);
        let after = world.movements.actions()[1].after.clone().unwrap();
        assert_eq!(after["price_per_sack"], 6_500);
    }

    #[tokio::test]
    async fn a_typed_price_needs_the_permission_to_price_a_sale() {
        let world = world();

        assert!(matches!(
            register(&world, priced_sale(&world, 6_500)).await,
            Err(UseCaseError::Forbidden("sale:update"))
        ));
        assert!(world.movements.actions().is_empty());
    }

    #[tokio::test]
    async fn a_typed_price_is_only_for_a_sale_of_grain_and_worth_at_least_a_cent() {
        let mut world = world();
        seller(&mut world);
        let mut correction = RegisterMovementRequest {
            transfer_purpose: Some(TransferPurpose::Correction),
            ..priced_sale(&world, 6_500)
        };
        correction.lines[0].owner_id = Some(world.joao);
        correction.lines[0].harvest_id = None;
        correction.lines[1].owner_id = Some(world.joao);
        correction.lines[1].harvest_id = Some(world.harvest.id());
        let mut fuel = priced_sale(&world, 6_500);
        for line in &mut fuel.lines {
            line.product_id = world.diesel.id();
        }
        let mut dust = priced_sale(&world, 1);
        for line in &mut dust.lines {
            line.quantity = 1;
        }

        for wrong in [
            correction,
            fuel,
            dust,
            priced_sale(&world, 0),
            priced_sale(&world, i64::MAX),
        ] {
            assert_eq!(field_of(&world, wrong).await, "price_per_sack");
        }
    }

    async fn field_of_after(world: &World, request: RegisterMovementRequest) -> &'static str {
        match register(world, request).await {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_purchase_never_comes_from_here_and_a_transfer_needs_a_purpose() {
        let world = world();

        assert_eq!(
            field_of(
                &world,
                transfer(
                    &world,
                    Some(TransferPurpose::Purchase),
                    (Some(world.joao), None),
                    (None, None),
                    10
                )
            )
            .await,
            "transfer_purpose"
        );
        assert_eq!(
            field_of(
                &world,
                transfer(&world, None, (Some(world.joao), None), (None, None), 10)
            )
            .await,
            "transfer_purpose"
        );
        assert_eq!(
            field_of(
                &world,
                transfer(
                    &world,
                    Some(TransferPurpose::Correction),
                    (None, None),
                    (None, None),
                    10
                )
            )
            .await,
            "transfer_purpose"
        );
    }

    #[tokio::test]
    async fn the_destination_moves_the_same_quantity_of_the_same_product() {
        let mut world = world();
        world.actor = owner(world.company_id);
        let mut uneven = transfer(
            &world,
            Some(TransferPurpose::Correction),
            (Some(world.joao), None),
            (None, None),
            10,
        );
        uneven.lines[1].quantity = 9;
        let mut other_product = transfer(
            &world,
            Some(TransferPurpose::Correction),
            (Some(world.joao), None),
            (None, None),
            10,
        );
        other_product.lines[1].product_id = world.diesel.id();

        assert_eq!(field_of(&world, uneven).await, "lines.1.quantity");
        assert_eq!(field_of(&world, other_product).await, "lines.1.product_id");
    }

    #[tokio::test]
    async fn a_transfer_has_two_lines_and_the_others_one() {
        let world = world();

        assert_eq!(
            field_of(
                &world,
                request(MovementKind::Transfer, vec![line(&world.soybean, 10)])
            )
            .await,
            "lines"
        );
        assert_eq!(
            field_of(
                &world,
                request(
                    MovementKind::Exit,
                    vec![line(&world.soybean, 10), line(&world.soybean, 10)]
                )
            )
            .await,
            "lines"
        );
        assert_eq!(
            field_of(
                &world,
                request(MovementKind::Exit, vec![line(&world.soybean, 0)])
            )
            .await,
            "lines.0.quantity"
        );
    }

    fn to_other_company(
        world: &World,
        product: &Product,
        owner: Option<Uuid>,
    ) -> RegisterMovementRequest {
        request(
            MovementKind::Transfer,
            vec![
                line(&world.soybean, 1_000),
                MovementLineInput {
                    company_id: Some(world.other_company),
                    owner_id: owner,
                    ..line(product, 1_000)
                },
            ],
        )
    }

    #[tokio::test]
    async fn a_transfer_between_companies_of_the_same_owner_moves_the_stock_there() {
        let world = world();
        register(
            &world,
            request(MovementKind::Entry, vec![line(&world.soybean, 5_000)]),
        )
        .await
        .unwrap();

        let movement = register(
            &world,
            to_other_company(&world, &world.other_soybean, Some(world.maria)),
        )
        .await
        .unwrap();

        assert!(movement.is_between_companies());
        assert_eq!(movement.transfer_purpose(), None);
        assert_eq!(
            world.movements.balance(own(&world, &world.soybean)),
            (4_000, 0)
        );
        assert_eq!(
            world.movements.balance((
                world.other_company,
                world.other_soybean.id(),
                Some(world.maria),
                None
            )),
            (1_000, 0)
        );
        let event: MovementRegistered = decode(&world.movements.events()[1]);
        assert_eq!(event.changes[1].company_id, world.other_company);
    }

    #[tokio::test]
    async fn a_transfer_between_companies_has_no_purpose() {
        let world = world();
        register(
            &world,
            request(MovementKind::Entry, vec![line(&world.soybean, 5_000)]),
        )
        .await
        .unwrap();

        assert_eq!(
            field_of_after(
                &world,
                RegisterMovementRequest {
                    transfer_purpose: Some(TransferPurpose::Correction),
                    ..to_other_company(&world, &world.other_soybean, None)
                }
            )
            .await,
            "transfer_purpose"
        );
    }

    #[tokio::test]
    async fn a_transfer_between_companies_needs_the_permission_in_the_destination() {
        let world = world_with(true, false);

        assert!(matches!(
            register(&world, to_other_company(&world, &world.other_soybean, None)).await,
            Err(UseCaseError::Forbidden(ENTRY_EXIT))
        ));
    }

    #[tokio::test]
    async fn only_a_user_transfers_between_companies() {
        let world = world();

        assert!(matches!(
            world
                .usecase
                .handle(
                    &integration(world.company_id, &["movement:create"]),
                    to_other_company(&world, &world.other_soybean, None)
                )
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }

    #[tokio::test]
    async fn companies_of_different_owners_cannot_transfer() {
        let world = world_with(false, true);

        assert!(matches!(
            register(&world, to_other_company(&world, &world.other_soybean, None)).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "companies_not_same_owner",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_destination_product_must_match_the_origin_and_exist_there() {
        let world = world();

        assert!(matches!(
            register(&world, to_other_company(&world, &world.diesel, None)).await,
            Err(UseCaseError::NotFound("product"))
        ));
        assert_eq!(
            field_of(&world, to_other_company(&world, &world.other_diesel, None)).await,
            "lines.1.product_id"
        );
    }

    #[tokio::test]
    async fn the_destination_owner_must_exist_in_the_destination() {
        let world = world();

        assert!(matches!(
            register(
                &world,
                to_other_company(&world, &world.other_soybean, Some(world.joao))
            )
            .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn an_owner_or_buyer_of_another_company_is_not_found() {
        let world = world();
        let foreign_owner = request(
            MovementKind::Entry,
            vec![MovementLineInput {
                owner_id: Some(world.maria),
                ..line(&world.soybean, 10)
            }],
        );
        let foreign_buyer = RegisterMovementRequest {
            counterparty_id: Some(world.maria),
            ..request(MovementKind::Exit, vec![line(&world.soybean, 10)])
        };

        assert!(matches!(
            register(&world, foreign_owner).await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert!(matches!(
            register(&world, foreign_buyer).await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn a_product_of_another_company_is_not_found() {
        let world = world();

        assert!(matches!(
            register(
                &world,
                request(MovementKind::Entry, vec![line(&world.other_soybean, 10)])
            )
            .await,
            Err(UseCaseError::NotFound("product"))
        ));
    }

    #[tokio::test]
    async fn the_used_in_harvest_is_for_exits_and_losses_of_products_that_are_not_grain() {
        let world = world();
        let grain_exit = RegisterMovementRequest {
            used_in_harvest_id: Some(world.harvest.id()),
            ..request(MovementKind::Exit, vec![line(&world.soybean, 10)])
        };
        let entry = RegisterMovementRequest {
            used_in_harvest_id: Some(world.harvest.id()),
            ..entry_of(&world.diesel, 10, 1)
        };
        let missing = RegisterMovementRequest {
            used_in_harvest_id: Some(Uuid::now_v7()),
            ..request(MovementKind::Exit, vec![line(&world.diesel, 10)])
        };

        assert_eq!(field_of(&world, grain_exit).await, "used_in_harvest_id");
        assert_eq!(field_of(&world, entry).await, "used_in_harvest_id");
        assert!(matches!(
            register(&world, missing).await,
            Err(UseCaseError::NotFound("harvest"))
        ));
    }

    #[tokio::test]
    async fn only_an_exit_has_a_buyer() {
        let world = world();

        assert_eq!(
            field_of(
                &world,
                RegisterMovementRequest {
                    counterparty_id: Some(world.joao),
                    ..entry_of(&world.diesel, 10, 1)
                }
            )
            .await,
            "counterparty_id"
        );
    }

    #[tokio::test]
    async fn the_reason_is_personal_data_in_the_audit_record() {
        let world = world();
        register(&world, entry_of(&world.diesel, 1_000, 600))
            .await
            .unwrap();

        register(
            &world,
            RegisterMovementRequest {
                reason: Some("Vazamento no tanque do João".to_string()),
                ..request(MovementKind::Loss, vec![line(&world.diesel, 10)])
            },
        )
        .await
        .unwrap();

        let action = &world.movements.actions()[1];
        assert_eq!(action.personal_fields, ["/reason"]);
        assert_eq!(
            action.after.as_ref().unwrap()["reason"],
            "Vazamento no tanque do João"
        );
    }

    #[tokio::test]
    async fn the_owners_of_both_companies_are_subjects_of_the_audit_record() {
        let world = world();
        stock_joao(&world, 5_000).await;
        let mut moved = to_other_company(&world, &world.other_soybean, Some(world.maria));
        moved.lines[0].owner_id = Some(world.joao);

        register(&world, moved).await.unwrap();

        let mut expected = vec![world.joao, world.maria];
        expected.sort();
        assert_eq!(world.movements.actions()[1].subject_ids, expected);
    }

    #[tokio::test]
    async fn the_buyer_is_a_subject_of_the_audit_record() {
        let world = world();
        register(
            &world,
            request(MovementKind::Entry, vec![line(&world.soybean, 1_000)]),
        )
        .await
        .unwrap();

        register(
            &world,
            RegisterMovementRequest {
                counterparty_id: Some(world.joao),
                ..request(MovementKind::Exit, vec![line(&world.soybean, 400)])
            },
        )
        .await
        .unwrap();

        assert_eq!(world.movements.actions()[1].subject_ids, [world.joao]);
    }

    #[tokio::test]
    async fn a_reversal_never_comes_in_the_request() {
        let world = world();

        assert_eq!(
            field_of(
                &world,
                request(MovementKind::Reversal, vec![line(&world.diesel, 10)])
            )
            .await,
            "kind"
        );
    }

    #[tokio::test]
    async fn a_movement_cannot_happen_in_the_future() {
        let world = world();

        assert_eq!(
            field_of(
                &world,
                RegisterMovementRequest {
                    occurred_at: Some(Utc::now() + Duration::hours(1)),
                    ..entry_of(&world.diesel, 10, 1)
                }
            )
            .await,
            "occurred_at"
        );
    }

    #[tokio::test]
    async fn requires_the_permission_of_entries_and_exits() {
        let world = world();

        assert!(matches!(
            world
                .usecase
                .handle(
                    &member(world.company_id, &["movement:read"]),
                    entry_of(&world.diesel, 10, 1)
                )
                .await,
            Err(UseCaseError::Forbidden(ENTRY_EXIT))
        ));
    }

    fn joao_loss(world: &World) -> RegisterMovementRequest {
        RegisterMovementRequest {
            reason: Some("Quebra".to_string()),
            ..request(
                MovementKind::Loss,
                vec![MovementLineInput {
                    owner_id: Some(world.joao),
                    ..line(&world.soybean, 10)
                }],
            )
        }
    }

    #[tokio::test]
    async fn entries_and_exits_alone_never_allow_a_loss_an_adjustment_or_a_correction() {
        let world = world();
        let clerk = member(world.company_id, &[ENTRY_EXIT]);
        world
            .usecase
            .handle(&clerk, stock_joao_request(&world, 1_000))
            .await
            .unwrap();
        world
            .usecase
            .handle(&clerk, joao_exit(&world, 100, false))
            .await
            .unwrap();

        let refused: [fn(&World) -> RegisterMovementRequest; 3] = [
            joao_loss,
            |world| joao_decrease(world, 10, false),
            |world| joao_correction(world, 10, false),
        ];
        let key = integration(world.company_id, &[ENTRY_EXIT]);
        let assistant =
            member(world.company_id, &[ENTRY_EXIT]).with_assistant_connection(Uuid::now_v7());
        for request in refused {
            for actor in [&clerk, &key, &assistant] {
                assert!(matches!(
                    world.usecase.handle(actor, request(&world)).await,
                    Err(UseCaseError::Forbidden("movement:create"))
                ));
            }
            let batch = || vec![stock_joao_request(&world, 1), request(&world)];
            for refusal in [
                world
                    .usecase
                    .handle_batch(&clerk, batch(), None)
                    .await
                    .err(),
                world.usecase.check_batch(&clerk, batch()).await.err(),
            ] {
                match refusal {
                    Some(UseCaseError::AtIndex { index: 1, error }) => {
                        assert!(matches!(*error, UseCaseError::Forbidden("movement:create")));
                    }
                    other => panic!("expected item 1 forbidden, got {other:?}"),
                }
            }
        }
        assert_eq!(world.movements.actions().len(), 2);
    }

    #[tokio::test]
    async fn who_already_had_movement_create_keeps_every_kind_and_the_owner_can_be_told() {
        let world = world();
        stock_joao(&world, 1_000).await;

        for request in [
            joao_loss(&world),
            joao_decrease(&world, 10, false),
            joao_correction(&world, 10, false),
        ] {
            register(&world, request).await.unwrap();
        }

        let actions = world.movements.actions();
        assert_eq!(actions.len(), 4);
        for action in &actions {
            assert!(crate::STOCK_CHANGE_ACTIONS.contains(&action.action.as_str()));
        }
    }

    #[tokio::test]
    async fn a_correction_between_a_partner_and_the_company_is_only_for_the_owner_with_a_reason() {
        let mut world = world();
        stock_joao(&world, 1_000).await;
        let to_the_company = |reason: Option<&str>| RegisterMovementRequest {
            reason: reason.map(str::to_string),
            ..transfer(
                &world,
                Some(TransferPurpose::Correction),
                (Some(world.joao), None),
                (None, None),
                10,
            )
        };
        let from_the_company = transfer(
            &world,
            Some(TransferPurpose::Correction),
            (None, None),
            (Some(world.joao), None),
            10,
        );
        for request in [to_the_company(Some("Acerto")), from_the_company] {
            assert!(matches!(
                register(&world, request).await,
                Err(UseCaseError::Forbidden("owner"))
            ));
        }
        let (blank, explained) = (to_the_company(Some("  ")), to_the_company(Some("Acerto")));
        world.actor = owner(world.company_id);

        assert_eq!(field_of_after(&world, blank).await, "reason");
        register(&world, explained).await.unwrap();
    }

    #[tokio::test]
    async fn the_owners_assistant_corrects_between_a_partner_and_the_company_and_no_other_does() {
        let world = world();
        stock_joao(&world, 1_000).await;
        let correction = || RegisterMovementRequest {
            reason: Some("Acerto".to_string()),
            ..transfer(
                &world,
                Some(TransferPurpose::Correction),
                (Some(world.joao), None),
                (None, None),
                10,
            )
        };
        let members_assistant =
            member(world.company_id, &[EVERY_MOVEMENT]).with_assistant_connection(Uuid::now_v7());
        let key = integration(world.company_id, &[EVERY_MOVEMENT]);
        let owners_limited_assistant = Actor::assistant(
            None,
            Uuid::now_v7(),
            world.company_id,
            false,
            [ENTRY_EXIT, EVERY_MOVEMENT].map(str::to_string).into(),
            AssistantReach::Only([ENTRY_EXIT, EVERY_MOVEMENT].map(str::to_string).into()),
            Uuid::now_v7(),
        );
        for refused in [members_assistant, key, owners_limited_assistant] {
            assert!(matches!(
                world.usecase.handle(&refused, correction()).await,
                Err(UseCaseError::Forbidden("owner"))
            ));
            assert!(
                world
                    .usecase
                    .check_batch(&refused, vec![correction()])
                    .await
                    .is_err()
            );
        }
        let owners_assistant = owner(world.company_id).with_assistant_connection(Uuid::now_v7());

        world
            .usecase
            .check_batch(&owners_assistant, vec![correction()])
            .await
            .unwrap();
        world
            .usecase
            .handle_batch(&owners_assistant, vec![correction()], Some(Uuid::now_v7()))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_transfer_without_charge_keeps_its_mark_and_needs_a_reason_and_two_partners() {
        let mut world = world();
        let bento = Uuid::now_v7();
        world.usecase.partner_directory = Arc::new(
            FakePartnerDirectory::default()
                .with(world.company_id, world.joao, "João")
                .with(world.company_id, bento, "Bento"),
        );
        stock_joao(&world, 1_000).await;
        let free = |to: Option<Uuid>, reason: &str| RegisterMovementRequest {
            without_charge: true,
            reason: Some(reason.to_string()),
            ..transfer(
                &world,
                Some(TransferPurpose::Correction),
                (Some(world.joao), None),
                (to, None),
                10,
            )
        };

        assert_eq!(
            field_of_after(&world, free(Some(bento), " ")).await,
            "reason"
        );
        let harvest_only = RegisterMovementRequest {
            without_charge: true,
            ..joao_correction(&world, 10, false)
        };
        assert_eq!(field_of_after(&world, harvest_only).await, "without_charge");
        let clerk = member(world.company_id, &[ENTRY_EXIT]);
        assert!(matches!(
            world
                .usecase
                .handle(&clerk, free(Some(bento), "Sacas do motorista"))
                .await,
            Err(UseCaseError::Forbidden("movement:create"))
        ));

        let given = register(&world, free(Some(bento), "Sacas do motorista"))
            .await
            .unwrap();

        assert!(given.is_without_charge());
        let actions = world.movements.actions();
        let after = actions.last().unwrap().after.clone().unwrap();
        assert_eq!(after["without_charge"], true);
        assert_eq!(after["transfer_purpose"], "correction");
    }

    #[tokio::test]
    async fn a_destination_company_that_does_not_exist_is_forbidden() {
        let world = world();
        let mut request = to_other_company(&world, &world.other_soybean, None);
        let unknown = Uuid::now_v7();
        request.lines[1].company_id = Some(unknown);
        let usecase = RegisterMovementUseCase::new(
            world.movements.clone(),
            Arc::new(FakeProductRepository::with(vec![world.soybean.clone()])),
            Arc::new(FakeHarvestRepository::default()),
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(FakeMembershipDirectory::default().allowing(
                unknown,
                world.actor.user_id().unwrap(),
                ENTRY_EXIT,
            )),
            Arc::new(FakeCompanyDirectory::default().with(world.company_id, "11222333000181")),
            Arc::new(FakeHarvestClosingDirectory::default()),
        );

        assert!(matches!(
            usecase.handle(&world.actor, request).await,
            Err(UseCaseError::Forbidden(ENTRY_EXIT))
        ));
    }

    fn removed_meanwhile(
        world: &World,
        product: Option<&Product>,
        harvest: Option<&Harvest>,
    ) -> (Arc<FakeMovementRepository>, RegisterMovementUseCase) {
        let mut stale_products = Vec::new();
        let mut stale_harvests = Vec::new();
        if let Some(product) = product {
            let mut product = product.clone();
            product.remove();
            stale_products.push(product);
        }
        if let Some(harvest) = harvest {
            let mut harvest = harvest.clone();
            harvest.remove();
            stale_harvests.push(harvest);
        }
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_products(&stale_products)
                .with_harvests(&stale_harvests),
        );
        let usecase = RegisterMovementUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![
                world.soybean.clone(),
                world.diesel.clone(),
            ])),
            Arc::new(FakeHarvestRepository::with(vec![world.harvest.clone()])),
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(FakeMembershipDirectory::default()),
            Arc::new(FakeCompanyDirectory::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        );
        (movements, usecase)
    }

    #[tokio::test]
    async fn a_product_removed_while_the_movement_is_registered_is_not_found_and_writes_nothing() {
        let world = world();
        let (movements, usecase) = removed_meanwhile(&world, Some(&world.diesel), None);

        let result = usecase
            .handle(&world.actor, entry_of(&world.diesel, 10, 5))
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("product"))));
        assert!(movements.stored().is_empty());
        assert!(movements.actions().is_empty());
        assert!(movements.events().is_empty());
        assert_eq!(movements.balance(own(&world, &world.diesel)), (0, 0));
    }

    #[tokio::test]
    async fn a_harvest_removed_while_the_movement_is_registered_is_not_found_and_writes_nothing() {
        let world = world();
        let (movements, usecase) = removed_meanwhile(&world, None, Some(&world.harvest));
        let mut grain = line(&world.soybean, 10);
        grain.harvest_id = Some(world.harvest.id());

        let result = usecase
            .handle(&world.actor, request(MovementKind::Entry, vec![grain]))
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("harvest"))));
        assert!(movements.stored().is_empty());
        assert!(movements.actions().is_empty());
        assert!(movements.events().is_empty());
    }

    fn used_exit(world: &World) -> RegisterMovementRequest {
        RegisterMovementRequest {
            used_in_harvest_id: Some(world.harvest.id()),
            ..request(MovementKind::Exit, vec![line(&world.diesel, 10)])
        }
    }

    fn purged_meanwhile(
        world: &World,
        ids: &[Uuid],
    ) -> (Arc<FakeMovementRepository>, RegisterMovementUseCase) {
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_balance(own(world, &world.diesel), 100, 60)
                .with_purged(ids),
        );
        let usecase = RegisterMovementUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![
                world.soybean.clone(),
                world.diesel.clone(),
            ])),
            Arc::new(FakeHarvestRepository::with(vec![world.harvest.clone()])),
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(FakeMembershipDirectory::default()),
            Arc::new(FakeCompanyDirectory::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        );
        (movements, usecase)
    }

    #[tokio::test]
    async fn a_product_purged_while_the_movement_is_registered_is_not_found_and_writes_nothing() {
        let world = world();
        let (movements, usecase) = purged_meanwhile(&world, &[world.diesel.id()]);

        let result = usecase
            .handle(&world.actor, entry_of(&world.diesel, 10, 5))
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("product"))));
        assert!(movements.stored().is_empty());
        assert!(movements.actions().is_empty());
        assert!(movements.events().is_empty());
        assert_eq!(movements.balance(own(&world, &world.diesel)), (100, 60));
    }

    #[tokio::test]
    async fn a_harvest_purged_while_the_movement_is_registered_is_not_found_and_writes_nothing() {
        let world = world();
        let (movements, usecase) = purged_meanwhile(&world, &[world.harvest.id()]);
        let mut grain = line(&world.soybean, 10);
        grain.harvest_id = Some(world.harvest.id());

        let result = usecase
            .handle(&world.actor, request(MovementKind::Entry, vec![grain]))
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("harvest"))));
        assert!(movements.stored().is_empty());
        assert!(movements.actions().is_empty());
        assert!(movements.events().is_empty());
    }

    #[tokio::test]
    async fn a_used_in_harvest_removed_while_the_movement_is_registered_is_not_found_and_writes_nothing()
     {
        let world = world();
        let (movements, usecase) = removed_meanwhile(&world, None, Some(&world.harvest));

        let result = usecase.handle(&world.actor, used_exit(&world)).await;

        assert!(matches!(result, Err(UseCaseError::NotFound("harvest"))));
        assert!(movements.stored().is_empty());
        assert!(movements.actions().is_empty());
        assert!(movements.events().is_empty());
    }

    #[tokio::test]
    async fn a_used_in_harvest_purged_while_the_movement_is_registered_is_not_found_and_writes_nothing()
     {
        let world = world();
        let (movements, usecase) = purged_meanwhile(&world, &[world.harvest.id()]);

        let result = usecase.handle(&world.actor, used_exit(&world)).await;

        assert!(matches!(result, Err(UseCaseError::NotFound("harvest"))));
        assert!(movements.stored().is_empty());
        assert!(movements.actions().is_empty());
        assert!(movements.events().is_empty());
        assert_eq!(movements.balance(own(&world, &world.diesel)), (100, 60));
    }

    fn joao_decrease(world: &World, quantity: i64, confirm: bool) -> RegisterMovementRequest {
        RegisterMovementRequest {
            direction: Some(AdjustmentDirection::Decrease),
            reason: Some("Troca entre parceiros".to_string()),
            confirm_negative_balance: confirm,
            ..request(
                MovementKind::Adjustment,
                vec![MovementLineInput {
                    owner_id: Some(world.joao),
                    ..line(&world.soybean, quantity)
                }],
            )
        }
    }

    fn joao_correction(world: &World, quantity: i64, confirm: bool) -> RegisterMovementRequest {
        RegisterMovementRequest {
            confirm_negative_balance: confirm,
            ..transfer(
                world,
                Some(TransferPurpose::Correction),
                (Some(world.joao), None),
                (Some(world.joao), Some(world.harvest.id())),
                quantity,
            )
        }
    }

    async fn joao_below_zero(world: &World, below: i64) {
        register(world, joao_exit(world, below, true))
            .await
            .unwrap();
        assert_eq!(world.movements.balance(joao_soybean(world)), (-below, 0));
    }

    #[tokio::test]
    async fn ac1_a_confirmed_correction_takes_a_negative_partner_further_below_zero() {
        let world = world();
        joao_below_zero(&world, 1_000).await;

        let response = world
            .usecase
            .handle(&world.actor, joao_correction(&world, 600, true))
            .await
            .unwrap();

        assert_eq!(world.movements.balance(joao_soybean(&world)), (-1_600, 0));
        assert_eq!(
            world.movements.balance((
                world.company_id,
                world.soybean.id(),
                Some(world.joao),
                Some(world.harvest.id())
            )),
            (600, 0)
        );
        assert_eq!(response.negative_balances.len(), 1);
        assert_eq!(response.negative_balances[0].quantity, -1_600);
    }

    #[tokio::test]
    async fn ac1_a_confirmed_correction_takes_a_positive_partner_below_zero() {
        let world = world();
        stock_joao(&world, 1_000).await;

        register(&world, joao_correction(&world, 1_500, true))
            .await
            .unwrap();

        assert_eq!(world.movements.balance(joao_soybean(&world)), (-500, 0));
    }

    #[tokio::test]
    async fn ac2_a_confirmed_decrease_adjustment_takes_a_negative_partner_further_below_zero() {
        let world = world();
        joao_below_zero(&world, 1_000).await;

        let response = world
            .usecase
            .handle(&world.actor, joao_decrease(&world, 600, true))
            .await
            .unwrap();

        assert_eq!(world.movements.balance(joao_soybean(&world)), (-1_600, 0));
        assert_eq!(response.negative_balances[0].quantity, -1_600);
    }

    #[tokio::test]
    async fn ac3_without_the_flag_a_correction_or_decrease_beyond_a_partner_balance_asks_for_confirmation_and_writes_nothing()
     {
        let world = world();
        joao_below_zero(&world, 1_000).await;
        let written = world.movements.actions().len();

        for refused in [
            joao_correction(&world, 600, false),
            joao_decrease(&world, 600, false),
        ] {
            match register(&world, refused).await {
                Err(UseCaseError::StockShortfall {
                    code,
                    field,
                    shortfall,
                    ..
                }) => {
                    assert_eq!(code, "negative_balance_unconfirmed");
                    assert_eq!(field, "lines.0.quantity");
                    assert_eq!(shortfall.owner_id, Some(world.joao));
                    assert_eq!(shortfall.harvest_id, None);
                    assert_eq!(shortfall.unit, "kilogram");
                    assert_eq!((shortfall.current, shortfall.resulting), (-1_000, -1_600));
                }
                other => panic!("expected a shortfall, got {other:?}"),
            }
        }

        assert_eq!(world.movements.actions().len(), written);
        assert_eq!(world.movements.balance(joao_soybean(&world)), (-1_000, 0));
    }

    #[tokio::test]
    async fn ac4_company_stock_refuses_a_correction_or_decrease_beyond_its_balance_even_confirmed()
    {
        let mut world = world();
        world.actor = owner(world.company_id);
        for confirm in [false, true] {
            let correction = RegisterMovementRequest {
                confirm_negative_balance: confirm,
                ..transfer(
                    &world,
                    Some(TransferPurpose::Correction),
                    (None, None),
                    (Some(world.joao), None),
                    600,
                )
            };
            let decrease = RegisterMovementRequest {
                direction: Some(AdjustmentDirection::Decrease),
                reason: Some("Inventário".to_string()),
                confirm_negative_balance: confirm,
                ..request(MovementKind::Adjustment, vec![line(&world.soybean, 600)])
            };
            for refused in [correction, decrease] {
                assert_eq!(
                    rule_of(register(&world, refused).await),
                    (
                        "insufficient_stock",
                        "Saldo insuficiente no estoque da companhia.".to_string()
                    )
                );
            }
        }
        assert!(world.movements.actions().is_empty());
        assert_eq!(world.movements.balance(own(&world, &world.soybean)), (0, 0));
    }

    #[tokio::test]
    async fn an_integration_key_cannot_confirm_a_correction_or_decrease_below_zero_but_still_confirms_an_exit()
     {
        let world = world();
        joao_below_zero(&world, 1_000).await;
        let key = integration(world.company_id, &["movement:create"]);

        for refused in [
            joao_correction(&world, 600, true),
            joao_decrease(&world, 600, true),
        ] {
            let (code, _) = rule_of(
                world
                    .usecase
                    .handle(&key, refused)
                    .await
                    .map(|response| response.data),
            );
            assert_eq!(code, "negative_balance_unconfirmed");
        }
        assert_eq!(world.movements.balance(joao_soybean(&world)), (-1_000, 0));

        world
            .usecase
            .handle(&key, joao_exit(&world, 100, true))
            .await
            .unwrap();
        assert_eq!(world.movements.balance(joao_soybean(&world)), (-1_100, 0));
    }

    #[tokio::test]
    async fn ac13_the_audit_marks_a_confirmed_negative_and_ac6_not_an_ignored_flag() {
        let world = world();
        stock_joao(&world, 1_000).await;

        register(&world, joao_decrease(&world, 400, true))
            .await
            .unwrap();
        register(&world, joao_correction(&world, 1_000, true))
            .await
            .unwrap();

        let actions = world.movements.actions();
        let ignored = actions[1].after.clone().unwrap();
        let confirmed = actions[2].after.clone().unwrap();
        assert!(
            ignored.get("negative_balance_confirmed").is_none(),
            "{ignored}"
        );
        assert_eq!(confirmed["negative_balance_confirmed"], true, "{confirmed}");
        assert!(confirmed.get("channel").is_none(), "{confirmed}");
        assert_eq!(confirmed["negative_balances"][0]["quantity"], -400);
    }

    #[tokio::test]
    async fn an_assistant_connection_cannot_confirm_a_correction_or_decrease_below_zero_on_this_route()
     {
        let world = world();
        joao_below_zero(&world, 1_000).await;
        let written = world.movements.actions().len();
        let assistant = member(world.company_id, &["movement:create", "stock_balance:read"])
            .with_assistant_connection(Uuid::now_v7());

        for refused in [
            joao_correction(&world, 600, true),
            joao_decrease(&world, 600, true),
        ] {
            let (code, _) = rule_of(
                world
                    .usecase
                    .handle(&assistant, refused)
                    .await
                    .map(|response| response.data),
            );
            assert_eq!(code, "negative_balance_unconfirmed");
        }

        assert_eq!(world.movements.actions().len(), written);
        assert_eq!(world.movements.balance(joao_soybean(&world)), (-1_000, 0));
    }

    fn long_reason(world: &World) -> RegisterMovementRequest {
        RegisterMovementRequest {
            reason: Some("a".repeat(201)),
            ..joao_decrease(world, 1, false)
        }
    }

    #[tokio::test]
    async fn ac24a_without_stock_balance_read_the_check_hides_every_balance_outcome_but_keeps_the_field_checks()
     {
        let world = world();
        joao_below_zero(&world, 1_000).await;
        let clerk = member(world.company_id, &["movement:create"]);

        let hidden = world
            .usecase
            .check_batch(&clerk, vec![joao_decrease(&world, 600, false)])
            .await
            .unwrap();
        assert!(!hidden.balance_checked);
        assert!(hidden.balances.is_empty());
        let own_stock = world
            .usecase
            .check_batch(
                &clerk,
                vec![RegisterMovementRequest {
                    direction: Some(AdjustmentDirection::Decrease),
                    reason: Some("Inventário".to_string()),
                    ..request(MovementKind::Adjustment, vec![line(&world.soybean, 600)])
                }],
            )
            .await
            .unwrap();
        assert!(!own_stock.balance_checked);

        match world
            .usecase
            .check_batch(
                &clerk,
                vec![joao_decrease(&world, 1, false), long_reason(&world)],
            )
            .await
        {
            Err(UseCaseError::AtIndex { index, error }) => {
                assert_eq!(index, 1);
                assert!(matches!(
                    *error,
                    UseCaseError::Domain(DomainError::Invalid {
                        field: "reason",
                        ..
                    })
                ));
            }
            other => panic!("expected the reason refused, got {:?}", other.map(|_| ())),
        }
        assert_eq!(world.movements.balance(joao_soybean(&world)), (-1_000, 0));
    }

    #[tokio::test]
    async fn l3_the_check_assumes_the_confirmation_the_write_needs_and_leaves_the_same_balances() {
        let world = world();
        stock_joao(&world, 1_000).await;
        let batch = || {
            vec![
                joao_decrease(&world, 600, false),
                joao_decrease(&world, 600, false),
            ]
        };
        let written = world.movements.actions().len();

        let checked = world
            .usecase
            .check_batch(&world.actor_reading(), batch())
            .await
            .unwrap();
        assert!(checked.balance_checked);
        assert_eq!(checked.balances.len(), 2);
        assert_eq!(
            (
                checked.balances[0].balance.current,
                checked.balances[0].balance.resulting
            ),
            (1_000, 400)
        );
        assert!(!checked.balances[0].below_zero());
        assert!(!checked.balances[0].confirmation_required);
        let below: Vec<_> = checked
            .balances
            .iter()
            .filter(|line| line.below_zero())
            .collect();
        assert_eq!(below.len(), 1);
        let only = below[0];
        assert_eq!((only.balance.index, only.balance.line), (1, 0));
        assert_eq!((only.balance.current, only.balance.resulting), (400, -200));
        assert!(only.confirmation_required);
        assert_eq!(world.movements.actions().len(), written);
        assert_eq!(world.movements.balance(joao_soybean(&world)), (1_000, 0));

        match world
            .usecase
            .handle_batch(&world.actor, batch(), None)
            .await
        {
            Err(UseCaseError::AtIndex { index: 1, error }) => {
                assert!(matches!(
                    *error,
                    UseCaseError::StockShortfall {
                        code: "negative_balance_unconfirmed",
                        ..
                    }
                ));
            }
            other => panic!("expected item 1 unconfirmed, got {:?}", other.map(|_| ())),
        }

        let confirmed = world
            .usecase
            .handle_batch(
                &world.actor,
                vec![
                    joao_decrease(&world, 600, false),
                    joao_decrease(&world, 600, true),
                ],
                None,
            )
            .await
            .unwrap();
        assert_eq!(confirmed.negative_balances[0].0, 1);
        assert_eq!(confirmed.negative_balances[0].1.quantity, -200);
        assert_eq!(world.movements.balance(joao_soybean(&world)), (-200, 0));
    }

    #[tokio::test]
    async fn d6_every_movement_of_an_assistant_batch_audits_its_batch() {
        let world = world();
        joao_below_zero(&world, 1_000).await;
        let batch_id = Uuid::now_v7();
        let assistant = owner(world.company_id).with_assistant_connection(Uuid::now_v7());

        world
            .usecase
            .handle_batch(
                &assistant,
                vec![
                    stock_joao_request(&world, 10),
                    joao_decrease(&world, 600, true),
                ],
                Some(batch_id),
            )
            .await
            .unwrap();

        let actions = world.movements.actions();
        let afters: Vec<_> = actions[actions.len() - 2..]
            .iter()
            .map(|action| action.after.clone().unwrap())
            .collect();
        for after in &afters {
            assert_eq!(after["batch_id"], batch_id.to_string(), "{after}");
        }
        assert_eq!(afters[1]["negative_balance_confirmed"], true);
        assert_eq!(world.movements.balance(joao_soybean(&world)), (-1_590, 0));
    }

    #[tokio::test]
    async fn a_batch_holds_one_to_fifty_movements_and_refuses_an_integration_key() {
        let world = world();
        for requests in [
            Vec::new(),
            (0..51).map(|_| stock_joao_request(&world, 1)).collect(),
        ] {
            match world
                .usecase
                .handle_batch(&world.actor, requests, None)
                .await
            {
                Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                    assert_eq!(field, "movements")
                }
                other => panic!("expected invalid movements, got {:?}", other.map(|_| ())),
            }
        }
        let key = integration(world.company_id, &["movement:create"]);
        assert!(matches!(
            world
                .usecase
                .check_batch(&key, vec![stock_joao_request(&world, 1)])
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(world.movements.actions().is_empty());
    }

    struct SlowCommit(Arc<FakeMovementRepository>);

    #[async_trait::async_trait]
    impl MovementRepository for SlowCommit {
        async fn find_by_id(
            &self,
            company_id: Uuid,
            id: Uuid,
        ) -> Result<Option<Movement>, shared_kernel::RepositoryError> {
            self.0.find_by_id(company_id, id).await
        }

        async fn find_by_origin(
            &self,
            company_id: Uuid,
            origin: MovementOrigin,
        ) -> Result<Vec<Movement>, shared_kernel::RepositoryError> {
            self.0.find_by_origin(company_id, origin).await
        }

        async fn find_moves_of(
            &self,
            company_id: Uuid,
            entry_id: Uuid,
        ) -> Result<Vec<Movement>, shared_kernel::RepositoryError> {
            self.0.find_moves_of(company_id, entry_id).await
        }

        async fn taken_since(
            &self,
            entry: &Movement,
            balance: crate::enterprise::entities::movement::BalanceKey,
            page: &shared_kernel::PageRequest,
        ) -> Result<
            crate::application::repositories::traits::movement_repository::Taken,
            shared_kernel::RepositoryError,
        > {
            self.0.taken_since(entry, balance, page).await
        }

        async fn accept_entry_reversal(
            &self,
            acceptance: &EntryReversalAcceptance,
            action: shared_kernel::events::ActionPerformed,
        ) -> Result<(), shared_kernel::RepositoryError> {
            self.0.accept_entry_reversal(acceptance, action).await
        }

        async fn find_entry_reversal_acceptance(
            &self,
            company_id: Uuid,
            movement_id: Uuid,
            accepted_by: Uuid,
        ) -> Result<Option<EntryReversalAcceptance>, shared_kernel::RepositoryError> {
            self.0
                .find_entry_reversal_acceptance(company_id, movement_id, accepted_by)
                .await
        }

        async fn list(
            &self,
            company_id: Uuid,
            filter: &crate::application::repositories::traits::movement_repository::MovementFilter,
            page: &shared_kernel::PageRequest,
        ) -> Result<shared_kernel::Page<Movement>, shared_kernel::RepositoryError> {
            self.0.list(company_id, filter, page).await
        }

        async fn used_in(
            &self,
            company_id: Uuid,
            harvest_id: Uuid,
        ) -> Result<
            Vec<crate::application::repositories::traits::movement_repository::UsedItem>,
            shared_kernel::RepositoryError,
        > {
            self.0.used_in(company_id, harvest_id).await
        }

        async fn register(
            &self,
            movements: &[Movement],
            inbox: Option<&shared_kernel::events::InboxEntry>,
            records: crate::application::repositories::traits::movement_repository::RecordMovements<
                '_,
            >,
        ) -> Result<Registration, shared_kernel::RepositoryError> {
            self.0.register(movements, inbox, records).await
        }

        async fn register_reversal(
            &self,
            reversals: &[Movement],
            inbox: Option<&shared_kernel::events::InboxEntry>,
            records: crate::application::repositories::traits::movement_repository::RecordMovements<
                '_,
            >,
            accounts: &crate::application::ports::undo_check::UndoAccounts,
        ) -> Result<Registration, shared_kernel::RepositoryError> {
            self.0
                .register_reversal(reversals, inbox, records, accounts)
                .await
        }

        async fn register_exit_reversal(
            &self,
            company_id: Uuid,
            exit_id: Uuid,
            reversals: &[Movement],
            records: crate::application::repositories::traits::movement_repository::RecordMovements<
                '_,
            >,
            accounts: &crate::application::ports::undo_check::UndoAccounts,
        ) -> Result<
            crate::application::repositories::traits::movement_repository::ExitReversal,
            shared_kernel::RepositoryError,
        > {
            self.0
                .register_exit_reversal(company_id, exit_id, reversals, records, accounts)
                .await
        }

        async fn register_accepted(
            &self,
            accepted: crate::application::repositories::traits::movement_repository::AcceptedByFinance,
            movements: &[Movement],
            inbox: &shared_kernel::events::InboxEntry,
            records: crate::application::repositories::traits::movement_repository::RecordMovements<
                '_,
            >,
        ) -> Result<Registration, shared_kernel::RepositoryError> {
            self.0
                .register_accepted(accepted, movements, inbox, records)
                .await
        }

        async fn register_attempt(
            &self,
            movement: &Movement,
            attempt: &shared_kernel::idempotency::Attempt,
            records: crate::application::repositories::traits::movement_repository::RecordMovements<
                '_,
            >,
        ) -> Result<Registration, shared_kernel::RepositoryError> {
            self.0.register_attempt(movement, attempt, records).await
        }

        async fn find_attempt(
            &self,
            attempt: &shared_kernel::idempotency::Attempt,
        ) -> Result<Option<shared_kernel::idempotency::Stored>, shared_kernel::RepositoryError>
        {
            self.0.find_attempt(attempt).await
        }

        async fn register_batch(
            &self,
            movements: &[Movement],
            records: crate::application::repositories::traits::movement_repository::RecordMovements<
                '_,
            >,
            limits: BatchLimits,
        ) -> Result<Registration, shared_kernel::RepositoryError> {
            let registered = self.0.register_batch(movements, records, limits).await;
            tokio::time::sleep(limits.deadline * 5).await;
            registered
        }

        async fn check_register(
            &self,
            movements: &[Movement],
            records: crate::application::repositories::traits::movement_repository::RecordMovements<
                '_,
            >,
            limits: BatchLimits,
        ) -> Result<Checked, shared_kernel::RepositoryError> {
            self.0.check_register(movements, records, limits).await
        }

        async fn answer(
            &self,
            inbox: &shared_kernel::events::InboxEntry,
            events: &[shared_kernel::events::EventEnvelope],
        ) -> Result<bool, shared_kernel::RepositoryError> {
            self.0.answer(inbox, events).await
        }
    }

    #[tokio::test]
    async fn s2_l1_a_batch_whose_commit_outlasts_the_deadline_is_answered_registered_never_nothing_written()
     {
        let world = world();
        let usecase = RegisterMovementUseCase::new(
            Arc::new(SlowCommit(world.movements.clone())),
            Arc::new(FakeProductRepository::with(vec![world.soybean.clone()])),
            Arc::new(FakeHarvestRepository::default()),
            Arc::new(FakePartnerDirectory::default().with(world.company_id, world.joao, "João")),
            Arc::new(FakeMembershipDirectory::default()),
            Arc::new(FakeCompanyDirectory::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
        .with_limits(BatchLimits {
            lock_timeout: std::time::Duration::from_millis(5),
            deadline: std::time::Duration::from_millis(10),
        });

        let registered = usecase
            .handle_batch(&world.actor, vec![stock_joao_request(&world, 10)], None)
            .await
            .unwrap();

        assert_eq!(registered.data.len(), 1);
        assert_eq!(world.movements.balance(joao_soybean(&world)), (10, 0));
    }

    #[tokio::test]
    async fn f2_a_one_item_batch_refused_on_a_balance_still_names_its_index() {
        let world = world();
        joao_below_zero(&world, 1_000).await;

        for result in [
            world
                .usecase
                .handle_batch(&world.actor, vec![joao_decrease(&world, 600, false)], None)
                .await
                .map(|_| ()),
            world
                .usecase
                .check_batch(
                    &world.actor_reading(),
                    vec![RegisterMovementRequest {
                        direction: Some(AdjustmentDirection::Decrease),
                        reason: Some("Inventário".to_string()),
                        ..request(MovementKind::Adjustment, vec![line(&world.soybean, 600)])
                    }],
                )
                .await
                .map(|_| ()),
        ] {
            assert!(
                matches!(result, Err(UseCaseError::AtIndex { index: 0, .. })),
                "{result:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_member_never_adds_to_a_partners_balance_below_zero_and_the_owner_may() {
        let world = world();
        let debt = |harvest_id| {
            (
                world.company_id,
                world.soybean.id(),
                Some(world.joao),
                harvest_id,
            )
        };
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_products(std::slice::from_ref(&world.soybean))
                .with_balance(debt(None), -500, 0)
                .with_balance(debt(Some(world.harvest.id())), 900, 0),
        );
        let usecase = RegisterMovementUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![world.soybean.clone()])),
            Arc::new(FakeHarvestRepository::with(vec![world.harvest.clone()])),
            Arc::new(FakePartnerDirectory::default().with(world.company_id, world.joao, "João")),
            Arc::new(FakeMembershipDirectory::default()),
            Arc::new(FakeCompanyDirectory::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        );
        let joao = |harvest_id| MovementLineInput {
            owner_id: Some(world.joao),
            harvest_id,
            ..line(&world.soybean, 100)
        };
        let entry = || request(MovementKind::Entry, vec![joao(None)]);
        let increase = || RegisterMovementRequest {
            direction: Some(AdjustmentDirection::Increase),
            reason: Some("Contagem".to_string()),
            ..request(MovementKind::Adjustment, vec![joao(None)])
        };
        let other_harvest = || RegisterMovementRequest {
            transfer_purpose: Some(TransferPurpose::Correction),
            ..request(
                MovementKind::Transfer,
                vec![joao(Some(world.harvest.id())), joao(None)],
            )
        };

        for refused in [entry(), increase(), other_harvest()] {
            let result = usecase.handle(&world.actor, refused).await;
            assert!(matches!(result, Err(UseCaseError::ForbiddenBecause { .. })));
        }
        assert!(movements.actions().is_empty());

        usecase
            .handle(&owner(world.company_id), entry())
            .await
            .unwrap();
        assert_eq!(movements.balance(debt(None)), (-400, 0));
    }

    fn closing(world: &mut World, company_id: Uuid, harvest_id: Uuid) {
        world.usecase.harvest_closings =
            Arc::new(FakeHarvestClosingDirectory::default().closed(company_id, harvest_id));
    }

    fn assert_harvest_closed(error: UseCaseError, harvest_id: Uuid) {
        match error {
            UseCaseError::Refused {
                code,
                message,
                harvest_id: refused,
                ..
            } => {
                assert_eq!(code, "harvest_closing_in_force");
                assert_eq!(refused, Some(harvest_id));
                assert_eq!(
                    message,
                    "A safra Soja 2025/26 está fechada. Reabra o fechamento da safra antes de registrar este movimento."
                );
            }
            other => panic!("expected the closed harvest, got {other:?}"),
        }
    }

    fn of_the_harvest(world: &World, owner_id: Option<Uuid>) -> MovementLineInput {
        MovementLineInput {
            owner_id,
            harvest_id: Some(world.harvest.id()),
            ..line(&world.soybean, 100)
        }
    }

    /// João takes his soybean out of `world.harvest`.
    fn withdrawal(world: &World) -> RegisterMovementRequest {
        RegisterMovementRequest {
            confirm_negative_balance: true,
            ..request(
                MovementKind::Exit,
                vec![of_the_harvest(world, Some(world.joao))],
            )
        }
    }

    /// What else a person types in `world.harvest`, one of each kind.
    fn typed_besides_a_withdrawal(world: &World) -> Vec<RegisterMovementRequest> {
        let of = |owner_id| of_the_harvest(world, owner_id);
        let reason = Some("Contagem".to_string());
        let adjustment = |direction| RegisterMovementRequest {
            direction: Some(direction),
            reason: reason.clone(),
            ..request(MovementKind::Adjustment, vec![of(None)])
        };
        vec![
            request(MovementKind::Entry, vec![of(None)]),
            request(MovementKind::Entry, vec![of(None)]),
            request(MovementKind::Exit, vec![of(None)]),
            RegisterMovementRequest {
                reason: reason.clone(),
                ..request(MovementKind::Loss, vec![of(None)])
            },
            adjustment(AdjustmentDirection::Increase),
            adjustment(AdjustmentDirection::Decrease),
            request(MovementKind::Entry, vec![of(Some(world.joao))]),
            RegisterMovementRequest {
                transfer_purpose: Some(TransferPurpose::Correction),
                ..request(
                    MovementKind::Transfer,
                    vec![
                        of(Some(world.joao)),
                        MovementLineInput {
                            harvest_id: None,
                            ..of(Some(world.joao))
                        },
                    ],
                )
            },
        ]
    }

    #[tokio::test]
    async fn est_p6_a_closed_harvest_refuses_the_withdrawal_typed_by_hand_and_writes_nothing() {
        let mut world = world();
        let (company_id, harvest_id) = (world.company_id, world.harvest.id());
        closing(&mut world, company_id, harvest_id);

        let refused = register(&world, withdrawal(&world)).await.unwrap_err();

        assert_harvest_closed(refused, harvest_id);
        assert!(world.movements.stored().is_empty());
        assert!(world.movements.actions().is_empty());
    }

    #[tokio::test]
    async fn a_closed_harvest_still_takes_everything_else_typed_by_hand() {
        let mut world = world();
        let (company_id, harvest_id) = (world.company_id, world.harvest.id());
        closing(&mut world, company_id, harvest_id);
        let typed = typed_besides_a_withdrawal(&world);
        let expected = typed.len();

        for typed in typed {
            register(&world, typed).await.unwrap();
        }

        assert_eq!(world.movements.stored().len(), expected);
    }

    #[tokio::test]
    async fn est_p6_the_batch_and_its_check_refuse_a_closed_harvest_naming_the_item() {
        let mut world = world();
        let (company_id, harvest_id) = (world.company_id, world.harvest.id());
        closing(&mut world, company_id, harvest_id);
        let batch = || {
            vec![
                request(MovementKind::Entry, vec![of_the_harvest(&world, None)]),
                withdrawal(&world),
            ]
        };

        let written = world
            .usecase
            .handle_batch(&world.actor, batch(), None)
            .await;
        let checked = world.usecase.check_batch(&world.actor, batch()).await;

        for error in [written.err().unwrap(), checked.err().unwrap()] {
            match error {
                UseCaseError::AtIndex { index, error } => {
                    assert_eq!(index, 1);
                    assert_harvest_closed(*error, harvest_id);
                }
                other => panic!("expected the item's index, got {other:?}"),
            }
        }
        assert!(world.movements.stored().is_empty());
    }

    #[tokio::test]
    async fn est_p6_another_harvest_or_company_closed_changes_nothing_here() {
        let mut world = world();
        for (company_id, harvest_id) in [
            (world.company_id, world.corn_harvest.id()),
            (world.other_company, world.harvest.id()),
        ] {
            closing(&mut world, company_id, harvest_id);
            let entry = request(
                MovementKind::Entry,
                vec![of_the_harvest(&world, Some(world.joao))],
            );
            register(&world, entry).await.unwrap();
            register(&world, withdrawal(&world)).await.unwrap();
        }
        assert_eq!(world.movements.stored().len(), 4);
    }

    #[tokio::test]
    async fn est_p6_without_the_permission_the_closing_is_never_asked() {
        let mut world = world();
        world.actor = member(world.company_id, &["movement:read"]);
        let closings = Arc::new(
            FakeHarvestClosingDirectory::default().closed(world.company_id, world.harvest.id()),
        );
        world.usecase.harvest_closings = closings.clone();

        assert!(matches!(
            register(&world, withdrawal(&world)).await,
            Err(UseCaseError::Forbidden("stock_entry_exit:create"))
        ));

        assert!(closings.asked().is_empty());
    }
}
