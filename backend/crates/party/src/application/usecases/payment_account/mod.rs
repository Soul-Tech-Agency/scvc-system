pub mod changes;
pub mod count_changes;
pub mod get;
pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, EventEnvelope, PartnerPaymentAccountChanged};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::conflict;
use crate::enterprise::entities::company::Company;
use crate::enterprise::entities::partner::Partner;
use crate::enterprise::entities::partner_payment_account::PartnerPaymentAccount;
use crate::enterprise::value_objects::payment_account::bank_account::{
    BankAccount, BankAccountKind,
};
use crate::enterprise::value_objects::payment_account::holder::AccountHolder;
use crate::enterprise::value_objects::payment_account::method::{PaymentDetails, PaymentMethod};
use crate::enterprise::value_objects::payment_account::pix_key::{PixKey, PixKeyType};

const ENTITY: &str = "partner_payment_account";

const READ_PERMISSION: &str = "partner_payment_account:read";

const PERSONAL_FIELDS: [&str; 7] = [
    "/pix_key",
    "/bank_code",
    "/branch",
    "/number",
    "/holder/name",
    "/holder/document",
    "/notes",
];

#[derive(Debug, Clone, Default)]
pub struct PixInput {
    pub key_type: Option<PixKeyType>,
    pub key: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct BankAccountInput {
    pub bank_code: Option<String>,
    pub branch: Option<String>,
    pub number: Option<String>,
    pub kind: Option<BankAccountKind>,
}

#[derive(Debug, Clone, Default)]
pub struct HolderInput {
    pub name: Option<String>,
    pub document: Option<String>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn not_primary() -> DomainError {
    invalid("primary", "Escolha outra conta como principal.")
}

fn already_registered() -> UseCaseError {
    conflict(
        "payment_account_exists",
        "Esta conta já está cadastrada para este parceiro.",
    )
}

fn pix_key(current: Option<&PixKey>, input: PixInput) -> Result<PixKey, DomainError> {
    let key_type = input
        .key_type
        .or(current.map(PixKey::key_type))
        .ok_or_else(|| invalid("pix_key_type", "Escolha o tipo da chave."))?;
    let key = input
        .key
        .as_deref()
        .or(current.map(PixKey::as_str))
        .unwrap_or_default();
    PixKey::new(key_type, key)
}

fn bank_account(
    current: Option<&BankAccount>,
    input: BankAccountInput,
) -> Result<BankAccount, DomainError> {
    let text = |value: Option<&str>, stored: fn(&BankAccount) -> &str| {
        value
            .or(current.map(stored))
            .unwrap_or_default()
            .to_string()
    };
    let bank_code = text(input.bank_code.as_deref(), BankAccount::bank_code);
    let branch = text(input.branch.as_deref(), BankAccount::branch);
    let number = text(input.number.as_deref(), BankAccount::number);
    let kind = input
        .kind
        .or(current.map(BankAccount::kind))
        .ok_or_else(|| invalid("account_kind", "Escolha o tipo de conta."))?;
    BankAccount::new(&bank_code, &branch, &number, kind)
}

fn details(
    method: PaymentMethod,
    pix: Option<PixInput>,
    bank: Option<BankAccountInput>,
) -> Result<PaymentDetails, DomainError> {
    if (pix.is_some() && method != PaymentMethod::Pix)
        || (bank.is_some() && method != PaymentMethod::BankAccount)
    {
        return Err(invalid(
            "method",
            "Envie só os dados da forma de pagamento escolhida.",
        ));
    }

    Ok(match method {
        PaymentMethod::Pix => PaymentDetails::Pix(pix_key(None, pix.unwrap_or_default())?),
        PaymentMethod::BankAccount => {
            PaymentDetails::BankAccount(bank_account(None, bank.unwrap_or_default())?)
        }
        PaymentMethod::Boleto => PaymentDetails::Boleto,
        PaymentMethod::Check => PaymentDetails::Check,
        PaymentMethod::Cash => PaymentDetails::Cash,
    })
}

fn holder(input: HolderInput) -> Result<AccountHolder, DomainError> {
    AccountHolder::new(
        input.name.as_deref().unwrap_or_default(),
        input.document.as_deref().unwrap_or_default(),
    )
}

fn account_json(account: &PartnerPaymentAccount) -> serde_json::Value {
    let pix = account.details().pix_key();
    let bank = account.details().bank_account();
    json!({
        "id": account.id(),
        "company_id": account.company_id(),
        "partner_id": account.partner_id(),
        "method": account.method().as_str(),
        "pix_key_type": pix.map(|key| key.key_type().as_str()),
        "pix_key": pix.map(PixKey::as_str),
        "bank_code": bank.map(BankAccount::bank_code),
        "branch": bank.map(BankAccount::branch),
        "number": bank.map(BankAccount::number),
        "account_kind": bank.map(|bank| bank.kind().as_str()),
        "holder": account.holder().map(|holder| json!({
            "name": holder.name(),
            "document": holder.document().as_str(),
        })),
        "notes": account.notes(),
        "primary": account.is_primary(),
        "created_at": account.created_at(),
        "deleted_at": account.deleted_at(),
    })
}

fn audit(
    actor: &Actor,
    action: &str,
    account: &PartnerPaymentAccount,
    before: Option<serde_json::Value>,
    after: Option<serde_json::Value>,
) -> ActionPerformed {
    let mut record = ActionPerformed::new(actor, action, ENTITY, account.id())
        .personal_fields(PERSONAL_FIELDS)
        .subject_ids([account.partner_id()])
        .read_permission(READ_PERMISSION);
    if let Some(before) = before {
        record = record.before(before);
    }
    if let Some(after) = after {
        record = record.after(after);
    }
    record
}

fn unmark_previous_primary(
    actor: &Actor,
    others: &[PartnerPaymentAccount],
    actions: &mut Vec<ActionPerformed>,
) -> Option<Uuid> {
    let mut previous = others.iter().find(|other| other.is_primary()).cloned()?;
    let before = account_json(&previous);
    previous.unmark_primary();
    actions.push(audit(
        actor,
        "party.partner_payment_account.update",
        &previous,
        Some(before),
        Some(account_json(&previous)),
    ));
    Some(previous.id())
}

fn changed(
    actor: &Actor,
    company: &Company,
    partner: &Partner,
    account: &PartnerPaymentAccount,
    change: &str,
) -> EventEnvelope {
    EventEnvelope::new(
        actor,
        &PartnerPaymentAccountChanged {
            company_id: company.id(),
            company_name: company.name().to_string(),
            partner_id: partner.id(),
            partner_name: partner.name().to_string(),
            account_id: account.id(),
            method: account.method().as_str().to_string(),
            change: change.to_string(),
            primary: account.is_primary(),
            changed_by: actor.user_id(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full_account() -> PartnerPaymentAccount {
        PartnerPaymentAccount::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            PaymentDetails::BankAccount(
                BankAccount::new("001", "1234-5", "12345-6", BankAccountKind::Savings).unwrap(),
            ),
            Some(AccountHolder::new("Maria da Silva", "11144477735").unwrap()),
            Some("conta da esposa"),
            true,
        )
        .unwrap()
    }

    fn pix_account() -> PartnerPaymentAccount {
        PartnerPaymentAccount::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            PaymentDetails::Pix(PixKey::new(PixKeyType::Document, "52998224725").unwrap()),
            None,
            None,
            false,
        )
        .unwrap()
    }

    fn leaves(value: &serde_json::Value, path: String, found: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, child) in map {
                    leaves(child, format!("{path}/{key}"), found);
                }
            }
            _ => found.push(path),
        }
    }

    #[test]
    fn every_audit_record_shows_its_personal_values_only_to_who_reads_payment_accounts() {
        let actor = Actor::user(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            true,
            std::collections::BTreeSet::new(),
        );
        let account = full_account();

        for action in [
            "party.partner_payment_account.register",
            "party.partner_payment_account.update",
            "party.partner_payment_account.remove",
        ] {
            let record = audit(&actor, action, &account, None, Some(account_json(&account)));

            assert_eq!(
                record.read_permission.as_deref(),
                Some("partner_payment_account:read"),
                "{action}"
            );
        }
        let mut actions = Vec::new();
        unmark_previous_primary(&actor, &[account], &mut actions);
        assert_eq!(
            actions[0].read_permission.as_deref(),
            Some("partner_payment_account:read")
        );
    }

    #[test]
    fn the_personal_fields_are_the_key_the_bank_account_the_holder_and_the_notes() {
        assert_eq!(
            PERSONAL_FIELDS,
            [
                "/pix_key",
                "/bank_code",
                "/branch",
                "/number",
                "/holder/name",
                "/holder/document",
                "/notes",
            ]
        );
    }

    #[test]
    fn every_personal_field_points_to_a_value_of_a_full_account() {
        let json = account_json(&full_account());

        for pointer in PERSONAL_FIELDS
            .iter()
            .filter(|pointer| **pointer != "/pix_key")
        {
            assert!(
                json.pointer(pointer).is_some_and(|value| value.is_string()),
                "{pointer}"
            );
        }
        assert_eq!(
            account_json(&pix_account())["pix_key"],
            serde_json::json!("52998224725")
        );
    }

    #[test]
    fn every_audited_value_is_personal_or_an_id_a_kind_a_flag_or_a_date() {
        let mut found = Vec::new();
        leaves(&account_json(&full_account()), String::new(), &mut found);

        let mut unmarked: Vec<String> = found
            .into_iter()
            .filter(|path| !PERSONAL_FIELDS.contains(&path.as_str()))
            .collect();
        unmarked.sort();

        assert_eq!(
            unmarked,
            [
                "/account_kind",
                "/company_id",
                "/created_at",
                "/deleted_at",
                "/id",
                "/method",
                "/partner_id",
                "/pix_key_type",
                "/primary",
            ]
        );
    }

    #[test]
    fn anonymizing_the_personal_fields_leaves_no_identifying_text() {
        let mut json = account_json(&full_account());

        for pointer in PERSONAL_FIELDS {
            if let Some(value) = json.pointer_mut(pointer) {
                *value = serde_json::json!("[anonymized]");
            }
        }

        let text = json.to_string();
        for identifying in [
            "1234-5",
            "12345-6",
            "Maria da Silva",
            "11144477735",
            "conta da esposa",
        ] {
            assert!(!text.contains(identifying), "{identifying}");
        }
        assert_eq!(json["account_kind"], "savings");
        assert_eq!(json["method"], "bank_account");
    }

    #[test]
    fn a_method_takes_no_object_of_another_method() {
        assert_eq!(
            details(PaymentMethod::Boleto, None, None).unwrap(),
            PaymentDetails::Boleto
        );
        assert!(matches!(
            details(PaymentMethod::Cash, Some(PixInput::default()), None),
            Err(DomainError::Invalid {
                field: "method",
                ..
            })
        ));
        assert!(matches!(
            details(PaymentMethod::Pix, None, Some(BankAccountInput::default())),
            Err(DomainError::Invalid {
                field: "method",
                ..
            })
        ));
    }

    #[test]
    fn a_pix_without_its_object_asks_for_the_key_type() {
        assert!(matches!(
            details(PaymentMethod::Pix, None, None),
            Err(DomainError::Invalid {
                field: "pix_key_type",
                ..
            })
        ));
    }

    #[test]
    fn a_patch_of_the_key_type_checks_the_stored_key_again() {
        let stored = PixKey::new(PixKeyType::Phone, "+5514999991111").unwrap();

        let changed = pix_key(
            Some(&stored),
            PixInput {
                key_type: Some(PixKeyType::Email),
                key: None,
            },
        );

        assert!(matches!(
            changed,
            Err(DomainError::Invalid {
                field: "pix_key",
                ..
            })
        ));
    }

    #[test]
    fn a_patch_of_one_bank_field_keeps_the_others() {
        let stored = BankAccount::new("001", "1234", "1-0", BankAccountKind::Checking).unwrap();

        let changed = bank_account(
            Some(&stored),
            BankAccountInput {
                number: Some("2-0".to_string()),
                ..BankAccountInput::default()
            },
        )
        .unwrap();

        assert_eq!(changed.bank_code(), "001");
        assert_eq!(changed.branch(), "1234");
        assert_eq!(changed.number(), "2-0");
        assert_eq!(changed.kind(), BankAccountKind::Checking);
    }
}
