use chrono::Datelike;
use uuid::Uuid;

use super::register::{RegisterPartnerContractRequest, RegisterPartnerContractUseCase};
use crate::application::usecases::fixtures::{Kit, date, sacks};
use crate::enterprise::entities::partner_contract::PartnerContract;
use crate::enterprise::entities::settings::Settings;
use crate::enterprise::entities::withdrawal::Withdrawal;
use crate::enterprise::value_objects::calendar::today;

pub fn shareholders(kit: &Kit, ids: &[Uuid]) {
    let mut settings = Settings::defaults(kit.company_id);
    settings.set_shareholders(ids.to_vec());
    kit.store.seed(|state| {
        state
            .settings
            .retain(|stored| stored.company_id() != kit.company_id);
        state.settings.push(settings);
    });
}

pub fn year() -> i32 {
    today().year()
}

pub fn request(kit: &Kit) -> RegisterPartnerContractRequest {
    RegisterPartnerContractRequest {
        retry: None,
        number: None,
        seller_id: kit.producer,
        buyer_id: kit.buyer,
        product_id: kit.soybean.id,
        harvest_id: kit.harvest.id,
        quantity: sacks(1_000),
        price_per_sack: 13_000,
        delivery_from: date("2026-03-01"),
        delivery_until: date("2026-05-31"),
        notes: Some("Retirada pela Trading".to_string()),
    }
}

pub fn ready() -> Kit {
    let kit = Kit::new();
    shareholders(&kit, &[kit.producer]);
    kit
}

pub async fn registered(kit: &Kit) -> PartnerContract {
    RegisterPartnerContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), request(kit))
        .await
        .unwrap()
        .data
        .contract
}

pub fn stored(kit: &Kit, id: Uuid) -> PartnerContract {
    kit.store
        .state()
        .partner_contracts
        .iter()
        .find(|contract| contract.id() == id)
        .cloned()
        .unwrap()
}

pub fn link(kit: &Kit, withdrawal: &Withdrawal, contract: &PartnerContract) {
    kit.store.seed(|state| {
        if let Some(slot) = state
            .withdrawals
            .iter_mut()
            .find(|stored| stored.id() == withdrawal.id())
        {
            slot.link_to(contract.id(), Uuid::now_v7(), chrono::Utc::now());
        }
    });
}

pub fn withdrawal_with_ticket(kit: &Kit, ticket_id: Uuid, sacks_count: i64) -> Withdrawal {
    use crate::enterprise::entities::withdrawal::WithdrawalDraft;

    let withdrawal = Withdrawal::new(WithdrawalDraft {
        company_id: kit.company_id,
        movement_id: Uuid::now_v7(),
        ticket_id: Some(ticket_id),
        producer_id: kit.producer,
        product_id: kit.soybean.id,
        quantity: sacks(sacks_count),
        occurred_at: chrono::Utc::now(),
        harvest_id: Some(kit.old_harvest.id),
    })
    .unwrap();
    kit.store
        .seed(|state| state.withdrawals.push(withdrawal.clone()));
    withdrawal
}

pub fn key(kit: &Kit, granted: &[&str]) -> shared_kernel::Actor {
    shared_kernel::Actor::integration(
        Some(uuid::Uuid::now_v7()),
        uuid::Uuid::now_v7(),
        kit.company_id,
        granted.iter().map(|value| value.to_string()).collect(),
    )
}
