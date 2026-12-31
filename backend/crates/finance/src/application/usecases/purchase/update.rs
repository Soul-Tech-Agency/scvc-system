use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ContractInput, SpotPriceInput, check_due_on, label_ids, purchase_json, single_due_on};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::brokerage::{
    bill_months, books_json, brokers, earn, purchase_delivery, restate, settle_books, write_books,
};
use crate::application::usecases::commercial::{
    check_negotiation, check_net_total, price_over_contract, price_purchase, purchase_due,
    purchase_title, title_of,
};
use crate::application::usecases::period_lock::{self, due_months};
use crate::application::usecases::reversal::asked_by;
use crate::application::usecases::title::{InstallmentInput, capped_installments, drafts};
use crate::application::usecases::withholding::{
    GUIDE_REVERSAL_ACTIVE, LeftGuides, SECOND_GUIDE_ACTIVE, added, changed, choose_taxes,
    explain_left_out, leave_by_reversal, left_out_path, month_changes, months_json, name_paths,
    named, payees,
};
use crate::application::usecases::{
    Labels, Ports, Repositories, invalid, load_labels, product_name, system_category,
};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::entities::title::{InstallmentDraft, Title};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::competence::{Competence, Resolved};
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::producer_note::ProducerNote;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

#[derive(Default)]
pub struct UpdatePurchaseRequest {
    pub id: Uuid,
    pub spot_price: Option<SpotPriceInput>,
    pub contract: Option<ContractInput>,
    pub producer_note: Option<ProducerNote>,
    pub withholding_tax_ids: Option<Vec<Uuid>>,
    pub withholding_reason: Option<String>,
    pub installments: Option<Vec<InstallmentInput>>,
    /// Whether the company is a farm, which only keeps or takes off taxes withheld before.
    pub farm: bool,
}

fn revalued(
    mut title: Title,
    net: i64,
    installments: Option<Vec<InstallmentDraft>>,
) -> Result<Option<Title>, UseCaseError> {
    let drafts = match (installments, title.installments()) {
        (Some(installments), _) => {
            check_net_total(&installments, net)?;
            installments
        }
        (None, [single]) => vec![InstallmentDraft {
            due_on: single.due_on(),
            amount: net,
        }],
        (None, _) if title.amount() == net => return Ok(None),
        (None, current) => {
            let current: Vec<InstallmentDraft> = current
                .iter()
                .map(|installment| InstallmentDraft {
                    due_on: installment.due_on(),
                    amount: installment.amount(),
                })
                .collect();
            check_net_total(&current, net)?;
            current
        }
    };
    let before = title.clone();
    title.revalue(drafts)?;
    Ok((title != before).then_some(title))
}

pub struct UpdatePurchaseResponse {
    pub data: Purchase,
    pub labels: Labels,
}

pub struct UpdatePurchaseUseCase {
    repositories: Repositories,
    ports: Ports,
    confirm_over_contract: bool,
    over_contract_quantity: Option<i64>,
    typed_price: Option<i64>,
    due_on: Option<NaiveDate>,
    guide_reversal: bool,
}

impl UpdatePurchaseUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            confirm_over_contract: false,
            over_contract_quantity: None,
            typed_price: None,
            due_on: None,
            guide_reversal: GUIDE_REVERSAL_ACTIVE,
        }
    }

    /// As the release that writes what leaves a guide as a reversal.
    #[cfg(test)]
    pub fn reversing_guides(mut self) -> Self {
        self.guide_reversal = true;
        self
    }

    /// The price a person typed in place of the lousa plus the premium or, with a fixed-price
    /// contract, for the sacks above it.
    pub fn typing_price(mut self, price_per_sack: Option<i64>) -> Self {
        self.typed_price = price_per_sack;
        self
    }

    /// The due date a person chose for the bill in place of the company's term.
    pub fn choosing_due_on(mut self, due_on: Option<NaiveDate>) -> Self {
        self.due_on = due_on;
        self
    }

    /// The person confirmed the quantity above the purchase contract.
    pub fn confirming_over_contract(mut self, confirmed: bool) -> Self {
        self.confirm_over_contract = confirmed;
        self
    }

    /// The grams above the contract the person saw, required for them to take another price.
    pub fn seeing_over_contract(mut self, quantity: Option<i64>) -> Self {
        self.over_contract_quantity = quantity;
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        mut request: UpdatePurchaseRequest,
    ) -> Result<UpdatePurchaseResponse, UseCaseError> {
        actor.require("purchase:update")?;
        request
            .spot_price
            .and_then(|spot| spot.premium)
            .map(|premium| capped_money("premium", premium))
            .transpose()?;
        self.typed_price
            .map(|price| capped_money("price_per_sack", price))
            .transpose()?;
        capped_installments(request.installments.as_deref().unwrap_or_default())?;

        let stored = self
            .repositories
            .purchases
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("purchase"))?;
        if request.farm
            && let Some(ids) = &mut request.withholding_tax_ids
        {
            ids.retain(|id| {
                stored
                    .withholdings()
                    .iter()
                    .any(|withholding| withholding.tax_id() == *id)
            });
        }
        if request.installments.is_some() && request.withholding_tax_ids.is_none() {
            return Err(invalid(
                "installments",
                "As parcelas só podem ser informadas junto com os impostos retidos.",
            ));
        }
        check_due_on(
            self.due_on,
            stored.purchased_on(),
            request.spot_price.is_some(),
            request.installments.is_some(),
        )?;
        let prices = request.spot_price.is_some() || request.contract.is_some();
        let taxed = request.withholding_tax_ids.is_some() || request.producer_note.is_some();
        if prices || !taxed {
            stored.check_pending()?;
        } else {
            stored.check_open()?;
        }
        let mut purchase = stored.clone();
        let payable = match stored.status() {
            CommercialStatus::Priced if taxed => {
                title_of(
                    &self.repositories,
                    actor.company_id(),
                    TitleOrigin::Purchase(stored.id()),
                )
                .await?
            }
            _ => None,
        };
        if let Some(note) = request.producer_note {
            purchase.answer_note(note)?;
        }
        let gains_note = !request.farm
            && stored.producer_note() == Some(ProducerNote::WithoutNote)
            && purchase.producer_note() != Some(ProducerNote::WithoutNote);
        if request.withholding_tax_ids.is_some() || gains_note {
            let taxes = choose_taxes(
                &self.repositories,
                actor.company_id(),
                purchase.producer_id(),
                request.withholding_tax_ids.as_deref(),
            )
            .await?;
            purchase.withhold(&taxes)?;
        }
        let mut expected: Vec<(Uuid, String)> = stored
            .withholdings()
            .iter()
            .filter(|withholding| withholding.status() != WithholdingStatus::Reverted)
            .map(|withholding| (withholding.tax_id(), withholding.name().to_string()))
            .collect();
        if gains_note && request.withholding_tax_ids.is_some() {
            let usual = choose_taxes(
                &self.repositories,
                actor.company_id(),
                purchase.producer_id(),
                None,
            )
            .await?;
            expected.extend(named(&usual));
        }
        if request.farm {
            expected.clear();
        }
        let notice = explain_left_out(
            actor,
            &mut purchase,
            &expected,
            request.withholding_reason.as_deref(),
        )?;
        let name = product_name(&self.ports, actor.company_id(), purchase.product_id()).await?;
        let contract = price_purchase(
            &self.repositories,
            &mut purchase,
            name.as_deref(),
            request.spot_price.map(|spot| spot.request()),
            request.contract.map(|contract| contract.request()),
            self.typed_price,
        )
        .await?;
        check_negotiation(actor, &purchase, contract.as_ref(), self.typed_price)?;
        let excess = price_over_contract(
            &self.repositories,
            actor,
            &mut purchase,
            contract.as_ref(),
            self.typed_price,
            self.confirm_over_contract,
            self.over_contract_quantity,
        )
        .await?;
        if request.installments.is_some() && purchase.value().is_none() {
            return Err(invalid(
                "installments",
                "As parcelas só podem ser informadas junto com o preço da compra.",
            ));
        }
        let installments = request.installments.as_deref().map(drafts);
        let unchanged = purchase == stored && installments.is_none();
        if !unchanged {
            let month = PeriodTouch::month(actor.company_id(), stored.competence().month());
            period_lock::refuse_closed(&self.repositories, &[month]).await?;
        }
        if !unchanged
            && let Some(settled) = payable.as_ref().filter(|title| title.has_settlements())
        {
            return Err(
                crate::application::usecases::not_charged::origin_guard::settled_refusal(
                    &self.repositories,
                    actor.company_id(),
                    &[settled.id()],
                    settled.settled_refusal(),
                )
                .await,
            );
        }
        if !unchanged
            && stored.status() == CommercialStatus::Pending
            && let Resolved::Known(resolution) = self
                .repositories
                .competence
                .resolve(actor.company_id(), stored.id(), today())
                .await?
        {
            purchase.set_competence(Competence::resolved(&resolution));
        }

        let mut left = LeftGuides::new();
        let (title, deltas) = if unchanged {
            (None, Vec::new())
        } else if stored.status() == CommercialStatus::Pending {
            let title = self
                .new_payable(
                    actor,
                    &purchase,
                    contract.as_ref(),
                    name.as_deref(),
                    installments,
                )
                .await?;
            (title.map(Stored::New), added(&purchase))
        } else {
            let (deltas, leaving) = changed(
                &self.repositories,
                &stored,
                &mut purchase,
                self.guide_reversal,
                SECOND_GUIDE_ACTIVE,
            )
            .await?;
            left = leaving;
            let title = match (payable, purchase.net_value()) {
                (Some(payable), Some(net)) => {
                    revalued(payable, net, installments)?.map(Stored::Changed)
                }
                _ => None,
            };
            (title, deltas)
        };

        if purchase != stored || title.is_some() {
            let mut months = month_changes(&self.repositories, actor, &purchase, &deltas).await?;
            let mut books = Vec::new();
            if let Some(contract) = &contract {
                books.extend(
                    earn(&self.repositories, contract, &purchase_delivery(&purchase)).await?,
                );
            }
            if stored.status() != CommercialStatus::Pending
                && stored.withheld_value() != purchase.withheld_value()
            {
                books.extend(
                    restate(
                        &self.repositories,
                        actor.company_id(),
                        &purchase_delivery(&purchase),
                    )
                    .await?,
                );
            }
            settle_books(&mut books, &self.repositories, &self.ports, actor).await?;
            let mut personal = name_paths(&stored, "");
            personal.extend(name_paths(&purchase, "/purchase"));
            personal.extend(left_out_path(&notice));
            let action =
                ActionPerformed::new(actor, "finance.purchase.update", "purchase", purchase.id())
                    .before(purchase_json(&stored))
                    .after(json!({
                        "purchase": purchase_json(&purchase),
                        "title_id": title.as_ref().map(|title| title.entity().id()),
                        "due_on": title.as_ref().and_then(|title| single_due_on(title.entity())),
                        "over_contract_excess": excess,
                        "withholding_months": months_json(&months),
                        "taxes_not_withheld": notice.as_ref().map(|notice| &notice.tax_name),
                        "commissions": books_json(&books),
                    }))
                    .personal_fields(personal)
                    .subject_ids(
                        std::iter::once(purchase.producer_id())
                            .chain(payees(&months))
                            .chain(brokers(&books)),
                    );
            let mut changes = Changes::audited(action);
            changes.purchases.push(Stored::Changed(purchase.clone()));
            changes
                .periods
                .extend(title.iter().map(Stored::entity).flat_map(due_months));
            changes.titles.extend(title);
            leave_by_reversal(
                actor,
                asked_by(actor, ReversalReason::WithholdingLeftMonth),
                &left,
                &mut months,
                &mut changes,
            );
            changes.monthly_withholdings = months;
            changes.withholding_notices.extend(notice);
            if let Some(contract) = contract {
                changes.touched_contracts.push(contract);
            }
            write_books(&books, &mut changes);
            changes.periods.extend(
                [stored.competence().month(), purchase.competence().month()]
                    .map(|month| PeriodTouch::month(actor.company_id(), month)),
            );
            changes.periods.extend(bill_months(&books));
            period_lock::commit(&self.repositories, changes).await?;
        }

        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(actor, std::iter::once(&purchase)),
        )
        .await?;
        Ok(UpdatePurchaseResponse {
            data: purchase,
            labels,
        })
    }

    async fn new_payable(
        &self,
        actor: &Actor,
        purchase: &Purchase,
        contract: Option<&Contract>,
        name: Option<&str>,
        installments: Option<Vec<InstallmentDraft>>,
    ) -> Result<Option<Title>, UseCaseError> {
        if purchase.value().is_none() {
            return Ok(None);
        }
        let category =
            system_category(&self.repositories, actor, SystemCategory::GrainPurchase).await?;
        let due_on =
            purchase_due(&self.repositories, purchase, contract, self.due_on, today()).await?;
        purchase_title(purchase, due_on, name, category.id(), installments)
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{
        Kit, assert_typed_text_is_personal, date, moment, sacks,
    };
    use crate::enterprise::entities::brokerage::{Brokerage, BrokerageTerms};
    use crate::enterprise::entities::purchase::PurchaseDraft;
    use crate::enterprise::value_objects::commission_rate::CommissionRate;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::payment_terms::add_business_days;
    use crate::enterprise::value_objects::pricing::Pricing;
    use crate::enterprise::value_objects::withholding_rate::WithholdingRate;

    fn pending(kit: &Kit, harvest_id: Option<Uuid>) -> Purchase {
        let purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(100),
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id,
        })
        .unwrap();
        kit.store
            .seed(|state| state.purchases.push(purchase.clone()));
        purchase
    }

    #[tokio::test]
    async fn taxes_that_would_leave_the_commission_below_the_paid_write_nothing() {
        let kit = Kit::new();
        let purchase = pending(&kit, Some(kit.harvest.id));
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::Term,
            Some(30),
            None,
        );
        let brokerage = Brokerage::new(
            kit.company_id,
            contract.id(),
            BrokerageTerms {
                broker_id: kit.broker,
                rate: CommissionRate::Percentage(50),
                due_on: Some(date("2026-06-30")),
                on_net: true,
            },
        );
        kit.store
            .seed(|state| state.brokerages.push(brokerage.clone()));
        let usecase = || UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let priced = usecase()
            .handle(
                &kit.owner(),
                UpdatePurchaseRequest {
                    id: purchase.id(),
                    contract: Some(ContractInput {
                        contract_id: contract.id(),
                        board_price_id: None,
                    }),
                    ..UpdatePurchaseRequest::default()
                },
            )
            .await
            .unwrap()
            .data;
        let payable = kit.broker_payable(brokerage.id()).unwrap();
        assert_eq!(payable.amount(), 3_000);
        kit.pay(&payable, 3_000);
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let commits = kit.store.commits();

        let refused = usecase()
            .handle(
                &kit.owner(),
                UpdatePurchaseRequest {
                    id: purchase.id(),
                    withholding_tax_ids: Some(vec![funrural.id()]),
                    ..UpdatePurchaseRequest::default()
                },
            )
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "commission_below_paid",
                ..
            }))
        ));
        assert_eq!(kit.store.commits(), commits);
        assert_eq!(kit.store.state().purchases[0], priced.next_version());
        assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 3_000);
    }

    #[tokio::test]
    async fn the_closed_month_answers_before_the_paid_purchase() {
        let kit = Kit::new();
        let purchase = pending(&kit, Some(kit.harvest.id));
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let usecase = || UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let priced = usecase()
            .handle(
                &kit.owner(),
                UpdatePurchaseRequest {
                    id: purchase.id(),
                    contract: Some(ContractInput {
                        contract_id: contract.id(),
                        board_price_id: None,
                    }),
                    ..UpdatePurchaseRequest::default()
                },
            )
            .await
            .unwrap()
            .data;
        kit.pay(&kit.payable_of(purchase.id()), 1_000);
        let funrural = kit.withholding_tax("Funrural", 163, true);
        kit.store
            .close_month(kit.company_id, priced.competence().month());

        let refused = usecase()
            .handle(
                &kit.owner(),
                UpdatePurchaseRequest {
                    id: purchase.id(),
                    withholding_tax_ids: Some(vec![funrural.id()]),
                    ..UpdatePurchaseRequest::default()
                },
            )
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == priced.competence().month()
        ));
        assert_eq!(kit.store.state().purchases[0], priced.next_version());
    }

    #[tokio::test]
    async fn pricing_above_the_contract_asks_and_the_audit_keeps_the_excess() {
        let kit = Kit::new();
        let purchase = pending(&kit, Some(kit.harvest.id));
        let contract = kit.contract(
            ContractKind::Purchase,
            60,
            Pricing::Fixed(6_000),
            PaymentModality::Term,
            Some(30),
            None,
        );
        let above = || UpdatePurchaseRequest {
            id: purchase.id(),
            contract: Some(ContractInput {
                contract_id: contract.id(),
                board_price_id: None,
            }),
            ..UpdatePurchaseRequest::default()
        };
        let usecase = || UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(usecase().handle(&kit.owner(), above()).await.is_err());
        usecase()
            .confirming_over_contract(true)
            .handle(&kit.owner(), above())
            .await
            .unwrap();

        let audit = kit.store.actions().pop().unwrap().after.unwrap();
        assert_eq!(audit["over_contract_excess"], serde_json::json!(sacks(40)));
    }

    #[tokio::test]
    async fn the_price_of_the_sacks_above_the_contract_stays_when_the_taxes_change() {
        let kit = Kit::new();
        let purchase = pending(&kit, Some(kit.harvest.id));
        let contract = kit.contract(
            ContractKind::Purchase,
            60,
            Pricing::Fixed(6_000),
            PaymentModality::Term,
            Some(30),
            None,
        );
        let usecase = || UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let price = async |seen: i64| {
            usecase()
                .typing_price(Some(7_000))
                .confirming_over_contract(true)
                .seeing_over_contract(Some(sacks(seen)))
                .handle(
                    &kit.owner(),
                    UpdatePurchaseRequest {
                        id: purchase.id(),
                        contract: Some(ContractInput {
                            contract_id: contract.id(),
                            board_price_id: None,
                        }),
                        ..UpdatePurchaseRequest::default()
                    },
                )
                .await
        };
        assert!(matches!(
            price(30).await,
            Err(UseCaseError::Detailed(refused)) if refused.code == "over_contract_changed"
        ));
        assert_eq!(kit.store.state().purchases[0], purchase);
        let priced = price(40).await.unwrap().data;
        assert_eq!(priced.value(), Some(360_000 + 280_000));
        assert_eq!(kit.payable_of(purchase.id()).amount(), 640_000);

        let funrural = kit.withholding_tax("Funrural", 163, true);
        let taxed = usecase()
            .handle(
                &kit.owner(),
                UpdatePurchaseRequest {
                    id: purchase.id(),
                    withholding_tax_ids: Some(vec![funrural.id()]),
                    ..UpdatePurchaseRequest::default()
                },
            )
            .await
            .unwrap()
            .data;
        assert_eq!(taxed.over_contract(), priced.over_contract());
        assert_eq!(taxed.value(), Some(640_000));
        assert_eq!(kit.payable_of(purchase.id()).amount(), 640_000 - 10_432);
    }

    #[tokio::test]
    async fn allocating_a_pending_purchase_to_a_contract_prices_it_and_generates_the_payable() {
        let kit = Kit::new();
        let purchase = pending(&kit, Some(kit.harvest.id));
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::Term,
            Some(30),
            None,
        );

        let priced = UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["purchase:update"]),
                UpdatePurchaseRequest {
                    id: purchase.id(),
                    spot_price: None,
                    contract: Some(ContractInput {
                        contract_id: contract.id(),
                        board_price_id: None,
                    }),
                    ..UpdatePurchaseRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(priced.status(), CommercialStatus::Priced);
        assert_eq!(priced.value(), Some(600_000));
        let title = &kit.store.titles()[0];
        assert_eq!(title.installments()[0].due_on(), date("2026-04-09"));
        assert_eq!(
            kit.store.action_names().last().map(String::as_str),
            Some("finance.purchase.update")
        );
    }

    #[tokio::test]
    async fn pricing_days_later_counts_the_term_from_that_day_unless_a_date_is_typed() {
        let kit = Kit::new();
        kit.board_price(kit.soybean.id, "2026-03-20T08:00:00-03:00", 6_000);
        kit.payment_terms(None, Some(5));
        let price = async |typed: Option<&str>| {
            let purchase = pending(&kit, None);
            UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .choosing_due_on(typed.map(date))
                .handle(
                    &kit.owner(),
                    UpdatePurchaseRequest {
                        id: purchase.id(),
                        spot_price: Some(SpotPriceInput {
                            board_price_id: None,
                            premium: None,
                        }),
                        ..UpdatePurchaseRequest::default()
                    },
                )
                .await
                .map(|response| response.data)
        };

        for (typed, due) in [
            (None, add_business_days(today(), 5)),
            (Some("2026-04-30"), date("2026-04-30")),
        ] {
            let priced = price(typed).await.unwrap();
            let payable = kit.payable_of(priced.id());
            assert_eq!(payable.installments()[0].due_on(), due);
            let after = kit.store.actions().pop().unwrap().after.unwrap();
            assert_eq!(after["due_on"], due.to_string());
        }
        assert!(matches!(
            price(Some("2026-03-09")).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "due_on",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_bill_due_in_a_closed_month_is_neither_created_nor_changed() {
        let kit = Kit::new();
        let funrural = kit.withholding_tax("Funrural", 163, false);
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::Term,
            Some(30),
            None,
        );
        let purchase = pending(&kit, Some(kit.harvest.id));
        let update = async |request: UpdatePurchaseRequest| {
            UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request)
                .await
        };
        let priced = || UpdatePurchaseRequest {
            id: purchase.id(),
            contract: Some(ContractInput {
                contract_id: contract.id(),
                board_price_id: None,
            }),
            ..UpdatePurchaseRequest::default()
        };
        let taxed = UpdatePurchaseRequest {
            id: purchase.id(),
            withholding_tax_ids: Some(vec![funrural.id()]),
            ..UpdatePurchaseRequest::default()
        };

        kit.store.close_month(kit.company_id, date("2026-04-01"));
        assert!(matches!(
            update(priced()).await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-04-01")
        ));
        assert_eq!(kit.store.state().purchases, std::slice::from_ref(&purchase));
        assert!(kit.store.titles().is_empty());

        kit.store.seed(|state| state.month_closes.clear());
        update(priced()).await.unwrap();
        kit.store.close_month(kit.company_id, date("2026-04-01"));
        assert!(matches!(
            update(taxed).await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-04-01")
        ));
        let payable = kit.payable_of(purchase.id());
        assert_eq!(payable.installments()[0].due_on(), date("2026-04-09"));
        assert_eq!(payable.amount(), 600_000);
    }

    #[tokio::test]
    async fn a_priced_purchase_keeps_its_due_date_when_the_term_changes() {
        let kit = Kit::new();
        kit.board_price(kit.soybean.id, "2026-03-10T08:00:00-03:00", 6_000);
        let funrural = kit.withholding_tax("Funrural", 163, false);
        let purchase = pending(&kit, None);
        let update = async |request: UpdatePurchaseRequest| {
            UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request)
                .await
                .unwrap()
        };
        update(UpdatePurchaseRequest {
            id: purchase.id(),
            spot_price: Some(SpotPriceInput {
                board_price_id: None,
                premium: None,
            }),
            ..UpdatePurchaseRequest::default()
        })
        .await;

        kit.payment_terms(None, Some(5));
        update(UpdatePurchaseRequest {
            id: purchase.id(),
            withholding_tax_ids: Some(vec![funrural.id()]),
            ..UpdatePurchaseRequest::default()
        })
        .await;

        let payable = kit.payable_of(purchase.id());
        assert_eq!(payable.amount(), 590_220);
        assert_eq!(payable.installments()[0].due_on(), date("2026-03-10"));
    }

    #[tokio::test]
    async fn pricing_days_later_takes_the_last_lousa_and_keeps_the_moment() {
        let kit = Kit::new();
        kit.board_price(kit.soybean.id, "2026-03-10T08:00:00-03:00", 12_000);
        kit.board_price(kit.soybean.id, "2026-03-10T14:00:00-03:00", 12_150);
        let last = kit.board_price(kit.soybean.id, "2026-03-12T08:00:00-03:00", 13_000);
        let at = moment("2026-03-10T11:00:00-03:00");

        for purchased_at in [Some(at), None] {
            let purchase = Purchase::new(PurchaseDraft {
                company_id: kit.company_id,
                producer_id: kit.producer,
                product_id: kit.soybean.id,
                quantity: sacks(100),
                purchased_on: date("2026-03-10"),
                purchased_at,
                harvest_id: None,
            })
            .unwrap();
            kit.store
                .seed(|state| state.purchases.push(purchase.clone()));

            let priced = UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdatePurchaseRequest {
                        id: purchase.id(),
                        spot_price: Some(SpotPriceInput {
                            board_price_id: None,
                            premium: None,
                        }),
                        ..UpdatePurchaseRequest::default()
                    },
                )
                .await
                .unwrap()
                .data;

            assert_eq!(priced.item().board_price_id(), Some(last.id()));
            assert_eq!(priced.purchased_at(), purchased_at);
            let action = kit.store.actions().pop().unwrap();
            assert_eq!(action.before.unwrap()["purchased_at"], json!(purchased_at));
            let after = action.after.unwrap();
            assert_eq!(after["purchase"]["purchased_at"], json!(purchased_at));
        }
    }

    #[tokio::test]
    async fn allocating_a_pending_purchase_to_a_brokered_contract_earns_the_commission_and_names_the_broker()
     {
        use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
        use crate::enterprise::value_objects::commission_rate::CommissionRate;
        use crate::enterprise::value_objects::commission_status::CommissionStatus;

        let kit = Kit::new();
        let purchase = pending(&kit, Some(kit.harvest.id));
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));

        UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["purchase:update"]),
                UpdatePurchaseRequest {
                    id: purchase.id(),
                    spot_price: None,
                    contract: Some(ContractInput {
                        contract_id: contract.id(),
                        board_price_id: None,
                    }),
                    ..UpdatePurchaseRequest::default()
                },
            )
            .await
            .unwrap();

        let commission = &kit.commissions()[0];
        assert_eq!(
            commission.origin(),
            CommissionOrigin::Purchase(purchase.id())
        );
        assert_eq!(commission.status(), CommissionStatus::Earned);
        assert_eq!(commission.value(), Some(1_000));
        assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 1_000);
        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.purchase.update")
            .unwrap();
        assert!(action.subject_ids.contains(&kit.broker));
        assert!(action.subject_ids.contains(&kit.producer));
    }

    #[tokio::test]
    async fn a_purchase_of_another_harvest_is_not_allocated_to_the_contract() {
        let kit = Kit::new();
        let purchase = pending(&kit, Some(kit.old_harvest.id));
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );

        assert!(matches!(
            UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdatePurchaseRequest {
                        id: purchase.id(),
                        spot_price: None,
                        contract: Some(ContractInput {
                            contract_id: contract.id(),
                            board_price_id: None,
                        }),
                        ..UpdatePurchaseRequest::default()
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_harvest_mismatch",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_closed_contract_or_a_contract_of_another_producer_takes_no_purchase() {
        let kit = Kit::new();
        let purchase = pending(&kit, Some(kit.harvest.id));
        let mut closed = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        closed.close();
        kit.store.seed(|state| state.contracts[0] = closed.clone());
        let sale_contract = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let usecase = UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let allocate = |contract_id| UpdatePurchaseRequest {
            id: purchase.id(),
            spot_price: None,
            contract: Some(ContractInput {
                contract_id,
                board_price_id: None,
            }),
            ..UpdatePurchaseRequest::default()
        };

        assert!(matches!(
            usecase.handle(&kit.owner(), allocate(closed.id())).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_closed",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.owner(), allocate(sale_contract.id()))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_mismatch",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn only_a_pending_purchase_changes_and_updating_needs_permission() {
        let kit = Kit::new();
        let purchase = pending(&kit, None);
        let mut priced = purchase.clone();
        priced
            .price_by_contract(Uuid::now_v7(), 6_000, None)
            .unwrap();
        kit.store.seed(|state| state.purchases[0] = priced.clone());
        let usecase = UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let request = || UpdatePurchaseRequest {
            id: purchase.id(),
            spot_price: Some(SpotPriceInput {
                board_price_id: None,
                premium: None,
            }),
            contract: None,
            ..UpdatePurchaseRequest::default()
        };

        assert!(matches!(
            usecase.handle(&kit.owner(), request()).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_not_pending",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&["purchase:read"]), request())
                .await,
            Err(UseCaseError::Forbidden("purchase:update"))
        ));
    }

    fn withholding_kit() -> Kit {
        let kit = Kit::new();
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            sacks(5_000),
        );
        kit.board_price(kit.soybean.id, "2026-01-01T11:00:00Z", 6_000);
        kit
    }

    async fn registered(
        kit: &Kit,
        purchased_on: &str,
        taxes: Option<Vec<Uuid>>,
        installments: Option<Vec<InstallmentInput>>,
    ) -> Purchase {
        use crate::application::usecases::purchase::register::{
            RegisterPurchaseRequest, RegisterPurchaseUseCase,
        };

        RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    farm: false,
                    retry: None,
                    producer_id: kit.producer,
                    product_id: kit.soybean.id,
                    harvest_id: Some(kit.harvest.id),
                    quantity: sacks(500),
                    purchased_on: date(purchased_on),
                    purchased_at: None,
                    spot_price: Some(SpotPriceInput {
                        board_price_id: None,
                        premium: None,
                    }),
                    contract: None,
                    producer_note: Some(ProducerNote::WithNote),
                    withholding_tax_ids: taxes,
                    withholding_reason: Some("Produtor isento por liminar".to_string()),
                    installments,
                },
            )
            .await
            .unwrap()
            .data
    }

    fn taxes(purchase: &Purchase, ids: Vec<Uuid>) -> UpdatePurchaseRequest {
        UpdatePurchaseRequest {
            id: purchase.id(),
            withholding_tax_ids: Some(ids),
            withholding_reason: Some("Produtor isento por liminar".to_string()),
            ..UpdatePurchaseRequest::default()
        }
    }

    async fn update(kit: &Kit, request: UpdatePurchaseRequest) -> Result<Purchase, UseCaseError> {
        Ok(
            UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&["purchase:update"]), request)
                .await?
                .data,
        )
    }

    fn settle(kit: &Kit, mut title: Title, amount: i64) {
        title.settle(1, amount).unwrap();
        kit.store_title(&title);
    }

    fn installments(amount: i64) -> Option<Vec<InstallmentInput>> {
        Some(vec![
            InstallmentInput {
                due_on: date("2026-04-10"),
                amount,
            },
            InstallmentInput {
                due_on: date("2026-05-10"),
                amount,
            },
        ])
    }

    #[tokio::test]
    async fn pricing_later_withholds_at_the_rate_copied_at_registration() {
        let kit = withholding_kit();
        let mut funrural = kit.withholding_tax("Funrural", 163, true);
        let mut purchase = pending(&kit, Some(kit.harvest.id));
        purchase.withhold(std::slice::from_ref(&funrural)).unwrap();
        kit.store
            .seed(|state| state.purchases[0] = purchase.clone());
        funrural.set_rate(WithholdingRate::new(150).unwrap());
        kit.store_tax(&funrural);

        let priced = update(
            &kit,
            UpdatePurchaseRequest {
                id: purchase.id(),
                spot_price: Some(SpotPriceInput {
                    board_price_id: None,
                    premium: None,
                }),
                ..UpdatePurchaseRequest::default()
            },
        )
        .await
        .unwrap();

        assert_eq!(priced.value(), Some(600_000));
        assert_eq!(priced.withholdings()[0].amount(), Some(9_780));
        assert_eq!(kit.payable_of(priced.id()).amount(), 590_220);
        assert_eq!(kit.month_payables()[0].amount(), 9_780);
    }

    #[tokio::test]
    async fn pricing_a_purchase_linked_to_an_april_note_writes_straight_into_april() {
        use crate::enterprise::value_objects::competence::{CompetenceSource, FiscalDate};

        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        registered(&kit, "2026-03-10", None, None).await;
        settle(&kit, kit.month_payables()[0].clone(), 48_900);
        let mut purchase = pending(&kit, Some(kit.harvest.id));
        purchase.withhold(std::slice::from_ref(&funrural)).unwrap();
        kit.store.seed(|state| {
            state
                .purchases
                .retain(|stored| stored.id() != purchase.id());
            state.purchases.push(purchase.clone());
            state.competence_sources.insert(
                purchase.id(),
                (
                    vec![FiscalDate {
                        invoice_id: Uuid::now_v7(),
                        issued_on: Some(date("2026-04-02")),
                    }],
                    vec![],
                ),
            );
        });

        let priced = update(
            &kit,
            UpdatePurchaseRequest {
                id: purchase.id(),
                spot_price: Some(SpotPriceInput {
                    board_price_id: None,
                    premium: None,
                }),
                ..UpdatePurchaseRequest::default()
            },
        )
        .await
        .unwrap();

        assert_eq!(priced.competence().month(), date("2026-04-01"));
        assert_eq!(
            priced.competence().source(),
            CompetenceSource::FiscalInvoice
        );
        let rows: Vec<(chrono::NaiveDate, Uuid)> = kit
            .store
            .state()
            .monthly_withholdings
            .iter()
            .map(|month| (month.month(), month.id()))
            .collect();
        let payables = kit.month_payables();
        let months: Vec<(chrono::NaiveDate, i64)> = rows
            .into_iter()
            .map(|(month, id)| {
                let amount = payables
                    .iter()
                    .find(|title| title.origin() == TitleOrigin::MonthlyWithholding(id))
                    .map_or(0, Title::amount);
                (month, amount)
            })
            .collect();
        assert!(months.contains(&(date("2026-03-01"), 48_900)), "{months:?}");
        assert!(months.contains(&(date("2026-04-01"), 9_780)), "{months:?}");
    }

    #[tokio::test]
    async fn a_farm_keeps_the_tax_withheld_before_takes_it_off_and_never_adds_one() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let purchase = registered(&kit, "2026-03-10", None, None).await;
        let senar = kit.withholding_tax("Senar", 20, true);
        let by_farm = |ids| UpdatePurchaseRequest {
            farm: true,
            withholding_reason: None,
            ..taxes(&purchase, ids)
        };

        let kept = update(&kit, by_farm(vec![funrural.id(), senar.id()]))
            .await
            .unwrap();
        assert_eq!(kept, purchase);
        assert_eq!(kit.month_payables()[0].amount(), 48_900);

        let off = update(&kit, by_farm(vec![])).await.unwrap();
        assert!(off.withholdings().is_empty());
        let still_off = update(&kit, by_farm(vec![funrural.id()])).await.unwrap();
        assert!(still_off.withholdings().is_empty());
        assert_eq!(off.withholding_reason(), None);
        assert_eq!(kit.payable_of(purchase.id()).amount(), 3_000_000);
        assert!(kit.store.state().withholding_notices.is_empty());
    }

    #[tokio::test]
    async fn a_farm_whose_note_comes_back_still_withholds_nothing() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        let purchase = registered(&kit, "2026-03-10", None, None).await;
        let by_farm = |producer_note| UpdatePurchaseRequest {
            id: purchase.id(),
            producer_note: Some(producer_note),
            farm: true,
            ..UpdatePurchaseRequest::default()
        };

        let without = update(&kit, by_farm(ProducerNote::WithoutNote))
            .await
            .unwrap();
        let back = update(&kit, by_farm(ProducerNote::WithNote)).await.unwrap();

        assert!(without.withholdings().is_empty());
        assert_eq!(back.producer_note(), Some(ProducerNote::WithNote));
        assert!(back.withholdings().is_empty());
        assert_eq!(kit.payable_of(purchase.id()).amount(), 3_000_000);
    }

    #[tokio::test]
    async fn turning_the_funrural_off_makes_the_payable_the_gross_and_keeps_its_due_date() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        let purchase = registered(&kit, "2026-03-10", None, None).await;

        let changed = update(&kit, taxes(&purchase, vec![])).await.unwrap();

        assert!(changed.withholdings().is_empty());
        assert_eq!(changed.net_value(), Some(3_000_000));
        let payable = kit.payable_of(purchase.id());
        assert_eq!(payable.amount(), 3_000_000);
        assert_eq!(payable.installments()[0].due_on(), date("2026-03-10"));
        assert!(kit.month_payables().is_empty());
    }

    fn note(purchase: &Purchase, note: ProducerNote) -> UpdatePurchaseRequest {
        UpdatePurchaseRequest {
            id: purchase.id(),
            producer_note: Some(note),
            ..UpdatePurchaseRequest::default()
        }
    }

    #[tokio::test]
    async fn the_answer_about_the_note_moves_the_payable_and_the_guide_both_ways() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        let purchase = registered(&kit, "2026-03-10", None, None).await;
        assert_eq!(purchase.producer_note(), Some(ProducerNote::WithNote));

        let without = update(&kit, note(&purchase, ProducerNote::WithoutNote))
            .await
            .unwrap();
        assert_eq!(without.producer_note(), Some(ProducerNote::WithoutNote));
        assert!(without.withholdings().is_empty());
        assert_eq!(kit.payable_of(purchase.id()).amount(), 3_000_000);
        assert!(kit.month_payables().is_empty());

        let with = update(&kit, note(&purchase, ProducerNote::NoteToCome))
            .await
            .unwrap();
        assert_eq!(with.producer_note(), Some(ProducerNote::NoteToCome));
        assert_eq!(kit.payable_of(purchase.id()).amount(), 2_951_100);
        assert_eq!(kit.month_payables()[0].amount(), 48_900);
    }

    #[tokio::test]
    async fn answering_that_the_note_will_come_keeps_the_taxes_the_purchase_already_has() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        let purchase = registered(&kit, "2026-03-10", Some(vec![]), None).await;

        let answered = update(&kit, note(&purchase, ProducerNote::NoteToCome))
            .await
            .unwrap();

        assert_eq!(answered.producer_note(), Some(ProducerNote::NoteToCome));
        assert!(answered.withholdings().is_empty());
        assert_eq!(kit.payable_of(purchase.id()).amount(), 3_000_000);
    }

    #[tokio::test]
    async fn a_purchase_without_note_takes_no_tax_until_its_answer_changes() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let purchase = registered(&kit, "2026-03-10", None, None).await;
        let both = |producer_note: Option<ProducerNote>| UpdatePurchaseRequest {
            producer_note,
            ..taxes(&purchase, vec![funrural.id()])
        };
        let refused = |answer: Result<Purchase, UseCaseError>| {
            matches!(
                answer,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "withholding_tax_ids",
                    ..
                }))
            )
        };

        assert!(refused(
            update(&kit, both(Some(ProducerNote::WithoutNote))).await
        ));
        update(&kit, note(&purchase, ProducerNote::WithoutNote))
            .await
            .unwrap();
        assert!(refused(update(&kit, both(None)).await));
        let with = update(&kit, both(Some(ProducerNote::WithNote)))
            .await
            .unwrap();
        assert_eq!(with.withheld_value(), Some(48_900));
    }

    #[tokio::test]
    async fn pricing_later_keeps_the_answer_and_withholds_nothing_without_note() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let mut purchase = pending(&kit, Some(kit.harvest.id));
        purchase.withhold(&[funrural]).unwrap();
        kit.store
            .seed(|state| state.purchases[0] = purchase.clone());
        update(&kit, note(&purchase, ProducerNote::WithoutNote))
            .await
            .unwrap();

        let priced = update(
            &kit,
            UpdatePurchaseRequest {
                id: purchase.id(),
                spot_price: Some(SpotPriceInput {
                    board_price_id: None,
                    premium: None,
                }),
                ..UpdatePurchaseRequest::default()
            },
        )
        .await
        .unwrap();

        assert_eq!(priced.producer_note(), Some(ProducerNote::WithoutNote));
        assert_eq!(kit.payable_of(priced.id()).amount(), 600_000);
        assert!(kit.month_payables().is_empty());
    }

    #[tokio::test]
    async fn once_the_producer_was_paid_the_answer_about_the_note_no_longer_changes() {
        let kit = withholding_kit();
        let purchase = registered(&kit, "2026-03-10", None, None).await;
        update(&kit, note(&purchase, ProducerNote::WithoutNote))
            .await
            .unwrap();
        settle(&kit, kit.payable_of(purchase.id()), 1_000);

        update(&kit, note(&purchase, ProducerNote::WithoutNote))
            .await
            .unwrap();
        assert!(matches!(
            update(&kit, note(&purchase, ProducerNote::WithNote)).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "title_has_settlements",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_tax_leaves_only_with_a_reason_kept_until_a_tax_comes_back() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let purchase = registered(&kit, "2026-03-10", None, None).await;
        let commits = kit.store.commits();

        assert!(matches!(
            update(
                &kit,
                UpdatePurchaseRequest {
                    withholding_reason: None,
                    ..taxes(&purchase, vec![])
                }
            )
            .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "withholding_reason",
                ..
            }))
        ));
        assert_eq!(kit.store.commits(), commits);
        assert!(kit.store.state().withholding_notices.is_empty());

        let without = update(&kit, taxes(&purchase, vec![])).await.unwrap();
        assert_eq!(
            without.withholding_reason(),
            Some("Produtor isento por liminar")
        );
        let notices = kit.store.state().withholding_notices.clone();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].tax_name, "Funrural");
        assert_eq!(notices[0].change.kind(), "tax_removed");

        let back = update(&kit, taxes(&purchase, vec![funrural.id()]))
            .await
            .unwrap();
        assert_eq!(back.withholding_reason(), None);
        assert_eq!(kit.store.state().withholding_notices.len(), 1);
    }

    #[tokio::test]
    async fn no_note_is_its_own_reason_and_the_note_coming_back_without_the_tax_needs_one() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        let purchase = registered(&kit, "2026-03-10", None, None).await;

        let without = update(&kit, note(&purchase, ProducerNote::WithoutNote))
            .await
            .unwrap();
        assert_eq!(without.withholding_reason(), None);
        assert!(kit.store.state().withholding_notices.is_empty());

        let refused = update(
            &kit,
            UpdatePurchaseRequest {
                producer_note: Some(ProducerNote::WithNote),
                withholding_reason: None,
                ..taxes(&purchase, vec![])
            },
        )
        .await;
        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "withholding_reason",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn turning_one_off_shrinks_its_month_by_the_amount() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        registered(&kit, "2026-03-10", None, None).await;
        let second = registered(&kit, "2026-03-25", None, None).await;
        assert_eq!(kit.month_payables()[0].amount(), 97_800);

        update(&kit, taxes(&second, vec![])).await.unwrap();
        assert_eq!(kit.month_payables()[0].amount(), 48_900);
        update(&kit, taxes(&second, vec![funrural.id()]))
            .await
            .unwrap();
        assert_eq!(kit.month_payables()[0].amount(), 97_800);
    }

    #[tokio::test]
    async fn with_several_installments_the_request_brings_new_ones_adding_up_to_the_new_net() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        let purchase = registered(&kit, "2026-03-10", None, installments(1_475_550)).await;

        assert!(matches!(
            update(&kit, taxes(&purchase, vec![])).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "installments_total_mismatch",
                ..
            }))
        ));
        assert!(matches!(
            update(
                &kit,
                UpdatePurchaseRequest {
                    installments: installments(1_475_550),
                    ..taxes(&purchase, vec![])
                }
            )
            .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "installments_total_mismatch",
                ..
            }))
        ));
        update(
            &kit,
            UpdatePurchaseRequest {
                installments: installments(1_500_000),
                ..taxes(&purchase, vec![])
            },
        )
        .await
        .unwrap();

        let payable = kit.payable_of(purchase.id());
        assert_eq!(payable.amount(), 3_000_000);
        assert_eq!(payable.installments().len(), 2);
    }

    #[tokio::test]
    async fn once_the_payable_has_a_settlement_its_taxes_no_longer_change() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        let purchase = registered(&kit, "2026-03-10", None, None).await;
        settle(&kit, kit.payable_of(purchase.id()), 1_000);

        assert!(matches!(
            update(&kit, taxes(&purchase, vec![])).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "title_has_settlements",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn resending_the_same_taxes_on_a_paid_payable_changes_nothing() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let purchase = registered(&kit, "2026-03-10", None, None).await;
        settle(&kit, kit.payable_of(purchase.id()), 1_000);
        let commits = kit.store.commits();

        let same = update(&kit, taxes(&purchase, vec![funrural.id()]))
            .await
            .unwrap();

        assert_eq!(same, purchase);
        assert_eq!(kit.store.commits(), commits);
        assert!(matches!(
            update(
                &kit,
                UpdatePurchaseRequest {
                    installments: installments(1_475_550),
                    ..taxes(&purchase, vec![funrural.id()])
                }
            )
            .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "title_has_settlements",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn turning_the_funrural_off_after_its_month_was_paid_is_refused() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        let purchase = registered(&kit, "2026-03-10", None, None).await;
        settle(&kit, kit.month_payables()[0].clone(), 48_900);

        match update(&kit, taxes(&purchase, vec![])).await {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "withholding_month_settled");
                assert_eq!(
                    message,
                    "O Funrural de 03/2026 já foi pago ao governo com esta retenção. Acerte com o contador antes de mudar os impostos desta compra."
                );
            }
            other => panic!("expected withholding_month_settled, got {:?}", other.err()),
        }
    }

    #[tokio::test]
    async fn adding_a_tax_to_a_paid_month_raises_it_and_leaves_the_rest_owed() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        registered(&kit, "2026-03-10", None, None).await;
        let payroll = registered(&kit, "2026-03-12", Some(vec![]), None).await;
        settle(&kit, kit.month_payables()[0].clone(), 48_900);

        update(&kit, taxes(&payroll, vec![funrural.id()]))
            .await
            .unwrap();

        let month = &kit.month_payables()[0];
        assert_eq!(month.amount(), 97_800);
        assert_eq!(month.open_amount(), 48_900);
        assert!(month.is_overdue(date("2026-04-21")));
    }

    #[tokio::test]
    async fn a_purchase_of_a_paid_month_priced_later_raises_that_month() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        registered(&kit, "2026-03-10", None, None).await;
        settle(&kit, kit.month_payables()[0].clone(), 48_900);
        let mut late = pending(&kit, Some(kit.harvest.id));
        late.withhold(std::slice::from_ref(&funrural)).unwrap();
        kit.store.seed(|state| {
            state.purchases.retain(|stored| stored.id() != late.id());
            state.purchases.push(late.clone());
        });

        update(
            &kit,
            UpdatePurchaseRequest {
                id: late.id(),
                spot_price: Some(SpotPriceInput {
                    board_price_id: None,
                    premium: None,
                }),
                ..UpdatePurchaseRequest::default()
            },
        )
        .await
        .unwrap();

        let month = &kit.month_payables()[0];
        assert_eq!(month.amount(), 58_680);
        assert_eq!(month.open_amount(), 9_780);
    }

    #[tokio::test]
    async fn a_tax_deactivated_after_the_purchase_can_stay_but_an_inactive_one_is_never_added() {
        let kit = withholding_kit();
        let mut funrural = kit.withholding_tax("Funrural", 163, true);
        let senar = kit.withholding_tax("Senar", 20, false);
        let mut old = kit.withholding_tax("Antigo", 100, false);
        let purchase = registered(&kit, "2026-03-10", None, None).await;
        funrural.set_active(false);
        funrural.set_rate(WithholdingRate::new(150).unwrap());
        kit.store_tax(&funrural);
        old.set_active(false);
        kit.store_tax(&old);

        let kept = update(&kit, taxes(&purchase, vec![funrural.id(), senar.id()]))
            .await
            .unwrap();
        let copies: Vec<(&str, i32, Option<i64>)> = kept
            .withholdings()
            .iter()
            .map(|withholding| {
                (
                    withholding.name(),
                    withholding.rate().hundredths(),
                    withholding.amount(),
                )
            })
            .collect();
        assert_eq!(
            copies,
            [("Funrural", 163, Some(48_900)), ("Senar", 20, Some(6_000))]
        );
        assert!(matches!(
            update(&kit, taxes(&purchase, vec![funrural.id(), old.id()])).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "withholding_tax_inactive",
                ..
            }))
        ));
        update(&kit, taxes(&purchase, vec![senar.id()]))
            .await
            .unwrap();
        assert!(matches!(
            update(&kit, taxes(&purchase, vec![funrural.id(), senar.id()])).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "withholding_tax_inactive",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_tax_left_out_of_the_new_set_leaves_the_purchase_and_only_its_month_shrinks() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        let senar = kit.withholding_tax("Senar", 20, true);
        let purchase = registered(&kit, "2026-03-10", None, None).await;
        assert_eq!(kit.month_payables().len(), 2);

        let changed = update(&kit, taxes(&purchase, vec![senar.id()]))
            .await
            .unwrap();

        let left: Vec<(String, WithholdingStatus)> = changed
            .withholdings()
            .iter()
            .map(|withholding| (withholding.name().to_string(), withholding.status()))
            .collect();
        assert_eq!(left, [("Senar".to_string(), WithholdingStatus::Withheld)]);
        assert_eq!(changed.withheld_value(), Some(6_000));
        assert_eq!(changed.net_value(), Some(2_994_000));
        assert_eq!(
            kit.store.state().purchases[0].withholdings(),
            changed.withholdings()
        );
        assert_eq!(kit.payable_of(purchase.id()).amount(), 2_994_000);
        let months: Vec<(String, i64)> = kit
            .month_payables()
            .iter()
            .map(|title| (title.description().to_string(), title.amount()))
            .collect();
        assert_eq!(months, [("Senar retido em 03/2026".to_string(), 6_000)]);
    }

    fn split(month: &Title, installments: [(&str, i64); 2]) -> Title {
        let mut month = month.clone();
        month
            .replace_installments(
                installments
                    .iter()
                    .map(|(due_on, amount)| InstallmentDraft {
                        due_on: date(due_on),
                        amount: *amount,
                    })
                    .collect(),
            )
            .unwrap();
        month
    }

    fn settled_month_error(result: Result<Purchase, UseCaseError>) {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "withholding_month_settled");
                assert_eq!(
                    message,
                    "O Funrural de 03/2026 já foi pago ao governo com esta retenção. Acerte com o contador antes de mudar os impostos desta compra."
                );
            }
            other => panic!("expected withholding_month_settled, got {:?}", other.err()),
        }
    }

    #[tokio::test]
    async fn turning_the_funrural_off_never_shrinks_a_guide_paid_in_part() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        registered(&kit, "2026-03-10", None, None).await;
        let second = registered(&kit, "2026-03-25", None, None).await;
        settle(&kit, kit.month_payables()[0].clone(), 1_000);

        let without = update(&kit, taxes(&second, vec![])).await.unwrap();

        assert_eq!(
            without.withholdings()[0].status(),
            WithholdingStatus::Reverted
        );
        assert_eq!(without.net_value(), Some(3_000_000));
        assert_eq!(kit.payable_of(second.id()).amount(), 3_000_000);
        let guide = kit.month_payables()[0].clone();
        assert_eq!((guide.amount(), guide.settled()), (97_800, 1_000));

        let back = update(&kit, taxes(&second, vec![funrural.id()]))
            .await
            .unwrap();

        assert_eq!(back.withholdings()[0].status(), WithholdingStatus::Withheld);
        assert_eq!(back.withholding_reason(), None);
        assert_eq!(kit.payable_of(second.id()).amount(), 2_951_100);
        assert_eq!(kit.month_payables()[0].amount(), 97_800);
    }

    #[tokio::test]
    async fn a_tax_taken_off_leaves_the_guide_by_a_reversal_and_comes_back_as_a_new_amount() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        registered(&kit, "2026-03-10", None, None).await;
        let second = registered(&kit, "2026-03-25", None, None).await;
        let owner = kit.owner();
        let update = async |ids: Vec<Uuid>| {
            UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .reversing_guides()
                .handle(&owner, taxes(&second, ids))
                .await
                .unwrap()
                .data
        };

        let without = update(vec![]).await;

        assert!(without.withholdings().is_empty());
        let guide = kit.month_payables()[0].clone();
        assert_eq!((guide.amount(), guide.settled()), (97_800, 48_900));
        let offset = kit.store.state().offsets[0].clone();
        assert_eq!(
            offset.reason(),
            Some("Retenção saiu do mês: imposto da compra alterado")
        );
        assert_eq!(offset.amount(), 48_900);
        assert_eq!(offset.settled_on(), today());
        assert_eq!(offset.created_by(), owner.user_id());
        assert_eq!(offset.purchase_id(), Some(second.id()));
        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.title.reverse")
            .unwrap();
        assert_eq!(action.entity_id, guide.id());

        update(vec![funrural.id()]).await;

        let guide = kit.month_payables()[0].clone();
        assert_eq!((guide.amount(), guide.settled()), (146_700, 48_900));
        assert_eq!(kit.store.state().offsets.len(), 1);
    }

    #[tokio::test]
    async fn a_shrink_that_would_empty_the_last_installment_of_a_split_month_is_refused() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        registered(&kit, "2026-03-10", None, None).await;
        let second = registered(&kit, "2026-03-25", None, None).await;
        kit.store_title(&split(
            &kit.month_payables()[0],
            [("2026-04-20", 48_900), ("2026-05-20", 48_900)],
        ));
        let commits = kit.store.commits();

        settled_month_error(update(&kit, taxes(&second, vec![])).await);

        assert_eq!(kit.store.commits(), commits);
        assert_eq!(kit.payable_of(second.id()).amount(), 2_951_100);
        assert_eq!(kit.month_payables()[0].amount(), 97_800);
        assert_eq!(kit.store.state().purchases[1].withholdings().len(), 1);
    }

    #[tokio::test]
    async fn a_shrink_below_what_was_settled_on_the_last_installment_of_a_split_month_is_refused() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        registered(&kit, "2026-03-10", None, None).await;
        registered(&kit, "2026-03-12", None, None).await;
        let third = registered(&kit, "2026-03-25", None, None).await;
        let mut month = split(
            &kit.month_payables()[0],
            [("2026-04-20", 48_900), ("2026-05-20", 97_800)],
        );
        month.settle(2, 60_000).unwrap();
        kit.store_title(&month);

        settled_month_error(update(&kit, taxes(&third, vec![])).await);

        assert_eq!(kit.month_payables()[0].amount(), 146_700);
    }

    #[tokio::test]
    async fn a_shrink_the_last_installment_of_a_split_month_can_take_is_applied_to_it() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        registered(&kit, "2026-03-10", None, None).await;
        registered(&kit, "2026-03-12", None, None).await;
        let third = registered(&kit, "2026-03-25", None, None).await;
        kit.store_title(&split(
            &kit.month_payables()[0],
            [("2026-04-20", 48_900), ("2026-05-20", 97_800)],
        ));

        update(&kit, taxes(&third, vec![])).await.unwrap();

        let amounts: Vec<i64> = kit.month_payables()[0]
            .installments()
            .iter()
            .map(|installment| installment.amount())
            .collect();
        assert_eq!(amounts, [48_900, 48_900]);
    }

    #[tokio::test]
    async fn pricing_later_still_withholds_a_tax_deactivated_since_registration() {
        let kit = withholding_kit();
        let mut funrural = kit.withholding_tax("Funrural", 163, true);
        let mut purchase = pending(&kit, Some(kit.harvest.id));
        purchase.withhold(std::slice::from_ref(&funrural)).unwrap();
        kit.store
            .seed(|state| state.purchases[0] = purchase.clone());
        funrural.set_active(false);
        kit.store_tax(&funrural);

        let priced = update(
            &kit,
            UpdatePurchaseRequest {
                id: purchase.id(),
                spot_price: Some(SpotPriceInput {
                    board_price_id: None,
                    premium: None,
                }),
                ..UpdatePurchaseRequest::default()
            },
        )
        .await
        .unwrap();

        assert_eq!(priced.withholdings()[0].amount(), Some(9_780));
        assert_eq!(kit.payable_of(priced.id()).amount(), 590_220);
        assert_eq!(kit.month_payables()[0].amount(), 9_780);
    }

    #[tokio::test]
    async fn an_update_names_only_taxes_of_the_company_once_and_below_100_percent() {
        let kit = withholding_kit();
        let other = Kit::new();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let half = kit.withholding_tax("A", 5_000, false);
        let other_half = kit.withholding_tax("B", 5_000, false);
        let foreign = other.withholding_tax("Funrural", 163, true);
        let purchase = registered(&kit, "2026-03-10", None, None).await;
        let commits = kit.store.commits();

        assert!(matches!(
            update(&kit, taxes(&purchase, vec![foreign.id()])).await,
            Err(UseCaseError::NotFound("withholding_tax"))
        ));
        assert!(matches!(
            update(&kit, taxes(&purchase, vec![funrural.id(), funrural.id()])).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "withholding_tax_ids",
                ..
            }))
        ));
        match update(&kit, taxes(&purchase, vec![half.id(), other_half.id()])).await {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "withholding_tax_ids");
                assert_eq!(
                    message,
                    "Os impostos retidos somam 100% ou mais do valor da compra."
                );
            }
            other => panic!(
                "expected invalid withholding_tax_ids, got {:?}",
                other.err()
            ),
        }
        assert_eq!(kit.store.commits(), commits);
        assert_eq!(kit.payable_of(purchase.id()).amount(), 2_951_100);
    }

    fn tiny_purchase(kit: &Kit, grams: i64) -> Purchase {
        Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: grams,
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap()
    }

    fn reaches_the_gross(result: Result<Purchase, UseCaseError>) {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "withholding_tax_ids");
                assert_eq!(
                    message,
                    "Os impostos retidos não podem somar o valor total da compra."
                );
            }
            other => panic!(
                "expected invalid withholding_tax_ids, got {:?}",
                other.err()
            ),
        }
    }

    #[tokio::test]
    async fn pricing_a_tiny_purchase_whose_rounded_amounts_reach_its_gross_is_refused() {
        let kit = withholding_kit();
        let half = kit.withholding_tax("A", 5_000, false);
        let almost_half = kit.withholding_tax("B", 4_999, false);
        let mut purchase = tiny_purchase(&kit, 30);
        purchase.withhold(&[half, almost_half]).unwrap();
        kit.store
            .seed(|state| state.purchases.push(purchase.clone()));
        let commits = kit.store.commits();

        reaches_the_gross(
            update(
                &kit,
                UpdatePurchaseRequest {
                    id: purchase.id(),
                    spot_price: Some(SpotPriceInput {
                        board_price_id: None,
                        premium: None,
                    }),
                    ..UpdatePurchaseRequest::default()
                },
            )
            .await,
        );

        assert_eq!(kit.store.commits(), commits);
        assert_eq!(
            kit.store.state().purchases[0].status(),
            CommercialStatus::Pending
        );
        assert!(kit.store.live_titles().is_empty());
    }

    #[tokio::test]
    async fn changing_the_taxes_of_a_tiny_priced_purchase_to_ones_reaching_its_gross_is_refused() {
        let kit = withholding_kit();
        let half = kit.withholding_tax("A", 5_000, false);
        let almost_half = kit.withholding_tax("B", 4_999, false);
        let mut purchase = tiny_purchase(&kit, 30);
        purchase
            .price_by_contract(Uuid::now_v7(), 6_000, None)
            .unwrap();
        kit.store
            .seed(|state| state.purchases.push(purchase.clone()));
        let commits = kit.store.commits();

        reaches_the_gross(update(&kit, taxes(&purchase, vec![half.id(), almost_half.id()])).await);

        assert_eq!(kit.store.commits(), commits);
        assert!(kit.store.state().purchases[0].withholdings().is_empty());
    }

    #[tokio::test]
    async fn a_purchase_whose_gross_rounds_to_zero_withholds_zero_and_has_no_payable() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let mut purchase = tiny_purchase(&kit, 1);
        purchase.withhold(std::slice::from_ref(&funrural)).unwrap();
        kit.store
            .seed(|state| state.purchases.push(purchase.clone()));

        let priced = update(
            &kit,
            UpdatePurchaseRequest {
                id: purchase.id(),
                spot_price: Some(SpotPriceInput {
                    board_price_id: None,
                    premium: None,
                }),
                ..UpdatePurchaseRequest::default()
            },
        )
        .await
        .unwrap();

        assert_eq!(priced.value(), Some(0));
        assert_eq!(priced.withholdings()[0].amount(), Some(0));
        assert_eq!(priced.withheld_value(), Some(0));
        assert!(kit.store.live_titles().is_empty());
        assert!(kit.month_payables().is_empty());
    }

    #[tokio::test]
    async fn a_tiny_purchase_whose_withholding_rounds_to_zero_keeps_its_whole_value_payable() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let mut purchase = tiny_purchase(&kit, 30);
        purchase.withhold(std::slice::from_ref(&funrural)).unwrap();
        kit.store
            .seed(|state| state.purchases.push(purchase.clone()));

        let priced = update(
            &kit,
            UpdatePurchaseRequest {
                id: purchase.id(),
                spot_price: Some(SpotPriceInput {
                    board_price_id: None,
                    premium: None,
                }),
                ..UpdatePurchaseRequest::default()
            },
        )
        .await
        .unwrap();

        assert_eq!(priced.value(), Some(3));
        assert_eq!(priced.withholdings()[0].amount(), Some(0));
        assert_eq!(priced.net_value(), Some(3));
        assert_eq!(kit.payable_of(priced.id()).amount(), 3);
        assert!(kit.month_payables().is_empty());
    }

    #[tokio::test]
    async fn the_same_taxes_again_write_nothing() {
        let kit = withholding_kit();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let purchase = registered(&kit, "2026-03-10", None, None).await;
        let commits = kit.store.commits();

        update(&kit, taxes(&purchase, vec![funrural.id()]))
            .await
            .unwrap();

        assert_eq!(kit.store.commits(), commits);
    }

    #[tokio::test]
    async fn installments_come_only_with_the_taxes_and_an_undone_purchase_takes_none() {
        let kit = withholding_kit();
        let purchase = registered(&kit, "2026-03-10", None, None).await;
        let mut canceled = purchase.clone();
        canceled.undo(false, None);
        kit.store.seed(|state| state.purchases[0] = canceled);

        assert!(matches!(
            update(
                &kit,
                UpdatePurchaseRequest {
                    id: purchase.id(),
                    installments: installments(1_500_000),
                    ..UpdatePurchaseRequest::default()
                }
            )
            .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "installments",
                ..
            }))
        ));
        assert!(matches!(
            update(&kit, taxes(&purchase, vec![])).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_not_pending",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_audit_of_a_tax_change_marks_the_names_and_names_the_payee() {
        let kit = withholding_kit();
        kit.withholding_tax("Funrural", 163, true);
        let purchase = registered(&kit, "2026-03-10", None, None).await;

        update(&kit, taxes(&purchase, vec![])).await.unwrap();

        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.purchase.update")
            .unwrap();
        assert_eq!(action.subject_ids, [kit.producer, kit.government]);
        assert_typed_text_is_personal(&action, &["Funrural", "Produtor isento por liminar"]);
    }

    #[tokio::test]
    async fn the_audit_names_the_producer_and_marks_nothing_as_personal() {
        let kit = Kit::new();
        let purchase = pending(&kit, Some(kit.harvest.id));
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );

        UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdatePurchaseRequest {
                    id: purchase.id(),
                    spot_price: None,
                    contract: Some(ContractInput {
                        contract_id: contract.id(),
                        board_price_id: None,
                    }),
                    ..UpdatePurchaseRequest::default()
                },
            )
            .await
            .unwrap();

        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.purchase.update")
            .unwrap();
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.subject_ids, [kit.producer]);
    }
}
