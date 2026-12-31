use std::collections::BTreeSet;

use chrono::{NaiveDate, TimeDelta};
use serde_json::json;
use shared_kernel::Actor;
use shared_kernel::events::{Event, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::{Address, AddressFields, Document};
use uuid::Uuid;

use crate::application::gateways::certificate_cipher::SecretField;
use crate::application::gateways::fakes::certificate_cipher::FakeCertificateCipher;
use crate::application::ports::finance_directory::{
    InstallmentInfo, PurchaseRef, SaleInfo, SaleItemInfo,
};
use crate::application::ports::partner_directory::{PartnerDocument, PartnerInfo};
use crate::enterprise::entities::certificate::{Certificate, CertificateRecord};
use crate::enterprise::entities::customer_tax_profile::CustomerTaxProfile;
use crate::enterprise::entities::fiscal_profile::{FiscalProfile, ProfileData};
use crate::enterprise::entities::invoice::{Invoice, ReceivedData};
use crate::enterprise::entities::product_tax::ProductTax;
use crate::enterprise::entities::tax_rule::{TaxRule, TaxRuleData, TaxRuleScope};
use crate::enterprise::value_objects::access_key::{AccessKey, check_digit};
use crate::enterprise::value_objects::cfop::Cfop;
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::fiscal_operation::FiscalOperation;
use crate::enterprise::value_objects::invoice::{InvoiceKind, InvoiceOperation};
use crate::enterprise::value_objects::ncm::Ncm;
use crate::enterprise::value_objects::payment_means::PaymentMeans;
use crate::enterprise::value_objects::sealed_secret::SealedSecret;
use crate::enterprise::value_objects::tax_regime::TaxRegime;

pub const COMPANY_CNPJ: &str = "11222333000181";
pub const FARMER_CPF: &str = "52998224725";
pub const BUYER_CNPJ: &str = "45723174000110";
pub const CORN_NCM: &str = "10059010";
pub const PFX_PASSWORD: &str = "senha-do-certificado";

pub fn owner(company_id: Uuid) -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        true,
        BTreeSet::new(),
    )
}

pub fn member(company_id: Uuid, granted: &[&str]) -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        false,
        granted.iter().map(|value| value.to_string()).collect(),
    )
}

pub fn system(company_id: Uuid) -> Actor {
    Actor::system(Some(Uuid::now_v7()), company_id)
}

pub fn inbox(subscriber: &'static str) -> InboxEntry {
    InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber,
    }
}

pub fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

pub fn document(value: &str) -> Document {
    Document::new(value).unwrap()
}

pub fn address(state: &str) -> Address {
    Address::new(AddressFields {
        street: "Rodovia PR 317".to_string(),
        number: "km 12".to_string(),
        complement: None,
        district: "Zona Rural".to_string(),
        city: "Toledo".to_string(),
        city_code: "4127700".to_string(),
        state: state.to_string(),
        zip: "85900000".to_string(),
    })
    .unwrap()
}

pub fn sealed(plain: &[u8]) -> SealedSecret {
    SealedSecret::new(
        b"sealed:"
            .iter()
            .copied()
            .chain(plain.iter().rev().copied())
            .collect(),
    )
}

pub fn profile_data() -> ProfileData {
    ProfileData {
        legal_name: "Cerealista Boa Safra Ltda".to_string(),
        trade_name: Some("Boa Safra".to_string()),
        state_registration: "9012345678".to_string(),
        tax_regime: TaxRegime::Normal,
        address: address("PR"),
        series: Some(1),
        next_number: Some(1),
        next_production_number: Some(1),
        payment_means: Some(PaymentMeans::BankSlip),
    }
}

pub fn certificate(days_left: i64) -> Certificate {
    Certificate::restore(CertificateRecord {
        pfx: sealed(b"pfx-bytes"),
        password: sealed(PFX_PASSWORD.as_bytes()),
        owner: "CEREALISTA BOA SAFRA LTDA".to_string(),
        expires_at: shared_kernel::now() + TimeDelta::days(days_left),
        last_warned_days: None,
    })
}

pub fn profile(company_id: Uuid) -> FiscalProfile {
    FiscalProfile::new(company_id, profile_data()).unwrap()
}

pub fn sealed_certificate(company_id: Uuid, days_left: i64) -> Certificate {
    Certificate::restore(CertificateRecord {
        pfx: FakeCertificateCipher::sealed(company_id, SecretField::Pfx, b"pfx-bytes"),
        password: FakeCertificateCipher::sealed(
            company_id,
            SecretField::Password,
            PFX_PASSWORD.as_bytes(),
        ),
        owner: "CEREALISTA BOA SAFRA LTDA".to_string(),
        expires_at: shared_kernel::now() + TimeDelta::days(days_left),
        last_warned_days: None,
    })
}

pub fn ready_profile(company_id: Uuid) -> FiscalProfile {
    let mut profile = profile(company_id);
    profile.set_certificate(sealed_certificate(company_id, 200));
    profile
}

pub fn partner(
    id: Uuid,
    name: &str,
    document_value: &str,
    ie: Option<&str>,
    state: &str,
) -> PartnerInfo {
    PartnerInfo {
        id,
        name: name.to_string(),
        document: Some(document(document_value)),
        state_registration: ie.map(str::to_string),
        address: Some(address(state)),
    }
}

/// The same partner, registered without a CPF/CNPJ (ADR 0026).
pub fn without_document(mut partner: PartnerInfo) -> PartnerInfo {
    partner.document = None;
    partner
}

/// One of the branches of a customer who has several (#139).
pub fn branch(partner_id: Uuid, unit_name: &str, cnpj: &str, state: &str) -> PartnerDocument {
    PartnerDocument {
        id: Uuid::now_v7(),
        partner_id,
        unit_name: Some(unit_name.to_string()),
        document: document(cnpj),
        state_registration: Some("9012345678".to_string()),
        address: Some(address(state)),
        removed: false,
    }
}

pub fn sale(id: Uuid, buyer_id: Uuid, product_id: Uuid) -> SaleInfo {
    SaleInfo {
        id,
        version: 0,
        buyer_id: Some(buyer_id),
        product_id,
        quantity: 30_000_000,
        sold_on: date("2026-10-10"),
        ticket_id: None,
        status: "priced".to_string(),
        fully_priced: true,
        items: vec![SaleItemInfo {
            quantity: 30_000_000,
            price_per_sack: 13_000,
            value: 6_500_000,
        }],
        value: 6_500_000,
        installments: vec![InstallmentInfo {
            due_on: date("2026-11-10"),
            amount: 6_500_000,
        }],
        freight: None,
    }
}

pub fn product_tax(company_id: Uuid, product_id: Uuid) -> ProductTax {
    ProductTax::new(company_id, product_id, Ncm::new(CORN_NCM).unwrap(), None)
}

pub fn tax_profile(company_id: Uuid, name: &str) -> CustomerTaxProfile {
    CustomerTaxProfile::new(company_id, name).unwrap()
}

pub fn taxes() -> serde_json::Value {
    json!({
        "icms": { "cst": "41", "origin": "0" },
        "pis": { "cst": "07" },
        "cofins": { "cst": "07" }
    })
}

pub fn rule_data(
    profile_id: Uuid,
    destination: Destination,
    ncm: Option<&str>,
    cfop: &str,
) -> TaxRuleData {
    TaxRuleData {
        name: format!("Venda {cfop} {destination} {}", ncm.unwrap_or("todos")),
        scope: TaxRuleScope {
            operation: FiscalOperation::Sale,
            profile_id,
            destination,
            ncm: ncm.map(|ncm| Ncm::new(ncm).unwrap()),
        },
        nature: "Venda de produção do estabelecimento".to_string(),
        cfop: Cfop::new(cfop).unwrap(),
        taxes: taxes(),
        additional_info: Some(format!("Texto legal {cfop}")),
    }
}

pub fn tax_rule(
    company_id: Uuid,
    profile_id: Uuid,
    destination: Destination,
    ncm: Option<&str>,
    cfop: &str,
) -> TaxRule {
    TaxRule::new(company_id, rule_data(profile_id, destination, ncm, cfop)).unwrap()
}

pub fn access_key(seed: u64) -> AccessKey {
    let body = format!("{:043}", 352_610_000_000_000 + seed);
    let digit = check_digit(body.as_bytes());
    AccessKey::new(&format!("{body}{digit}")).unwrap()
}

pub fn received_data(seed: u64) -> ReceivedData {
    ReceivedData {
        kind: InvoiceKind::Nfe,
        access_key: Some(access_key(seed)),
        number: "123".to_string(),
        series: Some("1".to_string()),
        issuer_document: document(FARMER_CPF),
        issuer_name: "João da Silva".to_string(),
        recipient_document: Some(document(COMPANY_CNPJ)),
        issued_on: date("2026-10-01"),
        total: 2_196_000,
    }
}

/// A purchase as finance answers it for a note.
pub fn purchase(id: Uuid, status: &str, opened_from_note: bool) -> PurchaseRef {
    PurchaseRef {
        id,
        purchased_on: date("2026-10-28"),
        status: status.to_string(),
        opened_from_note,
    }
}

pub fn received(company_id: Uuid, operation: Option<InvoiceOperation>) -> Invoice {
    Invoice::received(company_id, received_data(1), operation).unwrap()
}

pub fn decode<E: Event>(envelope: &EventEnvelope) -> E {
    assert_eq!(envelope.event_type, E::TYPE);
    envelope.decode().unwrap()
}
