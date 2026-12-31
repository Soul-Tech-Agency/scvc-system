use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{Actor, DomainError, PageMeta, PageRequest, StockShortfall, UseCaseError};
use uuid::Uuid;

use super::charge::{GRAIN_DEBT, sacks_text};
use super::history::GrainDebtHistoryResponse;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::user_directory::UserDirectory;
use crate::application::repositories::traits::grain_debt_repository::{
    ChargeOutcome, GrainDebtRepository,
};
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::movement_repository::{
    MovementRecords, NegativeBalance,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::movement::{
    balance_overflow, movement_json, movement_registered_payload, period_closed,
};
use crate::application::usecases::{LabelIds, load_labels, rule};
use crate::enterprise::entities::grain_debt_action::{GrainDebtAction, OffsetDraft};
use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
use crate::enterprise::entities::product::Product;
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

pub struct OffsetGrainDebtRequest {
    pub owner_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Option<Uuid>,
    pub from_harvest_id: Option<Uuid>,
    pub quantity: i64,
    pub expected_open_quantity: i64,
}

/// "Abater com o saldo" (ADR 0046 D3.5): the owner, in person, pays a grain debt with the partner's own grain
/// of another harvest.
pub struct OffsetGrainDebtUseCase {
    grain_debt_repository: Arc<dyn GrainDebtRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    user_directory: Arc<dyn UserDirectory>,
}

fn invalid(field: &'static str, message: &str) -> UseCaseError {
    UseCaseError::from(DomainError::Invalid {
        field,
        message: message.to_string(),
    })
}

impl OffsetGrainDebtUseCase {
    pub fn new(
        grain_debt_repository: Arc<dyn GrainDebtRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        user_directory: Arc<dyn UserDirectory>,
    ) -> Self {
        Self {
            grain_debt_repository,
            product_repository,
            harvest_repository,
            partner_directory,
            user_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: OffsetGrainDebtRequest,
    ) -> Result<GrainDebtHistoryResponse, UseCaseError> {
        let user_id = actor.caller().require_user()?;
        if actor.caller().assistant_connection_id().is_some() {
            return Err(UseCaseError::Forbidden("owner"));
        }
        actor.require_owner()?;
        if request.quantity <= 0 {
            return Err(invalid("quantity", "A quantidade deve ser maior que zero."));
        }
        if request.expected_open_quantity <= 0 {
            return Err(invalid(
                "expected_open_quantity",
                "Informe a quantidade em aberto que a tela mostrou.",
            ));
        }
        if request.from_harvest_id == request.harvest_id {
            return Err(invalid(
                "from_harvest_id",
                "Escolha o saldo de outra safra.",
            ));
        }

        let company_id = actor.company_id();
        if !self
            .partner_directory
            .exists(company_id, request.owner_id)
            .await?
        {
            return Err(UseCaseError::NotFound("partner"));
        }
        let product = self
            .product_repository
            .find_by_id(company_id, request.product_id)
            .await?
            .ok_or(UseCaseError::NotFound("product"))?;
        if !product.is_grain() {
            return Err(rule(
                "grain_debt_offset_not_grain",
                "Só dívidas de grão são abatidas com o saldo de outra safra.",
            ));
        }
        self.harvest_name(company_id, &product, request.harvest_id)
            .await?;
        let from_name = self
            .harvest_name(company_id, &product, request.from_harvest_id)
            .await?;

        let action = self
            .save(actor, user_id, &request, &product, &from_name)
            .await?;

        let labels = load_labels(
            self.product_repository.as_ref(),
            self.harvest_repository.as_ref(),
            Some(self.partner_directory.as_ref()),
            company_id,
            LabelIds {
                products: vec![action.product_id()],
                harvests: action
                    .harvest_id()
                    .into_iter()
                    .chain(action.source_harvest_id())
                    .collect(),
                partners: vec![action.owner_id()],
            },
        )
        .await?;
        let residues = self
            .grain_debt_repository
            .residue_product_ids(company_id, &[action.product_id()])
            .await?;
        let users = self.user_directory.names(company_id, &[user_id]).await?;
        let page = PageRequest::new(None, None)?;
        Ok(GrainDebtHistoryResponse {
            data: vec![action],
            labels,
            residues,
            users,
            titles: HashMap::new(),
            shows_money: false,
            shows_board_price: false,
            shows_people: true,
            meta: PageMeta::new(&page, 1),
        })
    }

    /// The name of a harvest of the product's crop; `None` is "sem safra".
    async fn harvest_name(
        &self,
        company_id: Uuid,
        product: &Product,
        harvest_id: Option<Uuid>,
    ) -> Result<String, UseCaseError> {
        let Some(id) = harvest_id else {
            return Ok("sem safra".to_string());
        };
        let harvest = self
            .harvest_repository
            .find_by_id(company_id, id)
            .await?
            .filter(|harvest| product.category().grain_crop() == Some(harvest.crop()))
            .ok_or(UseCaseError::NotFound("harvest"))?;
        Ok(harvest.name().to_string())
    }

    async fn save(
        &self,
        actor: &Actor,
        user_id: Uuid,
        request: &OffsetGrainDebtRequest,
        product: &Product,
        from_name: &str,
    ) -> Result<GrainDebtAction, UseCaseError> {
        let company_id = actor.company_id();
        let action_id = Uuid::now_v7();
        let line = |harvest_id, quantity, cost| {
            MovementLine::new(
                company_id,
                product.id(),
                Some(request.owner_id),
                harvest_id,
                quantity,
                cost,
            )
        };
        let movement = Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::GrainDebtAction(action_id),
            transfer_purpose: Some(TransferPurpose::Correction),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![
                line(
                    request.from_harvest_id,
                    -request.quantity,
                    LineCost::Average,
                ),
                line(request.harvest_id, request.quantity, LineCost::FromOrigin),
            ],
        })?;
        let action = GrainDebtAction::offset(
            OffsetDraft {
                id: action_id,
                owner_id: request.owner_id,
                product_id: product.id(),
                harvest_id: request.harvest_id,
                from_harvest_id: request.from_harvest_id,
                quantity: request.quantity,
                movement_id: movement.id(),
                created_by: user_id,
            },
            movement.created_at(),
        )?;

        let category = product.category().category();
        let records = |settled: &[Movement], _: &[NegativeBalance]| {
            let actions = settled
                .iter()
                .map(|movement| offset_action(actor, &action, movement))
                .collect();
            let events = settled
                .iter()
                .map(|movement| {
                    let mut payload = movement_registered_payload(movement, category, None);
                    payload.actor_user_id = Some(user_id);
                    EventEnvelope::new(actor, &payload)
                })
                .collect();
            MovementRecords { actions, events }
        };

        match self
            .grain_debt_repository
            .offset(&action, &movement, request.expected_open_quantity, &records)
            .await?
        {
            ChargeOutcome::Charged(..) => Ok(action),
            ChargeOutcome::DebtNotFound => Err(UseCaseError::NotFound(GRAIN_DEBT)),
            ChargeOutcome::DebtChanged => Err(UseCaseError::Conflict {
                code: "grain_debt_changed",
                message: "Esta dívida mudou desde que você abriu. Atualize e tente de novo."
                    .to_string(),
            }),
            ChargeOutcome::DebtExceeded { open_quantity } => Err(UseCaseError::FieldRule {
                code: "grain_debt_exceeded",
                field: "quantity",
                message: format!(
                    "A quantidade passa da dívida em aberto: {} sc.",
                    sacks_text(open_quantity)
                ),
            }),
            ChargeOutcome::InsufficientStock(shortfall) => Err(UseCaseError::StockShortfall {
                code: "insufficient_stock",
                message: format!(
                    "O saldo de {from_name} mudou e já não tem {} sc. Atualize e tente de novo.",
                    sacks_text(request.quantity)
                ),
                field: "quantity",
                shortfall: Box::new(StockShortfall {
                    index: shortfall.index,
                    line: shortfall.line,
                    product_id: shortfall.product_id,
                    owner_id: shortfall.owner_id,
                    harvest_id: shortfall.harvest_id,
                    unit: product.unit().as_str().to_string(),
                    current: shortfall.current,
                    resulting: shortfall.resulting,
                }),
                shows_balances: actor.has("stock_balance:read"),
            }),
            ChargeOutcome::Overflow(line) => Err(balance_overflow(line)),
            ChargeOutcome::Unavailable(entity) => Err(UseCaseError::NotFound(entity)),
            ChargeOutcome::Residue => Err(UseCaseError::NotFound(GRAIN_DEBT)),
            ChargeOutcome::PeriodClosed(closed) => Err(period_closed(closed, None)),
        }
    }
}

fn offset_action(actor: &Actor, action: &GrainDebtAction, movement: &Movement) -> ActionPerformed {
    ActionPerformed::new(
        actor,
        "inventory.grain_debt.offset",
        "grain_debt_action",
        action.id(),
    )
    .after(json!({
        "id": action.id(),
        "kind": action.kind().as_str(),
        "owner_id": action.owner_id(),
        "product_id": action.product_id(),
        "harvest_id": action.harvest_id(),
        "from_harvest_id": action.source_harvest_id(),
        "quantity": action.quantity(),
        "movement": movement_json(movement),
    }))
    .subject_ids([action.owner_id()])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::fakes::user_directory::FakeUserDirectory;
    use crate::application::repositories::fakes::grain_debt_repository::FakeGrainDebtRepository;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{member, owner, soybean, soybean_harvest};
    use crate::enterprise::entities::harvest::Harvest;

    const SACK: i64 = 60_000;

    struct World {
        company_id: Uuid,
        partner: Uuid,
        product: Product,
        harvest: Harvest,
        debts: Arc<FakeGrainDebtRepository>,
        usecase: OffsetGrainDebtUseCase,
    }

    /// Owes 100 sc in a harvest and has 150 sc "sem safra".
    fn world() -> World {
        let company_id = Uuid::now_v7();
        let partner = Uuid::now_v7();
        let product = soybean(company_id);
        let harvest = soybean_harvest(company_id);
        let debts = Arc::new(
            FakeGrainDebtRepository::default()
                .with_balance((company_id, product.id(), Some(partner), None), 150 * SACK)
                .with_balance(
                    (company_id, product.id(), Some(partner), Some(harvest.id())),
                    -100 * SACK,
                ),
        );
        let usecase = OffsetGrainDebtUseCase::new(
            debts.clone(),
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])),
            Arc::new(FakePartnerDirectory::default().with(company_id, partner, "João")),
            Arc::new(FakeUserDirectory::default()),
        );
        World {
            company_id,
            partner,
            product,
            harvest,
            debts,
            usecase,
        }
    }

    fn request(world: &World, quantity: i64) -> OffsetGrainDebtRequest {
        OffsetGrainDebtRequest {
            owner_id: world.partner,
            product_id: world.product.id(),
            harvest_id: Some(world.harvest.id()),
            from_harvest_id: None,
            quantity,
            expected_open_quantity: 100 * SACK,
        }
    }

    #[tokio::test]
    async fn the_owner_pays_the_debt_with_the_partners_other_balance() {
        let world = world();
        world
            .usecase
            .handle(&owner(world.company_id), request(&world, 100 * SACK))
            .await
            .unwrap();

        let (action, movement) = world.debts.charges().remove(0);
        assert_eq!(action.source_harvest_id(), None);
        assert_eq!(action.quantity(), 100 * SACK);
        assert!(
            movement
                .lines()
                .iter()
                .all(|line| line.owner_id() == Some(world.partner))
        );
        assert_eq!(
            world.debts.records()[0].actions[0].action,
            "inventory.grain_debt.offset"
        );
    }

    #[tokio::test]
    async fn never_takes_more_than_the_debt_and_only_the_owner_may() {
        let world = world();
        let clerk = member(world.company_id, &["movement:create"]);

        let above = world
            .usecase
            .handle(&owner(world.company_id), request(&world, 101 * SACK))
            .await;
        let refused = world
            .usecase
            .handle(&clerk, request(&world, 100 * SACK))
            .await;

        assert!(matches!(
            above,
            Err(UseCaseError::FieldRule {
                code: "grain_debt_exceeded",
                ..
            })
        ));
        assert!(matches!(refused, Err(UseCaseError::Forbidden(_))));
        assert!(world.debts.charges().is_empty());
    }
}
