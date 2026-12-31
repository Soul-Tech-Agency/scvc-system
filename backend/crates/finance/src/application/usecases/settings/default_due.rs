use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};

use crate::application::usecases::Repositories;

pub struct DefaultDueRequest {
    /// The day the term counts from: the operation's or, for a price agreed later, the price's.
    pub on: NaiveDate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefaultTerm {
    pub business_days: i32,
    pub due_on: NaiveDate,
}

/// `None` without a term: the bill is due on the operation's own day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefaultDue {
    pub sale: Option<DefaultTerm>,
    pub purchase: Option<DefaultTerm>,
}

pub struct DefaultDueResponse {
    pub data: DefaultDue,
}

pub struct DefaultDueUseCase {
    repositories: Repositories,
}

impl DefaultDueUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    /// When the bill of a sale or of a purchase without a contract is due, for whoever is about to
    /// register one (FIN-02). Any member reads it, as the terms themselves.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: DefaultDueRequest,
    ) -> Result<DefaultDueResponse, UseCaseError> {
        let settings = self.repositories.settings.get(actor.company_id()).await?;
        let term = |days: Option<i32>, due_on: NaiveDate| {
            days.filter(|days| *days > 0)
                .map(|business_days| DefaultTerm {
                    business_days,
                    due_on,
                })
        };
        Ok(DefaultDueResponse {
            data: DefaultDue {
                sale: term(
                    settings.buyer_payment_business_days(),
                    settings.sale_due(request.on, request.on),
                ),
                purchase: term(
                    settings.producer_payment_business_days(),
                    settings.purchase_due(request.on, request.on),
                ),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};

    async fn due(kit: &Kit, actor: &Actor, on: &str) -> DefaultDue {
        DefaultDueUseCase::new(kit.repositories.clone())
            .handle(actor, DefaultDueRequest { on: date(on) })
            .await
            .unwrap()
            .data
    }

    #[tokio::test]
    async fn any_member_sees_each_term_and_the_date_it_gives() {
        let kit = Kit::new();
        kit.payment_terms(Some(2), Some(5));

        for actor in [kit.owner(), kit.member(&[])] {
            assert_eq!(
                due(&kit, &actor, "2026-03-10").await,
                DefaultDue {
                    sale: Some(DefaultTerm {
                        business_days: 2,
                        due_on: date("2026-03-12"),
                    }),
                    purchase: Some(DefaultTerm {
                        business_days: 5,
                        due_on: date("2026-03-17"),
                    }),
                }
            );
        }
    }

    #[tokio::test]
    async fn no_term_and_a_term_of_zero_days_answer_none() {
        let kit = Kit::new();
        let none = DefaultDue {
            sale: None,
            purchase: None,
        };

        assert_eq!(due(&kit, &kit.owner(), "2026-03-10").await, none);
        kit.payment_terms(Some(0), Some(0));
        assert_eq!(due(&kit, &kit.owner(), "2026-03-10").await, none);
    }

    #[tokio::test]
    async fn another_company_never_sees_the_terms() {
        let kit = Kit::new();
        kit.payment_terms(Some(2), Some(5));
        let stranger = crate::application::usecases::fixtures::owner(uuid::Uuid::now_v7());

        let seen = due(&kit, &stranger, "2026-03-10").await;

        assert_eq!((seen.sale, seen.purchase), (None, None));
    }
}
