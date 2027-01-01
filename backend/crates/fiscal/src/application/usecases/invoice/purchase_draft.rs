use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::nfe::{FutureDelivery, NfeData, NoteDirection, NoteItem, NoteItems};
use shared_kernel::storage::FileStorage;
use shared_kernel::value_objects::PAYROLL_READ;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::InvoiceLabels;
use super::detail::holding_purchase;
use super::file_content::file_bytes;
use super::future_delivery::{kept_note, sale_note_kind};
use super::payroll::ensure_visible;
use super::ticket::ticket_of;
use super::update::{HAS_TITLE, has_purchase};
use crate::application::gateways::note_reader::NoteReader;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::partner_directory::{PartnerDirectory, PartnerRef};
use crate::application::ports::product_catalog::{ProductCatalog, ProductInfo};
use crate::application::ports::ticket_directory::TicketDirectory;
use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
use crate::application::repositories::traits::product_tax_repository::ProductTaxRepository;
use crate::application::usecases::import::read_note;
use crate::application::usecases::profile::company_document;
use crate::application::usecases::{invalid, rule};
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::value_objects::invoice::{FileKind, InvoiceKind, InvoiceOperation};
use crate::enterprise::value_objects::ncm::Ncm;
use crate::enterprise::value_objects::unit_price::{grams, price_per_sack};

pub(super) const GRAIN: &str = "grain";

pub struct PurchaseDraftRequest {
    pub id: Uuid,
}

/// What only the XML kept with the note says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlFacts {
    pub is_entry: bool,
    pub issued_at: Option<DateTime<Utc>>,
    pub nature: Option<String>,
    pub items: NoteItems,
    pub future_delivery: Option<FutureDelivery>,
}

impl XmlFacts {
    /// Of a note without its XML (`NoteItems::None`), or with one that can't be read.
    pub(super) fn missing(items: NoteItems) -> Self {
        Self {
            is_entry: false,
            issued_at: None,
            nature: None,
            items,
            future_delivery: None,
        }
    }

    fn only_item(&self) -> Option<&NoteItem> {
        match &self.items {
            NoteItems::Read(items) if items.len() == 1 => items.first(),
            _ => None,
        }
    }
}

impl From<NfeData> for XmlFacts {
    fn from(data: NfeData) -> Self {
        Self {
            is_entry: data.direction == NoteDirection::Inbound,
            issued_at: data.issued_at.map(|at| at.with_timezone(&Utc)),
            nature: data.nature,
            items: data.items,
            future_delivery: data.future_delivery,
        }
    }
}

/// What a received note fills in the purchase of its grain (#154, AC-8 to AC-16). A field the note
/// leaves in doubt is empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseDraft {
    pub invoice: Invoice,
    pub labels: InvoiceLabels,
    pub xml: XmlFacts,
    pub producer: Option<PartnerRef>,
    pub product: Option<ProductInfo>,
    pub quantity_grams: Option<i64>,
    pub price_per_sack: Option<i64>,
    pub ticket_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseDraftResponse {
    pub data: PurchaseDraft,
}

pub struct PurchaseDraftDeps {
    pub invoices: Arc<dyn InvoiceRepository>,
    pub product_taxes: Arc<dyn ProductTaxRepository>,
    pub partners: Arc<dyn PartnerDirectory>,
    pub finance: Arc<dyn FinanceDirectory>,
    pub companies: Arc<dyn CompanyDirectory>,
    pub catalog: Arc<dyn ProductCatalog>,
    pub tickets: Arc<dyn TicketDirectory>,
    pub reader: Arc<dyn NoteReader>,
    pub storage: Arc<dyn FileStorage>,
}

pub struct PurchaseDraftUseCase {
    deps: PurchaseDraftDeps,
}

impl PurchaseDraftUseCase {
    pub fn new(deps: PurchaseDraftDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurchaseDraftRequest,
    ) -> Result<PurchaseDraftResponse, UseCaseError> {
        actor.require("purchase:create")?;
        actor.require("invoice:read")?;
        let company_id = actor.company_id();
        let invoices = self.deps.invoices.as_ref();
        let invoice = note_of_another_issuer(&self.deps, actor, request.id).await?;
        refuse_used(self.deps.finance.as_ref(), actor, &invoice).await?;
        invoices.check_month(company_id, invoice.id()).await?;
        let xml = self.xml_facts(company_id, invoice.id()).await?;
        refuse_entry(&xml)?;

        let labels = labels_of(invoices, &invoice).await?;
        let producer = issuer_partner(self.deps.partners.as_ref(), &invoice).await?;
        let item = xml.only_item();
        let ticket = if actor.has("ticket:read") {
            ticket_of(
                invoices,
                self.deps.tickets.as_ref(),
                company_id,
                invoice.id(),
            )
            .await?
        } else {
            None
        };

        Ok(PurchaseDraftResponse {
            data: PurchaseDraft {
                producer,
                product: self.product_of(company_id, item).await?,
                quantity_grams: item.and_then(grams),
                price_per_sack: item.and_then(price_per_sack),
                ticket_id: ticket
                    .filter(|ticket| ticket.inbound == Some(true))
                    .map(|ticket| ticket.id),
                invoice,
                labels,
                xml,
            },
        })
    }

    async fn xml_facts(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<XmlFacts, UseCaseError> {
        let invoices = self.deps.invoices.as_ref();
        let storage = self.deps.storage.as_ref();
        Ok(match kept_xml(&self.deps, company_id, invoice_id).await? {
            Ok((data, bytes)) => XmlFacts {
                future_delivery: sale_note_kind(invoices, storage, company_id, &data, bytes)
                    .await?,
                ..XmlFacts::from(data)
            },
            Err(items) => XmlFacts::missing(items),
        })
    }

    /// The only grain product with the item's NCM (AC-13).
    async fn product_of(
        &self,
        company_id: Uuid,
        item: Option<&NoteItem>,
    ) -> Result<Option<ProductInfo>, UseCaseError> {
        let Some(ncm) = item
            .and_then(|item| item.ncm.as_deref())
            .and_then(|ncm| Ncm::new(ncm).ok())
        else {
            return Ok(None);
        };
        let ids: Vec<Uuid> = self
            .deps
            .product_taxes
            .products_with_ncms(company_id, &[ncm])
            .await?
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        let mut grains = self.deps.catalog.find(company_id, &ids).await?;
        grains.retain(|product| product.category == GRAIN);
        Ok(if grains.len() == 1 {
            grains.pop()
        } else {
            None
        })
    }
}

/// The note, for who may see it: an NF-e received from another issuer.
pub(super) async fn note_of_another_issuer(
    deps: &PurchaseDraftDeps,
    actor: &Actor,
    id: Uuid,
) -> Result<Invoice, UseCaseError> {
    let company_id = actor.company_id();
    let invoice = deps
        .invoices
        .find_by_id(company_id, id)
        .await?
        .ok_or(UseCaseError::NotFound("invoice"))?;
    ensure_visible(deps.finance.as_ref(), actor, &invoice).await?;
    if !invoice.is_received()
        || invoice.kind() == InvoiceKind::Cte
        || *invoice.issuer_document()
            == company_document(deps.companies.as_ref(), company_id).await?
    {
        return Err(invalid(
            "fiscal_invoice_id",
            "Só uma NF-e recebida de outro emitente abre uma compra.",
        ));
    }
    Ok(invoice)
}

/// A note opens one purchase at a time, of grain or of supplies, and none while it has a bill or
/// another link (#154, AC-41 and AC-43; #184, AC-10 and AC-15). A link to a purchase that no longer
/// holds the note refuses nothing, and a payroll bill hides its note, as `ensure_visible` does.
pub(super) async fn refuse_used(
    finance: &dyn FinanceDirectory,
    actor: &Actor,
    invoice: &Invoice,
) -> Result<(), UseCaseError> {
    let purchase = holding_purchase(
        finance,
        invoice.company_id(),
        invoice.id(),
        invoice.operation(),
    )
    .await?;
    if let Some(purchase) = purchase {
        return Err(has_purchase(actor, purchase));
    }
    let title = finance
        .title_by_fiscal_invoice(invoice.company_id(), invoice.id())
        .await?;
    if let Some(title) = title {
        return Err(if title.payroll && !actor.has(PAYROLL_READ) {
            UseCaseError::NotFound("invoice")
        } else {
            rule("invoice_has_title", HAS_TITLE)
        });
    }
    match invoice.operation() {
        None | Some(InvoiceOperation::Purchase(_) | InvoiceOperation::InputPurchase(_)) => Ok(()),
        Some(InvoiceOperation::Title(_)) => Err(rule(
            "invoice_linked_to_title",
            "Esta nota já está ligada a uma conta.",
        )),
        Some(InvoiceOperation::Sale(_) | InvoiceOperation::Freight(_)) => Err(rule(
            "invoice_operation_has_title",
            "Esta nota já tem uma compra, uma venda ou um frete, que já gerou a conta.",
        )),
    }
}

/// What the note's XML says, and the XML; without it, whether there is none or it can't be read.
/// A file that is gone or altered is unreadable; a storage outage is an error.
pub(super) async fn kept_xml(
    deps: &PurchaseDraftDeps,
    company_id: Uuid,
    invoice_id: Uuid,
) -> Result<Result<(NfeData, Vec<u8>), NoteItems>, UseCaseError> {
    let Some(stored) = deps
        .invoices
        .file(company_id, invoice_id, FileKind::ReceivedXml)
        .await?
    else {
        return Ok(Err(NoteItems::None));
    };
    let bytes = match file_bytes(deps.storage.as_ref(), invoice_id, stored).await {
        Ok(file) => file.bytes,
        Err(UseCaseError::Repository(_)) => return Ok(Err(NoteItems::Unreadable)),
        Err(error) => return Err(error),
    };
    let read = read_note(deps.reader.clone(), bytes.clone()).await?;
    Ok(read
        .map(|(data, _)| (data, bytes))
        .map_err(|_| NoteItems::Unreadable))
}

pub(super) fn refuse_entry(xml: &XmlFacts) -> Result<(), UseCaseError> {
    if xml.is_entry {
        return Err(rule(
            "fiscal_note_is_entry",
            "Esta é uma nota de entrada de outra empresa e não abre uma compra. Se ela comprou de você, registre a venda.",
        ));
    }
    Ok(())
}

/// What `refuse_entry` asks, for the note's page; `None` when no XML of it can be read.
pub(super) async fn is_entry(
    invoices: &dyn InvoiceRepository,
    storage: &dyn FileStorage,
    company_id: Uuid,
    invoice_id: Uuid,
) -> Result<Option<bool>, UseCaseError> {
    let kept = kept_note(invoices, storage, company_id, invoice_id).await?;
    Ok(kept.map(|(note, _)| XmlFacts::from(note).is_entry))
}

pub(super) async fn labels_of(
    invoices: &dyn InvoiceRepository,
    invoice: &Invoice,
) -> Result<InvoiceLabels, UseCaseError> {
    let (company_id, ids) = (invoice.company_id(), [invoice.id()]);
    Ok(InvoiceLabels {
        details: invoices.details(company_id, &ids).await?,
        late_remarks: invoices.late_remarks(company_id, &ids).await?,
        ..InvoiceLabels::default()
    })
}

/// The partner, not removed, with the issuer's document.
pub(super) async fn issuer_partner(
    partners: &dyn PartnerDirectory,
    invoice: &Invoice,
) -> Result<Option<PartnerRef>, UseCaseError> {
    let issuer = invoice.issuer_document();
    Ok(partners
        .by_documents(invoice.company_id(), std::slice::from_ref(issuer))
        .await?
        .into_iter()
        .find(|partner| !partner.removed && partner.document == *issuer))
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use shared_kernel::storage::InMemoryFileStorage;

    use super::*;
    use crate::application::gateways::fakes::note_reader::FakeNoteReader;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
    use crate::application::ports::fakes::ticket_directory::FakeTicketDirectory;
    use crate::application::ports::finance_directory::{OperationRef, TitleKind, TitleRef};
    use crate::application::ports::ticket_directory::WeighedTicket;
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::repositories::fakes::product_tax_repository::FakeProductTaxRepository;
    use crate::application::repositories::traits::invoice_repository::NoteTicket;
    use crate::application::usecases::fixtures::{
        COMPANY_CNPJ, FARMER_CPF, date, document, member, product_tax, purchase, received_data,
    };
    use crate::application::usecases::import::tests::{SUPPLIER_CNPJ, nfe_key, xml};
    use crate::enterprise::entities::invoice::{IssuedDraft, ReceivedData};
    use crate::enterprise::value_objects::invoice::OperationKind;
    use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;

    const BOTH: [&str; 2] = ["purchase:create", "invoice:read"];
    /// 30.000 kg of corn at R$ 1,00.
    const CORN: &str = "<det><prod><xProd>MILHO EM GRAOS</xProd><NCM>10059010</NCM><CFOP>5101</CFOP><uCom>KG</uCom><qCom>30000.0000</qCom><vUnCom>1.00</vUnCom><uTrib>KG</uTrib><qTrib>30000.0000</qTrib></prod></det>";

    fn data() -> ReceivedData {
        ReceivedData {
            access_key: Some(nfe_key(SUPPLIER_CNPJ, 7)),
            issuer_document: document(SUPPLIER_CNPJ),
            issuer_name: "AGROPECUARIA SAO JOAO LTDA".to_string(),
            ..received_data(1)
        }
    }

    fn note(operation: Option<InvoiceOperation>) -> Invoice {
        Invoice::received(Uuid::now_v7(), data(), operation).unwrap()
    }

    fn note_xml(items: &str) -> Vec<u8> {
        xml(
            &nfe_key(SUPPLIER_CNPJ, 7),
            SUPPLIER_CNPJ,
            COMPANY_CNPJ,
            "30000.00",
            1,
            items,
        )
    }

    fn issuer(removed: bool) -> PartnerRef {
        PartnerRef {
            id: Uuid::now_v7(),
            name: "Agropecuária São João".to_string(),
            document: document(SUPPLIER_CNPJ),
            removed,
        }
    }

    struct World {
        note: Invoice,
        deps: PurchaseDraftDeps,
    }

    impl World {
        /// The note kept with this XML, its issuer registered, and one grain product with the NCM of
        /// `CORN`.
        fn new(note: Invoice, bytes: &[u8]) -> Self {
            let (company_id, corn) = (note.company_id(), Uuid::now_v7());
            let deps = PurchaseDraftDeps {
                invoices: Arc::new(FakeInvoiceRepository::with(vec![note.clone()]).with_file(
                    note.id(),
                    FileKind::ReceivedXml,
                    bytes,
                )),
                product_taxes: Arc::new(FakeProductTaxRepository::with(vec![product_tax(
                    company_id, corn,
                )])),
                partners: Arc::new(
                    FakePartnerDirectory::default().with_ref(company_id, issuer(false)),
                ),
                finance: Arc::new(FakeFinanceDirectory::default()),
                companies: Arc::new(FakeCompanyDirectory::default().with(company_id, COMPANY_CNPJ)),
                catalog: Arc::new(FakeProductCatalog::default().with(company_id, corn, "Milho")),
                tickets: Arc::new(FakeTicketDirectory::default()),
                reader: Arc::new(FakeNoteReader::default()),
                storage: Arc::new(InMemoryFileStorage::default()),
            };
            Self { note, deps }
        }

        async fn open_as(self, actor: &Actor) -> Result<PurchaseDraft, UseCaseError> {
            PurchaseDraftUseCase::new(self.deps)
                .handle(actor, PurchaseDraftRequest { id: self.note.id() })
                .await
                .map(|response| response.data)
        }

        async fn open(self) -> Result<PurchaseDraft, UseCaseError> {
            let actor = member(self.note.company_id(), &BOTH);
            self.open_as(&actor).await
        }
    }

    /// The code of a refusal, or the field of an `invalid`, and the purchase it names.
    fn refusal(result: Result<PurchaseDraft, UseCaseError>) -> (&'static str, Option<Uuid>) {
        match result {
            Err(UseCaseError::Detailed(detailed)) => (detailed.code, detailed.purchase_id),
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => (code, None),
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => (field, None),
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn the_only_item_fills_the_purchase() {
        let draft = World::new(note(None), &note_xml(CORN))
            .open()
            .await
            .unwrap();

        assert_eq!(draft.producer.unwrap().document, document(SUPPLIER_CNPJ));
        assert_eq!(draft.product.unwrap().name, "Milho");
        assert_eq!(draft.quantity_grams, Some(30_000_000));
        assert_eq!(draft.price_per_sack, Some(6_000));
        assert_eq!(
            draft.xml.issued_at,
            Some("2026-10-01T13:30:00Z".parse().unwrap())
        );
    }

    #[tokio::test]
    async fn only_one_grain_product_with_the_ncm_is_chosen() {
        for (categories, chosen) in [
            (vec![], false),
            (vec!["grain"], true),
            (vec!["grain", "grain"], false),
            (vec!["seed"], false),
            (vec!["seed", "grain"], true),
        ] {
            let mut world = World::new(note(None), &note_xml(CORN));
            let company_id = world.note.company_id();
            let mut catalog = FakeProductCatalog::default();
            let mut taxes = Vec::new();
            for category in &categories {
                let id = Uuid::now_v7();
                catalog = catalog.with_category(company_id, id, "Milho", category);
                taxes.push(product_tax(company_id, id));
            }
            world.deps.catalog = Arc::new(catalog);
            world.deps.product_taxes = Arc::new(FakeProductTaxRepository::with(taxes));

            let draft = world.open().await.unwrap();

            assert_eq!(draft.product.is_some(), chosen, "{categories:?}");
        }
    }

    #[tokio::test]
    async fn several_items_leave_the_product_the_quantity_and_the_price_to_the_person() {
        let draft = World::new(note(None), &note_xml(&CORN.repeat(2)))
            .open()
            .await
            .unwrap();

        assert!(draft.producer.is_some());
        assert!(draft.xml.issued_at.is_some());
        assert!(matches!(&draft.xml.items, NoteItems::Read(items) if items.len() == 2));
        assert_eq!(draft.product, None);
        assert_eq!((draft.quantity_grams, draft.price_per_sack), (None, None));
    }

    #[tokio::test]
    async fn a_note_whose_xml_or_items_cannot_be_read_still_opens() {
        let without_unit = note_xml(&CORN.replace("<uCom>KG</uCom>", ""));
        for (bytes, has_hour) in [(without_unit, true), (b"<NFe/>".to_vec(), false)] {
            let draft = World::new(note(None), &bytes).open().await.unwrap();

            assert!(draft.producer.is_some());
            assert_eq!(draft.xml.items, NoteItems::Unreadable);
            assert_eq!(draft.xml.issued_at.is_some(), has_hour);
        }
    }

    #[tokio::test]
    async fn a_note_that_names_the_invoice_note_of_its_sale_is_one_of_its_trips() {
        let trip = note(None);
        let key = nfe_key(SUPPLIER_CNPJ, 6);
        let sale = Invoice::received(
            trip.company_id(),
            ReceivedData {
                access_key: Some(key.clone()),
                ..data()
            },
            None,
        )
        .unwrap();
        let named = format!(
            "<finNFe>1</finNFe><NFref><refNFe>{}</refNFe></NFref></ide>",
            key.as_str()
        );
        let named = String::from_utf8(note_xml(CORN))
            .unwrap()
            .replace("</ide>", &named);
        let mut world = World::new(trip.clone(), b"");
        world.deps.invoices = Arc::new(
            FakeInvoiceRepository::with(vec![trip.clone(), sale.clone()])
                .with_file(trip.id(), FileKind::ReceivedXml, named.as_bytes())
                .with_file(
                    sale.id(),
                    FileKind::ReceivedXml,
                    &note_xml(&CORN.replace("5101", "5922")),
                ),
        );

        let draft = world.open().await.unwrap();

        assert_eq!(draft.xml.future_delivery, Some(FutureDelivery::Trip));
        assert_eq!(draft.quantity_grams, Some(30_000_000));
    }

    #[tokio::test]
    async fn a_note_without_its_xml_still_opens_and_a_storage_outage_does_not() {
        let mut only_pdf = World::new(note(None), b"");
        only_pdf.deps.invoices = Arc::new(FakeInvoiceRepository::with(vec![only_pdf.note.clone()]));
        let stored = |failing: bool| {
            let mut world = World::new(note(None), b"");
            let (company_id, id) = (world.note.company_id(), world.note.id());
            world.deps.invoices = Arc::new(
                FakeInvoiceRepository::with(vec![world.note.clone()]).with_stored_file(
                    id,
                    FileKind::ReceivedXml,
                    &format!("fiscal/{company_id}/{id}"),
                    &note_xml(CORN),
                ),
            );
            let storage = InMemoryFileStorage::default();
            storage.fail_gets(failing);
            world.deps.storage = Arc::new(storage);
            world
        };

        let draft = only_pdf.open().await.unwrap();
        let gone = stored(false).open().await.unwrap();
        let outage = stored(true).open().await;

        assert!(draft.producer.is_some());
        assert_eq!(draft.xml, XmlFacts::missing(NoteItems::None));
        assert_eq!(gone.xml, XmlFacts::missing(NoteItems::Unreadable));
        assert!(matches!(outage, Err(UseCaseError::Gateway { .. })));
    }

    #[tokio::test]
    async fn an_issuer_unknown_or_removed_leaves_the_producer_empty() {
        for partners in [vec![], vec![issuer(true)]] {
            let mut world = World::new(note(None), &note_xml(CORN));
            let company_id = world.note.company_id();
            world.deps.partners = Arc::new(
                partners
                    .into_iter()
                    .fold(FakePartnerDirectory::default(), |directory, partner| {
                        directory.with_ref(company_id, partner)
                    }),
            );

            let draft = world.open().await.unwrap();

            assert_eq!(draft.producer, None);
            assert_eq!(draft.quantity_grams, Some(30_000_000));
        }
    }

    #[tokio::test]
    async fn a_note_already_used_is_refused_with_its_reason() {
        let id = Uuid::now_v7();
        for (operation, has_title, code) in [
            (None, true, "invoice_has_title"),
            (
                Some(InvoiceOperation::Title(id)),
                false,
                "invoice_linked_to_title",
            ),
            (
                Some(InvoiceOperation::Sale(id)),
                false,
                "invoice_operation_has_title",
            ),
            (
                Some(InvoiceOperation::Freight(id)),
                false,
                "invoice_operation_has_title",
            ),
        ] {
            let mut world = World::new(note(operation), &note_xml(CORN));
            if has_title {
                world.deps.finance =
                    Arc::new(FakeFinanceDirectory::default().with_title_from_note(
                        world.note.company_id(),
                        world.note.id(),
                        TitleRef {
                            id,
                            kind: TitleKind::Payable,
                            description: "NF-e 123".to_string(),
                            payroll: false,
                        },
                    ));
            }

            assert_eq!(refusal(world.open().await), (code, None));
        }
    }

    #[tokio::test]
    async fn a_purchase_of_supplies_holds_the_note_until_it_is_canceled() {
        let id = Uuid::now_v7();
        let linked = Some(InvoiceOperation::InputPurchase(id));
        for (operation, opened, status, refused) in [
            (None, true, "registered", true),
            (linked, false, "registered", true),
            (linked, true, "reverted", true),
            (linked, true, "canceled", false),
        ] {
            let mut world = World::new(note(operation), &note_xml(CORN));
            let company_id = world.note.company_id();
            world.deps.finance = Arc::new(FakeFinanceDirectory::default().with_input_purchase(
                company_id,
                opened.then_some(world.note.id()),
                purchase(id, status, opened),
            ));

            let answer = world.open().await;

            if refused {
                assert_eq!(refusal(answer), ("invoice_has_purchase", None), "{status}");
            } else {
                assert_eq!(answer.unwrap().quantity_grams, Some(30_000_000));
            }
        }
    }

    #[tokio::test]
    async fn the_payroll_bill_of_a_note_is_told_only_to_who_reads_payroll() {
        for (granted, hidden) in [(None, true), (Some(PAYROLL_READ), false)] {
            let mut world = World::new(note(None), &note_xml(CORN));
            let company_id = world.note.company_id();
            let bill = TitleRef {
                id: Uuid::now_v7(),
                kind: TitleKind::Payable,
                description: "NF-e 123".to_string(),
                payroll: true,
            };
            world.deps.finance = Arc::new(FakeFinanceDirectory::default().with_title_from_note(
                company_id,
                world.note.id(),
                bill,
            ));
            let granted: Vec<&str> = BOTH.into_iter().chain(granted).collect();

            let refused = world.open_as(&member(company_id, &granted)).await;

            if hidden {
                assert!(matches!(refused, Err(UseCaseError::NotFound("invoice"))));
            } else {
                assert_eq!(refusal(refused), ("invoice_has_title", None));
            }
        }
    }

    #[tokio::test]
    async fn a_note_opens_another_purchase_only_once_the_last_one_is_canceled() {
        let id = Uuid::now_v7();
        let linked = Some(InvoiceOperation::Purchase(id));
        for (operation, opened_from_note, status, refused) in [
            (linked, true, "pending", true),
            (linked, false, "pending", true),
            (None, true, "pending", true),
            (linked, true, "reverted", true),
            (linked, true, "canceled", false),
            (linked, false, "canceled", false),
        ] {
            for (granted, named) in [(None, None), (Some("purchase:read"), Some(id))] {
                let mut world = World::new(note(operation), &note_xml(CORN));
                let company_id = world.note.company_id();
                world.deps.finance = Arc::new(FakeFinanceDirectory::default().with_purchase(
                    company_id,
                    opened_from_note.then_some(world.note.id()),
                    purchase(id, status, opened_from_note),
                ));
                let granted: Vec<&str> = BOTH.into_iter().chain(granted).collect();

                let opened = world.open_as(&member(company_id, &granted)).await;

                if refused {
                    assert_eq!(refusal(opened), ("invoice_has_purchase", named));
                } else {
                    assert_eq!(opened.unwrap().quantity_grams, Some(30_000_000), "{status}");
                }
            }
        }
    }

    #[tokio::test]
    async fn only_a_note_of_another_issuer_opens_a_purchase() {
        let company_id = Uuid::now_v7();
        let received = |data| Invoice::received(company_id, data, None).unwrap();
        let cte = received(ReceivedData {
            kind: InvoiceKind::Cte,
            ..data()
        });
        let own = received(ReceivedData {
            issuer_document: document(COMPANY_CNPJ),
            ..data()
        });
        let issued = Invoice::issued(IssuedDraft {
            company_id,
            number: 7,
            series: 1,
            issuer_document: document(COMPANY_CNPJ),
            issuer_name: "Cerealista".to_string(),
            recipient_document: document(FARMER_CPF),
            issued_on: date("2026-10-15"),
            total: 100,
            sale_id: Uuid::now_v7(),
            environment: NfeEnvironment::Homologation,
            tax_rule_id: Uuid::now_v7(),
            additional_info: None,
        })
        .unwrap();
        for note in [cte, own, issued] {
            let refused = World::new(note, &note_xml(CORN)).open().await;

            assert_eq!(refusal(refused), ("fiscal_invoice_id", None));
        }

        let entry = String::from_utf8(note_xml(CORN))
            .unwrap()
            .replace("<tpNF>1</tpNF>", "<tpNF>0</tpNF>");
        let refused = World::new(note(None), entry.as_bytes()).open().await;

        assert_eq!(refusal(refused), ("fiscal_note_is_entry", None));
    }

    #[tokio::test]
    async fn the_ticket_needs_its_permission_and_one_removed_or_corrected_to_an_exit_is_left_out() {
        let ticket = WeighedTicket {
            id: Uuid::now_v7(),
            code: "48213".to_string(),
            inbound: true,
            weighed_at: "2026-10-28T13:40:00Z".parse().unwrap(),
            final_weight_grams: Some(29_700_000),
        };
        let exit = WeighedTicket {
            inbound: false,
            ..ticket.clone()
        };
        for (granted, at_the_scale, shown) in [
            (vec!["purchase:create", "invoice:read"], Some(&ticket), None),
            (
                vec!["purchase:create", "invoice:read", "ticket:read"],
                Some(&ticket),
                Some(ticket.id),
            ),
            (
                vec!["purchase:create", "invoice:read", "ticket:read"],
                Some(&exit),
                None,
            ),
            (
                vec!["purchase:create", "invoice:read", "ticket:read"],
                None,
                None,
            ),
        ] {
            let mut world = World::new(note(None), b"");
            let company_id = world.note.company_id();
            world.deps.invoices = Arc::new(
                FakeInvoiceRepository::with(vec![world.note.clone()]).with_ticket(
                    world.note.id(),
                    NoteTicket {
                        id: ticket.id,
                        code: ticket.code.clone(),
                    },
                ),
            );
            if let Some(weighed) = at_the_scale {
                world.deps.tickets = Arc::new(
                    FakeTicketDirectory::default().with_weighed(company_id, weighed.clone()),
                );
            }

            let draft = world.open_as(&member(company_id, &granted)).await.unwrap();

            assert_eq!(draft.ticket_id, shown, "{granted:?} {at_the_scale:?}");
        }
    }

    #[tokio::test]
    async fn opening_needs_both_permissions_and_a_note_of_the_company() {
        for granted in [
            vec!["purchase:create"],
            vec!["invoice:read"],
            vec!["invoice_import:create"],
        ] {
            let world = World::new(note(None), &note_xml(CORN));
            let actor = member(world.note.company_id(), &granted);

            let refused = world.open_as(&actor).await;

            assert!(
                matches!(refused, Err(UseCaseError::Forbidden(_))),
                "{granted:?}"
            );
        }

        let missing = World::new(note(None), &note_xml(CORN))
            .open_as(&member(Uuid::now_v7(), &BOTH))
            .await;

        assert!(matches!(missing, Err(UseCaseError::NotFound("invoice"))));
    }

    #[tokio::test]
    async fn a_note_hidden_by_payroll_is_not_found() {
        let id = Uuid::now_v7();
        let world = || {
            let mut world = World::new(note(Some(InvoiceOperation::Title(id))), &note_xml(CORN));
            world.deps.finance = Arc::new(FakeFinanceDirectory::default().with_candidate(
                world.note.company_id(),
                Uuid::now_v7(),
                1,
                OperationRef {
                    kind: OperationKind::Title,
                    id,
                    date: date("2026-10-01"),
                    label: "Folha".to_string(),
                },
                true,
            ));
            world
        };
        let shown = world();
        let who_sees = member(
            shown.note.company_id(),
            &["purchase:create", "invoice:read", PAYROLL_READ],
        );

        let hidden = world().open().await;

        assert!(matches!(hidden, Err(UseCaseError::NotFound("invoice"))));
        assert_eq!(
            refusal(shown.open_as(&who_sees).await),
            ("invoice_linked_to_title", None)
        );
    }
}
