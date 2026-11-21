use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::{positive, required_text};
use crate::enterprise::value_objects::money::sum;
use crate::enterprise::value_objects::rules::{
    settlement_exceeds_installment, title_generated, title_has_settlements, title_total_fixed,
};
use crate::enterprise::value_objects::{InstallmentStatus, TitleKind, TitleOrigin};

const MAX_INSTALLMENTS: usize = 360;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Installment {
    number: i16,
    due_on: NaiveDate,
    amount: i64,
    settled: i64,
}

impl Installment {
    pub(crate) fn restore(
        number: i16,
        due_on: NaiveDate,
        amount: i64,
        settled: i64,
    ) -> Result<Self, DomainError> {
        let amount = positive("amount", amount)?;
        if number < 1 || !(0..=amount).contains(&settled) {
            return Err(DomainError::invalid("installments", "Parcela inválida."));
        }
        Ok(Self {
            number,
            due_on,
            amount,
            settled,
        })
    }

    pub(crate) fn number(&self) -> i16 {
        self.number
    }

    pub(crate) fn due_on(&self) -> NaiveDate {
        self.due_on
    }

    pub(crate) fn amount(&self) -> i64 {
        self.amount
    }

    pub(crate) fn settled(&self) -> i64 {
        self.settled
    }

    pub(crate) fn remaining(&self) -> i64 {
        self.amount - self.settled
    }

    pub(crate) fn status(&self) -> InstallmentStatus {
        match self.settled {
            0 => InstallmentStatus::Open,
            settled if settled == self.amount => InstallmentStatus::Settled,
            _ => InstallmentStatus::Partial,
        }
    }

    pub(crate) fn overdue(&self, today: NaiveDate) -> bool {
        self.status() != InstallmentStatus::Settled && self.due_on < today
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TitleDraft {
    pub(crate) kind: TitleKind,
    pub(crate) partner_id: Uuid,
    pub(crate) description: String,
    pub(crate) category_id: Uuid,
    pub(crate) origin: TitleOrigin,
    pub(crate) installments: Vec<(NaiveDate, i64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Title {
    id: Uuid,
    company_id: Uuid,
    kind: TitleKind,
    partner_id: Uuid,
    description: String,
    category_id: Uuid,
    origin: TitleOrigin,
    installments: Vec<Installment>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

fn numbered(mut plan: Vec<(NaiveDate, i64)>) -> Result<Vec<Installment>, DomainError> {
    if plan.is_empty() {
        return Err(DomainError::invalid(
            "installments",
            "Informe ao menos uma parcela.",
        ));
    }
    if plan.len() > MAX_INSTALLMENTS {
        return Err(DomainError::invalid("installments", "Parcelas demais."));
    }
    plan.sort_by_key(|(due_on, _)| *due_on);
    let installments = plan
        .into_iter()
        .enumerate()
        .map(|(index, (due_on, amount))| Installment::restore(index as i16 + 1, due_on, amount, 0))
        .collect::<Result<Vec<_>, _>>()?;
    if sum(installments.iter().map(Installment::amount)).is_none() {
        return Err(DomainError::invalid("installments", "Valor grande demais."));
    }
    Ok(installments)
}

impl Title {
    pub(crate) fn new(
        company_id: Uuid,
        draft: TitleDraft,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let installments = numbered(draft.installments)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            kind: draft.kind,
            partner_id: draft.partner_id,
            description: required_text("description", &draft.description)?,
            category_id: draft.category_id,
            origin: draft.origin,
            installments,
            version: 0,
            created_at: now,
            deleted_at: None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        kind: TitleKind,
        partner_id: Uuid,
        description: &str,
        category_id: Uuid,
        origin: TitleOrigin,
        installments: Vec<Installment>,
        version: i64,
        created_at: DateTime<Utc>,
        deleted_at: Option<DateTime<Utc>>,
    ) -> Result<Self, DomainError> {
        if installments.is_empty() {
            return Err(DomainError::invalid("installments", "Título sem parcelas."));
        }
        Ok(Self {
            id,
            company_id,
            kind,
            partner_id,
            description: required_text("description", description)?,
            category_id,
            origin,
            installments,
            version,
            created_at,
            deleted_at,
        })
    }

    pub(crate) fn amount(&self) -> i64 {
        self.installments.iter().map(Installment::amount).sum()
    }

    #[cfg(test)]
    pub(crate) fn settled(&self) -> i64 {
        self.installments.iter().map(Installment::settled).sum()
    }

    pub(crate) fn has_settlements(&self) -> bool {
        self.installments.iter().any(|i| i.settled > 0)
    }

    pub(crate) fn is_generated(&self) -> bool {
        self.origin != TitleOrigin::Manual
    }

    pub(crate) fn next_due_on(&self) -> Option<NaiveDate> {
        self.installments
            .iter()
            .filter(|i| i.status() != InstallmentStatus::Settled)
            .map(Installment::due_on)
            .min()
    }

    #[cfg(test)]
    pub(crate) fn installment(&self, number: i16) -> Option<&Installment> {
        self.installments.iter().find(|i| i.number == number)
    }

    pub(crate) fn update_details(
        &mut self,
        description: Option<&str>,
        category_id: Option<Uuid>,
    ) -> Result<(), DomainError> {
        if let Some(description) = description {
            self.description = required_text("description", description)?;
        }
        if let Some(category_id) = category_id {
            self.category_id = category_id;
        }
        Ok(())
    }

    pub(crate) fn replace_installments(
        &mut self,
        plan: Vec<(NaiveDate, i64)>,
    ) -> Result<(), DomainError> {
        if self.has_settlements() {
            return Err(title_has_settlements());
        }
        let installments = numbered(plan)?;
        if self.is_generated()
            && installments.iter().map(Installment::amount).sum::<i64>() != self.amount()
        {
            return Err(title_total_fixed());
        }
        self.installments = installments;
        Ok(())
    }

    pub(crate) fn revalue(&mut self, plan: Vec<(NaiveDate, i64)>) -> Result<(), DomainError> {
        if self.has_settlements() {
            return Err(title_has_settlements());
        }
        self.installments = numbered(plan)?;
        Ok(())
    }

    pub(crate) fn settle(&mut self, number: i16, amount: i64) -> Result<(), DomainError> {
        let installment = self
            .installments
            .iter_mut()
            .find(|i| i.number == number)
            .ok_or_else(|| DomainError::invalid("installment_number", "Parcela inexistente."))?;
        if amount > installment.remaining() {
            return Err(settlement_exceeds_installment());
        }
        installment.settled += amount;
        Ok(())
    }

    pub(crate) fn unsettle(&mut self, number: i16, amount: i64) -> Result<(), DomainError> {
        let installment = self
            .installments
            .iter_mut()
            .find(|i| i.number == number)
            .filter(|i| i.settled >= amount)
            .ok_or_else(|| DomainError::invalid("installment_number", "Parcela inconsistente."))?;
        installment.settled -= amount;
        Ok(())
    }

    pub(crate) fn remove(&mut self, now: DateTime<Utc>) -> Result<(), DomainError> {
        if self.is_generated() {
            return Err(title_generated());
        }
        self.discard(now)
    }

    pub(crate) fn discard(&mut self, now: DateTime<Utc>) -> Result<(), DomainError> {
        if self.has_settlements() {
            return Err(title_has_settlements());
        }
        self.deleted_at = Some(now);
        Ok(())
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn kind(&self) -> TitleKind {
        self.kind
    }

    pub(crate) fn partner_id(&self) -> Uuid {
        self.partner_id
    }

    pub(crate) fn description(&self) -> &str {
        &self.description
    }

    pub(crate) fn category_id(&self) -> Uuid {
        self.category_id
    }

    pub(crate) fn origin(&self) -> TitleOrigin {
        self.origin
    }

    pub(crate) fn installments(&self) -> &[Installment] {
        &self.installments
    }

    pub(crate) fn version(&self) -> i64 {
        self.version
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub(crate) fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::enterprise::entities::tests::date;

    pub(crate) fn title(
        company_id: Uuid,
        kind: TitleKind,
        origin: TitleOrigin,
        installments: &[(&str, i64)],
    ) -> Title {
        Title::new(
            company_id,
            TitleDraft {
                kind,
                partner_id: Uuid::now_v7(),
                description: "Conta de luz".into(),
                category_id: Uuid::now_v7(),
                origin,
                installments: installments.iter().map(|(d, a)| (date(d), *a)).collect(),
            },
            Utc::now(),
        )
        .unwrap()
    }

    fn manual(installments: &[(&str, i64)]) -> Title {
        title(
            Uuid::now_v7(),
            TitleKind::Payable,
            TitleOrigin::Manual,
            installments,
        )
    }

    #[test]
    fn numbers_installments_in_due_date_order() {
        let title = manual(&[("2026-03-01", 200), ("2026-02-01", 100)]);
        let numbers: Vec<_> = title
            .installments()
            .iter()
            .map(|i| (i.number(), i.amount()))
            .collect();
        assert_eq!(numbers, vec![(1, 100), (2, 200)]);
        assert_eq!(title.amount(), 300);
        assert_eq!(title.next_due_on(), Some(date("2026-02-01")));
    }

    #[test]
    fn needs_installments_with_positive_amounts() {
        let draft = |installments| TitleDraft {
            kind: TitleKind::Payable,
            partner_id: Uuid::now_v7(),
            description: "X".into(),
            category_id: Uuid::now_v7(),
            origin: TitleOrigin::Manual,
            installments,
        };
        assert!(Title::new(Uuid::now_v7(), draft(vec![]), Utc::now()).is_err());
        assert!(
            Title::new(
                Uuid::now_v7(),
                draft(vec![(date("2026-01-01"), 0)]),
                Utc::now()
            )
            .is_err()
        );
    }

    #[test]
    fn settles_up_to_what_an_installment_owes() {
        let mut title = manual(&[("2026-02-01", 100), ("2026-03-01", 200)]);
        title.settle(1, 60).unwrap();
        assert_eq!(
            title.installment(1).map(Installment::status),
            Some(InstallmentStatus::Partial)
        );
        assert!(matches!(
            title.settle(1, 41),
            Err(DomainError::Rule {
                code: "settlement_exceeds_installment",
                ..
            })
        ));
        title.settle(1, 40).unwrap();
        assert_eq!(
            title.installment(1).map(Installment::status),
            Some(InstallmentStatus::Settled)
        );
        assert_eq!(title.next_due_on(), Some(date("2026-03-01")));
        title.settle(2, 200).unwrap();
        assert_eq!(title.next_due_on(), None);
        title.unsettle(2, 200).unwrap();
        assert_eq!(title.next_due_on(), Some(date("2026-03-01")));
        assert!(title.settle(3, 1).is_err());
    }

    #[test]
    fn an_installment_is_overdue_only_while_not_settled() {
        let mut title = manual(&[("2026-02-01", 100)]);
        assert!(title.installments()[0].overdue(date("2026-02-02")));
        assert!(!title.installments()[0].overdue(date("2026-02-01")));
        title.settle(1, 100).unwrap();
        assert!(!title.installments()[0].overdue(date("2026-02-02")));
    }

    #[test]
    fn installments_change_only_without_settlements_and_a_generated_title_keeps_its_total() {
        let mut generated = title(
            Uuid::now_v7(),
            TitleKind::Receivable,
            TitleOrigin::Sale(Uuid::now_v7()),
            &[("2026-02-01", 300)],
        );
        assert!(matches!(
            generated.replace_installments(vec![(date("2026-02-01"), 100)]),
            Err(DomainError::Rule {
                code: "title_total_fixed",
                ..
            })
        ));
        generated
            .replace_installments(vec![(date("2026-02-01"), 100), (date("2026-03-01"), 200)])
            .unwrap();
        generated.settle(1, 1).unwrap();
        assert!(matches!(
            generated.replace_installments(vec![(date("2026-02-01"), 300)]),
            Err(DomainError::Rule {
                code: "title_has_settlements",
                ..
            })
        ));
        assert!(matches!(
            generated.revalue(vec![(date("2026-02-01"), 300)]),
            Err(DomainError::Rule {
                code: "title_has_settlements",
                ..
            })
        ));
    }

    #[test]
    fn only_a_manual_title_without_settlements_is_removed() {
        let mut generated = title(
            Uuid::now_v7(),
            TitleKind::Receivable,
            TitleOrigin::Sale(Uuid::now_v7()),
            &[("2026-02-01", 300)],
        );
        assert!(matches!(
            generated.remove(Utc::now()),
            Err(DomainError::Rule {
                code: "title_generated",
                ..
            })
        ));
        assert!(generated.discard(Utc::now()).is_ok());
        let mut settled = manual(&[("2026-02-01", 100)]);
        settled.settle(1, 10).unwrap();
        assert!(matches!(
            settled.remove(Utc::now()),
            Err(DomainError::Rule {
                code: "title_has_settlements",
                ..
            })
        ));
        let mut open = manual(&[("2026-02-01", 100)]);
        assert!(open.remove(Utc::now()).is_ok());
        assert!(open.deleted_at().is_some());
    }
}
