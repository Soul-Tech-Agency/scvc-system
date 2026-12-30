use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::payment_account::holder::AccountHolder;
use crate::enterprise::value_objects::payment_account::method::{PaymentDetails, PaymentMethod};
use crate::enterprise::value_objects::payment_account::{notes, stored_notes};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerPaymentAccount {
    id: Uuid,
    company_id: Uuid,
    partner_id: Uuid,
    details: PaymentDetails,
    holder: Option<AccountHolder>,
    notes: Option<String>,
    primary: bool,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct PartnerPaymentAccountRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub partner_id: Uuid,
    pub details: PaymentDetails,
    pub holder: Option<AccountHolder>,
    pub notes: Option<String>,
    pub primary: bool,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

pub fn method_is_fixed() -> DomainError {
    DomainError::Invalid {
        field: "method",
        message: "A forma de pagamento não muda. Cadastre outra conta.".to_string(),
    }
}

impl PartnerPaymentAccount {
    pub fn new(
        company_id: Uuid,
        partner_id: Uuid,
        details: PaymentDetails,
        holder: Option<AccountHolder>,
        notes_input: Option<&str>,
        primary: bool,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            partner_id,
            details,
            holder,
            notes: notes(notes_input)?,
            primary,
            created_at: shared_kernel::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: PartnerPaymentAccountRecord) -> Result<Self, DomainError> {
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            partner_id: record.partner_id,
            details: record.details,
            holder: record.holder,
            notes: stored_notes(record.notes.as_deref())?,
            primary: record.primary,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn partner_id(&self) -> Uuid {
        self.partner_id
    }

    pub fn method(&self) -> PaymentMethod {
        self.details.method()
    }

    pub fn details(&self) -> &PaymentDetails {
        &self.details
    }

    pub fn holder(&self) -> Option<&AccountHolder> {
        self.holder.as_ref()
    }

    pub fn notes(&self) -> Option<&str> {
        self.notes.as_deref()
    }

    pub fn is_primary(&self) -> bool {
        self.primary
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub fn change_details(&mut self, details: PaymentDetails) -> Result<(), DomainError> {
        if details.method() != self.method() {
            return Err(method_is_fixed());
        }
        self.details = details;
        Ok(())
    }

    pub fn change_holder(&mut self, holder: Option<AccountHolder>) {
        self.holder = holder;
    }

    pub fn change_notes(&mut self, input: Option<&str>) -> Result<(), DomainError> {
        self.notes = notes(input)?;
        Ok(())
    }

    pub fn make_primary(&mut self) {
        self.primary = true;
    }

    pub fn unmark_primary(&mut self) {
        self.primary = false;
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(shared_kernel::now());
        }
    }

    pub fn same_destination(&self, other: &PartnerPaymentAccount) -> bool {
        self.partner_id == other.partner_id && self.details.same_destination(&other.details)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::payment_account::bank_account::{
        BankAccount, BankAccountKind,
    };
    use crate::enterprise::value_objects::payment_account::pix_key::{PixKey, PixKeyType};

    fn pix(key: &str) -> PaymentDetails {
        PaymentDetails::Pix(PixKey::new(PixKeyType::Document, key).unwrap())
    }

    fn account(partner_id: Uuid, details: PaymentDetails) -> PartnerPaymentAccount {
        PartnerPaymentAccount::new(Uuid::now_v7(), partner_id, details, None, None, false).unwrap()
    }

    #[test]
    fn a_new_account_keeps_its_partner_and_is_not_removed() {
        let company_id = Uuid::now_v7();
        let partner_id = Uuid::now_v7();
        let account = PartnerPaymentAccount::new(
            company_id,
            partner_id,
            pix("529.982.247-25"),
            Some(AccountHolder::new("Maria", "11144477735").unwrap()),
            Some(" o boleto chega por e-mail "),
            true,
        )
        .unwrap();

        assert_eq!(account.company_id(), company_id);
        assert_eq!(account.partner_id(), partner_id);
        assert_eq!(account.method(), PaymentMethod::Pix);
        assert_eq!(account.notes(), Some("o boleto chega por e-mail"));
        assert_eq!(account.holder().unwrap().name(), "Maria");
        assert!(account.is_primary());
        assert_eq!(account.deleted_at(), None);
    }

    #[test]
    fn refuses_invalid_notes() {
        assert!(matches!(
            PartnerPaymentAccount::new(
                Uuid::now_v7(),
                Uuid::now_v7(),
                PaymentDetails::Cash,
                None,
                Some("a\u{0}b"),
                false,
            ),
            Err(DomainError::Invalid { field: "notes", .. })
        ));
    }

    #[test]
    fn the_method_never_changes() {
        let mut account = account(Uuid::now_v7(), pix("52998224725"));
        let bank = PaymentDetails::BankAccount(
            BankAccount::new("001", "1234", "1-0", BankAccountKind::Checking).unwrap(),
        );

        match account.change_details(bank) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "method");
                assert_eq!(
                    message,
                    "A forma de pagamento não muda. Cadastre outra conta."
                );
            }
            other => panic!("expected the method to be fixed, got {other:?}"),
        }
        assert_eq!(account.method(), PaymentMethod::Pix);
        assert!(account.change_details(pix("11144477735")).is_ok());
        assert_eq!(account.details().pix_key().unwrap().as_str(), "11144477735");
    }

    #[test]
    fn the_holder_and_the_notes_can_be_cleared() {
        let mut account = account(Uuid::now_v7(), PaymentDetails::Check);
        account.change_holder(Some(AccountHolder::new("Maria", "11144477735").unwrap()));
        account.change_notes(Some("nominal")).unwrap();

        account.change_holder(None);
        account.change_notes(None).unwrap();

        assert_eq!(account.holder(), None);
        assert_eq!(account.notes(), None);
    }

    #[test]
    fn the_primary_mark_is_set_and_unset() {
        let mut account = account(Uuid::now_v7(), PaymentDetails::Cash);

        account.make_primary();
        assert!(account.is_primary());
        account.unmark_primary();
        assert!(!account.is_primary());
    }

    #[test]
    fn remove_sets_deleted_at_once() {
        let mut account = account(Uuid::now_v7(), PaymentDetails::Boleto);

        account.remove();
        let removed_at = account.deleted_at();
        account.remove();

        assert!(removed_at.is_some());
        assert_eq!(account.deleted_at(), removed_at);
    }

    #[test]
    fn the_same_destination_is_only_within_the_same_partner() {
        let partner_id = Uuid::now_v7();
        let first = account(partner_id, pix("52998224725"));
        let twin = account(partner_id, pix("529.982.247-25"));
        let elsewhere = account(Uuid::now_v7(), pix("52998224725"));

        assert!(first.same_destination(&twin));
        assert!(!first.same_destination(&elsewhere));
    }

    #[test]
    fn restore_keeps_every_field() {
        let source = PartnerPaymentAccount::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            pix("52998224725"),
            Some(AccountHolder::new("Maria", "11144477735").unwrap()),
            Some("nota"),
            true,
        )
        .unwrap();

        let restored = PartnerPaymentAccount::restore(PartnerPaymentAccountRecord {
            id: source.id(),
            company_id: source.company_id(),
            partner_id: source.partner_id(),
            details: source.details().clone(),
            holder: source.holder().cloned(),
            notes: source.notes().map(str::to_string),
            primary: source.is_primary(),
            created_at: source.created_at(),
            deleted_at: None,
        })
        .unwrap();

        assert_eq!(restored, source);
    }

    #[test]
    fn restores_long_notes_it_would_not_write() {
        let source = account(Uuid::now_v7(), pix("52998224725"));
        let long = "é".repeat(10_000);

        let mut restored = PartnerPaymentAccount::restore(PartnerPaymentAccountRecord {
            id: source.id(),
            company_id: source.company_id(),
            partner_id: source.partner_id(),
            details: source.details().clone(),
            holder: source.holder().cloned(),
            notes: Some(long.clone()),
            primary: source.is_primary(),
            created_at: source.created_at(),
            deleted_at: None,
        })
        .unwrap();

        assert_eq!(restored.notes(), Some(long.as_str()));
        assert!(restored.change_notes(Some(&"a".repeat(201))).is_err());
    }
}
