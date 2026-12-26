use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{Event, EventEnvelope};
use shared_kernel::print_image::PrintFormat;
use shared_kernel::storage::InMemoryFileStorage;
use shared_kernel::value_objects::{
    Channel, CompanyKind, Document, Email, PartnerType, Permission, Phone,
};
use shared_kernel::{Actor, Caller, CallerKind};
use uuid::Uuid;

use crate::application::repositories::fakes::company_logo_repository::FakeCompanyLogoRepository;
use crate::enterprise::entities::company::Company;
use crate::enterprise::entities::company_logo::CompanyLogo;
use crate::enterprise::entities::partner::Partner;
use crate::enterprise::entities::partner_payment_account::PartnerPaymentAccount;
use crate::enterprise::entities::user::User;
use crate::enterprise::value_objects::contact::Contact;
use crate::enterprise::value_objects::partner::phones::PartnerPhones;
use crate::enterprise::value_objects::payment_account::bank_account::{
    BankAccount, BankAccountKind,
};
use crate::enterprise::value_objects::payment_account::method::PaymentDetails;
use crate::enterprise::value_objects::payment_account::pix_key::{PixKey, PixKeyType};

pub const CATALOG: &[&str] = &[
    "company:update",
    "member:create",
    "member:read",
    "member:update",
    "member:delete",
    "partner:create",
    "partner:read",
    "partner:update",
    "partner:delete",
    "ticket:read",
    "ticket:update",
    "shared_account:use",
    "shareholder_account:read",
    "shareholder_account:post",
];

pub fn catalog() -> Arc<[&'static str]> {
    CATALOG.into()
}

pub fn permissions(values: &[&str]) -> BTreeSet<Permission> {
    values
        .iter()
        .map(|value| Permission::new(value, CATALOG).unwrap())
        .collect()
}

pub fn unconfirmed_user(name: &str, email: &str, phone: &str, document: &str) -> User {
    User::new(
        name,
        Some(Email::new(email).unwrap()),
        Phone::new(phone).unwrap(),
        Document::new(document).unwrap(),
        Channel::Email,
    )
    .unwrap()
}

pub fn unconfirmed_user_without_email(name: &str, phone: &str, document: &str) -> User {
    User::new(
        name,
        None,
        Phone::new(phone).unwrap(),
        Document::new(document).unwrap(),
        Channel::WhatsApp,
    )
    .unwrap()
}

pub fn jose() -> User {
    let mut user = unconfirmed_user_without_email("José", "+5514966666666", "39053344705");
    user.confirm(Utc::now(), Some(Channel::WhatsApp));
    user
}

pub fn confirmed_user(name: &str, email: &str, phone: &str, document: &str) -> User {
    let mut user = unconfirmed_user(name, email, phone, document);
    user.confirm(Utc::now(), Some(Channel::Email));
    user.change_contact(&Contact::Phone(user.phone().clone()));
    user
}

pub fn ana() -> User {
    confirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725")
}

pub fn bruno() -> User {
    confirmed_user(
        "Bruno",
        "bruno@example.com",
        "+5514988888888",
        "11144477735",
    )
}

pub fn company_owned_by(user_id: Uuid) -> Company {
    Company::new(
        "Cerealista Boa Safra",
        Document::new("11222333000181").unwrap(),
        CompanyKind::GrainMerchant,
        user_id,
    )
    .unwrap()
}

pub fn owner_of(company: &Company, user_id: Uuid) -> Actor {
    Actor::user(None, user_id, company.id(), true, BTreeSet::new())
}

pub fn restricted_in(company: &Company, user_id: Uuid, granted: &[&str]) -> Actor {
    Actor::user(
        None,
        user_id,
        company.id(),
        false,
        granted.iter().map(|value| value.to_string()).collect(),
    )
}

pub fn user_caller(user_id: Uuid) -> Caller {
    Caller::new(Some(Uuid::now_v7()), CallerKind::User(user_id))
}

pub fn anonymous() -> Caller {
    Caller::new(Some(Uuid::now_v7()), CallerKind::Anonymous)
}

pub fn partner(company_id: Uuid, name: &str, document: &str) -> Partner {
    Partner::new(
        company_id,
        name,
        PartnerPhones::single(Phone::new("+5514966666666").unwrap()),
        Some(Document::new(document).unwrap()),
        None,
        vec![PartnerType::Producer],
        None,
        None,
    )
    .unwrap()
}

pub fn payment_account(
    partner: &Partner,
    details: PaymentDetails,
    primary: bool,
) -> PartnerPaymentAccount {
    PartnerPaymentAccount::new(
        partner.company_id(),
        partner.id(),
        details,
        None,
        None,
        primary,
    )
    .unwrap()
}

pub fn pix(key_type: PixKeyType, key: &str) -> PaymentDetails {
    PaymentDetails::Pix(PixKey::new(key_type, key).unwrap())
}

pub fn bank(number: &str) -> PaymentDetails {
    PaymentDetails::BankAccount(
        BankAccount::new("001", "1234-5", number, BankAccountKind::Checking).unwrap(),
    )
}

pub fn decode<E: Event>(envelope: &EventEnvelope) -> E {
    assert_eq!(envelope.event_type, E::TYPE);
    envelope.decode().unwrap()
}

pub fn no_documents() -> Arc<crate::application::repositories::fakes::partner_document_repository::FakePartnerDocumentRepository>{
    Arc::new(crate::application::repositories::fakes::partner_document_repository::FakePartnerDocumentRepository::default())
}

pub const LOGO_FILE: &[u8] = include_bytes!("../../../../shared_kernel/src/progressive.jpg");

/// Transparent, 8 × 4 pixels, with "segredo" in a text block and after the image's end.
pub const OTHER_LOGO_FILE: &[u8] = include_bytes!("logo.png");

pub fn no_files() -> Arc<InMemoryFileStorage> {
    Arc::new(InMemoryFileStorage::default())
}

pub fn no_logos() -> Arc<FakeCompanyLogoRepository> {
    Arc::new(FakeCompanyLogoRepository::default())
}

pub fn company_logo(company_id: Uuid, seed: u8) -> CompanyLogo {
    CompanyLogo {
        company_id,
        file_id: Uuid::now_v7(),
        format: PrintFormat::Png,
        width_px: 300,
        height_px: 100,
        size_bytes: 1_234,
        sha256: vec![seed; 32],
        updated_by: Uuid::now_v7(),
        updated_at: Utc::now(),
    }
}
