use serde_json::{Value, json};

use crate::enterprise::entities::{
    Account, BoardPrice, Category, Freight, InputPurchase, Purchase, Sale, Settings, Settlement,
    Title, Transaction, Withdrawal,
};

pub(crate) fn account(account: &Account) -> Value {
    json!({
        "id": account.id(),
        "name": account.name(),
        "kind": account.kind().as_str(),
        "bank": account.bank().map(|b| json!({
            "bank_code": b.bank_code(),
            "branch": b.branch(),
            "number": b.number(),
        })),
        "opening_balance": account.opening_balance(),
        "opening_on": account.opening_on(),
        "deleted_at": account.deleted_at(),
    })
}

pub(crate) fn transaction(transaction: &Transaction) -> Value {
    json!({
        "id": transaction.id(),
        "account_id": transaction.account_id(),
        "direction": transaction.direction().as_str(),
        "amount": transaction.amount(),
        "occurred_on": transaction.occurred_on(),
        "description": transaction.description(),
        "origin": transaction.origin().as_str(),
        "origin_id": transaction.origin().origin_id(),
        "category_id": transaction.origin().category_id(),
        "deleted_at": transaction.deleted_at(),
    })
}

pub(crate) fn category(category: &Category) -> Value {
    json!({
        "id": category.id(),
        "name": category.name(),
        "kind": category.kind().as_str(),
        "system_key": category.system_key().map(|k| k.as_str()),
        "deleted_at": category.deleted_at(),
    })
}

pub(crate) fn title(title: &Title) -> Value {
    json!({
        "id": title.id(),
        "kind": title.kind().as_str(),
        "partner_id": title.partner_id(),
        "description": title.description(),
        "category_id": title.category_id(),
        "origin": title.origin().as_str(),
        "origin_id": title.origin().origin_id(),
        "installments": title.installments().iter().map(|i| json!({
            "number": i.number(),
            "due_on": i.due_on(),
            "amount": i.amount(),
            "settled": i.settled(),
        })).collect::<Vec<_>>(),
        "deleted_at": title.deleted_at(),
    })
}

pub(crate) fn settlement(settlement: &Settlement) -> Value {
    json!({
        "id": settlement.id(),
        "title_id": settlement.title_id(),
        "installment_number": settlement.installment_number(),
        "account_id": settlement.account_id(),
        "amount": settlement.amount(),
        "interest": settlement.interest(),
        "discount": settlement.discount(),
        "settled_on": settlement.settled_on(),
        "deleted_at": settlement.deleted_at(),
    })
}

pub(crate) fn settings(settings: &Settings) -> Value {
    json!({
        "withdrawal_markup_per_sack": settings.withdrawal_markup_per_sack(),
        "drying_cleaning_fee_per_sack": settings.drying_cleaning_fee_per_sack(),
    })
}

pub(crate) fn board_price(board_price: &BoardPrice) -> Value {
    json!({
        "id": board_price.id(),
        "product_id": board_price.product_id(),
        "effective_at": board_price.effective_at(),
        "price_per_sack": board_price.price_per_sack(),
    })
}

pub(crate) fn purchase(purchase: &Purchase) -> Value {
    json!({
        "id": purchase.id(),
        "producer_id": purchase.producer_id(),
        "product_id": purchase.product_id(),
        "quantity": purchase.quantity(),
        "purchased_on": purchase.purchased_on(),
        "harvest_id": purchase.harvest_id(),
        "spot_price": purchase.spot_price().map(|s| json!({
            "board_price_id": s.board_price_id(),
            "board_price": s.board_price(),
            "premium": s.premium(),
        })),
        "items": purchase.items().iter().map(|i| json!({
            "quantity": i.quantity,
            "price_per_sack": i.price_per_sack,
            "board_price_id": i.board_price_id,
            "value": i.value,
        })).collect::<Vec<_>>(),
        "status": purchase.status().as_str(),
    })
}

pub(crate) fn sale(sale: &Sale) -> Value {
    json!({
        "id": sale.id(),
        "movement_id": sale.movement_id(),
        "ticket_id": sale.ticket_id(),
        "buyer_id": sale.buyer_id(),
        "product_id": sale.product_id(),
        "quantity": sale.quantity(),
        "sold_on": sale.sold_on(),
        "harvest_id": sale.harvest_id(),
        "price_per_sack": sale.price_per_sack(),
        "items": sale.items().iter().map(|i| json!({
            "quantity": i.quantity,
            "price_per_sack": i.price_per_sack,
            "board_price_id": i.board_price_id,
            "value": i.value,
        })).collect::<Vec<_>>(),
        "status": sale.status().as_str(),
    })
}

pub(crate) fn withdrawal(withdrawal: &Withdrawal) -> Value {
    json!({
        "id": withdrawal.id(),
        "movement_id": withdrawal.movement_id(),
        "ticket_id": withdrawal.ticket_id(),
        "producer_id": withdrawal.producer_id(),
        "product_id": withdrawal.product_id(),
        "quantity": withdrawal.quantity(),
        "withdrawn_on": withdrawal.withdrawn_on(),
        "harvest_id": withdrawal.harvest_id(),
        "fee_per_sack": withdrawal.charge().map(|c| c.fee_per_sack()),
        "value": withdrawal.value(),
        "status": withdrawal.status().as_str(),
    })
}

pub(crate) fn input_purchase(purchase: &InputPurchase) -> Value {
    json!({
        "id": purchase.id(),
        "supplier_id": purchase.supplier_id(),
        "invoice_number": purchase.invoice_number(),
        "purchased_on": purchase.purchased_on(),
        "category_id": purchase.category_id(),
        "items": purchase.items().iter().map(|i| json!({
            "product_id": i.product_id(),
            "quantity": i.quantity(),
            "cost": i.cost(),
        })).collect::<Vec<_>>(),
        "status": purchase.status().as_str(),
    })
}

pub(crate) fn freight(freight: &Freight) -> Value {
    json!({
        "id": freight.id(),
        "ticket_id": freight.ticket_id(),
        "carrier_id": freight.carrier_id(),
        "terms": freight.terms().as_str(),
        "company_pays": freight.company_pays(),
        "payment": freight.payment().map(|p| json!({
            "method": p.method().as_str(),
            "rate": p.rate(),
            "measure": p.measure().map(|m| m.to_string()),
            "value": p.value(),
            "due_on": p.due_on(),
        })),
        "informed_value": freight.informed_value(),
        "deleted_at": freight.deleted_at(),
    })
}
