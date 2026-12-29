use crate::enterprise::value_objects::correction_status::CorrectionStatus;
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::fiscal_operation::FiscalOperation;
use crate::enterprise::value_objects::invoice::{
    InvoiceDirection, InvoiceKind, IssueStatus, OperationKind, SefazStep,
};
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::payment_means::PaymentMeans;
use crate::enterprise::value_objects::system_tax_profile::SystemTaxProfile;
use crate::enterprise::value_objects::tax_regime::TaxRegime;

pub fn tax_regime(regime: TaxRegime) -> &'static str {
    match regime {
        TaxRegime::Simples => "Simples Nacional",
        TaxRegime::SimplesExcess => "Simples Nacional, excesso de sublimite",
        TaxRegime::Normal => "Regime normal",
        TaxRegime::Mei => "MEI",
    }
}

pub fn payment_means(means: PaymentMeans) -> &'static str {
    match means {
        PaymentMeans::Cash => "Dinheiro",
        PaymentMeans::Check => "Cheque",
        PaymentMeans::BankSlip => "Boleto bancário",
        PaymentMeans::Deposit => "Depósito bancário",
        PaymentMeans::DynamicPix => "PIX dinâmico",
        PaymentMeans::BankTransfer => "Transferência bancária",
        PaymentMeans::StaticPix => "PIX estático",
        PaymentMeans::NoPayment => "Sem pagamento",
    }
}

pub fn environment(environment: NfeEnvironment) -> &'static str {
    match environment {
        NfeEnvironment::Homologation => "Homologação",
        NfeEnvironment::Production => "Produção",
    }
}

pub fn system_profile(key: SystemTaxProfile) -> &'static str {
    key.default_name()
}

pub fn fiscal_operation(operation: FiscalOperation) -> &'static str {
    match operation {
        FiscalOperation::Sale => "Venda",
    }
}

pub fn correction(status: CorrectionStatus) -> &'static str {
    match status {
        CorrectionStatus::Sending => "Enviando",
        CorrectionStatus::Registered => "Registrada",
        CorrectionStatus::Rejected => "Recusada",
    }
}

pub fn destination(destination: Destination) -> &'static str {
    match destination {
        Destination::InState => "Dentro do estado",
        Destination::OutOfState => "Fora do estado",
    }
}

pub fn direction(direction: InvoiceDirection) -> &'static str {
    match direction {
        InvoiceDirection::Issued => "Emitida",
        InvoiceDirection::Received => "Recebida",
    }
}

pub fn kind(kind: InvoiceKind) -> &'static str {
    match kind {
        InvoiceKind::Nfe => "NF-e (modelo 55)",
        InvoiceKind::Cte => "CT-e",
        InvoiceKind::Other => "Outra",
    }
}

pub fn operation(operation: OperationKind) -> &'static str {
    match operation {
        OperationKind::Sale => "Venda",
        OperationKind::Purchase => "Compra de grão",
        OperationKind::Freight => "Frete",
        OperationKind::InputPurchase => "Compra de insumos",
        OperationKind::Title => "Conta",
    }
}

pub fn status(status: IssueStatus) -> &'static str {
    match status {
        IssueStatus::Processing => "Processando",
        IssueStatus::Authorized => "Autorizada",
        IssueStatus::Rejected => "Rejeitada",
        IssueStatus::Denied => "Denegada",
        IssueStatus::Canceled => "Cancelada",
        IssueStatus::Voided => "Inutilizada",
    }
}

pub fn step(step: SefazStep) -> &'static str {
    match step {
        SefazStep::Transmission => "Envio",
        SefazStep::Query => "Consulta",
        SefazStep::Cancellation => "Cancelamento",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_labels_are_the_texts_the_module_doc_lists() {
        assert_eq!(tax_regime(TaxRegime::Simples), "Simples Nacional");
        assert_eq!(
            tax_regime(TaxRegime::SimplesExcess),
            "Simples Nacional, excesso de sublimite"
        );
        assert_eq!(tax_regime(TaxRegime::Normal), "Regime normal");
        assert_eq!(tax_regime(TaxRegime::Mei), "MEI");
        assert_eq!(payment_means(PaymentMeans::BankSlip), "Boleto bancário");
        assert_eq!(payment_means(PaymentMeans::NoPayment), "Sem pagamento");
        assert_eq!(environment(NfeEnvironment::Homologation), "Homologação");
        assert_eq!(environment(NfeEnvironment::Production), "Produção");
        assert_eq!(fiscal_operation(FiscalOperation::Sale), "Venda");
        assert_eq!(destination(Destination::InState), "Dentro do estado");
        assert_eq!(destination(Destination::OutOfState), "Fora do estado");
        assert_eq!(direction(InvoiceDirection::Issued), "Emitida");
        assert_eq!(direction(InvoiceDirection::Received), "Recebida");
        assert_eq!(kind(InvoiceKind::Nfe), "NF-e (modelo 55)");
        assert_eq!(kind(InvoiceKind::Cte), "CT-e");
        assert_eq!(kind(InvoiceKind::Other), "Outra");
        assert_eq!(operation(OperationKind::Sale), "Venda");
        assert_eq!(operation(OperationKind::Purchase), "Compra de grão");
        assert_eq!(operation(OperationKind::InputPurchase), "Compra de insumos");
        assert_eq!(operation(OperationKind::Freight), "Frete");
        assert_eq!(status(IssueStatus::Processing), "Processando");
        assert_eq!(status(IssueStatus::Authorized), "Autorizada");
        assert_eq!(status(IssueStatus::Rejected), "Rejeitada");
        assert_eq!(status(IssueStatus::Denied), "Denegada");
        assert_eq!(status(IssueStatus::Canceled), "Cancelada");
        assert_eq!(status(IssueStatus::Voided), "Inutilizada");
        assert_eq!(step(SefazStep::Transmission), "Envio");
        assert_eq!(step(SefazStep::Query), "Consulta");
        assert_eq!(step(SefazStep::Cancellation), "Cancelamento");
        assert_eq!(
            SystemTaxProfile::ALL
                .iter()
                .map(|v| system_profile(*v))
                .collect::<std::collections::BTreeSet<_>>(),
            [
                "Empresa contribuinte do ICMS",
                "Não contribuinte",
                "Produtor rural"
            ]
            .into_iter()
            .collect()
        );
    }

    #[test]
    fn every_value_has_a_label_users_read() {
        for value in TaxRegime::ALL {
            assert!(!tax_regime(*value).is_empty());
        }
        for value in IssueStatus::ALL {
            assert_ne!(status(*value), value.as_str());
        }
        for value in SefazStep::ALL {
            assert_ne!(step(*value), value.as_str());
        }
        for value in OperationKind::ALL {
            assert_ne!(operation(*value), value.as_str());
        }
        for value in SystemTaxProfile::ALL {
            assert_ne!(system_profile(*value), value.as_str());
        }
    }
}
