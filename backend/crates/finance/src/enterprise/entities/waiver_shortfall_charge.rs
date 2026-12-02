use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::capped_money;
use uuid::Uuid;

use crate::enterprise::value_objects::money::value_of;
use crate::enterprise::value_objects::waiver_shortfall::{
    LevelingCause, ShortfallChargeStatus, ShortfallOrigin,
};

#[cfg_attr(not(test), allow(dead_code))]
pub const MAX_REASON: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaiverContract {
    pub company_id: Uuid,
    pub service_contract_id: Uuid,
    pub partner_id: Uuid,
    pub product_id: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelingSubject {
    pub cause: LevelingCause,
    pub ticket_id: Option<Uuid>,
    pub withdrawal_id: Option<Uuid>,
    pub movement_id: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaiverChange {
    Fell {
        origin: ShortfallOrigin,
        ticket_id: Uuid,
    },
    Rose(LevelingSubject),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortfallReduction {
    pub id: Uuid,
    pub company_id: Uuid,
    pub charge_id: Uuid,
    pub quantity_before: i64,
    pub quantity_after: i64,
    pub cause: LevelingCause,
    pub ticket_id: Option<Uuid>,
    pub withdrawal_id: Option<Uuid>,
    pub movement_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub created_by: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaiverShortfallCharge {
    id: Uuid,
    contract: WaiverContract,
    quantity: i64,
    original_quantity: i64,
    origin: ShortfallOrigin,
    ticket_id: Uuid,
    fee_per_sack: Option<i64>,
    status: ShortfallChargeStatus,
    due_on: Option<NaiveDate>,
    decided_by: Option<Uuid>,
    decided_at: Option<DateTime<Utc>>,
    reason: Option<String>,
    title_id: Option<Uuid>,
    cancel: Option<LevelingSubject>,
    created_by: Option<Uuid>,
    version: i64,
    stored_version: i64,
    created_at: DateTime<Utc>,
}

pub struct WaiverShortfallChargeRecord {
    pub id: Uuid,
    pub contract: WaiverContract,
    pub quantity: i64,
    pub original_quantity: i64,
    pub origin: ShortfallOrigin,
    pub ticket_id: Uuid,
    pub fee_per_sack: Option<i64>,
    pub status: ShortfallChargeStatus,
    pub due_on: Option<NaiveDate>,
    pub decided_by: Option<Uuid>,
    pub decided_at: Option<DateTime<Utc>>,
    pub reason: Option<String>,
    pub title_id: Option<Uuid>,
    pub cancel: Option<LevelingSubject>,
    pub created_by: Option<Uuid>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leveling {
    pub created: Option<WaiverShortfallCharge>,
    pub canceled: Vec<WaiverShortfallCharge>,
    pub reduced: Vec<(WaiverShortfallCharge, ShortfallReduction)>,
}

impl Leveling {
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.created.is_none() && self.canceled.is_empty() && self.reduced.is_empty()
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn decided() -> DomainError {
    DomainError::Rule {
        code: "shortfall_charge_decided",
        message: "Esta cobrança já foi aprovada ou dispensada.".to_string(),
    }
}

#[cfg_attr(not(test), allow(dead_code))]
fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

pub fn uncovered(measured: i64, waived: i64) -> i64 {
    (waived - measured).max(0)
}

/// ADR 0034 D15.3: one function for the creation and the automatic cancel or reduction of a
/// contract's charges, from its measured and waived quantities after the change.
#[allow(clippy::too_many_arguments)]
pub fn level(
    contract: &WaiverContract,
    measured: i64,
    waived: i64,
    charges: &[WaiverShortfallCharge],
    change: &WaiverChange,
    fee_per_sack: Option<i64>,
    actor: Option<Uuid>,
    now: DateTime<Utc>,
) -> Leveling {
    let own: Vec<&WaiverShortfallCharge> = charges
        .iter()
        .filter(|charge| {
            charge.contract.company_id == contract.company_id
                && charge.contract.service_contract_id == contract.service_contract_id
        })
        .collect();
    let uncovered = uncovered(measured, waived);
    let covered: i64 = own
        .iter()
        .filter(|charge| charge.status != ShortfallChargeStatus::Canceled)
        .map(|charge| charge.quantity)
        .sum();
    let mut leveling = Leveling::default();
    match change {
        WaiverChange::Fell { origin, ticket_id } if uncovered > covered => {
            leveling.created = Some(WaiverShortfallCharge::new(
                *contract,
                uncovered - covered,
                *origin,
                *ticket_id,
                fee_per_sack.filter(|fee| *fee > 0),
                actor,
                now,
            ));
        }
        WaiverChange::Rose(subject) if covered > uncovered => {
            let mut pending: Vec<&WaiverShortfallCharge> = own
                .into_iter()
                .filter(|charge| charge.status == ShortfallChargeStatus::Pending)
                .collect();
            pending.sort_by(|left, right| {
                (right.created_at, right.id).cmp(&(left.created_at, left.id))
            });
            let mut excess = covered - uncovered;
            for charge in pending {
                if excess <= 0 {
                    break;
                }
                let mut changed = charge.clone();
                if charge.quantity <= excess {
                    excess -= charge.quantity;
                    changed.cancel(subject, actor, now);
                    leveling.canceled.push(changed);
                } else {
                    let reduction = changed.reduce(excess, subject, actor, now);
                    excess = 0;
                    leveling.reduced.push((changed, reduction));
                }
            }
        }
        _ => {}
    }
    leveling
}

impl WaiverShortfallCharge {
    pub fn new(
        contract: WaiverContract,
        quantity: i64,
        origin: ShortfallOrigin,
        ticket_id: Uuid,
        fee_per_sack: Option<i64>,
        created_by: Option<Uuid>,
        now: DateTime<Utc>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            contract,
            quantity,
            original_quantity: quantity,
            origin,
            ticket_id,
            fee_per_sack,
            status: ShortfallChargeStatus::Pending,
            due_on: None,
            decided_by: None,
            decided_at: None,
            reason: None,
            title_id: None,
            cancel: None,
            created_by,
            version: 1,
            stored_version: 1,
            created_at: now,
        }
    }

    pub fn restore(record: WaiverShortfallChargeRecord) -> Self {
        Self {
            id: record.id,
            contract: record.contract,
            quantity: record.quantity,
            original_quantity: record.original_quantity,
            origin: record.origin,
            ticket_id: record.ticket_id,
            fee_per_sack: record.fee_per_sack,
            status: record.status,
            due_on: record.due_on,
            decided_by: record.decided_by,
            decided_at: record.decided_at,
            reason: record.reason,
            title_id: record.title_id,
            cancel: record.cancel,
            created_by: record.created_by,
            version: record.version,
            stored_version: record.version,
            created_at: record.created_at,
        }
    }

    fn touch(&mut self) {
        self.version = self.stored_version + 1;
    }

    fn cancel(&mut self, subject: &LevelingSubject, actor: Option<Uuid>, now: DateTime<Utc>) {
        self.touch();
        self.status = ShortfallChargeStatus::Canceled;
        self.decided_by = actor;
        self.decided_at = Some(now);
        self.reason = Some(subject.cause.reason().to_string());
        self.cancel = Some(*subject);
    }

    fn reduce(
        &mut self,
        by: i64,
        subject: &LevelingSubject,
        actor: Option<Uuid>,
        now: DateTime<Utc>,
    ) -> ShortfallReduction {
        self.touch();
        let before = self.quantity;
        self.quantity -= by;
        ShortfallReduction {
            id: Uuid::now_v7(),
            company_id: self.contract.company_id,
            charge_id: self.id,
            quantity_before: before,
            quantity_after: self.quantity,
            cause: subject.cause,
            ticket_id: subject.ticket_id,
            withdrawal_id: subject.withdrawal_id,
            movement_id: subject.movement_id,
            created_at: now,
            created_by: actor,
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    fn check_pending(&self) -> Result<(), DomainError> {
        if self.status != ShortfallChargeStatus::Pending {
            return Err(decided());
        }
        Ok(())
    }

    /// Approves the charge at its current quantity; answers the value of its receivable.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn approve(
        &mut self,
        fee_per_sack: Option<i64>,
        due_on: NaiveDate,
        today: NaiveDate,
        actor: Option<Uuid>,
        now: DateTime<Utc>,
    ) -> Result<i64, DomainError> {
        self.check_pending()?;
        let fee = match (fee_per_sack, self.fee_per_sack) {
            (Some(fee), _) => {
                if fee <= 0 {
                    return Err(invalid(
                        "fee_per_sack",
                        "Informe uma taxa por saca maior que zero.",
                    ));
                }
                capped_money("fee_per_sack", fee)?
            }
            (None, Some(fee)) => fee,
            (None, None) => {
                return Err(invalid(
                    "fee_per_sack",
                    "Informe a taxa por saca: as configurações não têm taxa de secagem e limpeza.",
                ));
            }
        };
        if due_on < today {
            return Err(invalid(
                "due_on",
                "O vencimento não pode ser antes da data de hoje.",
            ));
        }
        let value = value_of(self.quantity, fee)?;
        self.touch();
        self.fee_per_sack = Some(fee);
        self.due_on = Some(due_on);
        self.status = ShortfallChargeStatus::Approved;
        self.decided_by = actor;
        self.decided_at = Some(now);
        Ok(value)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn set_title(&mut self, title_id: Uuid) {
        self.title_id = Some(title_id);
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn dismiss(
        &mut self,
        reason: &str,
        actor: Option<Uuid>,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        self.check_pending()?;
        let reason = reason.trim();
        if reason.is_empty() {
            return Err(invalid("reason", "Informe o motivo da dispensa."));
        }
        if reason.chars().any(char::is_control) {
            return Err(invalid("reason", "O motivo tem caracteres inválidos."));
        }
        if reason.chars().count() > MAX_REASON {
            return Err(invalid(
                "reason",
                "O motivo deve ter no máximo 500 caracteres.",
            ));
        }
        self.touch();
        self.status = ShortfallChargeStatus::Dismissed;
        self.reason = Some(reason.to_string());
        self.decided_by = actor;
        self.decided_at = Some(now);
        Ok(())
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.contract.company_id
    }

    pub fn service_contract_id(&self) -> Uuid {
        self.contract.service_contract_id
    }

    pub fn partner_id(&self) -> Uuid {
        self.contract.partner_id
    }

    pub fn product_id(&self) -> Uuid {
        self.contract.product_id
    }

    pub fn quantity(&self) -> i64 {
        self.quantity
    }

    pub fn original_quantity(&self) -> i64 {
        self.original_quantity
    }

    pub fn origin(&self) -> ShortfallOrigin {
        self.origin
    }

    pub fn ticket_id(&self) -> Uuid {
        self.ticket_id
    }

    pub fn fee_per_sack(&self) -> Option<i64> {
        self.fee_per_sack
    }

    pub fn status(&self) -> ShortfallChargeStatus {
        self.status
    }

    pub fn due_on(&self) -> Option<NaiveDate> {
        self.due_on
    }

    pub fn decided_by(&self) -> Option<Uuid> {
        self.decided_by
    }

    pub fn decided_at(&self) -> Option<DateTime<Utc>> {
        self.decided_at
    }

    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }

    pub fn title_id(&self) -> Option<Uuid> {
        self.title_id
    }

    pub fn cancel_subject(&self) -> Option<&LevelingSubject> {
        self.cancel.as_ref()
    }

    pub fn created_by(&self) -> Option<Uuid> {
        self.created_by
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn stored_version(&self) -> i64 {
        self.stored_version
    }

    #[cfg(test)]
    pub fn persisted(mut self) -> Self {
        self.stored_version = self.version;
        self
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    const SACK: i64 = 60_000;

    fn contract() -> WaiverContract {
        WaiverContract {
            company_id: Uuid::now_v7(),
            service_contract_id: Uuid::now_v7(),
            partner_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
        }
    }

    fn fell() -> WaiverChange {
        WaiverChange::Fell {
            origin: ShortfallOrigin::TicketUnlinked,
            ticket_id: Uuid::now_v7(),
        }
    }

    fn rose(cause: LevelingCause) -> WaiverChange {
        WaiverChange::Rose(LevelingSubject {
            cause,
            ticket_id: cause.is_ticket().then(Uuid::now_v7),
            withdrawal_id: (!cause.is_ticket()).then(Uuid::now_v7),
            movement_id: None,
        })
    }

    fn charge(contract: &WaiverContract, sacks: i64, minutes: i64) -> WaiverShortfallCharge {
        WaiverShortfallCharge::new(
            *contract,
            sacks * SACK,
            ShortfallOrigin::TicketUnlinked,
            Uuid::now_v7(),
            Some(200),
            None,
            Utc::now() + Duration::minutes(minutes),
        )
    }

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn an_unlink_below_the_waived_creates_one_pending_charge_for_the_difference() {
        let contract = contract();

        let leveling = level(
            &contract,
            80 * SACK,
            100 * SACK,
            &[],
            &fell(),
            Some(200),
            None,
            Utc::now(),
        );

        let created = leveling.created.unwrap();
        assert_eq!(created.quantity(), 20 * SACK);
        assert_eq!(created.original_quantity(), 20 * SACK);
        assert_eq!(created.status(), ShortfallChargeStatus::Pending);
        assert_eq!(created.fee_per_sack(), Some(200));
    }

    #[test]
    fn a_further_fall_charges_only_the_new_part() {
        let contract = contract();
        let first = charge(&contract, 20, 0);

        let leveling = level(
            &contract,
            50 * SACK,
            100 * SACK,
            &[first],
            &fell(),
            None,
            None,
            Utc::now(),
        );

        let created = leveling.created.unwrap();
        assert_eq!(created.quantity(), 30 * SACK);
        assert_eq!(created.fee_per_sack(), None);
    }

    #[test]
    fn a_settings_fee_of_zero_is_copied_as_no_fee() {
        let contract = contract();

        let leveling = level(&contract, 0, SACK, &[], &fell(), Some(0), None, Utc::now());

        assert_eq!(leveling.created.unwrap().fee_per_sack(), None);
    }

    #[test]
    fn dismissed_and_approved_sacks_are_never_charged_again() {
        let contract = contract();
        let mut dismissed = charge(&contract, 20, 0);
        dismissed
            .dismiss("Cliente antigo", None, Utc::now())
            .unwrap();
        let mut approved = charge(&contract, 10, 1);
        approved
            .approve(
                None,
                date("2026-12-02"),
                date("2026-12-02"),
                None,
                Utc::now(),
            )
            .unwrap();

        let leveling = level(
            &contract,
            70 * SACK,
            100 * SACK,
            &[dismissed, approved],
            &fell(),
            Some(200),
            None,
            Utc::now(),
        );

        assert!(leveling.is_empty());
    }

    #[test]
    fn a_rise_cancels_pending_charges_newest_first_and_reduces_the_last_one_reached() {
        let contract = contract();
        let oldest = charge(&contract, 10, 0);
        let middle = charge(&contract, 20, 1);
        let newest = charge(&contract, 30, 2);
        let actor = Uuid::now_v7();

        let leveling = level(
            &contract,
            75 * SACK,
            100 * SACK,
            &[oldest.clone(), middle.clone(), newest.clone()],
            &rose(LevelingCause::TicketLinked),
            None,
            Some(actor),
            Utc::now(),
        );

        assert_eq!(leveling.canceled.len(), 1);
        let canceled = &leveling.canceled[0];
        assert_eq!(canceled.id(), newest.id());
        assert_eq!(canceled.status(), ShortfallChargeStatus::Canceled);
        assert_eq!(canceled.decided_by(), Some(actor));
        assert_eq!(canceled.reason(), Some("Novo ticket vinculado ao contrato"));
        assert_eq!(
            canceled.cancel_subject().unwrap().cause,
            LevelingCause::TicketLinked
        );
        let (reduced, reduction) = &leveling.reduced[0];
        assert_eq!(reduced.id(), middle.id());
        assert_eq!(reduced.status(), ShortfallChargeStatus::Pending);
        assert_eq!(reduced.quantity(), 15 * SACK);
        assert_eq!(reduced.original_quantity(), 20 * SACK);
        assert_eq!(
            (reduction.quantity_before, reduction.quantity_after),
            (20 * SACK, 15 * SACK)
        );
        assert_eq!(reduction.cause, LevelingCause::TicketLinked);
        assert_eq!(reduction.created_by, Some(actor));
        assert!(leveling.created.is_none());
        assert_eq!(canceled.version(), newest.version() + 1);
        assert_eq!(reduced.version(), middle.version() + 1);
        assert_eq!(reduced.stored_version(), middle.version());
    }

    #[test]
    fn a_decision_bumps_the_version_once_from_the_stored_one() {
        let contract = contract();
        let mut approved = charge(&contract, 10, 0);
        let mut dismissed = charge(&contract, 10, 0);
        let today = date("2026-12-02");

        approved
            .approve(None, today, today, None, Utc::now())
            .unwrap();
        approved.set_title(Uuid::now_v7());
        dismissed.dismiss("Acordo", None, Utc::now()).unwrap();

        assert_eq!((approved.stored_version(), approved.version()), (1, 2));
        assert_eq!((dismissed.stored_version(), dismissed.version()), (1, 2));
    }

    #[test]
    fn a_rise_covering_two_charges_and_part_of_a_third_cancels_two_and_reduces_the_third() {
        let contract = contract();
        let charges = [
            charge(&contract, 10, 0),
            charge(&contract, 20, 1),
            charge(&contract, 30, 2),
        ];

        let leveling = level(
            &contract,
            95 * SACK,
            100 * SACK,
            &charges,
            &rose(LevelingCause::WithdrawalCanceled),
            None,
            None,
            Utc::now(),
        );

        assert_eq!(
            leveling
                .canceled
                .iter()
                .map(WaiverShortfallCharge::id)
                .collect::<Vec<_>>(),
            [charges[2].id(), charges[1].id()]
        );
        let (reduced, reduction) = &leveling.reduced[0];
        assert_eq!(reduced.id(), charges[0].id());
        assert_eq!(reduced.quantity(), 5 * SACK);
        assert!(reduction.withdrawal_id.is_some() && reduction.ticket_id.is_none());
    }

    #[test]
    fn approved_and_dismissed_charges_are_never_touched_by_a_rise() {
        let contract = contract();
        let mut approved = charge(&contract, 10, 0);
        approved
            .approve(
                None,
                date("2026-12-02"),
                date("2026-12-02"),
                None,
                Utc::now(),
            )
            .unwrap();
        let mut dismissed = charge(&contract, 10, 1);
        dismissed.dismiss("Acordo", None, Utc::now()).unwrap();

        let leveling = level(
            &contract,
            100 * SACK,
            100 * SACK,
            &[approved, dismissed],
            &rose(LevelingCause::TicketCorrectedUp),
            None,
            None,
            Utc::now(),
        );

        assert!(leveling.is_empty());
    }

    #[test]
    fn a_rise_that_leaves_the_contract_uncovered_still_keeps_what_is_needed() {
        let contract = contract();
        let pending = charge(&contract, 30, 0);

        let leveling = level(
            &contract,
            80 * SACK,
            100 * SACK,
            &[pending],
            &rose(LevelingCause::TicketCorrectedUp),
            None,
            None,
            Utc::now(),
        );

        assert!(leveling.canceled.is_empty());
        assert_eq!(leveling.reduced[0].0.quantity(), 20 * SACK);
    }

    #[test]
    fn another_contracts_charges_are_ignored() {
        let contract = contract();
        let other = charge(&self::contract(), 30, 0);

        let leveling = level(
            &contract,
            0,
            10 * SACK,
            &[other],
            &fell(),
            None,
            None,
            Utc::now(),
        );

        assert_eq!(leveling.created.unwrap().quantity(), 10 * SACK);
    }

    #[test]
    fn approval_uses_the_charge_fee_or_the_one_given_and_values_the_current_quantity() {
        let contract = contract();
        let mut with_fee = charge(&contract, 50, 0);
        assert_eq!(
            with_fee
                .approve(
                    None,
                    date("2026-12-10"),
                    date("2026-12-02"),
                    None,
                    Utc::now()
                )
                .unwrap(),
            10_000
        );
        assert_eq!(with_fee.due_on(), Some(date("2026-12-10")));
        let mut without = WaiverShortfallCharge::new(
            contract,
            SACK,
            ShortfallOrigin::TicketCorrected,
            Uuid::now_v7(),
            None,
            None,
            Utc::now(),
        );
        assert!(matches!(
            without.approve(
                None,
                date("2026-12-02"),
                date("2026-12-02"),
                None,
                Utc::now()
            ),
            Err(DomainError::Invalid {
                field: "fee_per_sack",
                ..
            })
        ));
        assert!(matches!(
            without.approve(
                Some(0),
                date("2026-12-02"),
                date("2026-12-02"),
                None,
                Utc::now()
            ),
            Err(DomainError::Invalid {
                field: "fee_per_sack",
                ..
            })
        ));
        assert!(matches!(
            without.approve(
                Some(300),
                date("2026-12-01"),
                date("2026-12-02"),
                None,
                Utc::now()
            ),
            Err(DomainError::Invalid {
                field: "due_on",
                ..
            })
        ));
        assert_eq!(
            without
                .approve(
                    Some(300),
                    date("2026-12-02"),
                    date("2026-12-02"),
                    None,
                    Utc::now()
                )
                .unwrap(),
            300
        );
    }

    #[test]
    fn a_decided_charge_is_decided_once() {
        let contract = contract();
        let mut charge = charge(&contract, 10, 0);
        charge.dismiss("Acordo", None, Utc::now()).unwrap();

        assert!(matches!(
            charge.dismiss("De novo", None, Utc::now()),
            Err(DomainError::Rule {
                code: "shortfall_charge_decided",
                ..
            })
        ));
        assert!(matches!(
            charge.approve(
                None,
                date("2026-12-02"),
                date("2026-12-02"),
                None,
                Utc::now()
            ),
            Err(DomainError::Rule {
                code: "shortfall_charge_decided",
                ..
            })
        ));
    }

    #[test]
    fn a_dismissal_needs_a_written_reason_up_to_500_characters() {
        let contract = contract();
        let mut charge = charge(&contract, 10, 0);

        for reason in ["   ", "linha\nquebrada", &"a".repeat(501)] {
            assert!(matches!(
                charge.dismiss(reason, None, Utc::now()),
                Err(DomainError::Invalid {
                    field: "reason",
                    ..
                })
            ));
        }
        charge
            .dismiss("  Cliente parceiro  ", None, Utc::now())
            .unwrap();
        assert_eq!(charge.reason(), Some("Cliente parceiro"));
    }
}
