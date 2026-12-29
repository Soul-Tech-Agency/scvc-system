use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::{Address, AddressFields, Document};
use shared_kernel::{Actor, RepositoryError, UseCaseError};

use super::{PERSONAL_FIELDS, company_document, profile_json};
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::repositories::traits::fiscal_profile_repository::{
    COUNTER_LOCKED_CONFLICT, CounterChanges, CounterLocks, FiscalProfileRepository,
    NUMBER_BELOW_HIGHEST_CONFLICT, VOIDING_PENDING_CONFLICT,
};
use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
use crate::application::usecases::{invalid, rule};
use crate::enterprise::entities::fiscal_profile::{
    FiscalProfile, ProfileData, next_after_last, typed_series,
};
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::payment_means::PaymentMeans;
use crate::enterprise::value_objects::tax_regime::TaxRegime;

#[derive(Default)]
pub struct UpdateProfileRequest {
    pub legal_name: Option<String>,
    pub trade_name: Option<Option<String>>,
    pub state_registration: Option<String>,
    pub tax_regime: Option<String>,
    pub address: Option<AddressFields>,
    pub series: Option<i32>,
    pub last_homologation_number: Option<i64>,
    pub last_production_number: Option<i64>,
    pub payment_means: Option<String>,
}

struct Numbering {
    series: Option<i32>,
    next_number: Option<i64>,
    next_production_number: Option<i64>,
}

fn typed_numbering(request: &UpdateProfileRequest) -> Result<Numbering, UseCaseError> {
    Ok(Numbering {
        series: request.series.map(typed_series).transpose()?,
        next_number: request
            .last_homologation_number
            .map(|last| next_after_last("last_homologation_number", last))
            .transpose()?,
        next_production_number: request
            .last_production_number
            .map(|last| next_after_last("last_production_number", last))
            .transpose()?,
    })
}

pub struct UpdateProfileResponse {
    pub data: FiscalProfile,
    pub document: Document,
    pub locks: CounterLocks,
}

pub struct UpdateProfileUseCase {
    profile_repository: Arc<dyn FiscalProfileRepository>,
    invoice_repository: Arc<dyn InvoiceRepository>,
    companies: Arc<dyn CompanyDirectory>,
}

fn counter_locked() -> UseCaseError {
    rule(
        "next_number_locked",
        "O próximo número é controlado pelo sistema depois da primeira nota emitida.",
    )
}

fn voiding_pending() -> UseCaseError {
    rule(
        "voiding_pending",
        "Há uma inutilização de números esperando a resposta da SEFAZ. O estado do endereço só pode mudar depois dela.",
    )
}

fn grouped(number: i64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push('.');
        }
        text.push(digit);
    }
    text
}

fn field_and_name(environment: NfeEnvironment) -> (&'static str, &'static str) {
    match environment {
        NfeEnvironment::Homologation => ("last_homologation_number", "homologação"),
        NfeEnvironment::Production => ("last_production_number", "produção"),
    }
}

fn number_below_highest(environment: NfeEnvironment, highest: i64) -> UseCaseError {
    let (field, name) = field_and_name(environment);
    invalid(
        field,
        &format!(
            "Este sistema já tem a nota nº {} nesta série em {name}. Informe um número igual ou maior.",
            grouped(highest)
        ),
    )
}

fn number_voided(environment: NfeEnvironment, next: i64, last_voided: i64) -> UseCaseError {
    let (field, name) = field_and_name(environment);
    invalid(
        field,
        &format!(
            "O número {} desta série já foi inutilizado ou está sendo inutilizado em {name}. O último número usado precisa ser {} ou maior.",
            grouped(next),
            grouped(last_voided)
        ),
    )
}

fn kept(series_changed: bool, counter: Option<i64>) -> Option<i64> {
    counter.filter(|_| !series_changed)
}

fn required<T>(value: Option<T>, field: &'static str, message: &str) -> Result<T, UseCaseError> {
    value.ok_or_else(|| invalid(field, message))
}

fn typed_payment_means(means: Option<String>) -> Result<Option<PaymentMeans>, UseCaseError> {
    Ok(means.map(|means| means.parse()).transpose()?)
}

fn first_data(
    request: UpdateProfileRequest,
    numbering: Numbering,
) -> Result<ProfileData, UseCaseError> {
    Ok(ProfileData {
        legal_name: required(
            request.legal_name,
            "legal_name",
            "Informe a razão social ou o nome do produtor.",
        )?,
        trade_name: request.trade_name.flatten(),
        state_registration: required(
            request.state_registration,
            "state_registration",
            "Informe a inscrição estadual. Use só números.",
        )?,
        tax_regime: required(
            request.tax_regime,
            "tax_regime",
            "Escolha o regime tributário.",
        )?
        .parse::<TaxRegime>()?,
        address: Address::new(required(request.address, "address", "Informe o endereço.")?)?,
        series: numbering.series,
        next_number: numbering.next_number,
        next_production_number: numbering.next_production_number,
        payment_means: typed_payment_means(request.payment_means)?,
    })
}

impl UpdateProfileUseCase {
    pub fn new(
        profile_repository: Arc<dyn FiscalProfileRepository>,
        invoice_repository: Arc<dyn InvoiceRepository>,
        companies: Arc<dyn CompanyDirectory>,
    ) -> Self {
        Self {
            profile_repository,
            invoice_repository,
            companies,
        }
    }

    async fn check_next_number(
        &self,
        actor: &Actor,
        data: &ProfileData,
        changes: CounterChanges,
    ) -> Result<(), UseCaseError> {
        let Some(series) = data.series else {
            return Ok(());
        };
        for (environment, changed, next) in [
            (
                NfeEnvironment::Homologation,
                changes.homologation,
                data.next_number,
            ),
            (
                NfeEnvironment::Production,
                changes.production,
                data.next_production_number,
            ),
        ] {
            let Some(next) = next.filter(|_| changed) else {
                continue;
            };
            let highest = self
                .invoice_repository
                .highest_issued_number(actor.company_id(), environment, series)
                .await?;
            if let Some(highest) = highest.filter(|highest| next <= *highest) {
                return Err(number_below_highest(environment, highest));
            }
            let free = self
                .invoice_repository
                .next_free_number(actor.company_id(), environment, series, next)
                .await?;
            if free != next {
                return Err(number_voided(environment, next, free - 1));
            }
        }
        Ok(())
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateProfileRequest,
    ) -> Result<UpdateProfileResponse, UseCaseError> {
        actor.require_owner()?;
        let numbering = typed_numbering(&request)?;
        let document = company_document(self.companies.as_ref(), actor.company_id()).await?;

        let Some(mut profile) = self.profile_repository.find(actor.company_id()).await? else {
            let profile = FiscalProfile::new(actor.company_id(), first_data(request, numbering)?)?;
            let action = ActionPerformed::new(
                actor,
                "fiscal.profile.update",
                "fiscal_profile",
                actor.company_id(),
            )
            .after(profile_json(&profile))
            .personal_fields(PERSONAL_FIELDS);
            self.profile_repository.save(&profile, &action).await?;
            return Ok(UpdateProfileResponse {
                data: profile,
                document,
                locks: self
                    .profile_repository
                    .counter_locks(actor.company_id())
                    .await?,
            });
        };

        let before = profile_json(&profile);
        let current = profile.data();
        let series_changed = numbering.series.is_some_and(|series| {
            current
                .series
                .is_some_and(|stored_series| stored_series != series)
        });
        let data = ProfileData {
            legal_name: request.legal_name.unwrap_or(current.legal_name),
            trade_name: request.trade_name.unwrap_or(current.trade_name),
            state_registration: request
                .state_registration
                .unwrap_or(current.state_registration),
            tax_regime: request
                .tax_regime
                .map(|regime| regime.parse::<TaxRegime>())
                .transpose()?
                .unwrap_or(current.tax_regime),
            address: request
                .address
                .map(Address::new)
                .transpose()?
                .unwrap_or(current.address),
            series: numbering.series.or(current.series),
            next_number: numbering
                .next_number
                .or(kept(series_changed, current.next_number)),
            next_production_number: numbering
                .next_production_number
                .or(kept(series_changed, current.next_production_number)),
            payment_means: typed_payment_means(request.payment_means)?.or(current.payment_means),
        };
        let changes = CounterChanges {
            homologation: data.next_number != current.next_number
                || (series_changed && data.next_number.is_some()),
            production: data.next_production_number != current.next_production_number
                || (series_changed && data.next_production_number.is_some()),
        };
        if let (false, Some(series)) = (series_changed, current.series) {
            for (environment, changed, stored) in [
                (
                    NfeEnvironment::Homologation,
                    changes.homologation,
                    current.next_number,
                ),
                (
                    NfeEnvironment::Production,
                    changes.production,
                    current.next_production_number,
                ),
            ] {
                if changed
                    && stored.is_some()
                    && self
                        .invoice_repository
                        .has_issued(actor.company_id(), environment, series)
                        .await?
                {
                    return Err(counter_locked());
                }
            }
        }
        self.check_next_number(actor, &data, changes).await?;
        if data.address.state() != profile.address().state()
            && !self
                .invoice_repository
                .sending_voidings(actor.company_id(), Utc::now())
                .await?
                .is_empty()
        {
            return Err(voiding_pending());
        }
        profile.change(data.clone())?;

        let after = profile_json(&profile);
        if before == after {
            return Ok(UpdateProfileResponse {
                data: profile,
                document,
                locks: self
                    .profile_repository
                    .counter_locks(actor.company_id())
                    .await?,
            });
        }
        let action = ActionPerformed::new(
            actor,
            "fiscal.profile.update",
            "fiscal_profile",
            actor.company_id(),
        )
        .before(before)
        .after(after)
        .personal_fields(PERSONAL_FIELDS);
        match self
            .profile_repository
            .save_update(&profile, changes, &action)
            .await
        {
            Err(RepositoryError::Conflict(name)) if name == COUNTER_LOCKED_CONFLICT => {
                return Err(counter_locked());
            }
            Err(RepositoryError::Conflict(name)) if name == VOIDING_PENDING_CONFLICT => {
                return Err(voiding_pending());
            }
            Err(RepositoryError::Conflict(name)) if name == NUMBER_BELOW_HIGHEST_CONFLICT => {
                self.check_next_number(actor, &data, changes).await?;
                return Err(RepositoryError::Conflict(name).into());
            }
            other => other?,
        }

        Ok(UpdateProfileResponse {
            data: profile,
            document,
            locks: self
                .profile_repository
                .counter_locks(actor.company_id())
                .await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use uuid::Uuid;

    use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;

    use super::*;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::repositories::fakes::fiscal_profile_repository::FakeFiscalProfileRepository;
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::usecases::fixtures::{
        COMPANY_CNPJ, document, member, owner, profile, ready_profile,
    };
    use crate::enterprise::entities::invoice::{Invoice, IssuedDraft};
    use crate::enterprise::entities::number_voiding::{NumberRange, NumberVoiding};

    struct Setup {
        profiles: Arc<FakeFiscalProfileRepository>,
        usecase: UpdateProfileUseCase,
    }

    fn setup(profiles: Vec<FiscalProfile>, invoices: Vec<Invoice>, company_id: Uuid) -> Setup {
        let profiles = Arc::new(FakeFiscalProfileRepository::with(profiles));
        Setup {
            profiles: profiles.clone(),
            usecase: UpdateProfileUseCase::new(
                profiles,
                Arc::new(FakeInvoiceRepository::with(invoices)),
                Arc::new(FakeCompanyDirectory::default().with(company_id, COMPANY_CNPJ)),
            ),
        }
    }

    fn address_fields() -> AddressFields {
        AddressFields {
            street: "Rua das Flores".to_string(),
            number: "10".to_string(),
            complement: None,
            district: "Centro".to_string(),
            city: "Cascavel".to_string(),
            city_code: "4104808".to_string(),
            state: "PR".to_string(),
            zip: "85801000".to_string(),
        }
    }

    fn whole() -> UpdateProfileRequest {
        UpdateProfileRequest {
            legal_name: Some("Agro Boa Safra Ltda".to_string()),
            trade_name: None,
            state_registration: Some("9012345678".to_string()),
            tax_regime: Some("simples".to_string()),
            address: Some(address_fields()),
            series: Some(1),
            last_homologation_number: Some(500),
            last_production_number: None,
            payment_means: None,
        }
    }

    fn issued(company_id: Uuid) -> Invoice {
        Invoice::issued(draft(company_id)).unwrap()
    }

    fn draft(company_id: Uuid) -> IssuedDraft {
        IssuedDraft {
            company_id,
            number: 1,
            series: 1,
            issuer_document: document(COMPANY_CNPJ),
            issuer_name: "Boa Safra".to_string(),
            recipient_document: document("52998224725"),
            issued_on: "2026-10-15".parse().unwrap(),
            total: 1,
            sale_id: Uuid::now_v7(),
            environment: NfeEnvironment::Homologation,
            tax_rule_id: Uuid::now_v7(),
            additional_info: None,
        }
    }

    #[tokio::test]
    async fn the_first_save_creates_the_profile_in_homologation_from_the_whole_body() {
        let company_id = Uuid::now_v7();
        let setup = setup(vec![], vec![], company_id);

        let response = setup
            .usecase
            .handle(&owner(company_id), whole())
            .await
            .unwrap();

        assert_eq!(response.data.environment(), NfeEnvironment::Homologation);
        assert_eq!(response.data.series(), Some(1));
        assert_eq!(response.data.next_number(), Some(501));
        assert_eq!(response.data.next_production_number(), None);
        assert_eq!(response.document.as_str(), COMPANY_CNPJ);
        assert_eq!(setup.profiles.stored(company_id), Some(response.data));
        let action = &setup.profiles.actions()[0];
        assert_eq!(action.action, "fiscal.profile.update");
        assert!(action.before.is_none());
        assert!(action.personal_fields.contains(&"/legal_name".to_string()));
    }

    #[tokio::test]
    async fn the_first_save_needs_every_required_field() {
        let company_id = Uuid::now_v7();
        let setup = setup(vec![], vec![], company_id);

        for (request, field) in [
            (
                UpdateProfileRequest {
                    legal_name: None,
                    ..whole()
                },
                "legal_name",
            ),
            (
                UpdateProfileRequest {
                    tax_regime: None,
                    ..whole()
                },
                "tax_regime",
            ),
            (
                UpdateProfileRequest {
                    address: None,
                    ..whole()
                },
                "address",
            ),
        ] {
            match setup.usecase.handle(&owner(company_id), request).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field: got, .. })) => {
                    assert_eq!(got, field)
                }
                other => panic!("expected invalid {field}, got {:?}", other.err()),
            }
        }
        assert!(setup.profiles.actions().is_empty());
    }

    #[tokio::test]
    async fn changes_only_the_fields_sent_and_keeps_the_environment_and_certificate() {
        let company_id = Uuid::now_v7();
        let stored = ready_profile(company_id);
        let setup = setup(vec![stored.clone()], vec![], company_id);

        let updated = setup
            .usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    trade_name: Some(None),
                    series: Some(2),
                    ..UpdateProfileRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.trade_name(), None);
        assert_eq!(updated.series(), Some(2));
        assert_eq!(updated.legal_name(), stored.legal_name());
        assert_eq!(updated.certificate(), stored.certificate());
        let action = &setup.profiles.actions()[0];
        assert_eq!(action.before.as_ref().unwrap()["series"], 1);
        assert_eq!(action.after.as_ref().unwrap()["series"], 2);
    }

    #[tokio::test]
    async fn the_payment_means_starts_empty_and_only_a_code_of_the_list_fills_it() {
        let company_id = Uuid::now_v7();
        let setup = setup(vec![], vec![], company_id);
        let with = |means: &str| UpdateProfileRequest {
            payment_means: Some(means.to_string()),
            ..UpdateProfileRequest::default()
        };

        let created = setup
            .usecase
            .handle(&owner(company_id), whole())
            .await
            .unwrap()
            .data;
        assert_eq!(created.payment_means(), None);

        match setup.usecase.handle(&owner(company_id), with("99")).await {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "payment_means");
                assert_eq!(message, "Escolha o meio de pagamento das parcelas.");
            }
            other => panic!("expected invalid, got {:?}", other.err()),
        }
        assert!(matches!(
            setup
                .usecase
                .handle(&member(company_id, &[]), with("15"))
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));

        let filled = setup
            .usecase
            .handle(&owner(company_id), with("15"))
            .await
            .unwrap()
            .data;
        assert_eq!(filled.payment_means(), Some(PaymentMeans::BankSlip));
        let kept = setup
            .usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    trade_name: Some(None),
                    ..UpdateProfileRequest::default()
                },
            )
            .await
            .unwrap()
            .data;
        assert_eq!(kept.payment_means(), Some(PaymentMeans::BankSlip));
        let actions = setup.profiles.actions();
        assert_eq!(actions.len(), 3);
        assert!(actions[1].before.as_ref().unwrap()["payment_means"].is_null());
        assert_eq!(actions[1].after.as_ref().unwrap()["payment_means"], "15");
    }

    #[tokio::test]
    async fn a_production_note_does_not_lock_the_homologation_counter() {
        let company_id = Uuid::now_v7();
        let production = Invoice::issued(IssuedDraft {
            environment: NfeEnvironment::Production,
            ..draft(company_id)
        })
        .unwrap();
        let setup = setup(vec![profile(company_id)], vec![production], company_id);

        let updated = setup
            .usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    last_homologation_number: Some(899),
                    ..UpdateProfileRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.next_number(), Some(900));
    }

    #[tokio::test]
    async fn the_next_number_is_locked_after_the_first_issued_note() {
        let company_id = Uuid::now_v7();
        let setup = setup(
            vec![profile(company_id)],
            vec![issued(company_id)],
            company_id,
        );

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &owner(company_id),
                    UpdateProfileRequest {
                        last_homologation_number: Some(899),
                        ..UpdateProfileRequest::default()
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "next_number_locked",
                ..
            }))
        ));
        assert!(
            setup
                .usecase
                .handle(
                    &owner(company_id),
                    UpdateProfileRequest {
                        last_homologation_number: Some(0),
                        legal_name: Some("Outro Nome".to_string()),
                        ..UpdateProfileRequest::default()
                    },
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn the_first_save_without_series_or_last_numbers_leaves_them_empty() {
        let company_id = Uuid::now_v7();
        let setup = setup(vec![], vec![], company_id);

        let saved = setup
            .usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    series: None,
                    last_homologation_number: None,
                    ..whole()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(
            (
                saved.series(),
                saved.next_number(),
                saved.next_production_number()
            ),
            (None, None, None)
        );
        let after = setup.profiles.actions()[0].after.clone().unwrap();
        assert!(after["series"].is_null());
        assert!(after["next_number"].is_null());
        assert!(after["next_production_number"].is_null());
    }

    #[tokio::test]
    async fn each_last_number_typed_is_stored_plus_one_in_its_environment() {
        let company_id = Uuid::now_v7();
        let setup = setup(vec![profile(company_id)], vec![], company_id);

        let updated = setup
            .usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    series: Some(0),
                    last_homologation_number: Some(0),
                    last_production_number: Some(1234),
                    ..UpdateProfileRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.series(), Some(0));
        assert_eq!(updated.next_number(), Some(1));
        assert_eq!(updated.next_production_number(), Some(1235));
        let action = &setup.profiles.actions()[0];
        assert_eq!(
            action.after.as_ref().unwrap()["next_production_number"],
            1235
        );
    }

    #[tokio::test]
    async fn refuses_a_reserved_series_or_a_last_number_out_of_range_and_saves_nothing() {
        let company_id = Uuid::now_v7();
        let setup = setup(vec![profile(company_id)], vec![], company_id);

        for (request, field, message) in [
            (
                UpdateProfileRequest {
                    series: Some(890),
                    ..UpdateProfileRequest::default()
                },
                "series",
                "Informe uma série de 0 a 889.",
            ),
            (
                UpdateProfileRequest {
                    last_homologation_number: Some(-1),
                    ..UpdateProfileRequest::default()
                },
                "last_homologation_number",
                "Informe um número de 0 a 999.999.998.",
            ),
            (
                UpdateProfileRequest {
                    last_production_number: Some(999_999_999),
                    ..UpdateProfileRequest::default()
                },
                "last_production_number",
                "Informe um número de 0 a 999.999.998.",
            ),
        ] {
            match setup.usecase.handle(&owner(company_id), request).await {
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: got,
                    message: text,
                })) => {
                    assert_eq!(got, field);
                    assert_eq!(text, message);
                }
                other => panic!("expected invalid {field}, got {:?}", other.err()),
            }
        }
        assert!(setup.profiles.actions().is_empty());
    }

    #[tokio::test]
    async fn a_stored_reserved_series_is_kept_when_another_field_changes() {
        let company_id = Uuid::now_v7();
        let mut stored = profile(company_id);
        stored
            .change(ProfileData {
                series: Some(950),
                ..stored.data()
            })
            .unwrap();
        let setup = setup(vec![stored], vec![], company_id);

        let updated = setup
            .usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    legal_name: Some("Outro Nome".to_string()),
                    ..UpdateProfileRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.series(), Some(950));
    }

    #[tokio::test]
    async fn a_homologation_note_does_not_lock_the_production_counter() {
        let company_id = Uuid::now_v7();
        let homologation = Invoice::issued(draft(company_id)).unwrap();
        let setup = setup(vec![profile(company_id)], vec![homologation], company_id);

        let updated = setup
            .usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    last_production_number: Some(41),
                    ..UpdateProfileRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.next_production_number(), Some(42));
    }

    #[tokio::test]
    async fn the_production_counter_is_locked_after_the_first_production_note() {
        let company_id = Uuid::now_v7();
        let production = Invoice::issued(IssuedDraft {
            environment: NfeEnvironment::Production,
            ..draft(company_id)
        })
        .unwrap();
        let setup = setup(vec![profile(company_id)], vec![production], company_id);

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &owner(company_id),
                    UpdateProfileRequest {
                        last_production_number: Some(10),
                        ..UpdateProfileRequest::default()
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "next_number_locked",
                ..
            }))
        ));
    }

    fn production(company_id: Uuid) -> Invoice {
        Invoice::issued(IssuedDraft {
            environment: NfeEnvironment::Production,
            ..draft(company_id)
        })
        .unwrap()
    }

    #[tokio::test]
    async fn a_series_change_empties_both_counters_even_locked() {
        let company_id = Uuid::now_v7();
        let setup = setup(
            vec![profile(company_id)],
            vec![issued(company_id), production(company_id)],
            company_id,
        );

        let updated = setup
            .usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    series: Some(2),
                    ..UpdateProfileRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(
            (
                updated.series(),
                updated.next_number(),
                updated.next_production_number()
            ),
            (Some(2), None, None)
        );
        assert_eq!(setup.profiles.stored(company_id), Some(updated));
    }

    #[tokio::test]
    async fn a_series_change_sets_each_counter_from_the_last_number_sent_with_it() {
        let company_id = Uuid::now_v7();
        let setup = setup(
            vec![profile(company_id)],
            vec![issued(company_id), production(company_id)],
            company_id,
        );

        let updated = setup
            .usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    series: Some(2),
                    last_production_number: Some(70),
                    ..UpdateProfileRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.next_number(), None);
        assert_eq!(updated.next_production_number(), Some(71));
    }

    #[tokio::test]
    async fn filling_the_series_for_the_first_time_keeps_the_counters_typed_before() {
        let company_id = Uuid::now_v7();
        let mut stored = profile(company_id);
        stored
            .change(ProfileData {
                series: None,
                next_number: Some(40),
                next_production_number: Some(9),
                ..stored.data()
            })
            .unwrap();
        let setup = setup(vec![stored], vec![], company_id);

        let updated = setup
            .usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    series: Some(3),
                    ..UpdateProfileRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(
            (
                updated.series(),
                updated.next_number(),
                updated.next_production_number()
            ),
            (Some(3), Some(40), Some(9))
        );
    }

    #[tokio::test]
    async fn sending_the_stored_series_again_clears_no_counter() {
        let company_id = Uuid::now_v7();
        let mut stored = profile(company_id);
        stored
            .change(ProfileData {
                next_number: Some(40),
                next_production_number: Some(9),
                ..stored.data()
            })
            .unwrap();
        let setup = setup(vec![stored], vec![], company_id);

        let updated = setup
            .usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    series: Some(1),
                    legal_name: Some("Outro Nome".to_string()),
                    ..UpdateProfileRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(
            (updated.next_number(), updated.next_production_number()),
            (Some(40), Some(9))
        );
    }

    #[tokio::test]
    async fn the_audit_of_a_series_change_shows_the_cleared_counters_as_null() {
        let company_id = Uuid::now_v7();
        let setup = setup(vec![profile(company_id)], vec![], company_id);

        setup
            .usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    series: Some(3),
                    ..UpdateProfileRequest::default()
                },
            )
            .await
            .unwrap();

        let action = &setup.profiles.actions()[0];
        let before = action.before.as_ref().unwrap();
        let after = action.after.as_ref().unwrap();
        assert_eq!(
            (
                &before["series"],
                &before["next_number"],
                &before["next_production_number"]
            ),
            (
                &serde_json::json!(1),
                &serde_json::json!(1),
                &serde_json::json!(1)
            )
        );
        assert_eq!(after["series"], 3);
        assert!(after["next_number"].is_null());
        assert!(after["next_production_number"].is_null());
    }

    #[tokio::test]
    async fn notes_of_the_old_series_do_not_lock_the_counters_of_the_new_one() {
        let company_id = Uuid::now_v7();
        let mut stored = profile(company_id);
        stored
            .change(ProfileData {
                series: Some(2),
                next_number: None,
                next_production_number: None,
                ..stored.data()
            })
            .unwrap();
        let setup = setup(
            vec![stored],
            vec![issued(company_id), production(company_id)],
            company_id,
        );

        let updated = setup
            .usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    last_homologation_number: Some(10),
                    last_production_number: Some(20),
                    ..UpdateProfileRequest::default()
                },
            )
            .await
            .unwrap()
            .data;
        let corrected = setup
            .usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    last_homologation_number: Some(11),
                    ..UpdateProfileRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.next_production_number(), Some(21));
        assert_eq!(corrected.next_number(), Some(12));
    }

    #[tokio::test]
    async fn the_first_note_on_the_new_series_locks_its_counter_again() {
        let company_id = Uuid::now_v7();
        let mut stored = profile(company_id);
        stored
            .change(ProfileData {
                series: Some(2),
                next_number: Some(11),
                next_production_number: Some(21),
                ..stored.data()
            })
            .unwrap();
        let on_new_series = Invoice::issued(IssuedDraft {
            series: 2,
            number: 11,
            ..draft(company_id)
        })
        .unwrap();
        let setup = setup(vec![stored], vec![on_new_series], company_id);

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &owner(company_id),
                    UpdateProfileRequest {
                        last_homologation_number: Some(30),
                        ..UpdateProfileRequest::default()
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "next_number_locked",
                ..
            }))
        ));
        let production = setup
            .usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    last_production_number: Some(30),
                    ..UpdateProfileRequest::default()
                },
            )
            .await
            .unwrap()
            .data;
        assert_eq!(production.next_production_number(), Some(31));
    }

    #[tokio::test]
    async fn a_series_change_by_someone_else_than_the_owner_is_refused() {
        let company_id = Uuid::now_v7();
        let setup = setup(vec![profile(company_id)], vec![], company_id);

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &member(company_id, &["fiscal_profile:read"]),
                    UpdateProfileRequest {
                        series: Some(2),
                        ..UpdateProfileRequest::default()
                    },
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert_eq!(setup.profiles.stored(company_id).unwrap().series(), Some(1));
    }

    #[tokio::test]
    async fn another_companys_notes_on_the_series_do_not_lock_the_counter() {
        let company_id = Uuid::now_v7();
        let setup = setup(
            vec![profile(company_id)],
            vec![issued(Uuid::now_v7())],
            company_id,
        );

        let updated = setup
            .usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    last_homologation_number: Some(5),
                    ..UpdateProfileRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.next_number(), Some(6));
    }

    #[tokio::test]
    async fn a_last_number_below_a_note_of_the_series_is_refused_and_saves_nothing() {
        let company_id = Uuid::now_v7();
        let note = |number, series, environment| {
            Invoice::issued(IssuedDraft {
                number,
                series,
                environment,
                ..draft(company_id)
            })
            .unwrap()
        };
        let stored = profile(company_id);
        let setup = setup(
            vec![stored.clone()],
            vec![
                note(9, 2, NfeEnvironment::Homologation),
                note(1234, 2, NfeEnvironment::Homologation),
                note(7, 2, NfeEnvironment::Production),
                note(5000, 3, NfeEnvironment::Production),
                Invoice::issued(IssuedDraft {
                    number: 6000,
                    series: 2,
                    ..draft(Uuid::now_v7())
                })
                .unwrap(),
            ],
            company_id,
        );
        let change = |homologation, production| UpdateProfileRequest {
            series: Some(2),
            last_homologation_number: homologation,
            last_production_number: production,
            ..UpdateProfileRequest::default()
        };

        for (request, wanted_field, wanted) in [
            (
                change(Some(0), None),
                "last_homologation_number",
                "Este sistema já tem a nota nº 1.234 nesta série em homologação. Informe um número igual ou maior.",
            ),
            (
                change(Some(1233), Some(7)),
                "last_homologation_number",
                "Este sistema já tem a nota nº 1.234 nesta série em homologação. Informe um número igual ou maior.",
            ),
            (
                change(Some(1234), Some(6)),
                "last_production_number",
                "Este sistema já tem a nota nº 7 nesta série em produção. Informe um número igual ou maior.",
            ),
        ] {
            match setup.usecase.handle(&owner(company_id), request).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                    assert_eq!((field, message.as_str()), (wanted_field, wanted));
                }
                other => panic!("expected invalid, got {:?}", other.err()),
            }
        }
        assert_eq!(setup.profiles.stored(company_id), Some(stored));
        assert!(setup.profiles.actions().is_empty());

        let updated = setup
            .usecase
            .handle(&owner(company_id), change(Some(1234), Some(7)))
            .await
            .unwrap()
            .data;
        assert_eq!(
            (updated.next_number(), updated.next_production_number()),
            (Some(1235), Some(8))
        );
    }

    #[tokio::test]
    async fn other_fields_are_saved_without_comparing_the_counter() {
        let company_id = Uuid::now_v7();
        let setup = setup(
            vec![profile(company_id)],
            vec![
                Invoice::issued(IssuedDraft {
                    number: 40,
                    ..draft(company_id)
                })
                .unwrap(),
            ],
            company_id,
        );

        let updated = setup
            .usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    trade_name: Some(Some("Outro nome".to_string())),
                    ..UpdateProfileRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.trade_name(), Some("Outro nome"));
        assert_eq!(updated.next_number(), Some(1));
    }

    struct LockedAtSave(
        Arc<FakeFiscalProfileRepository>,
        Option<(Arc<FakeInvoiceRepository>, Invoice)>,
    );

    #[async_trait::async_trait]
    impl FiscalProfileRepository for LockedAtSave {
        async fn find(&self, company_id: Uuid) -> Result<Option<FiscalProfile>, RepositoryError> {
            self.0.find(company_id).await
        }

        async fn counter_locks(&self, company_id: Uuid) -> Result<CounterLocks, RepositoryError> {
            self.0.counter_locks(company_id).await
        }

        async fn certificate_expiries(
            &self,
        ) -> Result<
            Vec<crate::application::repositories::traits::fiscal_profile_repository::CertificateExpiry>,
            RepositoryError,
        >{
            self.0.certificate_expiries().await
        }

        async fn save(
            &self,
            profile: &FiscalProfile,
            action: &ActionPerformed,
        ) -> Result<(), RepositoryError> {
            self.0.save(profile, action).await
        }

        async fn save_update(
            &self,
            _profile: &FiscalProfile,
            _changes: CounterChanges,
            action: &ActionPerformed,
        ) -> Result<(), RepositoryError> {
            if let Some((invoices, note)) = &self.1 {
                invoices.register_issued(note, 7, action).await?;
                return Err(RepositoryError::Conflict(
                    NUMBER_BELOW_HIGHEST_CONFLICT.to_string(),
                ));
            }
            Err(RepositoryError::Conflict(
                COUNTER_LOCKED_CONFLICT.to_string(),
            ))
        }

        async fn warn(
            &self,
            warned: &crate::application::repositories::traits::fiscal_profile_repository::CertificateExpiry,
            previous: Option<i16>,
            event: &shared_kernel::events::EventEnvelope,
            action: &ActionPerformed,
        ) -> Result<bool, RepositoryError> {
            self.0.warn(warned, previous, event, action).await
        }
    }

    #[tokio::test]
    async fn the_state_changes_only_after_the_answer_of_a_voiding() {
        let company_id = Uuid::now_v7();
        let invoices = Arc::new(FakeInvoiceRepository::with(vec![]));
        let usecase = UpdateProfileUseCase::new(
            Arc::new(FakeFiscalProfileRepository::with(vec![profile(company_id)])),
            invoices.clone(),
            Arc::new(FakeCompanyDirectory::default().with(company_id, COMPANY_CNPJ)),
        );
        let owner = owner(company_id);
        let mut voiding = NumberVoiding::send(
            company_id,
            NumberRange {
                environment: NfeEnvironment::Production,
                series: 1,
                first: 1,
                last: 1,
            },
            "Números pulados no sistema".to_string(),
            None,
            Utc::now(),
        );
        let action = ActionPerformed::new(&owner, "teste", "number_voiding", voiding.id);
        invoices
            .register_voiding(&voiding, "PR", &action)
            .await
            .unwrap();
        let moved_to = async |state: &str| {
            usecase
                .handle(
                    &owner,
                    UpdateProfileRequest {
                        address: Some(AddressFields {
                            state: state.to_string(),
                            ..address_fields()
                        }),
                        ..UpdateProfileRequest::default()
                    },
                )
                .await
        };

        assert!(moved_to("PR").await.is_ok());
        assert!(matches!(
            moved_to("SP").await,
            Err(UseCaseError::Domain(DomainError::Rule { code: "voiding_pending", message }))
                if message == "Há uma inutilização de números esperando a resposta da SEFAZ. O estado do endereço só pode mudar depois dela."
        ));
        voiding.reject("241", "Recusada");
        invoices
            .save_voiding(&voiding, None, None, &[])
            .await
            .unwrap();
        assert_eq!(moved_to("SP").await.unwrap().data.address().state(), "SP");
    }

    #[tokio::test]
    async fn a_note_committed_after_the_check_is_named_when_the_save_finds_it() {
        let company_id = Uuid::now_v7();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![profile(company_id)]));
        let invoices = Arc::new(FakeInvoiceRepository::with(vec![]));
        let note = Invoice::issued(IssuedDraft {
            number: 7,
            series: 2,
            ..draft(company_id)
        })
        .unwrap();
        let usecase = UpdateProfileUseCase::new(
            Arc::new(LockedAtSave(
                profiles.clone(),
                Some((invoices.clone(), note)),
            )),
            invoices,
            Arc::new(FakeCompanyDirectory::default().with(company_id, COMPANY_CNPJ)),
        );

        let refused = usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    series: Some(2),
                    last_homologation_number: Some(0),
                    ..UpdateProfileRequest::default()
                },
            )
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid { field: "last_homologation_number", message }))
                if message.contains("nota nº 7 nesta série em homologação")
        ));
        assert!(profiles.actions().is_empty());
    }

    #[tokio::test]
    async fn a_note_committed_after_the_check_locks_the_counter_at_save() {
        let company_id = Uuid::now_v7();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![profile(company_id)]));
        let usecase = UpdateProfileUseCase::new(
            Arc::new(LockedAtSave(profiles.clone(), None)),
            Arc::new(FakeInvoiceRepository::with(vec![])),
            Arc::new(FakeCompanyDirectory::default().with(company_id, COMPANY_CNPJ)),
        );

        assert!(matches!(
            usecase
                .handle(
                    &owner(company_id),
                    UpdateProfileRequest {
                        last_homologation_number: Some(899),
                        ..UpdateProfileRequest::default()
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "next_number_locked",
                ..
            }))
        ));
        assert_eq!(profiles.stored(company_id).unwrap().next_number(), Some(1));
        assert!(profiles.actions().is_empty());
    }

    #[tokio::test]
    async fn nothing_changed_writes_nothing() {
        let company_id = Uuid::now_v7();
        let stored = profile(company_id);
        let setup = setup(vec![stored.clone()], vec![], company_id);

        setup
            .usecase
            .handle(
                &owner(company_id),
                UpdateProfileRequest {
                    legal_name: Some(stored.legal_name().to_string()),
                    ..UpdateProfileRequest::default()
                },
            )
            .await
            .unwrap();

        assert!(setup.profiles.actions().is_empty());
    }

    #[tokio::test]
    async fn only_an_owner_changes_it() {
        let company_id = Uuid::now_v7();
        let setup = setup(vec![], vec![], company_id);

        assert!(matches!(
            setup
                .usecase
                .handle(&member(company_id, &["invoice:create"]), whole())
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
    }
}
