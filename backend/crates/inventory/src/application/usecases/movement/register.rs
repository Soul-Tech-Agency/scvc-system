use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::value_objects::{MovementKind, TransferPurpose, capped_money};
use shared_kernel::{
    Actor, CallerKind, DomainError, RepositoryError, StockShortfall, UseCaseError,
};
use uuid::Uuid;

use super::{
    INSUFFICIENT_STOCK, NEGATIVE_BALANCE_UNCONFIRMED, balance_overflow, movement_action,
    movement_batch_action, movement_labels, movement_registered, registered, single,
};
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::harvest_closing_directory::{
    ClosingCoverLine, HarvestClosingDirectory,
};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
pub use crate::application::repositories::traits::movement_repository::BatchLimits;
use crate::application::repositories::traits::movement_repository::{
    Checked, MovementRecords, MovementRepository, NegativeBalance, Registration, Shortfall,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::{Labels, rule};
use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
use crate::enterprise::entities::product::Product;
use crate::enterprise::value_objects::movement::adjustment_direction::AdjustmentDirection;
use crate::enterprise::value_objects::movement::closing_cover::{CoverRefusal, NegativeCover};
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
    pub covers_closing_id: Option<Uuid>,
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

/// ADR 0031 D2 and ADR 0052 D1: on this route an integration key (L-2,
/// pending the user, written on "refuse") and an assistant connection
/// (Ferrolho S1 M-1: its preview shows no balance line) cannot confirm a
/// negative balance on a `Correction` transfer, a decrease adjustment, or any
/// movement that takes from the company's own stock; a manual exit of a
/// partner keeps today's confirmation.
fn may_confirm(actor: &Actor, kind: MovementKind, takes_from_company: bool) -> bool {
    let caller = actor.caller();
    let restricted = matches!(caller.kind(), CallerKind::Integration(_))
        || caller.assistant_connection_id().is_some();
    !(restricted
        && (takes_from_company
            || matches!(kind, MovementKind::Transfer | MovementKind::Adjustment)))
}

const COMPANY_NEGATIVE_IN_HARVEST: &str = "O estoque da companhia não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.";
const COMPANY_NEGATIVE_WITHOUT_HARVEST: &str = "O estoque da companhia não tem essa quantidade no saldo sem safra. Se lançar assim, o saldo dele fica negativo.";

pub const MAX_BATCH: usize = 50;
pub const NEGATIVE_COVER_NOT_CHOSEN: &str = "negative_cover_not_chosen";
pub const NEGATIVE_COVER_SETTLED: &str = "negative_cover_settled";
pub const NEGATIVE_COVER_EXCEEDS: &str = "negative_cover_exceeds";
const COVERS_CLOSING_ID: &str = "covers_closing_id";
const SACK_GRAMS: i128 = 60_000;

const HUNDREDTH_OF_A_SACK: i64 = 600;

/// A non-negative scaled integer in pt-BR with `decimals` decimals
/// ("1.234,56").
fn pt_br(scaled: i128, decimals: u32) -> String {
    let unit = 10_i128.pow(decimals);
    let digits = (scaled / unit).to_string();
    let mut whole = String::new();
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && (digits.len() - position).is_multiple_of(3) {
            whole.push('.');
        }
        whole.push(digit);
    }
    format!(
        "{whole},{:0width$}",
        scaled % unit,
        width = decimals as usize
    )
}

/// A quantity in grams as sacas of 60 kg with two decimals ("406,90"),
/// rounded half up.
fn sacks(grams: i64) -> String {
    pt_br(
        (i128::from(grams).abs() * 100 + SACK_GRAMS / 2) / SACK_GRAMS,
        2,
    )
}

/// ADR 0052 A7.1 R3: sacas rounded down to 0,01 sc, so the figure is always
/// accepted when typed.
fn sacks_down(grams: i64) -> String {
    pt_br(i128::from(grams).abs() * 100 / SACK_GRAMS, 2)
}

/// A quantity in grams as kg with three decimals ("24.414,001").
fn kilograms(grams: i64) -> String {
    pt_br(i128::from(grams).abs(), 3)
}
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

fn contention(error: RepositoryError) -> UseCaseError {
    match error {
        RepositoryError::Conflict(code) if code == CONTENTION => contended(),
        other => UseCaseError::Repository(other),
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
                        if shortfall.harvest_id.is_some() {
                            COMPANY_NEGATIVE_IN_HARVEST
                        } else {
                            COMPANY_NEGATIVE_WITHOUT_HARVEST
                        }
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
    stock_shortfall_at(
        actor,
        product,
        (code, message, quantity_field(shortfall.line)),
        shortfall,
    )
}

fn stock_shortfall_at(
    actor: &Actor,
    product: Option<&Product>,
    (code, message, field): (&'static str, &str, &'static str),
    shortfall: Shortfall,
) -> UseCaseError {
    UseCaseError::StockShortfall {
        code,
        message: message.to_string(),
        field,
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
        actor.require("movement:create")?;
        let kind = request.kind;
        let requested = request.confirm_negative_balance;
        let covers = request.covers_closing_id;
        let (movement, product) = self.prepare(actor, request, requested).await?;
        let movement = match covers {
            Some(closing_id) => {
                let cover = self
                    .negative_cover(actor.company_id(), closing_id, &movement, &product)
                    .await?;
                movement.covering_negative(Some(cover))
            }
            None => movement,
        };
        let takes_from_company = movement
            .lines()
            .iter()
            .any(|line| line.quantity() < 0 && line.owner_id().is_none());
        let allowed = may_confirm(actor, kind, takes_from_company);
        let movement = movement.confirming_negative_balance(requested && allowed);
        let company_id = actor.company_id();
        let category = product.category().category();
        let records = |saved: &[Movement], negatives: &[NegativeBalance]| MovementRecords {
            actions: saved
                .iter()
                .map(|movement| movement_action(actor, "register", movement, negatives))
                .collect(),
            events: saved
                .iter()
                .map(|movement| movement_registered(actor, movement, category, None))
                .collect(),
        };
        let own_stock = movement.first_line().owner_id().is_none();
        let registration = self
            .movement_repository
            .register(std::slice::from_ref(&movement), None, &records)
            .await?;
        let (saved, negative_balances) = match registration {
            Registration::NegativeUnconfirmed(shortfall)
                if !allowed && shortfall.owner_id.is_none() =>
            {
                return Err(refusal(
                    actor,
                    std::slice::from_ref(&product),
                    Registration::InsufficientStock(shortfall),
                    false,
                ));
            }
            Registration::NegativeUnconfirmed(_) | Registration::InsufficientStock(_) => {
                return Err(refusal(
                    actor,
                    std::slice::from_ref(&product),
                    registration,
                    false,
                ));
            }
            Registration::CoverRefused(shortfall, refused) => {
                return Err(self
                    .cover_refusal(
                        actor,
                        &product,
                        (movement.first_line().quantity(), shortfall),
                        refused,
                    )
                    .await?);
            }
            other => registered(other).map_err(|error| own_stock_message(error, own_stock))?,
        };
        let movement = single(saved)?;
        let labels = movement_labels(
            self.product_repository.as_ref(),
            self.harvest_repository.as_ref(),
            self.partner_directory.as_ref(),
            company_id,
            std::slice::from_ref(&movement),
        )
        .await?;

        Ok(RegisterMovementResponse {
            data: movement,
            labels,
            negative_balances,
            shows_balances: actor.has("stock_balance:read"),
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
                .map(|(movement, category)| movement_registered(actor, movement, category, None))
                .collect(),
        };
        let registration = self
            .movement_repository
            .register_batch(&movements, &records, self.limits)
            .await
            .map_err(contention)?;
        let (saved, negatives) = match registration {
            Registration::Registered(saved, negatives) => (saved, negatives),
            refused => return Err(refusal(actor, &products, refused, true)),
        };
        let labels = movement_labels(
            self.product_repository.as_ref(),
            self.harvest_repository.as_ref(),
            self.partner_directory.as_ref(),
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
                .map(|(movement, category)| movement_registered(actor, movement, category, None))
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
            Checked::Refused(refused) => Err(refusal(actor, &products, refused, true)),
        }
    }

    async fn prepare_batch(
        &self,
        actor: &Actor,
        requests: Vec<RegisterMovementRequest>,
    ) -> Result<(Vec<Movement>, Vec<Product>), UseCaseError> {
        actor.require("movement:create")?;
        if matches!(actor.caller().kind(), CallerKind::Integration(_)) {
            return Err(UseCaseError::Forbidden("movement:create"));
        }
        if requests.is_empty() || requests.len() > MAX_BATCH {
            return Err(invalid("movements", "Um lote tem de 1 a 50 movimentos."));
        }
        let mut movements = Vec::with_capacity(requests.len());
        let mut products = Vec::with_capacity(requests.len());
        for (index, request) in requests.into_iter().enumerate() {
            if request.covers_closing_id.is_some() {
                return Err(invalid(
                    COVERS_CLOSING_ID,
                    "A entrada que cobre o saldo negativo de um fechamento é lançada sozinha, não em lote.",
                )
                .at_index(index));
            }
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
        let company_id = actor.company_id();
        let kind = request.kind;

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

        let movement = Movement::new(MovementDraft {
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
        .confirming_negative_balance(confirm);
        Ok((movement, product))
    }

    /// ADR 0052 A7: the closing's "Cobrir com entrada" line this increase
    /// adjustment of the company's own grain covers, in its harvest.
    async fn negative_cover(
        &self,
        company_id: Uuid,
        closing_id: Uuid,
        movement: &Movement,
        product: &Product,
    ) -> Result<NegativeCover, UseCaseError> {
        let line = movement.first_line();
        if movement.kind() != MovementKind::Adjustment
            || line.quantity() <= 0
            || line.owner_id().is_some()
            || !product.is_grain()
        {
            return Err(invalid(
                COVERS_CLOSING_ID,
                "Só um ajuste de «Aumentar o saldo» do estoque da companhia, de um grão, cobre o saldo negativo de um fechamento.",
            ));
        }
        match self
            .harvest_closings
            .cover_line(company_id, closing_id, product.id())
            .await?
        {
            ClosingCoverLine::ClosingNotFound => Err(UseCaseError::NotFound("harvest_closing")),
            ClosingCoverLine::Cover {
                harvest_id,
                negative_quantity,
            } if line.harvest_id() == Some(harvest_id) => {
                Ok(NegativeCover::new(closing_id, negative_quantity))
            }
            ClosingCoverLine::Cover { .. } | ClosingCoverLine::NotCover => Err(rule(
                NEGATIVE_COVER_NOT_CHOSEN,
                &format!(
                    "Este fechamento não tem saldo negativo de {} para cobrir com entrada.",
                    product.name()
                ),
            )),
        }
    }

    async fn cover_refusal(
        &self,
        actor: &Actor,
        product: &Product,
        (quantity, shortfall): (i64, Shortfall),
        refused: CoverRefusal,
    ) -> Result<UseCaseError, UseCaseError> {
        let harvest = match shortfall.harvest_id {
            Some(harvest_id) => self
                .harvest_repository
                .find_by_id(actor.company_id(), harvest_id)
                .await?
                .map(|harvest| harvest.name().trim().to_string())
                .filter(|name| !name.is_empty())
                .map(|name| format!(" na safra {name}"))
                .unwrap_or_default(),
            None => String::new(),
        };
        let product_name = product.name();
        let (code, message, field) = match refused {
            CoverRefusal::Settled => (
                NEGATIVE_COVER_SETTLED,
                format!(
                    "O saldo negativo de {product_name}{harvest} já foi coberto. Não há mais entrada a lançar por este fechamento."
                ),
                COVERS_CLOSING_ID,
            ),
            CoverRefusal::Exceeds { remaining } => {
                let (entry, left) = if quantity.saturating_sub(remaining) < HUNDREDTH_OF_A_SACK {
                    (
                        format!("{} kg", kilograms(quantity)),
                        format!("{} kg", kilograms(remaining)),
                    )
                } else {
                    (
                        format!("{} sc", sacks(quantity)),
                        format!("{} sc", sacks_down(remaining)),
                    )
                };
                let field = quantity_field(shortfall.line);
                if !actor.has("stock_balance:read") {
                    return Ok(UseCaseError::FieldRule {
                        code: NEGATIVE_COVER_EXCEEDS,
                        field,
                        message: format!(
                            "A entrada de {} sc passa do que falta cobrir do saldo negativo de {product_name}{harvest}.",
                            sacks(quantity)
                        ),
                    });
                }
                (
                    NEGATIVE_COVER_EXCEEDS,
                    format!(
                        "A entrada de {entry} passa do que falta cobrir do saldo negativo de {product_name}{harvest}: {left}. Lance no máximo {left}."
                    ),
                    field,
                )
            }
        };
        Ok(stock_shortfall_at(
            actor,
            Some(product),
            (code, &message, field),
            shortfall,
        ))
    }

    async fn check_destination_company(
        &self,
        actor: &Actor,
        destination: Uuid,
    ) -> Result<(), UseCaseError> {
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;
        if !self
            .membership_directory
            .allows(destination, user_id, "movement:create")
            .await?
        {
            return Err(UseCaseError::Forbidden("movement:create"));
        }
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
            _ => Err(UseCaseError::Forbidden("movement:create")),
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
        decode, diesel, integration, member, soybean, soybean_harvest,
    };
    use crate::enterprise::entities::harvest::Harvest;
    use crate::enterprise::value_objects::crop::Crop;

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

    type Closings = (FakeHarvestClosingDirectory, Option<i64>);

    fn world_with(same_owner: bool, member_of_other: bool) -> World {
        world_built(same_owner, member_of_other, |_, _, _| {
            (FakeHarvestClosingDirectory::default(), None)
        })
    }

    fn world_built(
        same_owner: bool,
        member_of_other: bool,
        closings: impl FnOnce(Uuid, &Product, &Harvest) -> Closings,
    ) -> World {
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
        let (closings, own_balance) = closings(company_id, &soybean, &harvest);
        let mut movements = FakeMovementRepository::default().with_products(&[
            soybean.clone(),
            diesel.clone(),
            other_soybean.clone(),
            other_diesel.clone(),
        ]);
        if let Some(quantity) = own_balance {
            movements = movements.with_balance(
                (company_id, soybean.id(), None, Some(harvest.id())),
                quantity,
                0,
            );
        }
        let movements = Arc::new(movements);
        let mut memberships = FakeMembershipDirectory::default();
        if member_of_other {
            memberships =
                memberships.allowing(other_company, actor.user_id().unwrap(), "movement:create");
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
            Arc::new(closings),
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
            kind,
            transfer_purpose: None,
            direction: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: None,
            lines,
            confirm_negative_balance: false,
            covers_closing_id: None,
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
        let world = world();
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
    async fn a_loss_never_goes_negative_even_confirmed() {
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
        let world = world();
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
        let world = world();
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
            Err(UseCaseError::Forbidden("movement:create"))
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
    async fn requires_movement_create() {
        let world = world();

        assert!(matches!(
            world
                .usecase
                .handle(
                    &member(world.company_id, &["movement:read"]),
                    entry_of(&world.diesel, 10, 1)
                )
                .await,
            Err(UseCaseError::Forbidden("movement:create"))
        ));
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
                "movement:create",
            )),
            Arc::new(FakeCompanyDirectory::default().with(world.company_id, "11222333000181")),
            Arc::new(FakeHarvestClosingDirectory::default()),
        );

        assert!(matches!(
            usecase.handle(&world.actor, request).await,
            Err(UseCaseError::Forbidden("movement:create"))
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

    fn company_correction(world: &World, quantity: i64, confirm: bool) -> RegisterMovementRequest {
        RegisterMovementRequest {
            confirm_negative_balance: confirm,
            ..transfer(
                world,
                Some(TransferPurpose::Correction),
                (None, None),
                (Some(world.joao), None),
                quantity,
            )
        }
    }

    fn company_decrease(
        product: &Product,
        harvest_id: Option<Uuid>,
        quantity: i64,
        confirm: bool,
    ) -> RegisterMovementRequest {
        RegisterMovementRequest {
            direction: Some(AdjustmentDirection::Decrease),
            reason: Some("Inventário".to_string()),
            confirm_negative_balance: confirm,
            ..request(
                MovementKind::Adjustment,
                vec![MovementLineInput {
                    harvest_id,
                    ..line(product, quantity)
                }],
            )
        }
    }

    fn company_exit(
        world: &World,
        product: &Product,
        quantity: i64,
        confirm: bool,
    ) -> RegisterMovementRequest {
        RegisterMovementRequest {
            counterparty_id: Some(world.joao),
            confirm_negative_balance: confirm,
            ..request(MovementKind::Exit, vec![line(product, quantity)])
        }
    }

    fn company_grain_requests(
        world: &World,
        quantity: i64,
        confirm: bool,
    ) -> [RegisterMovementRequest; 3] {
        [
            company_correction(world, quantity, confirm),
            company_decrease(&world.soybean, None, quantity, confirm),
            company_exit(world, &world.soybean, quantity, confirm),
        ]
    }

    #[tokio::test]
    async fn ac2_the_company_grain_beyond_its_balance_asks_for_confirmation_with_its_numbers_and_writes_nothing()
     {
        let world = world();
        register(&world, entry_of(&world.soybean, 400, 0))
            .await
            .unwrap();
        let written = world.movements.actions().len();
        let published = world.movements.events().len();

        for refused in company_grain_requests(&world, 1_000, false) {
            match register(&world, refused).await {
                Err(UseCaseError::StockShortfall {
                    code,
                    message,
                    field,
                    shortfall,
                    ..
                }) => {
                    assert_eq!(code, "negative_balance_unconfirmed");
                    assert_eq!(message, COMPANY_NEGATIVE_WITHOUT_HARVEST);
                    assert_eq!(field, "lines.0.quantity");
                    assert_eq!(shortfall.owner_id, None);
                    assert_eq!(shortfall.product_id, world.soybean.id());
                    assert_eq!(shortfall.harvest_id, None);
                    assert_eq!((shortfall.current, shortfall.resulting), (400, -600));
                }
                other => panic!("expected a shortfall, got {other:?}"),
            }
        }

        assert_eq!(world.movements.actions().len(), written);
        assert_eq!(world.movements.events().len(), published);
        assert_eq!(
            world.movements.balance(own(&world, &world.soybean)),
            (400, 0)
        );
    }

    #[tokio::test]
    async fn ac8_the_company_text_names_the_harvest_when_the_balance_has_one() {
        let world = world();

        match register(
            &world,
            company_decrease(&world.soybean, Some(world.harvest.id()), 1_000, false),
        )
        .await
        {
            Err(UseCaseError::StockShortfall {
                message, shortfall, ..
            }) => {
                assert_eq!(message, COMPANY_NEGATIVE_IN_HARVEST);
                assert_eq!(shortfall.harvest_id, Some(world.harvest.id()));
                assert_eq!((shortfall.current, shortfall.resulting), (0, -1_000));
            }
            other => panic!("expected a shortfall, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn ac1_ac3_ac14_confirmed_company_grain_movements_go_negative_and_the_audit_says_so() {
        let world = world();
        register(&world, entry_of(&world.soybean, 400, 0))
            .await
            .unwrap();

        for confirmed in company_grain_requests(&world, 1_000, true) {
            register(&world, confirmed).await.unwrap();
        }

        assert_eq!(
            world.movements.balance(own(&world, &world.soybean)),
            (-2_600, 0)
        );
        assert_eq!(world.movements.balance(joao_soybean(&world)), (1_000, 0));
        let actions = world.movements.actions();
        for (action, resulting) in actions[1..].iter().zip([-600, -1_600, -2_600]) {
            let after = action.after.clone().unwrap();
            assert_eq!(after["negative_balance_confirmed"], true, "{after}");
            assert!(
                after["negative_balances"][0]["owner_id"].is_null(),
                "{after}"
            );
            assert_eq!(
                after["negative_balances"][0]["quantity"], resulting,
                "{after}"
            );
        }
        let exit: MovementRegistered = decode(&world.movements.events()[3]);
        assert_eq!(exit.kind, MovementKind::Exit);
        assert_eq!(exit.counterparty_id, Some(world.joao));
    }

    #[tokio::test]
    async fn ac5_the_company_stock_outside_grain_refuses_even_confirmed() {
        let world = world();
        register(&world, entry_of(&world.diesel, 100, 60))
            .await
            .unwrap();
        let written = world.movements.actions().len();

        for refused in [
            company_decrease(&world.diesel, None, 1_000, true),
            company_exit(&world, &world.diesel, 1_000, true),
        ] {
            assert_eq!(
                rule_of(register(&world, refused).await),
                (
                    "insufficient_stock",
                    "Saldo insuficiente no estoque da companhia.".to_string()
                )
            );
        }
        assert_eq!(world.movements.actions().len(), written);
        assert_eq!(
            world.movements.balance(own(&world, &world.diesel)),
            (100, 60)
        );
    }

    #[tokio::test]
    async fn an_integration_key_or_an_assistant_cannot_take_the_company_grain_below_zero_on_this_route()
     {
        let world = world();
        register(&world, entry_of(&world.soybean, 400, 0))
            .await
            .unwrap();
        let written = world.movements.actions().len();
        let callers = [
            integration(world.company_id, &["movement:create"]),
            member(world.company_id, &["movement:create", "stock_balance:read"])
                .with_assistant_connection(Uuid::now_v7()),
        ];

        for caller in &callers {
            for refused in company_grain_requests(&world, 1_000, true) {
                let (code, message) = rule_of(
                    world
                        .usecase
                        .handle(caller, refused)
                        .await
                        .map(|response| response.data),
                );
                assert_eq!(
                    (code, message.as_str()),
                    (
                        "insufficient_stock",
                        "Saldo insuficiente no estoque da companhia."
                    )
                );
            }
        }

        assert_eq!(world.movements.actions().len(), written);
        assert_eq!(
            world.movements.balance(own(&world, &world.soybean)),
            (400, 0)
        );
    }

    #[tokio::test]
    async fn the_batch_preview_asks_for_the_company_grain_in_sequence_and_refuses_outside_grain() {
        let world = world();
        register(&world, entry_of(&world.soybean, 1_000, 0))
            .await
            .unwrap();
        let written = world.movements.actions().len();

        let checked = world
            .usecase
            .check_batch(
                &world.actor_reading(),
                vec![
                    company_decrease(&world.soybean, None, 600, false),
                    company_exit(&world, &world.soybean, 600, false),
                ],
            )
            .await
            .unwrap();

        let below: Vec<_> = checked
            .balances
            .iter()
            .filter(|line| line.below_zero())
            .collect();
        assert_eq!(below.len(), 1);
        assert_eq!(below[0].balance.index, 1);
        assert_eq!(below[0].balance.owner_id, None);
        assert_eq!(
            (below[0].balance.current, below[0].balance.resulting),
            (400, -200)
        );
        assert!(below[0].confirmation_required);
        assert_eq!(world.movements.actions().len(), written);

        let refused = world
            .usecase
            .check_batch(
                &world.actor_reading(),
                vec![company_decrease(&world.diesel, None, 600, true)],
            )
            .await;
        let refused = match refused {
            Err(UseCaseError::AtIndex { error, .. }) => Err(*error),
            other => other.map(|_| ()),
        };
        assert!(
            matches!(
                refused,
                Err(UseCaseError::StockShortfall {
                    code: "insufficient_stock",
                    ..
                })
            ),
            "{refused:?}"
        );
    }

    #[tokio::test]
    async fn a_key_keeps_its_partner_rules_for_a_correction_into_the_company_and_a_partner_exit() {
        let world = world();
        joao_below_zero(&world, 1_000).await;
        let key = integration(world.company_id, &["movement:create"]);
        let into_company = RegisterMovementRequest {
            confirm_negative_balance: true,
            ..transfer(
                &world,
                Some(TransferPurpose::Correction),
                (Some(world.joao), None),
                (None, None),
                600,
            )
        };

        let (code, _) = rule_of(
            world
                .usecase
                .handle(&key, into_company)
                .await
                .map(|response| response.data),
        );
        assert_eq!(code, "negative_balance_unconfirmed");
        world
            .usecase
            .handle(&key, joao_exit(&world, 100, true))
            .await
            .unwrap();
        assert_eq!(world.movements.balance(joao_soybean(&world)), (-1_100, 0));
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
        let assistant = member(world.company_id, &["movement:create", "stock_balance:read"])
            .with_assistant_connection(Uuid::now_v7());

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
                        ..request(MovementKind::Adjustment, vec![line(&world.diesel, 600)])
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

    const COVER_NEGATIVE: i64 = 24_414_000;

    struct Covered {
        world: World,
        closing_id: Uuid,
    }

    fn covered_at(balance: i64) -> Covered {
        let closing_id = Uuid::now_v7();
        let mut world = world_built(true, true, |company_id, soybean, harvest| {
            (
                FakeHarvestClosingDirectory::default().with_cover_line(
                    company_id,
                    closing_id,
                    soybean.id(),
                    harvest.id(),
                    COVER_NEGATIVE,
                ),
                Some(balance),
            )
        });
        world.actor = member(world.company_id, &["movement:create", "stock_balance:read"]);
        Covered { world, closing_id }
    }

    fn cover_request(covered: &Covered, quantity: i64) -> RegisterMovementRequest {
        let world = &covered.world;
        RegisterMovementRequest {
            direction: Some(AdjustmentDirection::Increase),
            reason: Some("Entrada que faltou na safra Soja 2025/26".to_string()),
            covers_closing_id: Some(covered.closing_id),
            ..request(
                MovementKind::Adjustment,
                vec![MovementLineInput {
                    harvest_id: Some(world.harvest.id()),
                    ..line(&world.soybean, quantity)
                }],
            )
        }
    }

    fn company_soybean(world: &World) -> (Uuid, Uuid, Option<Uuid>, Option<Uuid>) {
        (
            world.company_id,
            world.soybean.id(),
            None,
            Some(world.harvest.id()),
        )
    }

    fn cover_refusal(
        result: Result<Movement, UseCaseError>,
    ) -> (&'static str, String, &'static str, StockShortfall) {
        match result {
            Err(UseCaseError::StockShortfall {
                code,
                message,
                field,
                shortfall,
                ..
            }) => (code, message, field, *shortfall),
            other => panic!("expected a cover refusal, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_cover_entry_equal_to_the_remaining_negative_is_accepted_and_leaves_zero() {
        let covered = covered_at(-COVER_NEGATIVE);
        let world = &covered.world;

        register(world, cover_request(&covered, COVER_NEGATIVE))
            .await
            .unwrap();

        assert_eq!(world.movements.balance(company_soybean(world)), (0, 0));
        let after = world.movements.actions()[0].after.clone().unwrap();
        assert_eq!(
            after["covers_closing_id"],
            serde_json::json!(covered.closing_id)
        );
        assert_eq!(after["negative_cover_remaining"], COVER_NEGATIVE);
    }

    #[tokio::test]
    async fn a_cover_entry_below_the_remaining_negative_brings_the_balance_toward_zero() {
        let covered = covered_at(-COVER_NEGATIVE);
        let world = &covered.world;

        register(world, cover_request(&covered, 6_000_000))
            .await
            .unwrap();

        assert_eq!(
            world.movements.balance(company_soybean(world)).0,
            -COVER_NEGATIVE + 6_000_000
        );
    }

    #[tokio::test]
    async fn a_cover_entry_above_the_remaining_negative_is_refused_whole_with_the_numbers() {
        let covered = covered_at(-COVER_NEGATIVE);
        let world = &covered.world;

        let (code, message, field, balance) =
            cover_refusal(register(world, cover_request(&covered, COVER_NEGATIVE + 60_000)).await);

        assert_eq!(code, "negative_cover_exceeds");
        assert_eq!(
            message,
            "A entrada de 407,90 sc passa do que falta cobrir do saldo negativo de Soja na safra Soja 2025/26: 406,90 sc. Lance no máximo 406,90 sc."
        );
        assert_eq!(field, "lines.0.quantity");
        assert_eq!(
            (balance.current, balance.resulting),
            (-COVER_NEGATIVE, 60_000)
        );
        assert_eq!(balance.harvest_id, Some(world.harvest.id()));
        assert!(world.movements.stored().is_empty());
        assert!(world.movements.actions().is_empty());
        assert_eq!(
            world.movements.balance(company_soybean(world)).0,
            -COVER_NEGATIVE
        );
    }

    #[tokio::test]
    async fn the_remaining_negative_shrinks_with_the_entries_already_posted() {
        let covered = covered_at(-COVER_NEGATIVE);
        let world = &covered.world;
        register(world, cover_request(&covered, 20_000_000))
            .await
            .unwrap();

        let (code, message, _, _) =
            cover_refusal(register(world, cover_request(&covered, 4_500_000)).await);

        assert_eq!(code, "negative_cover_exceeds");
        assert!(
            message.ends_with(": 73,56 sc. Lance no máximo 73,56 sc."),
            "{message}"
        );
    }

    #[tokio::test]
    async fn the_remaining_negative_never_passes_the_closing_line() {
        let covered = covered_at(-2 * COVER_NEGATIVE);
        let world = &covered.world;

        let (code, _, _, _) =
            cover_refusal(register(world, cover_request(&covered, COVER_NEGATIVE + 1)).await);

        assert_eq!(code, "negative_cover_exceeds");
        assert!(world.movements.stored().is_empty());
    }

    #[tokio::test]
    async fn a_cover_entry_after_the_negative_was_covered_is_refused_as_settled() {
        let covered = covered_at(0);
        let world = &covered.world;

        let (code, message, field, balance) =
            cover_refusal(register(world, cover_request(&covered, 60_000)).await);

        assert_eq!(code, "negative_cover_settled");
        assert_eq!(
            message,
            "O saldo negativo de Soja na safra Soja 2025/26 já foi coberto. Não há mais entrada a lançar por este fechamento."
        );
        assert_eq!(field, "covers_closing_id");
        assert_eq!((balance.current, balance.resulting), (0, 60_000));
        assert!(world.movements.stored().is_empty());
    }

    #[tokio::test]
    async fn a_closing_without_a_cover_line_for_the_product_is_refused() {
        let closing_id = Uuid::now_v7();
        let world = world_built(true, true, |company_id, _, _| {
            (
                FakeHarvestClosingDirectory::default().with_closing(company_id, closing_id),
                Some(-COVER_NEGATIVE),
            )
        });
        let covered = Covered { world, closing_id };

        let result = register(&covered.world, cover_request(&covered, 60_000)).await;

        assert_eq!(
            rule_of(result),
            (
                "negative_cover_not_chosen",
                "Este fechamento não tem saldo negativo de Soja para cobrir com entrada."
                    .to_string()
            )
        );
        assert!(covered.world.movements.stored().is_empty());
    }

    #[tokio::test]
    async fn a_cover_entry_into_another_harvest_than_the_closings_is_refused() {
        let covered = covered_at(-COVER_NEGATIVE);
        let world = &covered.world;
        let mut request = cover_request(&covered, 60_000);
        request.lines[0].harvest_id = None;

        let (code, _) = rule_of(register(world, request).await);

        assert_eq!(code, "negative_cover_not_chosen");
        assert!(world.movements.stored().is_empty());
    }

    #[tokio::test]
    async fn a_closing_of_another_company_or_none_is_not_found() {
        let closing_id = Uuid::now_v7();
        let world = world_built(true, true, |_, soybean, harvest| {
            (
                FakeHarvestClosingDirectory::default().with_cover_line(
                    Uuid::now_v7(),
                    closing_id,
                    soybean.id(),
                    harvest.id(),
                    COVER_NEGATIVE,
                ),
                Some(-COVER_NEGATIVE),
            )
        });
        let covered = Covered { world, closing_id };

        let result = register(&covered.world, cover_request(&covered, 60_000)).await;

        assert!(
            matches!(result, Err(UseCaseError::NotFound("harvest_closing"))),
            "{result:?}"
        );
        assert!(covered.world.movements.stored().is_empty());
    }

    #[tokio::test]
    async fn only_an_increase_of_the_company_grain_stock_covers_a_closing() {
        let covered = covered_at(-COVER_NEGATIVE);
        let world = &covered.world;
        let decrease = RegisterMovementRequest {
            direction: Some(AdjustmentDirection::Decrease),
            confirm_negative_balance: true,
            ..cover_request(&covered, 60_000)
        };
        let mut partner = cover_request(&covered, 60_000);
        partner.lines[0].owner_id = Some(world.joao);
        let entry = RegisterMovementRequest {
            kind: MovementKind::Entry,
            direction: None,
            reason: None,
            ..cover_request(&covered, 60_000)
        };
        let diesel = RegisterMovementRequest {
            lines: vec![MovementLineInput {
                cost: Some(0),
                ..line(&world.diesel, 1_000)
            }],
            ..cover_request(&covered, 60_000)
        };

        for request in [decrease, partner, entry, diesel] {
            assert_eq!(field_of(world, request).await, "covers_closing_id");
        }
        assert!(world.movements.stored().is_empty());
    }

    #[tokio::test]
    async fn a_cover_entry_needs_movement_create() {
        let covered = covered_at(-COVER_NEGATIVE);
        let world = &covered.world;

        let result = world
            .usecase
            .handle(
                &member(world.company_id, &["stock_balance:read"]),
                cover_request(&covered, 60_000),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("movement:create"))
        ));
        assert!(world.movements.stored().is_empty());
    }

    #[tokio::test]
    async fn an_integration_key_may_post_a_cover_entry_within_the_cap() {
        let covered = covered_at(-COVER_NEGATIVE);
        let world = &covered.world;

        world
            .usecase
            .handle(
                &integration(world.company_id, &["movement:create"]),
                cover_request(&covered, COVER_NEGATIVE),
            )
            .await
            .unwrap();

        assert_eq!(world.movements.balance(company_soybean(world)), (0, 0));
    }

    #[tokio::test]
    async fn the_batch_and_its_preview_reject_covers_closing_id() {
        let covered = covered_at(-COVER_NEGATIVE);
        let world = &covered.world;
        let rejected = |error: UseCaseError| match error {
            UseCaseError::AtIndex { index, error } => match *error {
                UseCaseError::Domain(DomainError::Invalid { field, .. }) => (index, field),
                other => panic!("expected invalid, got {other:?}"),
            },
            other => panic!("expected an indexed error, got {other:?}"),
        };

        let batch = world
            .usecase
            .handle_batch(&world.actor, vec![cover_request(&covered, 60_000)], None)
            .await
            .err()
            .unwrap();
        let preview = world
            .usecase
            .check_batch(&world.actor, vec![cover_request(&covered, 60_000)])
            .await
            .err()
            .unwrap();

        assert_eq!(rejected(batch), (0, "covers_closing_id"));
        assert_eq!(rejected(preview), (0, "covers_closing_id"));
        assert!(world.movements.stored().is_empty());
    }

    #[test]
    fn sacks_are_written_in_pt_br_with_two_decimals() {
        assert_eq!(sacks(24_414_000), "406,90");
        assert_eq!(sacks(60_000_000_000), "1.000.000,00");
        assert_eq!(sacks(299), "0,00");
        assert_eq!(sacks(300), "0,01");
    }

    #[tokio::test]
    async fn a_cover_entry_unlocks_nothing_else_and_its_reversal_stays_refused_in_the_closed_harvest()
     {
        use crate::application::usecases::movement::reverse::{
            ReverseMovementRequest, ReverseMovementUseCase,
        };
        let covered = covered_at(-COVER_NEGATIVE);
        let world = &covered.world;
        let entry = register(world, cover_request(&covered, 6_000_000))
            .await
            .unwrap();
        let reverse = ReverseMovementUseCase::new(
            world.movements.clone(),
            Arc::new(FakeProductRepository::with(vec![world.soybean.clone()])),
            Arc::new(FakeHarvestRepository::with(vec![world.harvest.clone()])),
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(
                FakeHarvestClosingDirectory::default().closed(world.company_id, world.harvest.id()),
            ),
        );

        let result = reverse
            .handle(
                &world.actor,
                ReverseMovementRequest {
                    id: entry.id(),
                    reason: None,
                    confirm_negative_balance: true,
                },
            )
            .await;

        assert!(
            matches!(
                result,
                Err(UseCaseError::Refused {
                    code: "harvest_closing_in_force",
                    ..
                })
            ),
            "{:?}",
            result.err()
        );
        assert_eq!(
            world.movements.balance(company_soybean(world)).0,
            -COVER_NEGATIVE + 6_000_000
        );
    }

    #[tokio::test]
    async fn an_increase_without_covers_closing_id_stays_uncapped() {
        let covered = covered_at(-COVER_NEGATIVE);
        let world = &covered.world;

        register(
            world,
            RegisterMovementRequest {
                covers_closing_id: None,
                ..cover_request(&covered, 2 * COVER_NEGATIVE)
            },
        )
        .await
        .unwrap();

        assert_eq!(
            world.movements.balance(company_soybean(world)).0,
            COVER_NEGATIVE
        );
    }

    #[tokio::test]
    async fn a_cover_entry_one_gram_below_the_remaining_negative_is_accepted() {
        let covered = covered_at(-COVER_NEGATIVE);
        let world = &covered.world;

        register(world, cover_request(&covered, COVER_NEGATIVE - 1))
            .await
            .unwrap();

        assert_eq!(world.movements.balance(company_soybean(world)).0, -1);
    }

    #[tokio::test]
    async fn a_cover_entry_one_gram_above_the_remaining_negative_is_refused_and_writes_nothing() {
        let covered = covered_at(-COVER_NEGATIVE);
        let world = &covered.world;

        let (code, _, field, balance) =
            cover_refusal(register(world, cover_request(&covered, COVER_NEGATIVE + 1)).await);

        assert_eq!(code, "negative_cover_exceeds");
        assert_eq!(field, "lines.0.quantity");
        assert_eq!((balance.current, balance.resulting), (-COVER_NEGATIVE, 1));
        assert!(world.movements.stored().is_empty());
        assert!(world.movements.actions().is_empty());
        assert!(world.movements.events().is_empty());
        assert_eq!(
            world.movements.balance(company_soybean(world)).0,
            -COVER_NEGATIVE
        );
    }

    #[tokio::test]
    async fn the_cap_is_the_closings_line_when_the_balance_went_deeper() {
        let covered = covered_at(-2 * COVER_NEGATIVE);
        let world = &covered.world;

        register(world, cover_request(&covered, COVER_NEGATIVE))
            .await
            .unwrap();

        assert_eq!(
            world.movements.balance(company_soybean(world)).0,
            -COVER_NEGATIVE
        );
        let (code, _, _, _) = cover_refusal(register(world, cover_request(&covered, 1)).await);
        assert_eq!(code, "negative_cover_settled");
        assert_eq!(
            world.movements.balance(company_soybean(world)).0,
            -COVER_NEGATIVE
        );
    }

    #[tokio::test]
    async fn a_cover_entry_records_one_movement_event_and_its_audit_record() {
        let covered = covered_at(-COVER_NEGATIVE);
        let world = &covered.world;

        let movement = register(world, cover_request(&covered, 6_000_000))
            .await
            .unwrap();

        let events = world.movements.events();
        assert_eq!(events.len(), 1);
        let event: MovementRegistered = decode(&events[0]);
        assert_eq!(event.movement_id, movement.id());
        assert_eq!(event.kind, MovementKind::Adjustment);
        assert_eq!(event.product_id, world.soybean.id());
        assert_eq!(event.changes.len(), 1);
        assert_eq!(event.changes[0].delta, 6_000_000);
        let actions = world.movements.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "inventory.movement.register");
        assert_eq!(actions[0].personal_fields, ["/reason"]);
        assert_eq!(
            actions[0].after.as_ref().unwrap()["negative_cover_remaining"],
            COVER_NEGATIVE
        );
    }

    #[tokio::test]
    async fn the_audit_of_a_second_cover_entry_records_the_smaller_remainder() {
        let covered = covered_at(-COVER_NEGATIVE);
        let world = &covered.world;
        register(world, cover_request(&covered, 6_000_000))
            .await
            .unwrap();

        register(world, cover_request(&covered, 1_000_000))
            .await
            .unwrap();

        assert_eq!(
            world.movements.actions()[1].after.as_ref().unwrap()["negative_cover_remaining"],
            COVER_NEGATIVE - 6_000_000
        );
    }

    #[tokio::test]
    async fn a_cover_entry_with_no_balance_row_is_refused_as_settled() {
        let closing_id = Uuid::now_v7();
        let world = world_built(true, true, |company_id, soybean, harvest| {
            (
                FakeHarvestClosingDirectory::default().with_cover_line(
                    company_id,
                    closing_id,
                    soybean.id(),
                    harvest.id(),
                    COVER_NEGATIVE,
                ),
                None,
            )
        });
        let covered = Covered { world, closing_id };

        let (code, _, _, balance) =
            cover_refusal(register(&covered.world, cover_request(&covered, 60_000)).await);

        assert_eq!(code, "negative_cover_settled");
        assert_eq!((balance.current, balance.resulting), (0, 60_000));
        assert!(covered.world.movements.stored().is_empty());
    }

    #[tokio::test]
    async fn a_cover_entry_with_two_lines_is_invalid() {
        let covered = covered_at(-COVER_NEGATIVE);
        let world = &covered.world;
        let mut request = cover_request(&covered, 60_000);
        request.lines.push(MovementLineInput {
            harvest_id: Some(world.harvest.id()),
            ..line(&world.soybean, 60_000)
        });

        assert_eq!(field_of(world, request).await, "lines");
        assert!(world.movements.stored().is_empty());
    }

    #[tokio::test]
    async fn without_stock_balance_read_the_refusal_shows_no_remaining_and_no_balance() {
        let covered = covered_at(-COVER_NEGATIVE);
        let world = &covered.world;

        let result = world
            .usecase
            .handle(
                &member(world.company_id, &["movement:create"]),
                cover_request(&covered, COVER_NEGATIVE + 60_000),
            )
            .await;

        match result {
            Err(UseCaseError::FieldRule {
                code,
                field,
                message,
            }) => {
                assert_eq!(code, "negative_cover_exceeds");
                assert_eq!(field, "lines.0.quantity");
                assert_eq!(
                    message,
                    "A entrada de 407,90 sc passa do que falta cobrir do saldo negativo de Soja na safra Soja 2025/26."
                );
            }
            other => panic!("expected a refusal without numbers, got {:?}", other.err()),
        }
        assert!(world.movements.stored().is_empty());
    }

    async fn exceeds_message(remaining: i64, quantity: i64) -> String {
        let covered = covered_at(-remaining);
        let world = &covered.world;
        let reader = member(world.company_id, &["movement:create", "stock_balance:read"]);
        match world
            .usecase
            .handle(&reader, cover_request(&covered, quantity))
            .await
        {
            Err(UseCaseError::StockShortfall { code, message, .. }) => {
                assert_eq!(code, "negative_cover_exceeds");
                message
            }
            other => panic!("expected negative_cover_exceeds, got {:?}", other.err()),
        }
    }

    #[tokio::test]
    async fn the_most_to_post_is_rounded_down_to_a_hundredth_of_a_sack() {
        let message = exceeds_message(24_413_700, 24_414_300).await;

        assert_eq!(
            message,
            "A entrada de 406,91 sc passa do que falta cobrir do saldo negativo de Soja na safra Soja 2025/26: 406,89 sc. Lance no máximo 406,89 sc."
        );
    }

    #[tokio::test]
    async fn an_excess_below_a_hundredth_of_a_sack_is_shown_in_kg() {
        let half = exceeds_message(24_413_700, 24_414_000).await;
        let gram = exceeds_message(24_414_000, 24_414_001).await;

        assert_eq!(
            half,
            "A entrada de 24.414,000 kg passa do que falta cobrir do saldo negativo de Soja na safra Soja 2025/26: 24.413,700 kg. Lance no máximo 24.413,700 kg."
        );
        assert_eq!(
            gram,
            "A entrada de 24.414,001 kg passa do que falta cobrir do saldo negativo de Soja na safra Soja 2025/26: 24.414,000 kg. Lance no máximo 24.414,000 kg."
        );
    }

    #[tokio::test]
    async fn a_reversed_cover_entry_gives_its_quantity_back_to_the_cap() {
        use crate::application::usecases::movement::reverse::{
            ReverseMovementRequest, ReverseMovementUseCase,
        };
        let covered = covered_at(-2 * COVER_NEGATIVE);
        let world = &covered.world;
        let first = register(world, cover_request(&covered, COVER_NEGATIVE))
            .await
            .unwrap();
        let reverse = ReverseMovementUseCase::new(
            world.movements.clone(),
            Arc::new(FakeProductRepository::with(vec![world.soybean.clone()])),
            Arc::new(FakeHarvestRepository::with(vec![world.harvest.clone()])),
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        );
        reverse
            .handle(
                &world.actor,
                ReverseMovementRequest {
                    id: first.id(),
                    reason: None,
                    confirm_negative_balance: true,
                },
            )
            .await
            .unwrap();

        register(world, cover_request(&covered, COVER_NEGATIVE))
            .await
            .unwrap();

        assert_eq!(
            world.movements.balance(company_soybean(world)).0,
            -COVER_NEGATIVE
        );
    }

    #[test]
    fn kilograms_and_sacks_down_are_written_in_pt_br() {
        assert_eq!(kilograms(24_414_001), "24.414,001");
        assert_eq!(sacks_down(24_414_599), "406,90");
        assert_eq!(sacks_down(24_414_600), "406,91");
    }

    #[tokio::test]
    async fn without_stock_balance_read_an_excess_below_a_hundredth_of_a_sack_stays_in_sacks() {
        let covered = covered_at(-24_413_700);
        let world = &covered.world;

        let result = world
            .usecase
            .handle(
                &member(world.company_id, &["movement:create"]),
                cover_request(&covered, 24_414_000),
            )
            .await;

        match result {
            Err(UseCaseError::FieldRule { code, message, .. }) => {
                assert_eq!(code, "negative_cover_exceeds");
                assert_eq!(
                    message,
                    "A entrada de 406,90 sc passa do que falta cobrir do saldo negativo de Soja na safra Soja 2025/26."
                );
            }
            other => panic!("expected a refusal without numbers, got {:?}", other.err()),
        }
        assert!(world.movements.stored().is_empty());
    }
}
