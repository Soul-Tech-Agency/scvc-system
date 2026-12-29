use chrono::NaiveDate;
use serde_json::{Value, json};
use shared_kernel::events::{
    ActionPerformed, EventEnvelope, InputPurchaseItem as EventItem, InputPurchaseRegistered,
};
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{input_purchase_json, label_ids};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::card::used::with_card;
pub use crate::application::usecases::commercial::PaidFromInput;
use crate::application::usecases::commercial::{GeneratedTitle, generated, settle_paid};
use crate::application::usecases::period_lock;
use crate::application::usecases::purchase_request_expense::{
    has_expense_refusal, input_purchase_changed, refuse_payroll, require_bought,
};
use crate::application::usecases::settlement::card_race;
use crate::application::usecases::title::{InstallmentInput, capped_installments, drafts};
use crate::application::usecases::{
    Labels, Ports, Repositories, attempt_of, invalid, load_labels, record_removed, require_partner,
    rule,
};
use crate::enterprise::entities::input_purchase::{
    InputPurchase, InputPurchaseDraft, InputPurchaseItem,
};
use crate::enterprise::entities::title::InstallmentDraft;
use crate::enterprise::value_objects::calendar::{format_date, start_of};
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputItemInput {
    pub product_id: Uuid,
    pub quantity: i64,
    pub cost: i64,
}

pub struct RegisterInputPurchaseRequest {
    pub supplier_id: Uuid,
    pub invoice_number: Option<String>,
    pub purchased_on: NaiveDate,
    pub category_id: Uuid,
    pub items: Vec<InputItemInput>,
    pub installments: Option<Vec<InstallmentInput>>,
    pub paid_from: Option<PaidFromInput>,
    pub retry: Option<RequestKey>,
    pub purchase_request_id: Option<Uuid>,
    pub purchase_request_version: Option<i64>,
}

pub struct RegisterInputPurchaseResponse {
    pub data: InputPurchase,
    pub labels: Labels,
    /// The input purchase an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterInputPurchaseUseCase {
    repositories: Repositories,
    ports: Ports,
}

fn describe(purchase: &InputPurchase) -> String {
    match purchase.invoice_number() {
        Some(number) => format!(
            "Compra de insumos (NF {number}) em {}",
            format_date(purchase.purchased_on())
        ),
        None => format!(
            "Compra de insumos em {}",
            format_date(purchase.purchased_on())
        ),
    }
}

impl RegisterInputPurchaseUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterInputPurchaseRequest,
    ) -> Result<RegisterInputPurchaseResponse, UseCaseError> {
        actor.require("input_purchase:create")?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, &request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(response) => Ok(response),
            Outcome::Replayed(id) => {
                let purchase = self
                    .repositories
                    .input_purchases
                    .find(actor.company_id(), id)
                    .await?
                    .filter(|purchase| !purchase.is_undone())
                    .ok_or_else(record_removed)?;
                self.respond(actor, purchase, true).await
            }
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        request: &RegisterInputPurchaseRequest,
        attempt: Option<&Attempt>,
    ) -> Result<RegisterInputPurchaseResponse, UseCaseError> {
        for item in &request.items {
            capped_money("items", item.cost)?;
        }
        capped_installments(request.installments.as_deref().unwrap_or_default())?;

        let items = request
            .items
            .iter()
            .map(|item| InputPurchaseItem::new(item.product_id, item.quantity, item.cost))
            .collect::<Result<Vec<_>, _>>()?;
        let mut purchase = InputPurchase::new(InputPurchaseDraft {
            company_id: actor.company_id(),
            supplier_id: request.supplier_id,
            invoice_number: request.invoice_number.as_deref(),
            purchased_on: request.purchased_on,
            category_id: request.category_id,
            items,
        })?;
        purchase.name_purchase_request(request.purchase_request_id);
        let installments = match (&request.installments, request.paid_from) {
            (Some(_), Some(_)) => {
                return Err(invalid(
                    "paid_from",
                    "Informe as parcelas ou a conta do pagamento, não os dois.",
                ));
            }
            (None, None) => {
                return Err(invalid(
                    "installments",
                    "Informe as parcelas ou a conta de onde a compra já foi paga.",
                ));
            }
            (Some(installments), None) => {
                let total: i128 = installments
                    .iter()
                    .map(|installment| i128::from(installment.amount))
                    .sum();
                if total != i128::from(purchase.total()) {
                    return Err(rule(
                        "installments_total_mismatch",
                        "O total das parcelas deve ser igual ao total dos itens.",
                    ));
                }
                drafts(installments)
            }
            (None, Some(paid_from)) => vec![InstallmentDraft {
                due_on: paid_from.settled_on,
                amount: purchase.total(),
            }],
        };
        require_partner(&self.ports, actor.company_id(), request.supplier_id).await?;
        period_lock::check_month(
            &self.repositories,
            actor.company_id(),
            purchase.purchased_on(),
        )
        .await?;
        let category = self
            .repositories
            .categories
            .find(actor.company_id(), request.category_id)
            .await?
            .ok_or(UseCaseError::NotFound("category"))?;
        TitleKind::Payable.check_category(category.kind())?;
        refuse_payroll(
            "purchase_request_id",
            request.purchase_request_id,
            &category,
        )?;
        let mut product_ids: Vec<Uuid> = purchase
            .items()
            .iter()
            .map(|item| item.product_id())
            .collect();
        product_ids.sort();
        product_ids.dedup();
        let products = self
            .ports
            .products
            .find(actor.company_id(), &product_ids)
            .await?;
        for id in &product_ids {
            let product = products
                .iter()
                .find(|product| product.id == *id)
                .ok_or(UseCaseError::NotFound("product"))?;
            if product.is_grain() {
                return Err(rule(
                    "product_is_grain",
                    "Uma compra de insumos não leva grão: a compra de grão do produtor é registrada em Compras.",
                ));
            }
        }

        let purchase_request = require_bought(
            &self.ports,
            actor.company_id(),
            request.purchase_request_id,
            request.purchase_request_version,
        )
        .await?;

        let mut title = generated(GeneratedTitle {
            company_id: actor.company_id(),
            kind: TitleKind::Payable,
            partner_id: purchase.supplier_id(),
            description: &describe(&purchase),
            category_id: category.id(),
            origin: TitleOrigin::InputPurchase(purchase.id()),
            installments,
        })?;
        let mut changes = Changes::default();
        let mut paid_card = Value::Null;
        if let Some(paid_from) = request.paid_from {
            paid_card =
                settle_paid(&self.repositories, &mut title, paid_from, &mut changes).await?;
        }

        let mut after = json!({
            "input_purchase": input_purchase_json(&purchase),
            "title_id": title.id(),
            "paid": request.paid_from.is_some(),
        });
        with_card(&mut after, paid_card);
        changes.actions.push(
            ActionPerformed::new(
                actor,
                "finance.input_purchase.register",
                "input_purchase",
                purchase.id(),
            )
            .after(after)
            .subject_ids([purchase.supplier_id()]),
        );
        changes.events.push(EventEnvelope::new(
            actor,
            &InputPurchaseRegistered {
                input_purchase_id: purchase.id(),
                company_id: actor.company_id(),
                occurred_at: start_of(purchase.purchased_on()),
                items: purchase
                    .items()
                    .iter()
                    .map(|item| EventItem {
                        product_id: item.product_id(),
                        quantity: item.quantity(),
                        cost: item.cost(),
                    })
                    .collect(),
            },
        ));
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), purchase.id()));
        changes
            .events
            .extend(input_purchase_changed(actor, &purchase, true));
        changes.input_purchases.push(Stored::New(purchase.clone()));
        changes.periods.push(PeriodTouch::month(
            actor.company_id(),
            purchase.purchased_on(),
        ));
        changes.titles.push(Stored::New(title));
        period_lock::commit(&self.repositories, changes)
            .await
            .map_err(|error| has_expense_refusal(purchase_request.as_ref(), card_race(error)))?;

        self.respond(actor, purchase, false).await
    }

    async fn respond(
        &self,
        actor: &Actor,
        purchase: InputPurchase,
        replayed: bool,
    ) -> Result<RegisterInputPurchaseResponse, UseCaseError> {
        let mut ids = label_ids(std::iter::once(&purchase));
        if replayed && !actor.has("input_purchase:read") {
            ids.titles.clear();
        }
        let labels = load_labels(&self.repositories, &self.ports, actor.company_id(), ids).await?;
        Ok(RegisterInputPurchaseResponse {
            data: purchase,
            labels,
            replayed,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, decode};
    use crate::enterprise::value_objects::cash_direction::CashDirection;
    use crate::enterprise::value_objects::installment_status::InstallmentStatus;

    fn request(kit: &Kit) -> RegisterInputPurchaseRequest {
        RegisterInputPurchaseRequest {
            retry: None,
            supplier_id: kit.supplier,
            invoice_number: Some("4521".to_string()),
            purchased_on: date("2026-03-10"),
            category_id: kit.category("Combustível").id(),
            items: vec![InputItemInput {
                product_id: kit.diesel.id,
                quantity: 2_000_000,
                cost: 1_200_000,
            }],
            installments: Some(vec![InstallmentInput {
                due_on: date("2026-04-10"),
                amount: 1_200_000,
            }]),
            paid_from: None,
            purchase_request_id: None,
            purchase_request_version: None,
        }
    }

    #[tokio::test]
    async fn registers_the_purchase_its_payable_and_the_event_for_the_stock() {
        let kit = Kit::new();

        let purchase =
            RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&["input_purchase:create"]), request(&kit))
                .await
                .unwrap()
                .data;

        let title = &kit.store.titles()[0];
        assert_eq!(title.origin(), TitleOrigin::InputPurchase(purchase.id()));
        assert_eq!(title.amount(), 1_200_000);
        assert_eq!(
            title.description(),
            "Compra de insumos (NF 4521) em 10/03/2026"
        );
        assert_eq!(title.partner_id(), Some(kit.supplier));
        let event: InputPurchaseRegistered = decode(&kit.store.events()[0]);
        assert_eq!(event.items[0].cost, 1_200_000);
        assert_eq!(event.input_purchase_id, purchase.id());
    }

    #[tokio::test]
    async fn a_purchase_already_paid_is_settled_from_the_account() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);

        RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterInputPurchaseRequest {
                    retry: None,
                    invoice_number: None,
                    installments: None,
                    paid_from: Some(PaidFromInput {
                        card_id: None,
                        installments: None,
                        account_id: account.id(),
                        settled_on: date("2026-03-10"),
                    }),
                    ..request(&kit)
                },
            )
            .await
            .unwrap();

        let state = kit.store.state();
        assert_eq!(state.titles[0].status(), InstallmentStatus::Settled);
        assert_eq!(
            state.titles[0].description(),
            "Compra de insumos em 10/03/2026"
        );
        assert_eq!(state.settlements.len(), 1);
        assert_eq!(state.transactions[0].direction(), CashDirection::Out);
        assert_eq!(state.transactions[0].amount(), 1_200_000);
    }

    #[tokio::test]
    async fn the_installments_add_up_to_the_items_and_one_of_the_two_ways_to_pay_is_given() {
        let kit = Kit::new();
        let usecase =
            RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterInputPurchaseRequest {
                        retry: None,
                        installments: Some(vec![InstallmentInput {
                            due_on: date("2026-04-10"),
                            amount: 1,
                        }]),
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "installments_total_mismatch",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterInputPurchaseRequest {
                        retry: None,
                        installments: None,
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "installments",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn grain_is_not_an_input_and_the_category_is_an_expense() {
        let kit = Kit::new();
        let usecase =
            RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterInputPurchaseRequest {
                        retry: None,
                        items: vec![InputItemInput {
                            product_id: kit.soybean.id,
                            quantity: 1,
                            cost: 1_200_000,
                        }],
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "product_is_grain",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterInputPurchaseRequest {
                        retry: None,
                        category_id: kit.income().id(),
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "category_kind_mismatch",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_supplier_and_the_products_belong_to_the_company() {
        let kit = Kit::new();
        let usecase =
            RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterInputPurchaseRequest {
                        retry: None,
                        supplier_id: Uuid::now_v7(),
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterInputPurchaseRequest {
                        retry: None,
                        items: vec![InputItemInput {
                            product_id: Uuid::now_v7(),
                            quantity: 1,
                            cost: 1_200_000,
                        }],
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::NotFound("product"))
        ));
    }

    #[tokio::test]
    async fn requires_input_purchase_create() {
        let kit = Kit::new();

        assert!(matches!(
            RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&["input_purchase:read"]), request(&kit))
                .await,
            Err(UseCaseError::Forbidden("input_purchase:create"))
        ));
    }

    #[tokio::test]
    async fn the_audit_keeps_the_invoice_number_unmarked_and_names_the_supplier() {
        let kit = Kit::new();

        RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(&kit))
            .await
            .unwrap();

        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.input_purchase.register")
            .unwrap();
        assert!(action.personal_fields.is_empty());
        assert_eq!(
            action.after.as_ref().unwrap()["input_purchase"]["invoice_number"],
            "4521"
        );
        assert_eq!(action.subject_ids, [kit.supplier]);
    }

    #[tokio::test]
    async fn an_input_purchase_dated_in_a_closed_month_is_refused_and_writes_nothing() {
        let kit = Kit::new();
        kit.store.close_month(kit.company_id, date("2026-02-01"));
        kit.store.close_month(Uuid::now_v7(), date("2026-03-01"));
        let usecase =
            RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let on = |day: &str| {
            let mut request = request(&kit);
            request.purchased_on = date(day);
            request
        };

        let refused = usecase.handle(&kit.owner(), on("2026-02-28")).await;

        assert!(matches!(
            refused,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-02-01")
        ));
        assert_eq!(kit.store.commits(), 0);
        assert!(kit.store.events().is_empty());
        usecase
            .handle(&kit.owner(), on("2026-03-01"))
            .await
            .unwrap();
        assert_eq!(kit.store.commits(), 1);
    }
}
