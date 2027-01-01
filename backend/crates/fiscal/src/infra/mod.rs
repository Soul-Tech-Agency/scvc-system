pub mod assistant;
pub mod database;
pub mod events;
pub mod gateways;
pub mod http;
pub mod jobs;
pub mod note_refusals;

use std::sync::Arc;

use crate::application::gateways::nfe_gateway::NfeGateway;
use crate::application::ports::closed_months::ClosedMonths;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::document_directory::DocumentDirectory;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::integration_key_directory::IntegrationKeyDirectory;
use crate::application::ports::member_directory::MemberDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::ports::ticket_directory::TicketDirectory;
use crate::enterprise::value_objects::technical_supplier::TechnicalSupplier;
use gateways::aes_cipher::AesCertificateCipher;
use gateways::certificate_reader::X509CertificateReader;
use gateways::fiscal_crate_gateway::FiscalCrateGateway;
use gateways::icp_brasil_signature::signature_anchors;
use gateways::kernel_note_reader::KernelNoteReader;
use http::Engines;

#[derive(Clone)]
pub struct FiscalPorts {
    pub finance: Arc<dyn FinanceDirectory>,
    pub partners: Arc<dyn PartnerDirectory>,
    pub companies: Arc<dyn CompanyDirectory>,
    pub products: Arc<dyn ProductCatalog>,
    pub tickets: Arc<dyn TicketDirectory>,
    pub documents: Arc<dyn DocumentDirectory>,
    pub members: Arc<dyn MemberDirectory>,
    pub keys: Arc<dyn IntegrationKeyDirectory>,
    pub closed_months: Arc<dyn ClosedMonths>,
}

#[derive(Clone)]
pub struct FiscalGateways {
    nfe: Arc<dyn NfeGateway>,
    cipher: Arc<AesCertificateCipher>,
    notes: Arc<KernelNoteReader>,
}

impl FiscalGateways {
    pub fn new(certificate_key: [u8; 32], supplier: TechnicalSupplier) -> Result<Self, String> {
        Ok(Self {
            nfe: Arc::new(FiscalCrateGateway::new(supplier)?),
            cipher: Arc::new(AesCertificateCipher::new(certificate_key)),
            notes: Arc::new(KernelNoteReader::new(signature_anchors()?)),
        })
    }

    /// The real gateways with another NF-e engine; for tests only.
    #[cfg(feature = "testing")]
    pub fn with_engines(
        nfe: Arc<dyn NfeGateway>,
        certificate_key: [u8; 32],
    ) -> Result<Self, String> {
        Ok(Self {
            nfe,
            ..Self::new(certificate_key, TechnicalSupplier::default())?
        })
    }

    pub(crate) fn engines(&self) -> Engines {
        Engines {
            nfe: self.nfe.clone(),
            cipher: self.cipher.clone(),
            reader: Arc::new(X509CertificateReader::default()),
            notes: self.notes.clone(),
        }
    }
}
