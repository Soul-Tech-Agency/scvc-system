use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::{Document, DocumentKind};
use shared_kernel::{Actor, UseCaseError};
use zeroize::Zeroizing;

use super::company_document;
use crate::application::gateways::certificate_cipher::{CertificateCipher, SecretField};
use crate::application::gateways::certificate_reader::CertificateReader;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::repositories::traits::fiscal_profile_repository::{
    CounterLocks, FiscalProfileRepository,
};
use crate::application::usecases::invalid;
use crate::enterprise::entities::certificate::Certificate;
use crate::enterprise::entities::fiscal_profile::FiscalProfile;

pub const MAX_PFX_BYTES: usize = 64 * 1024;
pub const MAX_PASSWORD_CHARS: usize = 256;

pub struct SetCertificateRequest {
    pub file: Vec<u8>,
    pub password: String,
}

pub struct SetCertificateResponse {
    pub data: FiscalProfile,
    pub document: Document,
    pub locks: CounterLocks,
}

pub struct SetCertificateUseCase {
    profile_repository: Arc<dyn FiscalProfileRepository>,
    companies: Arc<dyn CompanyDirectory>,
    reader: Arc<dyn CertificateReader>,
    cipher: Arc<dyn CertificateCipher>,
}

fn certificate_json(certificate: Option<&Certificate>) -> serde_json::Value {
    json!({
        "certificate": certificate.map(|certificate| json!({
            "owner": certificate.owner(),
            "expires_at": certificate.expires_at(),
        })),
    })
}

impl SetCertificateUseCase {
    pub fn new(
        profile_repository: Arc<dyn FiscalProfileRepository>,
        companies: Arc<dyn CompanyDirectory>,
        reader: Arc<dyn CertificateReader>,
        cipher: Arc<dyn CertificateCipher>,
    ) -> Self {
        Self {
            profile_repository,
            companies,
            reader,
            cipher,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetCertificateRequest,
    ) -> Result<SetCertificateResponse, UseCaseError> {
        let mut file = Zeroizing::new(request.file);
        let mut password = Zeroizing::new(request.password);
        actor.require_owner()?;

        let mut profile = self
            .profile_repository
            .find(actor.company_id())
            .await?
            .ok_or(UseCaseError::NotFound("fiscal_profile"))?;
        if file.is_empty() {
            return Err(invalid("file", "Escolha o arquivo do certificado (.pfx)."));
        }
        if file.len() > MAX_PFX_BYTES {
            return Err(invalid(
                "file",
                "O arquivo passa de 64 KB: não parece um certificado A1 (.pfx).",
            ));
        }
        if password.is_empty() {
            return Err(invalid("password", "Informe a senha do certificado."));
        }
        if password.chars().count() > MAX_PASSWORD_CHARS {
            return Err(invalid(
                "password",
                "A senha do certificado pode ter no máximo 256 caracteres.",
            ));
        }
        let document = company_document(self.companies.as_ref(), actor.company_id()).await?;

        let facts = self.reader.read(&file, &password).await?;
        if !facts.belongs_to(document.root()) {
            let whose = match document.kind() {
                DocumentKind::Cnpj => "do CNPJ",
                DocumentKind::Cpf => "do CPF",
            };
            return Err(invalid(
                "file",
                &format!("Este certificado não é {whose} da companhia."),
            ));
        }
        let now = Utc::now();
        let company_id = actor.company_id();
        let pfx = self
            .cipher
            .seal(company_id, SecretField::Pfx, std::mem::take(&mut *file))
            .await?;
        let password = self
            .cipher
            .seal(
                company_id,
                SecretField::Password,
                std::mem::take(&mut *password).into_bytes(),
            )
            .await?;
        let certificate = Certificate::new(pfx, password, &facts.owner, facts.expires_at, now)?;

        let before = certificate_json(profile.certificate());
        profile.set_certificate(certificate);
        let action = ActionPerformed::new(
            actor,
            "fiscal.profile.set_certificate",
            "fiscal_profile",
            actor.company_id(),
        )
        .before(before)
        .after(certificate_json(profile.certificate()))
        .personal_fields(["/certificate/owner"]);
        self.profile_repository.save(&profile, &action).await?;

        Ok(SetCertificateResponse {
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
    use chrono::{DateTime, TimeDelta};
    use shared_kernel::DomainError;
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::certificate_reader::CertificateFacts;
    use crate::application::gateways::fakes::certificate_cipher::FakeCertificateCipher;
    use crate::application::gateways::fakes::certificate_reader::FakeCertificateReader;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::repositories::fakes::fiscal_profile_repository::FakeFiscalProfileRepository;
    use crate::application::usecases::fixtures::{
        COMPANY_CNPJ, FARMER_CPF, PFX_PASSWORD, certificate, member, owner, profile,
    };

    fn facts(cnpj: Option<&str>, cpf: Option<&str>, expires_at: DateTime<Utc>) -> CertificateFacts {
        CertificateFacts {
            owner: "CEREALISTA BOA SAFRA LTDA:11222333000181".to_string(),
            expires_at,
            cnpj: cnpj.map(str::to_string),
            cpf: cpf.map(str::to_string),
        }
    }

    fn usecase(
        profiles: Arc<FakeFiscalProfileRepository>,
        company_id: Uuid,
        company_document: &str,
        facts: CertificateFacts,
    ) -> SetCertificateUseCase {
        SetCertificateUseCase::new(
            profiles,
            Arc::new(FakeCompanyDirectory::default().with(company_id, company_document)),
            Arc::new(FakeCertificateReader::new(facts, PFX_PASSWORD)),
            Arc::new(FakeCertificateCipher),
        )
    }

    fn request(password: &str) -> SetCertificateRequest {
        SetCertificateRequest {
            file: b"pfx-file".to_vec(),
            password: password.to_string(),
        }
    }

    #[tokio::test]
    async fn keeps_the_file_and_password_sealed_and_shows_only_metadata_in_the_audit() {
        let company_id = Uuid::now_v7();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![profile(company_id)]));
        let expires_at = Utc::now() + TimeDelta::days(365);
        let usecase = usecase(
            profiles.clone(),
            company_id,
            COMPANY_CNPJ,
            facts(Some("11222333000270"), None, expires_at),
        );

        let saved = usecase
            .handle(&owner(company_id), request(PFX_PASSWORD))
            .await
            .unwrap()
            .data;

        let certificate = saved.certificate().unwrap();
        assert_eq!(certificate.expires_at(), expires_at);
        assert_eq!(certificate.last_warned_days(), None);
        assert_ne!(certificate.pfx().as_bytes(), b"pfx-file");
        assert!(!String::from_utf8_lossy(certificate.password().as_bytes()).contains(PFX_PASSWORD));
        let action = &profiles.actions()[0];
        assert_eq!(action.action, "fiscal.profile.set_certificate");
        let audited = action.after.as_ref().unwrap().to_string();
        assert!(!audited.contains(PFX_PASSWORD));
        assert!(audited.contains("expires_at"));
        assert_eq!(action.before.as_ref().unwrap()["certificate"], json!(null));
    }

    #[tokio::test]
    async fn each_secret_is_sealed_for_its_company_and_its_field() {
        let company_id = Uuid::now_v7();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![profile(company_id)]));
        let usecase = usecase(
            profiles,
            company_id,
            COMPANY_CNPJ,
            facts(
                Some("11222333000270"),
                None,
                Utc::now() + TimeDelta::days(365),
            ),
        );

        let saved = usecase
            .handle(&owner(company_id), request(PFX_PASSWORD))
            .await
            .unwrap()
            .data;

        let certificate = saved.certificate().unwrap();
        let cipher = FakeCertificateCipher;
        assert_eq!(
            cipher
                .open(company_id, SecretField::Pfx, certificate.pfx())
                .await
                .unwrap(),
            b"pfx-file"
        );
        assert_eq!(
            cipher
                .open(company_id, SecretField::Password, certificate.password())
                .await
                .unwrap(),
            PFX_PASSWORD.as_bytes()
        );
        assert!(
            cipher
                .open(company_id, SecretField::Password, certificate.pfx())
                .await
                .is_err()
        );
        assert!(
            cipher
                .open(Uuid::now_v7(), SecretField::Pfx, certificate.pfx())
                .await
                .is_err()
        );
    }

    fn usecase_opening_with(
        profiles: Arc<FakeFiscalProfileRepository>,
        company_id: Uuid,
        password: &str,
    ) -> SetCertificateUseCase {
        SetCertificateUseCase::new(
            profiles,
            Arc::new(FakeCompanyDirectory::default().with(company_id, COMPANY_CNPJ)),
            Arc::new(FakeCertificateReader::new(
                facts(
                    Some("11222333000270"),
                    None,
                    Utc::now() + TimeDelta::days(365),
                ),
                password,
            )),
            Arc::new(FakeCertificateCipher),
        )
    }

    #[tokio::test]
    async fn refuses_a_password_over_256_characters_before_opening_the_file() {
        let company_id = Uuid::now_v7();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![profile(company_id)]));
        let password = "a".repeat(257);

        let refused = usecase_opening_with(profiles.clone(), company_id, &password)
            .handle(&owner(company_id), request(&password))
            .await;

        match refused {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "password");
                assert_eq!(
                    message,
                    "A senha do certificado pode ter no máximo 256 caracteres."
                );
            }
            other => panic!("expected invalid password, got {:?}", other.err()),
        }
        assert!(profiles.actions().is_empty());
    }

    #[tokio::test]
    async fn a_password_over_256_characters_never_reaches_the_reader() {
        let company_id = Uuid::now_v7();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![profile(company_id)]));
        let password = "a".repeat(257);
        let reader = Arc::new(FakeCertificateReader::new(
            facts(
                Some("11222333000270"),
                None,
                Utc::now() + TimeDelta::days(365),
            ),
            &password,
        ));
        let usecase = SetCertificateUseCase::new(
            profiles,
            Arc::new(FakeCompanyDirectory::default().with(company_id, COMPANY_CNPJ)),
            reader.clone(),
            Arc::new(FakeCertificateCipher),
        );

        let refused = usecase.handle(&owner(company_id), request(&password)).await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "password",
                ..
            }))
        ));
        assert_eq!(reader.calls(), 0);
    }

    #[tokio::test]
    async fn a_password_of_257_multibyte_characters_is_refused() {
        let company_id = Uuid::now_v7();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![profile(company_id)]));
        let password = "ç".repeat(257);

        let refused = usecase_opening_with(profiles.clone(), company_id, &password)
            .handle(&owner(company_id), request(&password))
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "password",
                ..
            }))
        ));
        assert!(profiles.actions().is_empty());
    }

    #[tokio::test]
    async fn a_password_of_exactly_256_characters_is_taken() {
        let company_id = Uuid::now_v7();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![profile(company_id)]));
        let password = "a".repeat(256);

        let accepted = usecase_opening_with(profiles, company_id, &password)
            .handle(&owner(company_id), request(&password))
            .await;

        assert!(accepted.is_ok());
    }

    #[tokio::test]
    async fn a_member_without_ownership_gets_forbidden_before_the_password_is_judged() {
        let company_id = Uuid::now_v7();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![profile(company_id)]));
        let password = "a".repeat(257);

        let refused = usecase_opening_with(profiles, company_id, &password)
            .handle(&member(company_id, &["invoice:create"]), request(&password))
            .await;

        assert!(matches!(refused, Err(UseCaseError::Forbidden(_))));
    }

    #[tokio::test]
    async fn takes_a_password_of_256_characters_counted_as_characters_not_bytes() {
        let company_id = Uuid::now_v7();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![profile(company_id)]));
        let password = "ç".repeat(256);

        let accepted = usecase_opening_with(profiles, company_id, &password)
            .handle(&owner(company_id), request(&password))
            .await;

        assert!(accepted.is_ok());
    }

    #[tokio::test]
    async fn a_farm_with_a_cpf_takes_a_certificate_of_that_whole_cpf() {
        let company_id = Uuid::now_v7();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![profile(company_id)]));
        let expires_at = Utc::now() + TimeDelta::days(365);

        let accepted = usecase(
            profiles.clone(),
            company_id,
            FARMER_CPF,
            facts(None, Some(FARMER_CPF), expires_at),
        )
        .handle(&owner(company_id), request(PFX_PASSWORD))
        .await;
        let refused = usecase(
            profiles,
            company_id,
            FARMER_CPF,
            facts(None, Some("11144477735"), expires_at),
        )
        .handle(&owner(company_id), request(PFX_PASSWORD))
        .await;

        assert!(accepted.is_ok());
        match refused {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "file");
                assert_eq!(message, "Este certificado não é do CPF da companhia.");
            }
            other => panic!("expected invalid file, got {:?}", other.err()),
        }
    }

    #[tokio::test]
    async fn refuses_a_certificate_of_another_cnpj_root() {
        let company_id = Uuid::now_v7();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![profile(company_id)]));

        assert!(matches!(
            usecase(
                profiles.clone(),
                company_id,
                COMPANY_CNPJ,
                facts(
                    Some("45723174000110"),
                    None,
                    Utc::now() + TimeDelta::days(30)
                ),
            )
            .handle(&owner(company_id), request(PFX_PASSWORD))
            .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "file",
                ..
            }))
        ));
        assert!(profiles.actions().is_empty());
    }

    #[tokio::test]
    async fn refuses_a_wrong_password_and_an_expired_certificate() {
        let company_id = Uuid::now_v7();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![profile(company_id)]));

        assert!(matches!(
            usecase(
                profiles.clone(),
                company_id,
                COMPANY_CNPJ,
                facts(Some(COMPANY_CNPJ), None, Utc::now() + TimeDelta::days(30)),
            )
            .handle(&owner(company_id), request("errada"))
            .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "password",
                ..
            }))
        ));
        assert!(matches!(
            usecase(
                profiles,
                company_id,
                COMPANY_CNPJ,
                facts(Some(COMPANY_CNPJ), None, Utc::now() - TimeDelta::days(1)),
            )
            .handle(&owner(company_id), request(PFX_PASSWORD))
            .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "file",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_new_certificate_starts_its_warnings_over() {
        let company_id = Uuid::now_v7();
        let mut stored = profile(company_id);
        let mut old = certificate(10);
        old.warned(15);
        stored.set_certificate(old);
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![stored]));

        let saved = usecase(
            profiles,
            company_id,
            COMPANY_CNPJ,
            facts(Some(COMPANY_CNPJ), None, Utc::now() + TimeDelta::days(365)),
        )
        .handle(&owner(company_id), request(PFX_PASSWORD))
        .await
        .unwrap()
        .data;

        assert_eq!(saved.certificate().unwrap().last_warned_days(), None);
    }

    #[tokio::test]
    async fn needs_a_saved_profile_and_an_owner() {
        let company_id = Uuid::now_v7();
        let facts = facts(Some(COMPANY_CNPJ), None, Utc::now() + TimeDelta::days(30));

        assert!(matches!(
            usecase(
                Arc::new(FakeFiscalProfileRepository::default()),
                company_id,
                COMPANY_CNPJ,
                facts.clone(),
            )
            .handle(&owner(company_id), request(PFX_PASSWORD))
            .await,
            Err(UseCaseError::NotFound("fiscal_profile"))
        ));
        assert!(matches!(
            usecase(
                Arc::new(FakeFiscalProfileRepository::with(vec![profile(company_id)])),
                company_id,
                COMPANY_CNPJ,
                facts,
            )
            .handle(
                &member(company_id, &["invoice:create"]),
                request(PFX_PASSWORD)
            )
            .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
    }
}
