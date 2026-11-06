pub mod assistant;
pub mod database;
pub mod events;
pub mod gateways;
pub mod http;
pub mod jobs;

use std::sync::Arc;

use crate::application::gateways::nfe_gateway::NfeGateway;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::ports::ticket_directory::TicketDirectory;
use gateways::aes_cipher::AesCertificateCipher;
use gateways::certificate_reader::X509CertificateReader;
use gateways::fiscal_crate_gateway::FiscalCrateGateway;
use http::Engines;

#[derive(Clone)]
pub struct FiscalPorts {
    pub finance: Arc<dyn FinanceDirectory>,
    pub partners: Arc<dyn PartnerDirectory>,
    pub companies: Arc<dyn CompanyDirectory>,
    pub products: Arc<dyn ProductCatalog>,
    pub tickets: Arc<dyn TicketDirectory>,
}

#[derive(Clone)]
pub struct FiscalGateways {
    nfe: Arc<dyn NfeGateway>,
    cipher: Arc<AesCertificateCipher>,
}

impl FiscalGateways {
    pub fn new(certificate_key: [u8; 32]) -> Result<Self, String> {
        Ok(Self {
            nfe: Arc::new(FiscalCrateGateway::new()?),
            cipher: Arc::new(AesCertificateCipher::new(certificate_key)),
        })
    }

    #[cfg(feature = "testing")]
    pub fn with_engines(nfe: Arc<dyn NfeGateway>, certificate_key: [u8; 32]) -> Self {
        Self {
            nfe,
            cipher: Arc::new(AesCertificateCipher::new(certificate_key)),
        }
    }

    fn engines(&self) -> Engines {
        Engines {
            nfe: self.nfe.clone(),
            cipher: self.cipher.clone(),
            reader: Arc::new(X509CertificateReader::default()),
        }
    }
}
