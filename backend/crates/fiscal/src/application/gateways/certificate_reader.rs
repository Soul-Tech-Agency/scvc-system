use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CertificateFacts {
    pub owner: String,
    pub expires_at: DateTime<Utc>,
    pub cnpj: Option<String>,
    pub cpf: Option<String>,
}

impl CertificateFacts {
    pub fn belongs_to(&self, root: &str) -> bool {
        match (&self.cnpj, &self.cpf) {
            (Some(cnpj), _) => root.len() == 8 && cnpj.starts_with(root),
            (None, Some(cpf)) => cpf == root,
            (None, None) => false,
        }
    }
}

#[async_trait]
pub trait CertificateReader: Send + Sync {
    async fn read(&self, pfx: &[u8], password: &str) -> Result<CertificateFacts, UseCaseError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(cnpj: Option<&str>, cpf: Option<&str>) -> CertificateFacts {
        CertificateFacts {
            owner: "X".to_string(),
            expires_at: Utc::now(),
            cnpj: cnpj.map(str::to_string),
            cpf: cpf.map(str::to_string),
        }
    }

    #[test]
    fn an_ecnpj_belongs_to_the_root_of_the_cnpj() {
        let certificate = facts(Some("11222333000181"), Some("52998224725"));

        assert!(certificate.belongs_to("11222333"));
        assert!(!certificate.belongs_to("11222334"));
        assert!(!certificate.belongs_to("52998224725"));
    }

    #[test]
    fn an_ecpf_belongs_to_the_whole_cpf() {
        let certificate = facts(None, Some("52998224725"));

        assert!(certificate.belongs_to("52998224725"));
        assert!(!certificate.belongs_to("52998224"));
    }
}
