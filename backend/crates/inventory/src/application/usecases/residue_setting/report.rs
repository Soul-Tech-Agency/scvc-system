use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, UseCaseError};

use crate::application::repositories::traits::residue_setting_repository::{
    ResidueReport, ResidueSettingRepository,
};

/// A leap year, both ends counted, as in the other reports (ADR 0020 Decision 4).
const MAX_DAYS: i64 = 366;

pub struct ResidueReportRequest {
    pub from: NaiveDate,
    pub to: NaiveDate,
}

pub struct ResidueReportResponse {
    pub data: ResidueReport,
}

/// How much residue of the cleaning the company produced, sold and used in a period, and what is
/// left (EST-30).
pub struct ResidueReportUseCase {
    residue_setting_repository: Arc<dyn ResidueSettingRepository>,
}

impl ResidueReportUseCase {
    pub fn new(residue_setting_repository: Arc<dyn ResidueSettingRepository>) -> Self {
        Self {
            residue_setting_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ResidueReportRequest,
    ) -> Result<ResidueReportResponse, UseCaseError> {
        actor.require("movement:read")?;
        actor.require("stock_balance:read")?;
        check_period(request.from, request.to)?;

        Ok(ResidueReportResponse {
            data: self
                .residue_setting_repository
                .report(actor.company_id(), request.from, request.to)
                .await?,
        })
    }
}

fn check_period(from: NaiveDate, to: NaiveDate) -> Result<(), DomainError> {
    let message = if to < from {
        "A data final não pode ser antes da inicial."
    } else if (to - from).num_days() + 1 > MAX_DAYS {
        "Escolha um período de até um ano."
    } else {
        return Ok(());
    };
    Err(DomainError::Invalid {
        field: "to",
        message: message.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::residue_setting_repository::FakeResidueSettingRepository;
    use crate::application::repositories::traits::residue_setting_repository::ResidueFigures;
    use crate::application::usecases::fixtures::{date, member, owner};

    const READER: &[&str] = &["movement:read", "stock_balance:read"];

    fn request(from: &str, to: &str) -> ResidueReportRequest {
        ResidueReportRequest {
            from: date(from),
            to: date(to),
        }
    }

    fn usecase(repository: FakeResidueSettingRepository) -> ResidueReportUseCase {
        ResidueReportUseCase::new(Arc::new(repository))
    }

    fn report() -> ResidueReport {
        ResidueReport {
            ever_produced: true,
            products: vec![ResidueFigures {
                product_id: Uuid::now_v7(),
                product_name: "Quirera".to_string(),
                removed: false,
                opening: 0,
                produced: 6_000_000,
                bought: 0,
                sold: 3_600_000,
                donated: 0,
                without_buyer: 0,
                used: 600_000,
                corrections: 0,
                other: 0,
            }],
        }
    }

    #[tokio::test]
    async fn answers_the_companys_report_of_the_period() {
        let company_id = Uuid::now_v7();
        let march = (date("2026-03-01"), date("2026-03-31"));
        let usecase = usecase(
            FakeResidueSettingRepository::default()
                .with_report(Uuid::now_v7(), march, ResidueReport::default())
                .with_report(company_id, march, report()),
        );

        let data = usecase
            .handle(
                &member(company_id, READER),
                request("2026-03-01", "2026-03-31"),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(data.products[0].closing(), 1_800_000);
        assert!(data.ever_produced);
    }

    #[tokio::test]
    async fn needs_to_read_the_movements_and_the_balances() {
        for (granted, missing) in [
            (&["stock_balance:read"][..], "movement:read"),
            (&["movement:read", "product:read"][..], "stock_balance:read"),
        ] {
            let refused = usecase(FakeResidueSettingRepository::default())
                .handle(
                    &member(Uuid::now_v7(), granted),
                    request("2026-03-01", "2026-03-31"),
                )
                .await;

            assert!(
                matches!(refused, Err(UseCaseError::Forbidden(code)) if code == missing),
                "{missing}"
            );
        }
    }

    #[tokio::test]
    async fn refuses_a_period_that_ends_before_it_starts_or_passes_a_year() {
        let usecase = usecase(FakeResidueSettingRepository::default());
        let owner = owner(Uuid::now_v7());

        for (from, to, expected) in [
            (
                "2026-03-02",
                "2026-03-01",
                "A data final não pode ser antes da inicial.",
            ),
            (
                "2026-01-01",
                "2027-01-02",
                "Escolha um período de até um ano.",
            ),
        ] {
            let Err(UseCaseError::Domain(DomainError::Invalid { field, message })) =
                usecase.handle(&owner, request(from, to)).await
            else {
                panic!("expected the refusal of {from} to {to}");
            };
            assert_eq!((field, message.as_str()), ("to", expected));
        }
        for to in ["2026-01-01", "2027-01-01"] {
            assert!(
                usecase
                    .handle(&owner, request("2026-01-01", to))
                    .await
                    .is_ok(),
                "{to}"
            );
        }
    }
}
