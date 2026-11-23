use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{registered, snapshot, subject_ids};
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::{
    HarvestRepository, MovementRepository, ProductRepository, WriteExtra, fixed_events,
    single_action,
};
use crate::application::usecases::{MAX_AMOUNT, accepted, too_large};
use crate::enterprise::entities::{Movement, MovementDraft, MovementLine, Product};
use crate::enterprise::value_objects::rules::companies_not_same_owner;
use crate::enterprise::value_objects::{AdjustmentDirection, MovementOrigin};

pub(crate) struct DestinationRequest {
    pub(crate) company_id: Option<Uuid>,
    pub(crate) product_id: Option<Uuid>,
    pub(crate) owner_id: Option<Uuid>,
    pub(crate) harvest_id: Option<Uuid>,
}

pub(crate) struct RegisterMovementRequest {
    pub(crate) kind: MovementKind,
    pub(crate) occurred_at: Option<DateTime<Utc>>,
    pub(crate) reason: Option<String>,
    pub(crate) product_id: Uuid,
    pub(crate) owner_id: Option<Uuid>,
    pub(crate) harvest_id: Option<Uuid>,
    pub(crate) quantity: i64,
    pub(crate) cost: Option<i64>,
    pub(crate) direction: Option<AdjustmentDirection>,
    pub(crate) counterparty_id: Option<Uuid>,
    pub(crate) used_in_harvest_id: Option<Uuid>,
    pub(crate) transfer_purpose: Option<TransferPurpose>,
    pub(crate) destination: Option<DestinationRequest>,
}

pub(crate) struct RegisterMovementResponse {
    pub(crate) data: Movement,
}

pub(crate) struct RegisterMovementUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
    partners: Arc<dyn PartnerDirectory>,
    memberships: Arc<dyn MembershipDirectory>,
    companies: Arc<dyn CompanyDirectory>,
}

fn invalid(field: &'static str, message: &str) -> UseCaseError {
    DomainError::invalid(field, message).into()
}

impl RegisterMovementUseCase {
    pub(crate) fn new(
        movement_repository: Arc<dyn MovementRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
        partners: Arc<dyn PartnerDirectory>,
        memberships: Arc<dyn MembershipDirectory>,
        companies: Arc<dyn CompanyDirectory>,
    ) -> Self {
        Self {
            movement_repository,
            product_repository,
            harvest_repository,
            partners,
            memberships,
            companies,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RegisterMovementRequest,
    ) -> Result<RegisterMovementResponse, UseCaseError> {
        actor.require("movement:create")?;

        let company_id = actor.company_id();
        let kind = request.kind;
        if kind == MovementKind::Reversal {
            return Err(invalid("kind", "Um estorno não é registrado por aqui."));
        }
        if request.quantity <= 0 {
            return Err(invalid(
                "quantity",
                "A quantidade precisa ser maior que zero.",
            ));
        }
        if request.quantity > MAX_AMOUNT {
            return Err(too_large("quantity").into());
        }
        let product = self
            .product_repository
            .find_by_id(company_id, request.product_id)
            .await?
            .ok_or(UseCaseError::NotFound("product"))?;
        let grain = product.category().is_grain();
        let harvest_id = self
            .line_harvest(company_id, &product, request.harvest_id, "harvest_id")
            .await?;
        self.check_partner(company_id, request.owner_id).await?;
        if kind == MovementKind::Exit {
            self.check_partner(company_id, request.counterparty_id)
                .await?;
        }
        if let Some(used_in) = request.used_in_harvest_id {
            self.harvest_repository
                .find_by_id(company_id, used_in)
                .await?
                .ok_or(UseCaseError::NotFound("harvest"))?;
        }
        let sign = match (kind, request.direction) {
            (MovementKind::Adjustment, Some(AdjustmentDirection::Increase)) => 1,
            (MovementKind::Adjustment, Some(AdjustmentDirection::Decrease)) => -1,
            (MovementKind::Adjustment, None) => {
                return Err(invalid(
                    "direction",
                    "Informe se o ajuste aumenta ou diminui o saldo.",
                ));
            }
            (_, Some(_)) => return Err(invalid("direction", "Só o ajuste tem direção.")),
            (MovementKind::Entry, None) => 1,
            _ => -1,
        };
        let cost = self.typed_cost(&product, sign, kind, request.cost)?;
        let origin = MovementLine::new(
            1,
            company_id,
            product.id(),
            request.owner_id,
            harvest_id,
            sign * request.quantity,
            cost,
        );
        let mut lines = vec![origin];
        match (kind, request.destination) {
            (MovementKind::Transfer, Some(destination)) => {
                lines.push(
                    self.destination(actor, &product, destination, request.quantity)
                        .await?,
                );
            }
            (MovementKind::Transfer, None) => {
                return Err(invalid(
                    "destination",
                    "Informe o destino da transferência.",
                ));
            }
            (_, Some(_)) => return Err(invalid("destination", "Só a transferência tem destino.")),
            (_, None) => {}
        }
        if request.transfer_purpose == Some(TransferPurpose::Purchase) {
            return Err(invalid(
                "transfer_purpose",
                "A compra é registrada pelo financeiro.",
            ));
        }

        let now = Utc::now();
        let movement = Movement::new(
            MovementDraft {
                company_id,
                kind,
                origin: MovementOrigin::Manual,
                transfer_purpose: request.transfer_purpose,
                reason: request.reason,
                counterparty_id: request.counterparty_id,
                used_in_harvest_id: request.used_in_harvest_id,
                occurred_at: request.occurred_at.unwrap_or(now),
                grain,
                lines,
            },
            now,
        )?;
        let event = registered(actor, &movement, product.category().as_str(), None);
        let base = ActionPerformed::new(
            actor,
            "inventory.movement.register",
            "movement",
            movement.id(),
        )
        .personal_fields(["/reason"])
        .subject_ids(subject_ids(&movement));
        let base = match movement
            .lines()
            .iter()
            .map(|line| line.company_id)
            .find(|line_company| *line_company != company_id)
        {
            Some(destination) => base.other_company(destination),
            None => base,
        };
        let action = single_action(move |saved: &[Movement]| match saved.first() {
            Some(movement) => base.after(snapshot(movement)),
            None => base,
        });
        let saved = accepted(
            self.movement_repository
                .register(
                    vec![movement],
                    action,
                    fixed_events(vec![event]),
                    WriteExtra::default(),
                )
                .await?,
        )?
        .into_iter()
        .next()
        .ok_or(UseCaseError::NotFound("movement"))?;

        Ok(RegisterMovementResponse { data: saved })
    }

    fn typed_cost(
        &self,
        product: &Product,
        sign: i64,
        kind: MovementKind,
        cost: Option<i64>,
    ) -> Result<i64, UseCaseError> {
        let accepts = !product.category().is_grain()
            && sign > 0
            && matches!(kind, MovementKind::Entry | MovementKind::Adjustment);
        match cost {
            Some(_) if !accepts => Err(invalid(
                "cost",
                "Só a entrada e o ajuste para mais de um produto que não é grão têm custo.",
            )),
            Some(value) if value < 0 => Err(invalid("cost", "O custo não pode ser negativo.")),
            Some(value) if value > MAX_AMOUNT => Err(too_large("cost").into()),
            Some(value) => Ok(value),
            None if accepts => Err(invalid(
                "cost",
                "Informe o custo total. Use 0 se não houver.",
            )),
            None => Ok(0),
        }
    }

    async fn check_partner(
        &self,
        company_id: Uuid,
        partner_id: Option<Uuid>,
    ) -> Result<(), UseCaseError> {
        if let Some(id) = partner_id
            && !self.partners.exists(company_id, id).await?
        {
            return Err(UseCaseError::NotFound("partner"));
        }
        Ok(())
    }

    async fn line_harvest(
        &self,
        company_id: Uuid,
        product: &Product,
        harvest_id: Option<Uuid>,
        field: &'static str,
    ) -> Result<Option<Uuid>, UseCaseError> {
        let Some(id) = harvest_id else {
            return Ok(None);
        };
        let Some(crop) = product.category().grain_crop() else {
            return Err(invalid(field, "Só o grão é guardado por safra."));
        };
        let harvest = self
            .harvest_repository
            .find_by_id(company_id, id)
            .await?
            .ok_or(UseCaseError::NotFound("harvest"))?;
        if harvest.crop() != crop {
            return Err(invalid(field, "A safra é de outra cultura."));
        }
        Ok(Some(id))
    }

    async fn destination(
        &self,
        actor: &Actor,
        product: &Product,
        destination: DestinationRequest,
        quantity: i64,
    ) -> Result<MovementLine, UseCaseError> {
        let active = actor.company_id();
        let company_id = destination.company_id.unwrap_or(active);
        let destination_product = if company_id == active {
            if destination.product_id.is_some_and(|id| id != product.id()) {
                return Err(invalid(
                    "destination.product_id",
                    "Na mesma empresa, a transferência é do mesmo produto.",
                ));
            }
            product.clone()
        } else {
            self.check_other_company(actor, company_id).await?;
            let id = destination.product_id.ok_or_else(|| {
                invalid("destination.product_id", "Informe o produto no destino.")
            })?;
            let found = self
                .product_repository
                .find_by_id(company_id, id)
                .await?
                .ok_or(UseCaseError::NotFound("product"))?;
            if found.category() != product.category() || found.unit() != product.unit() {
                return Err(invalid(
                    "destination.product_id",
                    "O produto do destino precisa ter a mesma categoria, sub-item e unidade.",
                ));
            }
            found
        };
        let harvest_id = self
            .line_harvest(
                company_id,
                &destination_product,
                destination.harvest_id,
                "destination.harvest_id",
            )
            .await?;
        self.check_partner(company_id, destination.owner_id).await?;
        Ok(MovementLine::new(
            2,
            company_id,
            destination_product.id(),
            destination.owner_id,
            harvest_id,
            quantity,
            0,
        ))
    }

    async fn check_other_company(
        &self,
        actor: &Actor,
        company_id: Uuid,
    ) -> Result<(), UseCaseError> {
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;
        if !self
            .memberships
            .allows(company_id, user_id, "movement:create")
            .await?
        {
            return Err(UseCaseError::Forbidden("movement:create"));
        }
        let documents = self
            .companies
            .documents(&[actor.company_id(), company_id])
            .await?;
        let same_owner = match (
            documents.get(&actor.company_id()),
            documents.get(&company_id),
        ) {
            (Some(origin), Some(destination)) => origin.root() == destination.root(),
            _ => false,
        };
        if !same_owner {
            return Err(companies_not_same_owner().into());
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeSet;

    use shared_kernel::events::MovementRegistered;

    use super::*;
    use crate::application::ports::fakes::FakeDirectory;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{
        invalid_field, is_forbidden, is_not_found, owner, restricted, rule_code,
    };
    use crate::enterprise::entities::Harvest;
    use crate::enterprise::entities::harvest::tests::soybean_2025;
    use crate::enterprise::entities::product::tests::{diesel, soybean, soybean_seed};
    use crate::enterprise::entities::stock_balance::BalanceAddress;

    pub(crate) struct Fixture {
        pub(crate) inventory: Arc<FakeInventory>,
        pub(crate) directory: Arc<FakeDirectory>,
        pub(crate) company_id: Uuid,
        pub(crate) diesel: Product,
        pub(crate) soybean: Product,
        pub(crate) harvest: Harvest,
        pub(crate) partner: Uuid,
    }

    impl Fixture {
        pub(crate) fn new() -> Self {
            let inventory = FakeInventory::new();
            let directory = FakeDirectory::new();
            let company_id = Uuid::now_v7();
            let diesel = diesel(company_id);
            let soybean = soybean(company_id);
            let harvest = soybean_2025(company_id);
            let partner = Uuid::now_v7();
            inventory.add_product(diesel.clone());
            inventory.add_product(soybean.clone());
            inventory.add_harvest(harvest.clone());
            directory.add_partner(company_id, partner);
            Self {
                inventory,
                directory,
                company_id,
                diesel,
                soybean,
                harvest,
                partner,
            }
        }

        pub(crate) fn usecase(&self) -> RegisterMovementUseCase {
            RegisterMovementUseCase::new(
                self.inventory.clone(),
                self.inventory.clone(),
                self.inventory.clone(),
                self.directory.clone(),
                self.directory.clone(),
                self.directory.clone(),
            )
        }

        pub(crate) fn at(
            &self,
            product: &Product,
            owner_id: Option<Uuid>,
            harvest_id: Option<Uuid>,
        ) -> BalanceAddress {
            BalanceAddress {
                company_id: product.company_id(),
                product_id: product.id(),
                owner_id,
                harvest_id,
            }
        }
    }

    pub(crate) fn request(
        kind: MovementKind,
        product: &Product,
        quantity: i64,
    ) -> RegisterMovementRequest {
        RegisterMovementRequest {
            kind,
            occurred_at: None,
            reason: None,
            product_id: product.id(),
            owner_id: None,
            harvest_id: None,
            quantity,
            cost: (kind == MovementKind::Entry && !product.category().is_grain()).then_some(0),
            direction: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            transfer_purpose: None,
            destination: None,
        }
    }

    #[tokio::test]
    async fn a_manual_entry_or_increase_outside_grain_requires_its_cost_and_accepts_zero() {
        let f = Fixture::new();
        let mut without = request(MovementKind::Entry, &f.diesel, 1);
        without.cost = None;
        let increase = |cost| {
            let mut increase = request(MovementKind::Adjustment, &f.diesel, 1);
            increase.direction = Some(AdjustmentDirection::Increase);
            increase.reason = Some("Contagem".into());
            increase.cost = cost;
            increase
        };

        let missing = f.usecase().handle(&owner(f.company_id), without).await;
        let zero = f
            .usecase()
            .handle(
                &owner(f.company_id),
                request(MovementKind::Entry, &f.diesel, 1),
            )
            .await;
        let adjustment = f
            .usecase()
            .handle(&owner(f.company_id), increase(None))
            .await;
        let adjustment_zero = f
            .usecase()
            .handle(&owner(f.company_id), increase(Some(0)))
            .await;

        assert_eq!(invalid_field(&missing), Some("cost"));
        assert_eq!(zero.unwrap().data.lines()[0].cost, 0);
        assert_eq!(invalid_field(&adjustment), Some("cost"));
        assert_eq!(adjustment_zero.unwrap().data.lines()[0].cost, 0);
    }

    #[tokio::test]
    async fn an_entry_adds_quantity_and_cost_and_publishes_movement_registered() {
        let f = Fixture::new();
        let mut entry = request(MovementKind::Entry, &f.diesel, 2_000_000);
        entry.cost = Some(1_200_000);

        let movement = f
            .usecase()
            .handle(&restricted(f.company_id, &["movement:create"]), entry)
            .await
            .unwrap()
            .data;

        assert_eq!(movement.lines()[0].quantity, 2_000_000);
        assert_eq!(movement.lines()[0].cost, 1_200_000);
        assert_eq!(
            f.inventory.balance(f.at(&f.diesel, None, None)),
            crate::enterprise::entities::BalanceState {
                quantity: 2_000_000,
                value: 1_200_000
            }
        );
        let event = f.inventory.events()[0]
            .decode::<MovementRegistered>()
            .unwrap();
        assert_eq!(event.movement_id, movement.id());
        assert_eq!(event.category, "fuel");
        assert_eq!(event.changes[0].delta, 2_000_000);
        assert_eq!(
            f.inventory.actions()[0].action,
            "inventory.movement.register"
        );
        assert_eq!(
            f.inventory.actions()[0].personal_fields,
            vec!["/reason".to_string()]
        );
        assert_eq!(f.inventory.actions()[0].other_company_id, None);
    }

    #[tokio::test]
    async fn an_exit_takes_the_average_cost_and_can_say_the_harvest_it_was_used_in() {
        let f = Fixture::new();
        f.inventory
            .set_balance(f.at(&f.diesel, None, None), 3_000_000, 1_830_000);
        let mut exit = request(MovementKind::Exit, &f.diesel, 1_200_000);
        exit.used_in_harvest_id = Some(f.harvest.id());

        let movement = f
            .usecase()
            .handle(&owner(f.company_id), exit)
            .await
            .unwrap()
            .data;

        assert_eq!(movement.lines()[0].cost, -732_000);
        assert_eq!(movement.used_in_harvest_id(), Some(f.harvest.id()));
        let after = f.inventory.actions()[0].after.clone().unwrap();
        assert_eq!(after["lines"][0]["cost"], -732_000);
        let balance = f.inventory.balance(f.at(&f.diesel, None, None));
        assert_eq!((balance.quantity, balance.value), (1_800_000, 1_098_000));
    }

    #[tokio::test]
    async fn an_exit_without_stock_is_insufficient_and_writes_nothing() {
        let f = Fixture::new();

        let result = f
            .usecase()
            .handle(
                &owner(f.company_id),
                request(MovementKind::Exit, &f.diesel, 1),
            )
            .await;

        assert_eq!(rule_code(&result), Some("insufficient_stock"));
        assert!(f.inventory.movements().is_empty());
        assert!(f.inventory.events().is_empty());
    }

    #[tokio::test]
    async fn a_grain_exit_loss_or_decrease_beyond_the_balance_goes_negative() {
        let f = Fixture::new();
        let own = f.at(&f.soybean, None, None);
        let mut loss = request(MovementKind::Loss, &f.soybean, 2_000);
        loss.reason = Some("Quebra".into());
        let mut decrease = request(MovementKind::Adjustment, &f.soybean, 3_000);
        decrease.direction = Some(AdjustmentDirection::Decrease);
        decrease.reason = Some("Contagem".into());

        for movement in [
            request(MovementKind::Exit, &f.soybean, 1_000),
            loss,
            decrease,
        ] {
            f.usecase()
                .handle(&owner(f.company_id), movement)
                .await
                .unwrap();
        }

        assert_eq!(f.inventory.balance(own).quantity, -6_000);
        assert_eq!(f.inventory.balance(own).value, 0);
        assert_eq!(f.inventory.movements().len(), 3);
    }

    #[tokio::test]
    async fn a_partner_grain_exit_beyond_the_balance_goes_negative() {
        let f = Fixture::new();
        let held = f.at(&f.soybean, Some(f.partner), Some(f.harvest.id()));
        f.inventory.set_balance(held, 6_000, 0);
        let mut exit = request(MovementKind::Exit, &f.soybean, 18_000);
        exit.owner_id = Some(f.partner);
        exit.harvest_id = Some(f.harvest.id());

        f.usecase()
            .handle(&owner(f.company_id), exit)
            .await
            .unwrap();

        assert_eq!(f.inventory.balance(held).quantity, -12_000);
    }

    #[tokio::test]
    async fn a_grain_sale_transfer_from_own_stock_may_go_negative() {
        let f = Fixture::new();
        let mut sale = request(MovementKind::Transfer, &f.soybean, 5_000);
        sale.transfer_purpose = Some(TransferPurpose::Sale);
        sale.destination = Some(DestinationRequest {
            company_id: None,
            product_id: None,
            owner_id: Some(f.partner),
            harvest_id: None,
        });

        f.usecase()
            .handle(&owner(f.company_id), sale)
            .await
            .unwrap();

        assert_eq!(
            f.inventory.balance(f.at(&f.soybean, None, None)).quantity,
            -5_000
        );
        assert_eq!(
            f.inventory
                .balance(f.at(&f.soybean, Some(f.partner), None))
                .quantity,
            5_000
        );
    }

    #[tokio::test]
    async fn a_seed_exit_without_stock_is_insufficient_and_writes_nothing() {
        let f = Fixture::new();
        let seed = soybean_seed(f.company_id);
        f.inventory.add_product(seed.clone());
        f.inventory.set_balance(f.at(&seed, None, None), 10, 0);

        let result = f
            .usecase()
            .handle(&owner(f.company_id), request(MovementKind::Exit, &seed, 11))
            .await;

        assert_eq!(rule_code(&result), Some("insufficient_stock"));
        assert_eq!(f.inventory.balance(f.at(&seed, None, None)).quantity, 10);
        assert!(f.inventory.movements().is_empty());
    }

    #[tokio::test]
    async fn grain_goes_in_a_harvest_of_its_crop_and_never_carries_cost() {
        let f = Fixture::new();
        let mut entry = request(MovementKind::Entry, &f.soybean, 30_000_000);
        entry.harvest_id = Some(f.harvest.id());
        entry.owner_id = Some(f.partner);

        let movement = f
            .usecase()
            .handle(&owner(f.company_id), entry)
            .await
            .unwrap()
            .data;
        let mut with_cost = request(MovementKind::Entry, &f.soybean, 1);
        with_cost.cost = Some(10);
        let mut diesel_harvest = request(MovementKind::Entry, &f.diesel, 1);
        diesel_harvest.harvest_id = Some(f.harvest.id());

        assert_eq!(movement.lines()[0].harvest_id, Some(f.harvest.id()));
        assert_eq!(
            f.inventory
                .balance(f.at(&f.soybean, Some(f.partner), Some(f.harvest.id())))
                .quantity,
            30_000_000
        );
        assert_eq!(
            invalid_field(&f.usecase().handle(&owner(f.company_id), with_cost).await),
            Some("cost")
        );
        assert_eq!(
            invalid_field(
                &f.usecase()
                    .handle(&owner(f.company_id), diesel_harvest)
                    .await
            ),
            Some("harvest_id")
        );
    }

    #[tokio::test]
    async fn unknown_product_owner_counterparty_or_harvest_is_not_found() {
        let f = Fixture::new();
        let usecase = f.usecase();
        let other = diesel(Uuid::now_v7());
        let mut owner_missing = request(MovementKind::Entry, &f.diesel, 1);
        owner_missing.owner_id = Some(Uuid::now_v7());
        f.inventory.set_balance(f.at(&f.diesel, None, None), 10, 0);
        let mut buyer_missing = request(MovementKind::Exit, &f.diesel, 1);
        buyer_missing.counterparty_id = Some(Uuid::now_v7());
        let mut harvest_missing = request(MovementKind::Exit, &f.diesel, 1);
        harvest_missing.used_in_harvest_id = Some(Uuid::now_v7());

        for result in [
            usecase
                .handle(
                    &owner(f.company_id),
                    request(MovementKind::Entry, &other, 1),
                )
                .await,
            usecase.handle(&owner(f.company_id), owner_missing).await,
            usecase.handle(&owner(f.company_id), buyer_missing).await,
            usecase.handle(&owner(f.company_id), harvest_missing).await,
        ] {
            assert!(is_not_found(&result));
        }
    }

    #[tokio::test]
    async fn adjustment_needs_a_direction_and_a_reason_and_requires_permission() {
        let f = Fixture::new();
        let usecase = f.usecase();
        let mut no_direction = request(MovementKind::Adjustment, &f.diesel, 5);
        no_direction.reason = Some("Inventário".into());
        let mut increase = request(MovementKind::Adjustment, &f.diesel, 5);
        increase.reason = Some("Inventário".into());
        increase.direction = Some(AdjustmentDirection::Increase);
        increase.cost = Some(30);

        assert_eq!(
            invalid_field(&usecase.handle(&owner(f.company_id), no_direction).await),
            Some("direction")
        );
        let movement = usecase
            .handle(&owner(f.company_id), increase)
            .await
            .unwrap()
            .data;
        assert_eq!(movement.lines()[0].quantity, 5);
        assert_eq!(f.inventory.balance(f.at(&f.diesel, None, None)).value, 30);
        assert!(is_forbidden(
            &usecase
                .handle(
                    &restricted(f.company_id, &["movement:read"]),
                    request(MovementKind::Entry, &f.diesel, 1)
                )
                .await
        ));
    }

    #[tokio::test]
    async fn a_sale_moves_own_stock_to_a_partner_with_its_cost() {
        let f = Fixture::new();
        f.inventory.set_balance(f.at(&f.diesel, None, None), 3, 10);
        let mut sale = request(MovementKind::Transfer, &f.diesel, 1);
        sale.transfer_purpose = Some(TransferPurpose::Sale);
        sale.destination = Some(DestinationRequest {
            company_id: None,
            product_id: None,
            owner_id: Some(f.partner),
            harvest_id: None,
        });

        let movement = f
            .usecase()
            .handle(&owner(f.company_id), sale)
            .await
            .unwrap()
            .data;

        assert_eq!(movement.lines()[1].cost, 3);
        assert_eq!(
            f.inventory.balance(f.at(&f.diesel, Some(f.partner), None)),
            crate::enterprise::entities::BalanceState {
                quantity: 1,
                value: 3
            }
        );
        let event = f.inventory.events()[0]
            .decode::<MovementRegistered>()
            .unwrap();
        assert_eq!(event.transfer_purpose, Some(TransferPurpose::Sale));
        assert_eq!(event.changes.len(), 2);
    }

    #[tokio::test]
    async fn a_purchase_transfer_never_comes_from_the_api() {
        let f = Fixture::new();
        let mut purchase = request(MovementKind::Transfer, &f.diesel, 1);
        purchase.owner_id = Some(f.partner);
        purchase.transfer_purpose = Some(TransferPurpose::Purchase);
        purchase.destination = Some(DestinationRequest {
            company_id: None,
            product_id: None,
            owner_id: None,
            harvest_id: None,
        });

        let result = f.usecase().handle(&owner(f.company_id), purchase).await;

        assert_eq!(invalid_field(&result), Some("transfer_purpose"));
    }

    struct Between {
        f: Fixture,
        destination: Uuid,
        destination_diesel: Product,
        actor: Actor,
    }

    fn between(origin_document: &str, destination_document: &str) -> Between {
        let f = Fixture::new();
        let destination = Uuid::now_v7();
        let destination_diesel = diesel(destination);
        f.inventory.add_product(destination_diesel.clone());
        f.directory.add_company(f.company_id, origin_document);
        f.directory.add_company(destination, destination_document);
        f.inventory
            .set_balance(f.at(&f.diesel, None, None), 10, 100);
        let user_id = Uuid::now_v7();
        let actor = Actor::user(None, user_id, f.company_id, true, BTreeSet::new());
        f.directory.allow(destination, user_id, "movement:create");
        Between {
            f,
            destination,
            destination_diesel,
            actor,
        }
    }

    fn between_request(b: &Between) -> RegisterMovementRequest {
        let mut transfer = request(MovementKind::Transfer, &b.f.diesel, 4);
        transfer.destination = Some(DestinationRequest {
            company_id: Some(b.destination),
            product_id: Some(b.destination_diesel.id()),
            owner_id: None,
            harvest_id: None,
        });
        transfer
    }

    #[tokio::test]
    async fn a_transfer_between_companies_of_the_same_owner_moves_stock_and_cost() {
        let b = between("11222333000181", "11222333000262");

        let movement =
            b.f.usecase()
                .handle(&b.actor, between_request(&b))
                .await
                .unwrap()
                .data;

        assert_eq!(movement.lines()[1].company_id, b.destination);
        assert_eq!(movement.transfer_purpose(), None);
        assert_eq!(
            b.f.inventory.actions()[0].other_company_id,
            Some(b.destination)
        );
        assert_eq!(
            b.f.inventory
                .balance(b.f.at(&b.destination_diesel, None, None)),
            crate::enterprise::entities::BalanceState {
                quantity: 4,
                value: 40
            }
        );
    }

    #[tokio::test]
    async fn a_transfer_between_different_owners_is_refused() {
        let b = between("11222333000181", "52998224725");

        let result = b.f.usecase().handle(&b.actor, between_request(&b)).await;

        assert_eq!(rule_code(&result), Some("companies_not_same_owner"));
    }

    #[tokio::test]
    async fn a_transfer_between_companies_needs_the_permission_in_the_destination_and_a_user() {
        let b = between("11222333000181", "11222333000262");
        let stranger = Actor::user(None, Uuid::now_v7(), b.f.company_id, true, BTreeSet::new());
        let system = Actor::system(None, b.f.company_id);

        assert!(is_forbidden(
            &b.f.usecase().handle(&stranger, between_request(&b)).await
        ));
        assert!(is_forbidden(
            &b.f.usecase().handle(&system, between_request(&b)).await
        ));
    }

    #[tokio::test]
    async fn the_destination_product_must_match_category_and_unit() {
        let b = between("11222333000181", "11222333000262");
        let soybean_there = soybean(b.destination);
        b.f.inventory.add_product(soybean_there.clone());
        let mut transfer = between_request(&b);
        if let Some(destination) = transfer.destination.as_mut() {
            destination.product_id = Some(soybean_there.id());
        }

        let result = b.f.usecase().handle(&b.actor, transfer).await;

        assert_eq!(invalid_field(&result), Some("destination.product_id"));
    }

    #[tokio::test]
    async fn amounts_beyond_the_ceiling_or_sums_beyond_bigint_are_invalid() {
        let f = Fixture::new();
        let usecase = f.usecase();
        let mut huge_cost = request(MovementKind::Entry, &f.diesel, 1);
        huge_cost.cost = Some(MAX_AMOUNT + 1);
        f.inventory
            .set_balance(f.at(&f.diesel, None, None), i64::MAX - 5, 0);

        let quantity = usecase
            .handle(
                &owner(f.company_id),
                request(MovementKind::Entry, &f.diesel, MAX_AMOUNT + 1),
            )
            .await;
        let cost = usecase.handle(&owner(f.company_id), huge_cost).await;
        let overflow = usecase
            .handle(
                &owner(f.company_id),
                request(MovementKind::Entry, &f.diesel, 10),
            )
            .await;
        let at_ceiling = usecase
            .handle(
                &owner(f.company_id),
                request(MovementKind::Entry, &f.soybean, MAX_AMOUNT),
            )
            .await;

        assert_eq!(invalid_field(&quantity), Some("quantity"));
        assert_eq!(invalid_field(&cost), Some("cost"));
        assert_eq!(invalid_field(&overflow), Some("quantity"));
        assert!(at_ceiling.is_ok());
        assert_eq!(f.inventory.movements().len(), 1);
    }

    #[tokio::test]
    async fn a_reversal_cannot_be_registered_and_the_quantity_must_be_positive() {
        let f = Fixture::new();

        assert_eq!(
            invalid_field(
                &f.usecase()
                    .handle(
                        &owner(f.company_id),
                        request(MovementKind::Reversal, &f.diesel, 1)
                    )
                    .await
            ),
            Some("kind")
        );
        assert_eq!(
            invalid_field(
                &f.usecase()
                    .handle(
                        &owner(f.company_id),
                        request(MovementKind::Entry, &f.diesel, 0)
                    )
                    .await
            ),
            Some("quantity")
        );
    }
}
