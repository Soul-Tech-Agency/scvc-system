use std::sync::Arc;

use chrono::{NaiveDate, Utc};
use shared_kernel::events::{self, ActionPerformed, EventEnvelope, InputPurchaseRegistered};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::FinancePorts;
use crate::application::repositories::{
    AccountRepository, CategoryRepository, Changes, OperationWriter, TitleChange, Write,
};
use crate::application::usecases::settlement::description;
use crate::application::usecases::title::{InstallmentFields, plan};
use crate::application::usecases::{
    GRAIN, Generated, accepted, checked_category, generated_title, installments_total, snapshot,
};
use crate::enterprise::entities::{
    InputPurchase, InputPurchaseDraft, InputPurchaseItem, Settlement, Transaction, TransactionDraft,
};
use crate::enterprise::value_objects::rules::{
    installments_total_mismatch, product_is_grain, transaction_before_opening,
};
use crate::enterprise::value_objects::{
    CategoryKind, TitleKind, TitleOrigin, TransactionOrigin, brasilia,
};

pub(crate) struct InputPurchaseItemFields {
    pub(crate) product_id: Uuid,
    pub(crate) quantity: i64,
    pub(crate) cost: i64,
}

pub(crate) struct PaidFrom {
    pub(crate) account_id: Uuid,
    pub(crate) settled_on: NaiveDate,
}

pub(crate) struct RegisterInputPurchaseRequest {
    pub(crate) supplier_id: Uuid,
    pub(crate) invoice_number: Option<String>,
    pub(crate) purchased_on: NaiveDate,
    pub(crate) category_id: Uuid,
    pub(crate) items: Vec<InputPurchaseItemFields>,
    pub(crate) installments: Option<Vec<InstallmentFields>>,
    pub(crate) paid_from: Option<PaidFrom>,
}

pub(crate) struct RegisterInputPurchaseResponse {
    pub(crate) data: InputPurchase,
}

pub(crate) struct RegisterInputPurchaseUseCase {
    writer: Arc<dyn OperationWriter>,
    accounts: Arc<dyn AccountRepository>,
    categories: Arc<dyn CategoryRepository>,
    ports: FinancePorts,
}

impl RegisterInputPurchaseUseCase {
    pub(crate) fn new(
        writer: Arc<dyn OperationWriter>,
        accounts: Arc<dyn AccountRepository>,
        categories: Arc<dyn CategoryRepository>,
        ports: FinancePorts,
    ) -> Self {
        Self {
            writer,
            accounts,
            categories,
            ports,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RegisterInputPurchaseRequest,
    ) -> Result<RegisterInputPurchaseResponse, UseCaseError> {
        actor.require("input_purchase:create")?;

        let company_id = actor.company_id();
        let now = Utc::now();
        let items = request
            .items
            .iter()
            .map(|i| InputPurchaseItem::new(i.product_id, i.quantity, i.cost))
            .collect::<Result<Vec<_>, _>>()?;
        let purchase = InputPurchase::new(
            company_id,
            InputPurchaseDraft {
                supplier_id: request.supplier_id,
                invoice_number: request.invoice_number,
                purchased_on: request.purchased_on,
                category_id: request.category_id,
                items,
            },
            brasilia::today(),
            now,
        )?;
        if !self
            .ports
            .partners
            .exists(company_id, request.supplier_id)
            .await?
        {
            return Err(UseCaseError::NotFound("partner"));
        }
        let mut ids: Vec<Uuid> = purchase.items().iter().map(|i| i.product_id()).collect();
        ids.sort();
        ids.dedup();
        let products = self.ports.products.find(company_id, &ids).await?;
        for id in &ids {
            let product = products
                .iter()
                .find(|p| p.id == *id && !p.removed)
                .ok_or(UseCaseError::NotFound("product"))?;
            if product.category == GRAIN {
                return Err(product_is_grain().into());
            }
        }
        checked_category(
            self.categories.as_ref(),
            actor,
            request.category_id,
            CategoryKind::Expense,
        )
        .await?;

        let installments = match (request.installments, &request.paid_from) {
            (Some(installments), None) => {
                let plan = plan(installments);
                if installments_total(&plan)? != purchase.total() {
                    return Err(installments_total_mismatch().into());
                }
                plan
            }
            (None, Some(paid)) => vec![(paid.settled_on, purchase.total())],
            _ => {
                return Err(DomainError::invalid(
                    "installments",
                    "Informe as parcelas ou a conta de onde a compra já foi paga.",
                )
                .into());
            }
        };
        let mut title = generated_title(
            Generated {
                company_id,
                kind: TitleKind::Payable,
                partner_id: purchase.supplier_id(),
                description: purchase.description(),
                category_id: purchase.category_id(),
                origin: TitleOrigin::InputPurchase(purchase.id()),
                installments,
            },
            now,
        )?;
        let mut settlements = Vec::new();
        if let Some(paid) = request.paid_from {
            let account = self
                .accounts
                .find(company_id, paid.account_id)
                .await?
                .ok_or(UseCaseError::NotFound("account"))?;
            if paid.settled_on < account.account.opening_on() {
                return Err(transaction_before_opening().into());
            }
            let settlement = Settlement::new(
                company_id,
                title.id(),
                TitleKind::Payable.cash_direction(),
                1,
                paid.account_id,
                purchase.total(),
                0,
                0,
                paid.settled_on,
                now,
            )?;
            title.settle(1, purchase.total())?;
            let transaction = Transaction::new(
                company_id,
                TransactionDraft {
                    account_id: paid.account_id,
                    direction: TitleKind::Payable.cash_direction(),
                    amount: settlement.total(),
                    occurred_on: paid.settled_on,
                    description: description(&title, 1),
                    origin: TransactionOrigin::Settlement(settlement.id()),
                },
                now,
            )?;
            settlements.push((settlement, transaction));
        }

        let event = EventEnvelope::new(
            actor,
            &InputPurchaseRegistered {
                input_purchase_id: purchase.id(),
                company_id,
                occurred_at: brasilia::start_of(purchase.purchased_on()),
                items: purchase
                    .items()
                    .iter()
                    .map(|i| events::InputPurchaseItem {
                        product_id: i.product_id(),
                        quantity: i.quantity(),
                        cost: i.cost(),
                    })
                    .collect(),
            },
        );
        let action = ActionPerformed::new(
            actor,
            "finance.input_purchase.register",
            "input_purchase",
            purchase.id(),
        )
        .after(serde_json::json!({
            "input_purchase": snapshot::input_purchase(&purchase),
            "title": snapshot::title(&title),
        }))
        .personal_fields(["/title/description"])
        .subject_ids([purchase.supplier_id()]);
        accepted(
            self.writer
                .commit(Changes {
                    input_purchases: vec![Write::Insert(purchase.clone())],
                    titles: vec![TitleChange::Insert(title)],
                    settlements,
                    actions: vec![action],
                    events: vec![event],
                    ..Changes::default()
                })
                .await?,
        )?;

        Ok(RegisterInputPurchaseResponse { data: purchase })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::FakePorts;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::ensure_categories;
    use crate::application::usecases::support::{invalid_field, owner, rule_code};
    use crate::enterprise::entities::account::tests::cash;
    use crate::enterprise::entities::tests::date;

    struct Setup {
        fake: Arc<FakeFinance>,
        ports: Arc<FakePorts>,
        company_id: Uuid,
        supplier: Uuid,
        diesel: Uuid,
        fuel: Uuid,
    }

    async fn setup() -> Setup {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let supplier = ports.add_partner(company_id);
        let diesel = ports.add_product(company_id, "Diesel S10", "fuel", Some("diesel_s10"));
        ensure_categories(
            fake.as_ref(),
            &shared_kernel::Actor::system(None, company_id),
        )
        .await
        .unwrap();
        let fuel = fake
            .state()
            .categories
            .iter()
            .find(|c| c.name() == "Combustível")
            .unwrap()
            .id();
        Setup {
            fake,
            ports,
            company_id,
            supplier,
            diesel,
            fuel,
        }
    }

    fn request(
        s: &Setup,
        installments: Option<&[(&str, i64)]>,
        paid_from: Option<PaidFrom>,
    ) -> RegisterInputPurchaseRequest {
        RegisterInputPurchaseRequest {
            supplier_id: s.supplier,
            invoice_number: Some("4521".into()),
            purchased_on: date("2026-03-09"),
            category_id: s.fuel,
            items: vec![InputPurchaseItemFields {
                product_id: s.diesel,
                quantity: 1_000_000,
                cost: 650_000,
            }],
            installments: installments.map(|plan| {
                plan.iter()
                    .map(|(d, a)| InstallmentFields {
                        due_on: date(d),
                        amount: *a,
                    })
                    .collect()
            }),
            paid_from,
        }
    }

    fn usecase(s: &Setup) -> RegisterInputPurchaseUseCase {
        RegisterInputPurchaseUseCase::new(
            s.fake.clone(),
            s.fake.clone(),
            s.fake.clone(),
            s.ports.ports(),
        )
    }

    #[tokio::test]
    async fn registers_with_its_payable_and_tells_inventory() {
        let s = setup().await;

        let purchase = usecase(&s)
            .handle(
                &owner(s.company_id),
                request(
                    &s,
                    Some(&[("2026-04-09", 325_000), ("2026-05-09", 325_000)]),
                    None,
                ),
            )
            .await
            .unwrap()
            .data;

        let title = s
            .fake
            .title_of(TitleOrigin::InputPurchase(purchase.id()))
            .unwrap();
        assert_eq!(title.amount(), 650_000);
        assert_eq!(
            title.description(),
            "Compra de insumos (NF 4521) em 09/03/2026"
        );
        let event = s.fake.events()[0]
            .decode::<InputPurchaseRegistered>()
            .unwrap();
        assert_eq!(event.items[0].cost, 650_000);
        assert_eq!(
            s.fake
                .actions()
                .into_iter()
                .find(|a| a.action == "finance.input_purchase.register")
                .map(|a| a.personal_fields),
            Some(vec!["/title/description".to_string()])
        );
    }

    #[tokio::test]
    async fn a_paid_purchase_settles_its_payable_at_once() {
        let s = setup().await;
        let account = cash(s.company_id, "Caixa");
        s.fake.add_account(account.clone());

        let purchase = usecase(&s)
            .handle(
                &owner(s.company_id),
                request(
                    &s,
                    None,
                    Some(PaidFrom {
                        account_id: account.id(),
                        settled_on: date("2026-03-09"),
                    }),
                ),
            )
            .await
            .unwrap()
            .data;

        let title = s
            .fake
            .title_of(TitleOrigin::InputPurchase(purchase.id()))
            .unwrap();
        assert_eq!(title.next_due_on(), None);
        assert_eq!(s.fake.settlements().len(), 1);
        assert_eq!(s.fake.transactions()[0].amount(), 650_000);
    }

    #[tokio::test]
    async fn refuses_grain_a_wrong_total_and_both_or_neither_payment_form() {
        let s = setup().await;
        let corn = s.ports.add_grain(s.company_id);
        let usecase = usecase(&s);
        let account = cash(s.company_id, "Caixa");
        s.fake.add_account(account.clone());

        let mut grain = request(&s, Some(&[("2026-04-09", 650_000)]), None);
        grain.items[0].product_id = corn;
        let grain = usecase.handle(&owner(s.company_id), grain).await;
        let total = usecase
            .handle(
                &owner(s.company_id),
                request(&s, Some(&[("2026-04-09", 1)]), None),
            )
            .await;
        let neither = usecase
            .handle(&owner(s.company_id), request(&s, None, None))
            .await;
        let both = usecase
            .handle(
                &owner(s.company_id),
                request(
                    &s,
                    Some(&[("2026-04-09", 650_000)]),
                    Some(PaidFrom {
                        account_id: account.id(),
                        settled_on: date("2026-03-09"),
                    }),
                ),
            )
            .await;

        assert_eq!(rule_code(&grain), Some("product_is_grain"));
        assert_eq!(rule_code(&total), Some("installments_total_mismatch"));
        assert_eq!(invalid_field(&neither), Some("installments"));
        assert_eq!(invalid_field(&both), Some("installments"));
        assert!(s.fake.events().is_empty());
    }

    #[tokio::test]
    async fn a_removed_product_is_not_found() {
        let s = setup().await;
        s.ports.remove_product(s.company_id, s.diesel);

        let result = usecase(&s)
            .handle(
                &owner(s.company_id),
                request(&s, Some(&[("2026-04-09", 650_000)]), None),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("product"))));
    }

    #[tokio::test]
    async fn installments_that_overflow_are_invalid() {
        let s = setup().await;

        let result = usecase(&s)
            .handle(
                &owner(s.company_id),
                request(
                    &s,
                    Some(&[("2026-04-09", i64::MAX), ("2026-05-09", i64::MAX)]),
                    None,
                ),
            )
            .await;

        assert_eq!(invalid_field(&result), Some("installments"));
    }
}
