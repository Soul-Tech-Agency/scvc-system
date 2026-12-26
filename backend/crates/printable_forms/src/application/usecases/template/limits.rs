use shared_kernel::{Actor, UseCaseError};

use super::{ISSUE, MANAGE, READ, require_any};
use crate::enterprise::value_objects::template_limits::TemplateLimits;

pub struct GetLimitsRequest;

#[derive(Debug)]
pub struct GetLimitsResponse {
    pub data: TemplateLimits,
    pub designed_format: bool,
}

pub struct GetLimitsUseCase {
    designed_format: bool,
}

impl GetLimitsUseCase {
    pub fn new(designed_format: bool) -> Self {
        Self { designed_format }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: GetLimitsRequest,
    ) -> Result<GetLimitsResponse, UseCaseError> {
        require_any(actor, &[MANAGE, ISSUE, READ])?;
        Ok(GetLimitsResponse {
            data: TemplateLimits::CURRENT,
            designed_format: self.designed_format,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::template::testing::*;

    #[tokio::test]
    async fn any_of_the_three_reads_the_current_limits() {
        for actor in [manager(), issuer(), reader(), assistant()] {
            for designed_format in [true, false] {
                let limits = GetLimitsUseCase::new(designed_format)
                    .handle(&actor, GetLimitsRequest)
                    .await
                    .unwrap();
                assert_eq!(limits.data, TemplateLimits::CURRENT);
                assert_eq!(limits.designed_format, designed_format);
            }
        }
        for refused in [actor(&[]), reading_assistant(), integration()] {
            let error = GetLimitsUseCase::new(true)
                .handle(&refused, GetLimitsRequest)
                .await
                .unwrap_err();
            assert_eq!(code(&error), "forbidden");
        }
    }
}
