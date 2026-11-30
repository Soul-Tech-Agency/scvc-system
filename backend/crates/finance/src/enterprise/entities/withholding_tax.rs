use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::due_day_adjustment::DueDayAdjustment;
use crate::enterprise::value_objects::text::NAME;
use crate::enterprise::value_objects::withholding_rate::WithholdingRate;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithholdingTax {
    id: Uuid,
    company_id: Uuid,
    name: String,
    rate: WithholdingRate,
    withheld_by_default: bool,
    active: bool,
    payee_id: Uuid,
    due_day: i16,
    due_day_adjustment: DueDayAdjustment,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct WithholdingTaxDraft<'a> {
    pub company_id: Uuid,
    pub name: &'a str,
    pub rate: WithholdingRate,
    pub withheld_by_default: bool,
    pub active: bool,
    pub payee_id: Uuid,
    pub due_day: i16,
    pub due_day_adjustment: DueDayAdjustment,
}

pub struct WithholdingTaxRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub rate: WithholdingRate,
    pub withheld_by_default: bool,
    pub active: bool,
    pub payee_id: Uuid,
    pub due_day: i16,
    pub due_day_adjustment: DueDayAdjustment,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

fn check_due_day(due_day: i16) -> Result<i16, DomainError> {
    if !(1..=31).contains(&due_day) {
        return Err(DomainError::Invalid {
            field: "due_day",
            message: "Informe um dia de vencimento de 1 a 31.".to_string(),
        });
    }
    Ok(due_day)
}

impl WithholdingTax {
    pub fn new(draft: WithholdingTaxDraft<'_>) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            name: NAME.required(draft.name)?,
            rate: draft.rate,
            withheld_by_default: draft.withheld_by_default,
            active: draft.active,
            payee_id: draft.payee_id,
            due_day: check_due_day(draft.due_day)?,
            due_day_adjustment: draft.due_day_adjustment,
            created_at: shared_kernel::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: WithholdingTaxRecord) -> Result<Self, DomainError> {
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            name: NAME.required(&record.name)?,
            rate: record.rate,
            withheld_by_default: record.withheld_by_default,
            active: record.active,
            payee_id: record.payee_id,
            due_day: check_due_day(record.due_day)?,
            due_day_adjustment: record.due_day_adjustment,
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

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn rate(&self) -> WithholdingRate {
        self.rate
    }

    pub fn withheld_by_default(&self) -> bool {
        self.withheld_by_default
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn payee_id(&self) -> Uuid {
        self.payee_id
    }

    pub fn due_day(&self) -> i16 {
        self.due_day
    }

    pub fn due_day_adjustment(&self) -> DueDayAdjustment {
        self.due_day_adjustment
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn withheld_for(&self, setting: Option<bool>) -> bool {
        self.active && !self.is_removed() && setting.unwrap_or(self.withheld_by_default)
    }

    pub fn check_withholdable(&self) -> Result<(), DomainError> {
        if self.active && !self.is_removed() {
            return Ok(());
        }
        Err(DomainError::Rule {
            code: "withholding_tax_inactive",
            message: format!(
                "O imposto {} está inativo e não é retido em novas compras.",
                self.name
            ),
        })
    }

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = NAME.required(name)?;
        Ok(())
    }

    pub fn set_rate(&mut self, rate: WithholdingRate) {
        self.rate = rate;
    }

    pub fn set_withheld_by_default(&mut self, withheld: bool) {
        self.withheld_by_default = withheld;
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    pub fn set_payee(&mut self, payee_id: Uuid) {
        self.payee_id = payee_id;
    }

    pub fn set_due_day(&mut self, due_day: i16) -> Result<(), DomainError> {
        self.due_day = check_due_day(due_day)?;
        Ok(())
    }

    pub fn set_due_day_adjustment(&mut self, adjustment: DueDayAdjustment) {
        self.due_day_adjustment = adjustment;
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(shared_kernel::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn funrural(due_day: i16) -> Result<WithholdingTax, DomainError> {
        WithholdingTax::new(WithholdingTaxDraft {
            company_id: Uuid::now_v7(),
            name: "  Funrural ",
            rate: WithholdingRate::new(163).unwrap(),
            withheld_by_default: true,
            active: true,
            payee_id: Uuid::now_v7(),
            due_day,
            due_day_adjustment: DueDayAdjustment::default(),
        })
    }

    #[test]
    fn a_tax_has_a_trimmed_name_and_a_due_day_from_1_to_31() {
        assert_eq!(funrural(20).unwrap().name(), "Funrural");
        assert!(funrural(1).is_ok() && funrural(31).is_ok());
        for due_day in [0, 32, -1] {
            assert!(matches!(
                funrural(due_day),
                Err(DomainError::Invalid {
                    field: "due_day",
                    ..
                })
            ));
        }
    }

    #[test]
    fn a_blank_too_long_or_control_character_name_is_invalid() {
        let draft = |name: &str| {
            WithholdingTax::new(WithholdingTaxDraft {
                company_id: Uuid::now_v7(),
                name,
                rate: WithholdingRate::new(163).unwrap(),
                withheld_by_default: true,
                active: true,
                payee_id: Uuid::now_v7(),
                due_day: 20,
                due_day_adjustment: DueDayAdjustment::default(),
            })
        };

        for name in ["", "   ", "Fun\u{0}rural", &"a".repeat(201)] {
            assert!(
                matches!(draft(name), Err(DomainError::Invalid { field: "name", .. })),
                "{name:?}"
            );
        }
        assert!(draft(&"a".repeat(200)).is_ok());
        let mut tax = funrural(20).unwrap();
        assert!(tax.rename(" ").is_err());
        assert_eq!(tax.name(), "Funrural");
        tax.rename(" Senar ").unwrap();
        assert_eq!(tax.name(), "Senar");
    }

    #[test]
    fn a_new_tax_is_not_removed_and_removing_it_twice_keeps_the_first_moment() {
        let mut tax = funrural(20).unwrap();
        assert!(!tax.is_removed() && tax.deleted_at().is_none());

        tax.remove();
        let first = tax.deleted_at();
        tax.remove();

        assert!(tax.is_removed());
        assert_eq!(tax.deleted_at(), first);
    }

    #[test]
    fn the_due_day_of_an_update_is_checked_like_the_one_of_a_new_tax() {
        let mut tax = funrural(20).unwrap();

        assert!(matches!(
            tax.set_due_day(32),
            Err(DomainError::Invalid {
                field: "due_day",
                ..
            })
        ));
        assert_eq!(tax.due_day(), 20);
        tax.set_due_day(31).unwrap();
        assert_eq!(tax.due_day(), 31);
    }

    #[test]
    fn the_producer_setting_overrides_the_default_and_an_inactive_tax_is_never_withheld() {
        let mut tax = funrural(20).unwrap();

        assert!(tax.withheld_for(None));
        assert!(!tax.withheld_for(Some(false)));
        tax.set_withheld_by_default(false);
        assert!(!tax.withheld_for(None));
        assert!(tax.withheld_for(Some(true)));
        tax.set_active(false);
        assert!(!tax.withheld_for(Some(true)));
    }

    #[test]
    fn an_inactive_or_removed_tax_is_not_withholdable() {
        let mut inactive = funrural(20).unwrap();
        inactive.set_active(false);
        let mut removed = funrural(20).unwrap();
        removed.remove();

        for tax in [inactive, removed] {
            match tax.check_withholdable() {
                Err(DomainError::Rule { code, message }) => {
                    assert_eq!(code, "withholding_tax_inactive");
                    assert_eq!(
                        message,
                        "O imposto Funrural está inativo e não é retido em novas compras."
                    );
                }
                other => panic!("expected withholding_tax_inactive, got {other:?}"),
            }
        }
    }
}
