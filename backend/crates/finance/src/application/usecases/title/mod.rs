pub(crate) mod get;
pub(crate) mod list;
pub(crate) mod purge;
pub(crate) mod register;
pub(crate) mod remove;
pub(crate) mod summary;
pub(crate) mod update;

use chrono::NaiveDate;

pub(crate) struct InstallmentFields {
    pub(crate) due_on: NaiveDate,
    pub(crate) amount: i64,
}

pub(crate) fn plan(installments: Vec<InstallmentFields>) -> Vec<(NaiveDate, i64)> {
    installments
        .into_iter()
        .map(|i| (i.due_on, i.amount))
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use chrono::Utc;
    use uuid::Uuid;

    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::system_category;
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::entities::{Title, TitleDraft};
    use crate::enterprise::value_objects::{SystemCategory, TitleKind, TitleOrigin};

    pub(crate) async fn stored_title(
        fake: &FakeFinance,
        company_id: Uuid,
        origin: TitleOrigin,
        installments: &[(&str, i64)],
    ) -> Title {
        let category_id = system_category(
            fake,
            &shared_kernel::Actor::system(None, company_id),
            SystemCategory::Freight,
        )
        .await
        .unwrap();
        let title = Title::new(
            company_id,
            TitleDraft {
                kind: TitleKind::Payable,
                partner_id: Uuid::now_v7(),
                description: "Frete".into(),
                category_id,
                origin,
                installments: installments.iter().map(|(d, a)| (date(d), *a)).collect(),
            },
            Utc::now(),
        )
        .unwrap();
        fake.add_title(title.clone());
        title
    }
}
