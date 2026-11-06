use shared_kernel::DomainError;

use crate::enterprise::entities::charge_profile::ChargeProfile;
use crate::enterprise::value_objects::kinds::FgtsRounding;
use crate::enterprise::value_objects::money::overflow;
use crate::enterprise::value_objects::rate::{FAP_SCALE, RATE_SCALE};

pub const DIVERGENCE_TOLERANCE: i64 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChargeBase {
    pub inss_base: i64,
    pub fgts_base: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EstimatedCharges {
    pub fgts: i64,
    pub employer_inss: i64,
    pub rat: i64,
    pub third_parties: i64,
}

fn half_up(value: i128, divisor: i128) -> i128 {
    (value + divisor / 2) / divisor
}

fn to_cents(value: i128) -> Result<i64, DomainError> {
    i64::try_from(value).map_err(|_| overflow())
}

pub fn estimate(
    profile: &ChargeProfile,
    employees: &[ChargeBase],
) -> Result<EstimatedCharges, DomainError> {
    let rates = profile.rates();
    let fgts_rate = i128::from(rates.fgts_rate.value());
    let mut fgts: i128 = 0;
    let mut inss_base: i128 = 0;
    for employee in employees {
        let base = i128::from(employee.fgts_base.max(0));
        fgts += match rates.fgts_rounding {
            FgtsRounding::Truncate => base * fgts_rate / RATE_SCALE,
            FgtsRounding::HalfUp => half_up(base * fgts_rate, RATE_SCALE),
        };
        inss_base += i128::from(employee.inss_base.max(0));
    }
    let employer_inss = if rates.inss_substitution.is_some() {
        0
    } else {
        half_up(
            inss_base * i128::from(rates.employer_inss_rate.value()),
            RATE_SCALE,
        )
    };
    let rat = half_up(
        inss_base * i128::from(rates.rat_rate.value()) * i128::from(rates.fap_factor.value()),
        RATE_SCALE * FAP_SCALE,
    );
    let third_parties = half_up(
        inss_base * i128::from(rates.third_parties_total()),
        RATE_SCALE,
    );
    Ok(EstimatedCharges {
        fgts: to_cents(fgts)?,
        employer_inss: to_cents(employer_inss)?,
        rat: to_cents(rat)?,
        third_parties: to_cents(third_parties)?,
    })
}

pub fn diverges(estimated: i64, actual: i64) -> bool {
    (i128::from(estimated) - i128::from(actual)).abs() > i128::from(DIVERGENCE_TOLERANCE)
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::value_objects::CompanyKind;
    use uuid::Uuid;

    use super::*;
    use crate::enterprise::entities::charge_profile::{ChargeProfile, ChargeRates};
    use crate::enterprise::value_objects::competence::Competence;
    use crate::enterprise::value_objects::rate::{FapFactor, Rate};

    fn base(inss_base: i64, fgts_base: i64) -> ChargeBase {
        ChargeBase {
            inss_base,
            fgts_base,
        }
    }

    #[test]
    fn rounds_fgts_per_employee_by_the_profile_mode() {
        let mut rates = ChargeRates::farm_default();
        let truncate = ChargeProfile::new(
            Uuid::nil(),
            Competence::of(2026, 1).unwrap(),
            rates.clone(),
            Uuid::nil(),
            Utc::now(),
        )
        .unwrap();
        rates.fgts_rounding = FgtsRounding::HalfUp;
        let half_up = ChargeProfile::new(
            Uuid::nil(),
            Competence::of(2026, 1).unwrap(),
            rates,
            Uuid::nil(),
            Utc::now(),
        )
        .unwrap();
        let employees = [base(0, 350_837), base(0, 350_837)];

        assert_eq!(estimate(&truncate, &employees).unwrap().fgts, 56_132);
        assert_eq!(estimate(&half_up, &employees).unwrap().fgts, 56_134);
    }

    #[test]
    fn rat_is_multiplied_by_the_fap_and_rounded_once() {
        let mut rates = ChargeRates::grain_merchant_default();
        rates.rat_rate = Rate::new("rat_rate", 300).unwrap();
        rates.fap_factor = FapFactor::new(12_345).unwrap();
        let profile = ChargeProfile::new(
            Uuid::nil(),
            Competence::of(2026, 1).unwrap(),
            rates,
            Uuid::nil(),
            Utc::now(),
        )
        .unwrap();

        let charges = estimate(&profile, &[base(1_358_970, 0)]).unwrap();

        assert_eq!(charges.rat, 50_329);
    }

    #[test]
    fn substitution_zeroes_the_employer_inss() {
        let farm = ChargeProfile::seed(Uuid::nil(), CompanyKind::Farm, Utc::now());

        let charges = estimate(&farm, &[base(1_000_000, 1_000_000)]).unwrap();

        assert_eq!(charges.employer_inss, 0);
        assert_eq!(charges.rat, 0);
        assert_eq!(charges.third_parties, 27_000);
        assert_eq!(charges.fgts, 80_000);
    }

    #[test]
    fn divergence_is_strictly_more_than_one_real() {
        assert!(!diverges(36_692, 36_691));
        assert!(!diverges(10_000, 10_100));
        assert!(diverges(10_000, 10_101));
        assert!(diverges(108_714, 110_000));
        assert!(!diverges(i64::MAX, i64::MAX));
    }
}
