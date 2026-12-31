use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::text::harvest_text;
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{Actor, PageRequest, UseCaseError};
use uuid::Uuid;

use super::reverse::{honours_confirmation, not_reversible};
use super::{INSUFFICIENT_STOCK, closed_harvest, movement_labels, period_closed, place_of};
use crate::application::ports::closed_months::ClosedMonths;
use crate::application::ports::harvest_closing_directory::HarvestClosingDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::ticket_undo_check::TicketUndoCheck;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::movement_repository::{
    ClosedMonth, MovementRepository,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::repositories::traits::stock_balance_repository::StockBalanceRepository;
use crate::application::usecases::{Labels, conflict, rule, unique};
use crate::enterprise::entities::movement::{BalanceKey, Movement, NotReversible};
use crate::enterprise::entities::product::Product;
use crate::enterprise::stock_policy::grain_ticket_may_go_negative;
use crate::enterprise::value_objects::movement::entry_reversal_acceptance::EntryReversalAcceptance;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

pub const BALANCE_CHANGED: &str = "balance_changed";

/// Every one of them: to undo the ticket, to change the stock, and to see the balance accepted.
pub const WHO_CAN_ACCEPT: [&str; 3] = ["ticket:update", "movement:create", "stock_balance:read"];

pub struct PreviewEntryReversalRequest {
    pub id: Uuid,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct PreviewEntryReversalResponse {
    pub data: EntryReversalPreview,
    pub labels: Labels,
}

pub struct AcceptEntryReversalRequest {
    pub id: Uuid,
    pub preview_token: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryReversalPreview {
    pub used: bool,
    pub owner_id: Option<Uuid>,
    pub product_id: Uuid,
    /// Of the balance the grain is in, also when a harvest correction moved it.
    pub harvest_id: Option<Uuid>,
    pub entry_quantity: i64,
    pub balance_now: Option<i64>,
    pub balance_after: Option<i64>,
    pub uses: Option<EntryUses>,
    pub blockers: Vec<Blocker>,
    /// Only for who may accept, and with nothing against it.
    pub preview_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryUses {
    pub items: Vec<EntryUse>,
    pub total: i64,
    pub purchased: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryUse {
    pub movement_id: Uuid,
    pub kind: UseKind,
    pub occurred_at: DateTime<Utc>,
    pub quantity: i64,
    pub description: String,
    pub purchase_id: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UseKind {
    Purchase,
    Withdrawal,
    Sale,
    Transfer,
    Loss,
    Adjustment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocker {
    NotPosted,
    ClosedMonth(NaiveDate),
    ClosedHarvest(Uuid),
    InsufficientStock,
}

/// EST-12: undoing a ticket's entry whose grain was already used. The person reads what it does
/// and accepts it here; then the ticket's own undo, asked by that person, may leave the balance
/// below zero. Nothing else opens that way.
pub struct AcceptEntryReversalUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    stock_balance_repository: Arc<dyn StockBalanceRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    harvest_closings: Arc<dyn HarvestClosingDirectory>,
    closed_months: Arc<dyn ClosedMonths>,
    ticket_undo: Arc<dyn TicketUndoCheck>,
}

struct Undo {
    entry: Movement,
    /// The harvest corrections that moved it, undone with it.
    moves: Vec<Movement>,
    place: BalanceKey,
    now: i64,
    blockers: Vec<Blocker>,
}

impl Undo {
    fn quantity(&self) -> i64 {
        self.entry.first_line().quantity()
    }

    fn after(&self) -> i64 {
        self.now.saturating_sub(self.quantity())
    }

    /// Only compared with the one of a later moment: another balance, or another place for the
    /// grain, makes another token.
    fn token(&self) -> String {
        let harvest = self.place.3.map(|id| id.to_string()).unwrap_or_default();
        format!("{harvest}:{}", self.now)
    }
}

fn may_accept(actor: &Actor) -> Result<Uuid, UseCaseError> {
    for permission in WHO_CAN_ACCEPT {
        actor.require(permission)?;
    }
    let user_id = actor.caller().require_user()?;
    if !honours_confirmation(actor) {
        return Err(UseCaseError::Forbidden("user"));
    }
    Ok(user_id)
}

impl AcceptEntryReversalUseCase {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        movement_repository: Arc<dyn MovementRepository>,
        stock_balance_repository: Arc<dyn StockBalanceRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        harvest_closings: Arc<dyn HarvestClosingDirectory>,
        closed_months: Arc<dyn ClosedMonths>,
        ticket_undo: Arc<dyn TicketUndoCheck>,
    ) -> Self {
        Self {
            movement_repository,
            stock_balance_repository,
            product_repository,
            harvest_repository,
            partner_directory,
            harvest_closings,
            closed_months,
            ticket_undo,
        }
    }

    pub async fn preview(
        &self,
        actor: &Actor,
        request: PreviewEntryReversalRequest,
    ) -> Result<PreviewEntryReversalResponse, UseCaseError> {
        actor.require("ticket:update")?;
        let company_id = actor.company_id();
        let page = PageRequest::new(request.page, request.per_page)?;
        let undo = self.load(company_id, request.id).await?;
        let taken = if actor.has("movement:read") {
            Some(
                self.movement_repository
                    .taken_since(&undo.entry, undo.place, &page)
                    .await?,
            )
        } else {
            None
        };
        let mut shown: Vec<Movement> = std::iter::once(&undo.entry)
            .chain(&undo.moves)
            .cloned()
            .collect();
        if let Some(taken) = &taken {
            shown.extend(taken.page.items.iter().cloned());
        }
        let labels = movement_labels(
            self.product_repository.as_ref(),
            self.harvest_repository.as_ref(),
            self.partner_directory.as_ref(),
            None,
            company_id,
            &shown,
        )
        .await?;
        let uses = taken.map(|taken| EntryUses {
            items: taken
                .page
                .items
                .iter()
                .filter_map(|movement| use_of(movement, undo.place, &labels))
                .collect(),
            total: taken.page.total,
            purchased: taken.purchased,
        });
        let sees_balances = actor.has("stock_balance:read");
        let accepts = undo.blockers.is_empty() && may_accept(actor).is_ok();

        Ok(PreviewEntryReversalResponse {
            data: EntryReversalPreview {
                used: undo.after() < 0,
                owner_id: undo.place.2,
                product_id: undo.place.1,
                harvest_id: undo.place.3,
                entry_quantity: undo.quantity(),
                balance_now: sees_balances.then_some(undo.now),
                balance_after: sees_balances.then(|| undo.after()),
                uses,
                preview_token: accepts.then(|| undo.token()),
                blockers: undo.blockers,
            },
            labels,
        })
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AcceptEntryReversalRequest,
    ) -> Result<(), UseCaseError> {
        let accepted_by = may_accept(actor)?;
        let company_id = actor.company_id();
        let undo = self.load(company_id, request.id).await?;
        if let Some(blocker) = undo.blockers.first() {
            return Err(self.refusal(company_id, *blocker).await?);
        }
        if let MovementOrigin::Ticket(ticket_id) = undo.entry.origin() {
            self.ticket_undo.check(actor, ticket_id).await?;
        }
        if request.preview_token != undo.token() {
            return Err(conflict(
                BALANCE_CHANGED,
                "O saldo mudou enquanto você lia. Confira de novo e aceite.",
            ));
        }
        let (_, product_id, owner_id, harvest_id) = undo.place;
        let acceptance = EntryReversalAcceptance {
            company_id,
            movement_id: undo.entry.id(),
            accepted_by,
            harvest_id,
            balance_after: undo.after(),
            accepted_at: shared_kernel::now(),
        };
        let action = ActionPerformed::new(
            actor,
            "inventory.movement.accept_reversal",
            "movement",
            undo.entry.id(),
        )
        .after(json!({
            "ticket_id": undo.entry.origin().id(),
            "product_id": product_id,
            "owner_id": owner_id,
            "harvest_id": harvest_id,
            "quantity": undo.quantity(),
            "balance_before": undo.now,
            "balance_after": undo.after(),
        }))
        .personal_fields(["/quantity", "/balance_before", "/balance_after"])
        .read_permission("stock_balance:read")
        .subject_ids(undo.entry.partner_ids());
        self.movement_repository
            .accept_entry_reversal(&acceptance, action)
            .await?;
        Ok(())
    }

    async fn load(&self, company_id: Uuid, id: Uuid) -> Result<Undo, UseCaseError> {
        let entry = self
            .movement_repository
            .find_by_id(company_id, id)
            .await?
            .filter(|movement| {
                movement.company_id() == company_id
                    && movement.kind() == MovementKind::Entry
                    && matches!(movement.origin(), MovementOrigin::Ticket(_))
            })
            .ok_or(UseCaseError::NotFound("movement"))?;
        let moves = self
            .movement_repository
            .find_moves_of(company_id, entry.id())
            .await?;
        let place = place_of(&entry, &moves);
        let now = self
            .stock_balance_repository
            .quantities_by_harvest(company_id, place.1, place.2)
            .await?
            .get(&place.3)
            .copied()
            .unwrap_or_default();
        let mut undo = Undo {
            entry,
            moves,
            place,
            now,
            blockers: Vec::new(),
        };
        undo.blockers = self.blockers(company_id, &undo).await?;
        Ok(undo)
    }

    /// What the undo would be refused for, and a harvest with a closing in force, which the
    /// ordinary undo of a ticket doesn't look at. The closed months first, then the harvests.
    async fn blockers(&self, company_id: Uuid, undo: &Undo) -> Result<Vec<Blocker>, UseCaseError> {
        if undo.entry.reversed_by_id().is_some() {
            return Ok(vec![Blocker::NotPosted]);
        }
        let undone = || std::iter::once(&undo.entry).chain(&undo.moves);
        let mut months: Vec<NaiveDate> = undone().map(Movement::month).collect();
        months.sort();
        months.dedup();
        let mut blockers: Vec<Blocker> = self
            .closed_months
            .closed(company_id, &months)
            .await?
            .into_iter()
            .map(Blocker::ClosedMonth)
            .collect();
        let harvests = unique(undone().flat_map(Movement::touched_harvests).collect());
        if !harvests.is_empty() {
            let closed = self
                .harvest_closings
                .in_force(company_id, &harvests)
                .await?;
            blockers.extend(
                harvests
                    .into_iter()
                    .filter(|id| closed.contains(id))
                    .map(Blocker::ClosedHarvest),
            );
        }
        if undo.after() < 0 && undo.place.2.is_none() {
            let grain = self
                .product_repository
                .find_any(company_id, undo.place.1)
                .await?
                .is_some_and(|product| product.is_grain());
            if !(grain && grain_ticket_may_go_negative(None)) {
                blockers.push(Blocker::InsufficientStock);
            }
        }
        Ok(blockers)
    }

    async fn refusal(
        &self,
        company_id: Uuid,
        blocker: Blocker,
    ) -> Result<UseCaseError, UseCaseError> {
        Ok(match blocker {
            Blocker::NotPosted => not_reversible(NotReversible::AlreadyReversed),
            Blocker::ClosedMonth(month) => period_closed(
                ClosedMonth {
                    index: 0,
                    company_id,
                    month,
                },
                None,
            ),
            Blocker::ClosedHarvest(harvest_id) => {
                closed_harvest(
                    self.harvest_repository.as_ref(),
                    company_id,
                    harvest_id,
                    "desfazer esta entrada",
                )
                .await?
            }
            Blocker::InsufficientStock => rule(
                INSUFFICIENT_STOCK,
                "Saldo insuficiente no estoque da companhia.",
            ),
        })
    }
}

/// What this movement took from `balance`, in the words of the screen.
fn use_of(movement: &Movement, balance: BalanceKey, labels: &Labels) -> Option<EntryUse> {
    let (company_id, product_id, owner_id, _) = balance;
    let taken = movement
        .lines()
        .iter()
        .find(|line| line.balance_key() == balance && line.quantity() < 0)?;
    let given = movement.lines().iter().find(|line| line.quantity() > 0);
    let partner = |id: Option<Uuid>| id.and_then(|id| labels.partner(id));
    let of = |who: Option<&str>| who.map(|name| format!(", {name}")).unwrap_or_default();
    let (kind, verb, detail) = match (movement.kind(), movement.transfer_purpose()) {
        (MovementKind::Transfer, Some(TransferPurpose::Purchase)) => {
            (UseKind::Purchase, "Compra", of(partner(owner_id)))
        }
        (MovementKind::Transfer, Some(TransferPurpose::Sale)) => (
            UseKind::Sale,
            "Venda",
            of(partner(given.and_then(|line| line.owner_id()))),
        ),
        (MovementKind::Transfer, _) => {
            let to = given.map(|line| {
                let harvest = line.harvest_id();
                if line.company_id() != company_id {
                    "outra companhia".to_string()
                } else if line.owner_id() == owner_id {
                    harvest.map_or_else(
                        || "o saldo sem safra".to_string(),
                        |id| {
                            let name = labels.harvest(id).map(|harvest| harvest.name());
                            format!("a {}", harvest_text(name.unwrap_or("removida")))
                        },
                    )
                } else if line.owner_id().is_none() {
                    "o estoque da companhia".to_string()
                } else {
                    partner(line.owner_id())
                        .unwrap_or("outro parceiro")
                        .to_string()
                }
            });
            (
                UseKind::Transfer,
                "Transferência",
                to.map(|to| format!(" para {to}")).unwrap_or_default(),
            )
        }
        (MovementKind::Exit, _) if owner_id.is_none() && movement.counterparty_id().is_some() => (
            UseKind::Sale,
            "Venda",
            of(partner(movement.counterparty_id())),
        ),
        (MovementKind::Exit, _) => (UseKind::Withdrawal, "Retirada", of(partner(owner_id))),
        (MovementKind::Loss, _) => (UseKind::Loss, "Perda", String::new()),
        _ => (UseKind::Adjustment, "Ajuste", String::new()),
    };
    let product = labels
        .product(product_id)
        .map_or("produto removido", Product::name);
    Some(EntryUse {
        movement_id: movement.id(),
        kind,
        occurred_at: movement.occurred_at(),
        quantity: -taken.quantity(),
        description: format!("{verb} de {product}{detail}"),
        purchase_id: match movement.origin() {
            MovementOrigin::Purchase(id) => Some(id),
            _ => None,
        },
    })
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::ports::fakes::closed_months::FakeClosedMonths;
    use crate::application::ports::fakes::harvest_closing_directory::FakeHarvestClosingDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::fakes::ticket_undo_check::FakeTicketUndoCheck;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{
        integration, member, owner, soybean, soybean_harvest, system, urea,
    };
    use crate::enterprise::entities::harvest::Harvest;
    use crate::enterprise::entities::movement::{MovementDraft, MovementLine};
    use crate::enterprise::value_objects::movement::line_cost::LineCost;

    const SACK: i64 = 60_000;
    const ALL: [&str; 5] = [
        "ticket:read",
        "ticket:update",
        "movement:create",
        "movement:read",
        "stock_balance:read",
    ];

    struct World {
        company_id: Uuid,
        product: Product,
        harvest: Harvest,
        ana: Uuid,
        joao: Uuid,
        closings: Arc<FakeHarvestClosingDirectory>,
        months: Arc<FakeClosedMonths>,
        ticket_undo: Arc<FakeTicketUndoCheck>,
    }

    impl World {
        fn new() -> Self {
            let company_id = Uuid::now_v7();
            Self {
                company_id,
                product: soybean(company_id),
                harvest: soybean_harvest(company_id),
                ana: Uuid::now_v7(),
                joao: Uuid::now_v7(),
                closings: Arc::default(),
                months: Arc::default(),
                ticket_undo: Arc::default(),
            }
        }

        fn key(&self, owner_id: Option<Uuid>, harvest_id: Option<Uuid>) -> BalanceKey {
            (self.company_id, self.product.id(), owner_id, harvest_id)
        }

        fn anas(&self) -> BalanceKey {
            self.key(Some(self.ana), Some(self.harvest.id()))
        }

        fn movement(
            &self,
            kind: MovementKind,
            origin: MovementOrigin,
            transfer_purpose: Option<TransferPurpose>,
            counterparty_id: Option<Uuid>,
            lines: &[(BalanceKey, i64)],
        ) -> Movement {
            Movement::new(MovementDraft {
                company_id: self.company_id,
                kind,
                origin,
                transfer_purpose,
                reason: matches!(kind, MovementKind::Loss | MovementKind::Adjustment)
                    .then(|| "Contagem".to_string()),
                counterparty_id,
                used_in_harvest_id: None,
                occurred_at: Utc::now(),
                lines: lines
                    .iter()
                    .map(|((company_id, product_id, owner_id, harvest_id), sacks)| {
                        MovementLine::new(
                            *company_id,
                            *product_id,
                            *owner_id,
                            *harvest_id,
                            sacks * SACK,
                            LineCost::Known(0),
                        )
                    })
                    .collect(),
            })
            .unwrap()
        }

        fn ticket(&self, balance: BalanceKey) -> Movement {
            self.movement(
                MovementKind::Entry,
                MovementOrigin::Ticket(Uuid::now_v7()),
                None,
                None,
                &[(balance, 500)],
            )
        }

        /// Of Ana's grain, into the company's stock.
        fn purchase(&self, id: Uuid, sacks: i64) -> Movement {
            self.movement(
                MovementKind::Transfer,
                MovementOrigin::Purchase(id),
                Some(TransferPurpose::Purchase),
                None,
                &[
                    (self.anas(), -sacks),
                    (self.key(None, Some(self.harvest.id())), sacks),
                ],
            )
        }

        fn store(
            &self,
            entry: &Movement,
            balance: BalanceKey,
            sacks: i64,
        ) -> FakeMovementRepository {
            FakeMovementRepository::default()
                .with_products(std::slice::from_ref(&self.product))
                .with_movement(entry.clone())
                .with_balance(balance, sacks * SACK, 0)
        }

        fn usecase(&self, movements: FakeMovementRepository) -> Case {
            let movements = Arc::new(movements);
            Case {
                usecase: AcceptEntryReversalUseCase::new(
                    movements.clone(),
                    movements.clone(),
                    Arc::new(FakeProductRepository::with(vec![self.product.clone()])),
                    Arc::new(FakeHarvestRepository::with(vec![self.harvest.clone()])),
                    Arc::new(
                        FakePartnerDirectory::default()
                            .with(self.company_id, self.ana, "Ana")
                            .with(self.company_id, self.joao, "João"),
                    ),
                    self.closings.clone(),
                    self.months.clone(),
                    self.ticket_undo.clone(),
                ),
                movements,
            }
        }
    }

    struct Case {
        usecase: AcceptEntryReversalUseCase,
        movements: Arc<FakeMovementRepository>,
    }

    impl Case {
        async fn preview(&self, actor: &Actor, id: Uuid) -> EntryReversalPreview {
            self.usecase
                .preview(
                    actor,
                    PreviewEntryReversalRequest {
                        id,
                        page: None,
                        per_page: None,
                    },
                )
                .await
                .unwrap()
                .data
        }

        async fn accept(
            &self,
            actor: &Actor,
            id: Uuid,
            preview_token: Option<String>,
        ) -> Result<(), UseCaseError> {
            self.usecase
                .handle(
                    actor,
                    AcceptEntryReversalRequest {
                        id,
                        preview_token: preview_token.unwrap_or_default(),
                    },
                )
                .await
        }

        fn wrote_nothing(&self) -> bool {
            self.movements.acceptances().is_empty() && self.movements.actions().is_empty()
        }
    }

    fn code(error: &UseCaseError) -> &str {
        match error {
            UseCaseError::Refused { code, .. }
            | UseCaseError::Conflict { code, .. }
            | UseCaseError::Domain(DomainError::Rule { code, .. }) => code,
            UseCaseError::PeriodClosed { .. } => "period_closed",
            UseCaseError::NotFound(_) => "not_found",
            UseCaseError::Forbidden(_) => "forbidden",
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn an_entry_of_500_with_450_bought_leaves_minus_450_and_names_the_purchase() {
        let world = World::new();
        let entry = world.ticket(world.anas());
        let purchase_id = Uuid::now_v7();
        let purchase = world.purchase(purchase_id, 450);
        let case = world.usecase(
            world
                .store(&entry, world.anas(), 50)
                .with_movement(purchase.clone()),
        );

        let preview = case
            .preview(&member(world.company_id, &ALL), entry.id())
            .await;

        assert!(preview.used);
        assert_eq!(preview.owner_id, Some(world.ana));
        assert_eq!(preview.harvest_id, Some(world.harvest.id()));
        assert_eq!(preview.entry_quantity, 500 * SACK);
        assert_eq!(preview.balance_now, Some(50 * SACK));
        assert_eq!(preview.balance_after, Some(-450 * SACK));
        assert_eq!(
            preview.uses,
            Some(EntryUses {
                items: vec![EntryUse {
                    movement_id: purchase.id(),
                    kind: UseKind::Purchase,
                    occurred_at: purchase.occurred_at(),
                    quantity: 450 * SACK,
                    description: "Compra de Soja, Ana".to_string(),
                    purchase_id: Some(purchase_id),
                }],
                total: 1,
                purchased: 450 * SACK,
            })
        );
        assert_eq!(preview.blockers, []);
        assert!(preview.preview_token.is_some());
        assert!(case.wrote_nothing());
    }

    #[tokio::test]
    async fn an_entry_whose_grain_is_still_there_was_not_used() {
        let world = World::new();
        let entry = world.ticket(world.anas());
        let case = world.usecase(world.store(&entry, world.anas(), 500));

        let preview = case.preview(&owner(world.company_id), entry.id()).await;

        assert!(!preview.used);
        assert_eq!(preview.balance_after, Some(0));
    }

    #[tokio::test]
    async fn every_use_says_what_it_was_and_who_got_the_grain() {
        let world = World::new();
        let (anas, own) = (world.anas(), world.key(None, Some(world.harvest.id())));
        let elsewhere = (Uuid::now_v7(), Uuid::now_v7(), None, None);
        let correction = Some(TransferPurpose::Correction);
        let transfer = |purpose, from, to| {
            world.movement(
                MovementKind::Transfer,
                MovementOrigin::Manual,
                purpose,
                None,
                &[(from, -1), (to, 1)],
            )
        };
        let single = |kind, from, buyer| {
            world.movement(kind, MovementOrigin::Manual, None, buyer, &[(from, -1)])
        };
        let labels = {
            let entry = world.ticket(anas);
            let others = world.ticket(world.key(Some(world.joao), None));
            let case = world.usecase(world.store(&entry, anas, 500));
            movement_labels(
                case.usecase.product_repository.as_ref(),
                case.usecase.harvest_repository.as_ref(),
                case.usecase.partner_directory.as_ref(),
                None,
                world.company_id,
                &[entry, others],
            )
            .await
            .unwrap()
        };

        for (movement, balance, kind, description) in [
            (
                single(MovementKind::Exit, anas, None),
                anas,
                UseKind::Withdrawal,
                "Retirada de Soja, Ana",
            ),
            (
                single(MovementKind::Exit, own, Some(world.joao)),
                own,
                UseKind::Sale,
                "Venda de Soja, João",
            ),
            (
                single(MovementKind::Exit, own, None),
                own,
                UseKind::Withdrawal,
                "Retirada de Soja",
            ),
            (
                transfer(
                    Some(TransferPurpose::Sale),
                    own,
                    world.key(Some(world.joao), own.3),
                ),
                own,
                UseKind::Sale,
                "Venda de Soja, João",
            ),
            (
                transfer(correction, anas, world.key(Some(world.joao), anas.3)),
                anas,
                UseKind::Transfer,
                "Transferência de Soja para João",
            ),
            (
                transfer(correction, anas, own),
                anas,
                UseKind::Transfer,
                "Transferência de Soja para o estoque da companhia",
            ),
            (
                transfer(correction, anas, world.key(anas.2, None)),
                anas,
                UseKind::Transfer,
                "Transferência de Soja para o saldo sem safra",
            ),
            (
                transfer(correction, world.key(anas.2, None), anas),
                world.key(anas.2, None),
                UseKind::Transfer,
                "Transferência de Soja para a safra Soja 2025/26",
            ),
            (
                transfer(None, own, elsewhere),
                own,
                UseKind::Transfer,
                "Transferência de Soja para outra companhia",
            ),
            (
                single(MovementKind::Loss, anas, None),
                anas,
                UseKind::Loss,
                "Perda de Soja",
            ),
            (
                single(MovementKind::Adjustment, anas, None),
                anas,
                UseKind::Adjustment,
                "Ajuste de Soja",
            ),
        ] {
            let taken = use_of(&movement, balance, &labels).unwrap();

            assert_eq!(taken.description, description);
            assert_eq!(taken.kind, kind, "{description}");
            assert_eq!(taken.quantity, SACK, "{description}");
            assert_eq!(taken.purchase_id, None, "{description}");
        }
    }

    #[tokio::test]
    async fn the_uses_come_in_pages_and_the_purchases_add_up_over_all_of_them() {
        let world = World::new();
        let entry = world.ticket(world.anas());
        let case = world.usecase(
            world
                .store(&entry, world.anas(), 0)
                .with_movement(world.purchase(Uuid::now_v7(), 100))
                .with_movement(world.purchase(Uuid::now_v7(), 350)),
        );
        let page = |page| PreviewEntryReversalRequest {
            id: entry.id(),
            page: Some(page),
            per_page: Some(1),
        };
        let actor = owner(world.company_id);

        for (number, sacks) in [(1, 350), (2, 100)] {
            let uses = case
                .usecase
                .preview(&actor, page(number))
                .await
                .unwrap()
                .data
                .uses
                .unwrap();

            assert_eq!(uses.items.len(), 1);
            assert_eq!(uses.items[0].quantity, sacks * SACK);
            assert_eq!(uses.total, 2);
            assert_eq!(uses.purchased, 450 * SACK);
        }
        let refused = case.usecase.preview(&actor, page(0)).await;
        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "page",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_balances_and_the_uses_show_only_to_who_may_read_them() {
        let world = World::new();
        let entry = world.ticket(world.anas());
        let case = world.usecase(
            world
                .store(&entry, world.anas(), 50)
                .with_movement(world.purchase(Uuid::now_v7(), 450)),
        );

        let reader = case
            .preview(&member(world.company_id, &["ticket:update"]), entry.id())
            .await;

        assert!(reader.used);
        assert_eq!((reader.balance_now, reader.balance_after), (None, None));
        assert_eq!(reader.uses, None);
        assert_eq!(reader.preview_token, None);
        let refused = case
            .usecase
            .preview(
                &member(
                    world.company_id,
                    &["ticket:read", "movement:read", "stock_balance:read"],
                ),
                PreviewEntryReversalRequest {
                    id: entry.id(),
                    page: None,
                    per_page: None,
                },
            )
            .await;
        assert!(matches!(
            refused,
            Err(UseCaseError::Forbidden("ticket:update"))
        ));
    }

    #[tokio::test]
    async fn only_a_person_with_every_permission_accepts() {
        let world = World::new();
        let entry = world.ticket(world.anas());
        let case = world.usecase(world.store(&entry, world.anas(), 50));
        let token = case
            .preview(&owner(world.company_id), entry.id())
            .await
            .preview_token;
        let without = |missing: &str| {
            let granted: Vec<&str> = ALL.into_iter().filter(|code| *code != missing).collect();
            member(world.company_id, &granted)
        };

        let refused = case
            .accept(&without("ticket:update"), entry.id(), token.clone())
            .await;
        assert_eq!(code(&refused.unwrap_err()), "forbidden");
        for actor in [
            without("movement:create"),
            without("stock_balance:read"),
            integration(world.company_id, &ALL),
            owner(world.company_id).with_assistant_connection(Uuid::now_v7()),
        ] {
            let preview = case.preview(&actor, entry.id()).await;
            assert_eq!(preview.preview_token, None, "{actor:?}");
            assert_eq!(preview.blockers, [], "{actor:?}");
            let refused = case.accept(&actor, entry.id(), token.clone()).await;
            assert_eq!(code(&refused.unwrap_err()), "forbidden", "{actor:?}");
        }
        let automatic = case
            .accept(&system(world.company_id), entry.id(), token.clone())
            .await;
        assert_eq!(code(&automatic.unwrap_err()), "forbidden");
        assert!(case.wrote_nothing());

        for actor in [member(world.company_id, &ALL), owner(world.company_id)] {
            case.accept(&actor, entry.id(), token.clone())
                .await
                .unwrap();
        }
        assert_eq!(case.movements.acceptances().len(), 2);
    }

    #[tokio::test]
    async fn who_may_not_undo_the_ticket_accepts_nothing_and_reads_why() {
        let mut world = World::new();
        let entry = world.ticket(world.anas());
        world.ticket_undo = Arc::new(FakeTicketUndoCheck::refusing(
            entry.origin().id().unwrap(),
            "Só o dono pode desfazer.",
        ));
        let case = world.usecase(world.store(&entry, world.anas(), 50));
        let actor = member(world.company_id, &ALL);
        let token = case.preview(&actor, entry.id()).await.preview_token;

        let refused = case.accept(&actor, entry.id(), token).await.unwrap_err();

        assert!(matches!(
            refused,
            UseCaseError::ForbiddenBecause { message, .. } if message == "Só o dono pode desfazer."
        ));
        assert!(case.wrote_nothing());
    }

    #[tokio::test]
    async fn accepting_keeps_who_accepted_and_the_balance_and_touches_no_stock() {
        let world = World::new();
        let entry = world.ticket(world.anas());
        let case = world.usecase(world.store(&entry, world.anas(), 50));
        let actor = member(world.company_id, &ALL);
        let token = case.preview(&actor, entry.id()).await.preview_token;

        case.accept(&actor, entry.id(), token).await.unwrap();

        let acceptance = &case.movements.acceptances()[0];
        assert_eq!(acceptance.company_id, world.company_id);
        assert_eq!(acceptance.movement_id, entry.id());
        assert_eq!(Some(acceptance.accepted_by), actor.caller().user_id());
        assert_eq!(acceptance.harvest_id, Some(world.harvest.id()));
        assert_eq!(acceptance.balance_after, -450 * SACK);
        let action = &case.movements.actions()[0];
        assert_eq!(action.action, "inventory.movement.accept_reversal");
        assert_eq!(action.entity_id, entry.id());
        assert_eq!(
            action.read_permission.as_deref(),
            Some("stock_balance:read")
        );
        assert_eq!(
            action.personal_fields,
            ["/quantity", "/balance_before", "/balance_after"]
        );
        assert_eq!(action.subject_ids, [world.ana]);
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["balance_before"], 50 * SACK);
        assert_eq!(after["balance_after"], -450 * SACK);
        assert_eq!(after["ticket_id"], json!(entry.origin().id()));
        assert_eq!(case.movements.stored(), [entry]);
        assert_eq!(case.movements.balance(world.anas()), (50 * SACK, 0));
    }

    #[tokio::test]
    async fn a_balance_that_changed_since_the_preview_asks_again() {
        let world = World::new();
        let entry = world.ticket(world.anas());
        let actor = owner(world.company_id);
        let seen = world
            .usecase(world.store(&entry, world.anas(), 50))
            .preview(&actor, entry.id())
            .await
            .preview_token;

        for sacks in [49, 51, 500] {
            let case = world.usecase(world.store(&entry, world.anas(), sacks));

            let refused = case.accept(&actor, entry.id(), seen.clone()).await;

            assert_eq!(code(&refused.unwrap_err()), "balance_changed");
            assert!(case.wrote_nothing());
        }
        let case = world.usecase(world.store(&entry, world.anas(), 50));
        let refused = case.accept(&actor, entry.id(), None).await;
        assert_eq!(code(&refused.unwrap_err()), "balance_changed");
    }

    #[tokio::test]
    async fn a_closed_month_or_harvest_forbids_it_and_the_month_comes_first() {
        let mut world = World::new();
        world.closings = Arc::new(
            FakeHarvestClosingDirectory::default().closed(world.company_id, world.harvest.id()),
        );
        let entry = world.ticket(world.anas());
        let actor = owner(world.company_id);
        let case = world.usecase(world.store(&entry, world.anas(), 50));

        let preview = case.preview(&actor, entry.id()).await;
        assert_eq!(
            preview.blockers,
            [Blocker::ClosedHarvest(world.harvest.id())]
        );
        assert_eq!(preview.preview_token, None);
        let refused = case.accept(&actor, entry.id(), None).await.unwrap_err();
        assert!(matches!(
            &refused,
            UseCaseError::Refused { code: "harvest_closing_in_force", message, harvest_id, .. }
                if message == "A safra Soja 2025/26 está fechada. Reabra o fechamento da safra antes de desfazer esta entrada."
                    && *harvest_id == Some(world.harvest.id())
        ));

        world.months.close(world.company_id, entry.month());
        let preview = case.preview(&actor, entry.id()).await;
        assert_eq!(
            preview.blockers,
            [
                Blocker::ClosedMonth(entry.month()),
                Blocker::ClosedHarvest(world.harvest.id()),
            ]
        );
        let refused = case.accept(&actor, entry.id(), None).await.unwrap_err();
        assert_eq!(code(&refused), "period_closed");
        assert!(case.wrote_nothing());
    }

    #[tokio::test]
    async fn the_companys_own_grain_may_go_below_zero_and_its_other_products_have_to_cover_the_entry()
     {
        let mut world = World::new();
        let actor = owner(world.company_id);
        let own = world.key(None, None);
        let entry = world.ticket(own);
        let case = world.usecase(world.store(&entry, own, 50));
        assert_eq!(case.preview(&actor, entry.id()).await.blockers, []);

        world.product = urea(world.company_id);
        let own = world.key(None, None);
        let entry = world.ticket(own);
        let case = world.usecase(world.store(&entry, own, 50));
        let preview = case.preview(&actor, entry.id()).await;
        assert_eq!(preview.blockers, [Blocker::InsufficientStock]);
        let refused = case.accept(&actor, entry.id(), None).await.unwrap_err();
        assert_eq!(code(&refused), "insufficient_stock");
        let covered = world.usecase(world.store(&entry, own, 500));
        assert_eq!(covered.preview(&actor, entry.id()).await.blockers, []);
    }

    #[tokio::test]
    async fn an_entry_already_undone_has_nothing_to_accept() {
        let world = World::new();
        let entry = world.ticket(world.anas());
        let reversal = Movement::reversal(&entry, entry.occurred_at()).unwrap();
        world.months.close(world.company_id, entry.month());
        let case = world.usecase(
            world
                .store(&entry, world.anas(), 50)
                .with_movement(reversal),
        );
        let actor = owner(world.company_id);

        let preview = case.preview(&actor, entry.id()).await;

        assert_eq!(preview.blockers, [Blocker::NotPosted]);
        assert_eq!(preview.preview_token, None);
        let refused = case.accept(&actor, entry.id(), None).await.unwrap_err();
        assert_eq!(code(&refused), "movement_not_reversible");
    }

    #[tokio::test]
    async fn only_a_tickets_entry_of_the_company_is_found() {
        let world = World::new();
        let entry = world.ticket(world.anas());
        let exit = world.movement(
            MovementKind::Exit,
            MovementOrigin::Ticket(Uuid::now_v7()),
            None,
            None,
            &[(world.anas(), -1)],
        );
        let typed = world.movement(
            MovementKind::Entry,
            MovementOrigin::Manual,
            None,
            None,
            &[(world.anas(), 1)],
        );
        let case = world.usecase(
            world
                .store(&entry, world.anas(), 50)
                .with_movement(exit.clone())
                .with_movement(typed.clone()),
        );

        for (company_id, id) in [
            (Uuid::now_v7(), entry.id()),
            (world.company_id, exit.id()),
            (world.company_id, typed.id()),
            (world.company_id, Uuid::now_v7()),
        ] {
            let actor = owner(company_id);
            let preview = case
                .usecase
                .preview(
                    &actor,
                    PreviewEntryReversalRequest {
                        id,
                        page: None,
                        per_page: None,
                    },
                )
                .await;
            assert!(matches!(preview, Err(UseCaseError::NotFound("movement"))));
            let refused = case.accept(&actor, id, None).await;
            assert_eq!(code(&refused.unwrap_err()), "not_found");
        }
    }

    #[tokio::test]
    async fn a_moved_entry_is_shown_where_its_grain_is_now() {
        let world = World::new();
        let entry = world.ticket(world.anas());
        let none = world.key(Some(world.ana), None);
        let moved = world.movement(
            MovementKind::Transfer,
            MovementOrigin::Manual,
            Some(TransferPurpose::Correction),
            None,
            &[(world.anas(), -500), (none, 500)],
        );
        let case = world.usecase(
            world
                .store(&entry, world.anas(), 9_000)
                .with_move_of(entry.id(), moved)
                .with_balance(none, 20 * SACK, 0),
        );
        let actor = owner(world.company_id);

        let preview = case.preview(&actor, entry.id()).await;

        assert_eq!(preview.harvest_id, None);
        assert_eq!(preview.balance_now, Some(20 * SACK));
        assert_eq!(preview.balance_after, Some(-480 * SACK));
        assert_eq!(preview.uses.unwrap().total, 0);
        case.accept(&actor, entry.id(), preview.preview_token)
            .await
            .unwrap();
        assert_eq!(case.movements.acceptances()[0].harvest_id, None);
    }
}
