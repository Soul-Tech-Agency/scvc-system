use shared_kernel::{Actor, UseCaseError};

use super::{ISSUE, MANAGE, READ, require_any};
use crate::enterprise::value_objects::template_limits::TemplateLimits;

pub struct GetLimitsRequest;

#[derive(Debug)]
pub struct GetLimitsResponse {
    pub data: TemplateLimits,
}

#[derive(Default)]
pub struct GetLimitsUseCase;

impl GetLimitsUseCase {
    pub fn new() -> Self {
        Self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: GetLimitsRequest,
    ) -> Result<GetLimitsResponse, UseCaseError> {
        require_any(actor, &[MANAGE, ISSUE, READ])?;
        Ok(GetLimitsResponse {
            data: TemplateLimits::CURRENT,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::template::testing::*;

    #[tokio::test]
    async fn any_of_the_three_reads_the_current_limits() {
        for actor in [manager(), issuer(), reader()] {
            let limits = GetLimitsUseCase::new()
                .handle(&actor, GetLimitsRequest)
                .await
                .unwrap();
            assert_eq!(limits.data, TemplateLimits::CURRENT);
        }
        let error = GetLimitsUseCase::new()
            .handle(&actor(&[]), GetLimitsRequest)
            .await
            .unwrap_err();
        assert_eq!(code(&error), "forbidden");
    }
}
