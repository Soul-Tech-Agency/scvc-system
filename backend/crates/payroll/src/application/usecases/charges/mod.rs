use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::repositories::traits::charge_profile_repository::ChargeProfileRepository;
use crate::application::repositories::traits::guide_repository::GuideRepository;
use crate::application::repositories::traits::revenue_code_repository::RevenueCodeRepository;
use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::repositories::traits::run_repository::RunRepository;
use crate::application::usecases::figures::{
    GuideView, Ledger, LedgerSources, SocialSecurityGroup, charges_of_month,
};
use crate::application::usecases::{
    PAYROLL_GUIDE_MANAGE, PAYROLL_READ, PAYROLL_SUMMARY_READ, require_any,
};
use crate::enterprise::services::charges::diverges;
use crate::enterprise::services::cost::RoleConsistency;
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::FgtsRounding;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargeStatus {
    Ok,
    Divergent,
    NoGuide,
    NoBreakdown,
}

impl ChargeStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Divergent => "divergent",
            Self::NoGuide => "no_guide",
            Self::NoBreakdown => "no_breakdown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChargeGroup {
    pub estimated: i64,
    pub actual: Option<i64>,
    pub difference: Option<i64>,
    pub status: ChargeStatus,
    pub guide_basis: bool,
}

impl ChargeGroup {
    fn new(estimated: i64, actual: Option<i64>, no_breakdown: bool) -> Self {
        let status = match actual {
            None => ChargeStatus::NoGuide,
            Some(actual) if diverges(estimated, actual) => ChargeStatus::Divergent,
            Some(_) if no_breakdown => ChargeStatus::NoBreakdown,
            Some(_) => ChargeStatus::Ok,
        };
        Self {
            estimated,
            actual,
            difference: actual.map(|actual| actual - estimated),
            status,
            guide_basis: actual.is_some(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WithholdingCheck {
    pub run: i64,
    pub guide: Option<i64>,
    pub divergent: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmployeeFgts {
    pub employee_id: Uuid,
    pub partner_id: Uuid,
    pub reported: i64,
    pub estimated: i64,
}

pub struct GetChargesRequest {
    pub competence: NaiveDate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SocialSecurityCharges {
    pub group: ChargeGroup,
    pub employer_inss: i64,
    pub rat: i64,
    pub third_parties: i64,
    pub employee_inss: WithholdingCheck,
    pub irrf: WithholdingCheck,
}

impl SocialSecurityCharges {
    fn of(group: &SocialSecurityGroup) -> Self {
        Self {
            group: ChargeGroup::new(
                group.employer_estimate(),
                group.actual.employer_previdenciario,
                group.actual.no_breakdown,
            ),
            employer_inss: group.estimated.employer_inss,
            rat: group.estimated.rat,
            third_parties: group.estimated.third_parties,
            employee_inss: check(group.employee_inss, group.actual.employee_inss),
            irrf: check(group.irrf, group.actual.irrf),
        }
    }
}

pub struct GetChargesResponse {
    pub competence: Competence,
    pub profile_missing: bool,
    pub profile_valid_from: Option<NaiveDate>,
    pub fgts: ChargeGroup,
    pub social_security: SocialSecurityCharges,
    pub social_security_thirteenth: Option<SocialSecurityCharges>,
    pub guides: Vec<(GuideView, Vec<RoleConsistency>)>,
    pub fgts_by_employee: Option<Vec<EmployeeFgts>>,
}

pub struct ChargeSources {
    pub runs: Arc<dyn RunRepository>,
    pub rubrics: Arc<dyn RubricRepository>,
    pub profiles: Arc<dyn ChargeProfileRepository>,
    pub guides: Arc<dyn GuideRepository>,
    pub codes: Arc<dyn RevenueCodeRepository>,
    pub finance: Arc<dyn FinanceDirectory>,
}

impl ChargeSources {
    pub fn ledger(&self) -> LedgerSources<'_> {
        LedgerSources {
            runs: self.runs.as_ref(),
            rubrics: self.rubrics.as_ref(),
            profiles: self.profiles.as_ref(),
        }
    }
}

pub struct GetChargesUseCase {
    sources: ChargeSources,
}

fn check(run: i64, guide: Option<i64>) -> WithholdingCheck {
    WithholdingCheck {
        run,
        guide,
        divergent: guide.is_some_and(|guide| diverges(run, guide)),
    }
}

impl GetChargesUseCase {
    pub fn new(sources: ChargeSources) -> Self {
        Self { sources }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetChargesRequest,
    ) -> Result<GetChargesResponse, UseCaseError> {
        require_any(
            actor,
            &[PAYROLL_SUMMARY_READ, PAYROLL_READ, PAYROLL_GUIDE_MANAGE],
        )?;
        let company_id = actor.company_id();
        let competence = Competence::new("competence", request.competence)?;
        let ledger =
            Ledger::load(&self.sources.ledger(), company_id, competence, competence).await?;
        let month = charges_of_month(
            company_id,
            competence,
            &ledger,
            self.sources.guides.as_ref(),
            self.sources.codes.as_ref(),
            self.sources.finance.as_ref(),
        )
        .await?;
        let fgts_by_employee = actor.has(PAYROLL_READ).then(|| {
            let profile = ledger.profile(competence);
            ledger
                .month(competence)
                .into_iter()
                .map(|(employee_id, figures)| EmployeeFgts {
                    employee_id,
                    partner_id: figures.partner_id,
                    reported: figures.fgts_amount,
                    estimated: profile.map_or(0, |profile| {
                        let base = i128::from(figures.fgts_base)
                            * i128::from(profile.rates().fgts_rate.value());
                        let value = match profile.rates().fgts_rounding {
                            FgtsRounding::Truncate => base / 10_000,
                            FgtsRounding::HalfUp => (base + 5_000) / 10_000,
                        };
                        i64::try_from(value).unwrap_or(0)
                    }),
                })
                .collect()
        });
        Ok(GetChargesResponse {
            competence,
            profile_missing: !month.profile_found,
            profile_valid_from: ledger
                .profile(competence)
                .map(|profile| profile.valid_from().first_day()),
            fgts: ChargeGroup::new(month.fgts_estimated, month.fgts_actual, false),
            social_security: SocialSecurityCharges::of(&month.monthly),
            social_security_thirteenth: month.thirteenth.as_ref().map(SocialSecurityCharges::of),
            guides: month
                .guides
                .into_iter()
                .map(|view| {
                    let consistency = view.facts.consistency();
                    (view, consistency)
                })
                .collect(),
            fgts_by_employee,
        })
    }
}
