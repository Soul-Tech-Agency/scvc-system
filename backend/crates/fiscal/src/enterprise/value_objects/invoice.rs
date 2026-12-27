use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InvoiceDirection {
    Issued,
    Received,
}

text_enum!(InvoiceDirection, "direction", "Direção inválida: use issued ou received.", {
    Issued => "issued",
    Received => "received",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InvoiceKind {
    Nfe,
    Cte,
    Other,
}

text_enum!(InvoiceKind, "kind", "Escolha a espécie da nota.", {
    Nfe => "nfe",
    Cte => "cte",
    Other => "other",
});

impl InvoiceKind {
    pub fn needs_access_key(&self) -> bool {
        matches!(self, InvoiceKind::Nfe | InvoiceKind::Cte)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IssueStatus {
    Processing,
    Authorized,
    Rejected,
    Denied,
    Canceled,
    Voided,
}

text_enum!(IssueStatus, "status", "Situação inválida.", {
    Processing => "processing",
    Authorized => "authorized",
    Rejected => "rejected",
    Denied => "denied",
    Canceled => "canceled",
    Voided => "voided",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SefazStep {
    Transmission,
    Query,
    Cancellation,
}

text_enum!(SefazStep, "step", "Etapa inválida.", {
    Transmission => "transmission",
    Query => "query",
    Cancellation => "cancellation",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperationKind {
    Sale,
    Purchase,
    Freight,
    InputPurchase,
    Title,
}

text_enum!(OperationKind, "operation", "Operação inválida: use sale, purchase, freight, input_purchase ou title.", {
    Sale => "sale",
    Purchase => "purchase",
    Freight => "freight",
    InputPurchase => "input_purchase",
    Title => "title",
});

impl OperationKind {
    pub fn entity(&self) -> &'static str {
        match self {
            OperationKind::Sale => "sale",
            OperationKind::Purchase => "purchase",
            OperationKind::Freight => "freight",
            OperationKind::InputPurchase => "input_purchase",
            OperationKind::Title => "title",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InvoiceOperation {
    Sale(Uuid),
    Purchase(Uuid),
    Freight(Uuid),
    InputPurchase(Uuid),
    Title(Uuid),
}

impl InvoiceOperation {
    pub fn new(kind: OperationKind, id: Uuid) -> Self {
        match kind {
            OperationKind::Sale => InvoiceOperation::Sale(id),
            OperationKind::Purchase => InvoiceOperation::Purchase(id),
            OperationKind::Freight => InvoiceOperation::Freight(id),
            OperationKind::InputPurchase => InvoiceOperation::InputPurchase(id),
            OperationKind::Title => InvoiceOperation::Title(id),
        }
    }

    pub fn kind(&self) -> OperationKind {
        match self {
            InvoiceOperation::Sale(_) => OperationKind::Sale,
            InvoiceOperation::Purchase(_) => OperationKind::Purchase,
            InvoiceOperation::Freight(_) => OperationKind::Freight,
            InvoiceOperation::InputPurchase(_) => OperationKind::InputPurchase,
            InvoiceOperation::Title(_) => OperationKind::Title,
        }
    }

    pub fn id(&self) -> Uuid {
        match self {
            InvoiceOperation::Sale(id)
            | InvoiceOperation::Purchase(id)
            | InvoiceOperation::Freight(id)
            | InvoiceOperation::InputPurchase(id)
            | InvoiceOperation::Title(id) => *id,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileKind {
    SignedXml,
    AuthorizedXml,
    Danfe,
    CancellationXml,
    ReceivedXml,
    ReceivedPdf,
    ReceivedXmlSuperseded,
}

text_enum!(FileKind, "kind", "Tipo de arquivo inválido.", {
    SignedXml => "signed_xml",
    AuthorizedXml => "authorized_xml",
    Danfe => "danfe",
    CancellationXml => "cancellation_xml",
    ReceivedXml => "received_xml",
    ReceivedPdf => "received_pdf",
    ReceivedXmlSuperseded => "received_xml_superseded",
});

impl FileKind {
    pub fn content_type(&self) -> &'static str {
        match self {
            FileKind::Danfe | FileKind::ReceivedPdf => "application/pdf",
            FileKind::SignedXml
            | FileKind::AuthorizedXml
            | FileKind::CancellationXml
            | FileKind::ReceivedXml
            | FileKind::ReceivedXmlSuperseded => "application/xml",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_value_round_trips_its_stored_text() {
        for value in InvoiceDirection::ALL {
            assert_eq!(value.as_str().parse::<InvoiceDirection>().unwrap(), *value);
        }
        for value in InvoiceKind::ALL {
            assert_eq!(value.as_str().parse::<InvoiceKind>().unwrap(), *value);
        }
        for value in IssueStatus::ALL {
            assert_eq!(value.as_str().parse::<IssueStatus>().unwrap(), *value);
        }
        for value in SefazStep::ALL {
            assert_eq!(value.as_str().parse::<SefazStep>().unwrap(), *value);
        }
        for value in OperationKind::ALL {
            assert_eq!(value.as_str().parse::<OperationKind>().unwrap(), *value);
        }
        for value in FileKind::ALL {
            assert_eq!(value.as_str().parse::<FileKind>().unwrap(), *value);
        }
    }

    #[test]
    fn only_nfe_and_cte_need_an_access_key() {
        assert!(InvoiceKind::Nfe.needs_access_key());
        assert!(InvoiceKind::Cte.needs_access_key());
        assert!(!InvoiceKind::Other.needs_access_key());
    }

    #[test]
    fn an_operation_keeps_its_kind_and_id() {
        let id = Uuid::now_v7();
        for kind in OperationKind::ALL {
            let operation = InvoiceOperation::new(*kind, id);

            assert_eq!(operation.kind(), *kind);
            assert_eq!(operation.id(), id);
        }
    }
}
