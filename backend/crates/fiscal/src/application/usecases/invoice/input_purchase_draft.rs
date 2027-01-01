use std::collections::HashMap;

use chrono::NaiveDate;
use shared_kernel::nfe::{
    AccessKey, Duplicata, FutureDelivery, NoteDirection, NoteItem, NoteItems,
};
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, Detailed, DetailedStatus, UseCaseError};
use uuid::Uuid;

use super::InvoiceLabels;
use super::detail::{holding_purchase, purchases_of};
use super::future_delivery::{InvoiceNote, kept_note, own_named_notes, sale_notes, trips_of};
use super::payroll::ensure_visible;
use super::purchase_draft::{
    GRAIN, PurchaseDraftDeps, XmlFacts, issuer_partner, kept_xml, labels_of,
    note_of_another_issuer, refuse_entry, refuse_used,
};
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::partner_directory::PartnerRef;
use crate::application::ports::product_catalog::ProductInfo;
use crate::application::ports::ticket_directory::TicketDirectory;
use crate::application::repositories::traits::invoice_repository::{InvoiceRepository, NoteTicket};
use crate::application::usecases::import::confirm::duplicatas_of;
use crate::application::usecases::link_suggestion::read_permission;
use crate::application::usecases::rule;
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::value_objects::invoice::OperationKind;
use crate::enterprise::value_objects::ncm::Ncm;
use crate::enterprise::value_objects::unit_price::{StockQuantities, item_cost};

pub struct InputPurchaseDraftRequest {
    pub id: Uuid,
}

/// An item of the note and what it fills in a line of the purchase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftLine {
    pub item: NoteItem,
    /// Its NCM is only of grain products of the company.
    pub is_grain: bool,
    /// The only product outside grain with its NCM.
    pub product: Option<ProductInfo>,
    pub quantities: StockQuantities,
    pub cost: Option<i64>,
}

/// A delivery of the sale that a purchase in force already has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TripInPurchase {
    pub note_number: String,
    pub kind: OperationKind,
    /// `None` without the permission to read its kind.
    pub purchase_id: Option<Uuid>,
    pub purchased_on: NaiveDate,
}

/// What a note says of the sale for future delivery its purchase may be part of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaleOfNote {
    /// The note of the whole value, itself, or the ones a delivery names: the registers of one sale
    /// wait for each other by them.
    pub keys: Vec<AccessKey>,
    /// The sale's note of a trip.
    pub sale: Option<AccessKey>,
    /// The notes that name this one, of the whole value.
    pub trips: Vec<Uuid>,
}

/// What a supplier's note fills in the purchase of supplies (#184, AC-3 to AC-5 and AC-8). A field
/// the note leaves in doubt is empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputPurchaseDraft {
    pub invoice: Invoice,
    pub labels: InvoiceLabels,
    pub xml: XmlFacts,
    pub supplier: Option<PartnerRef>,
    pub lines: Vec<DraftLine>,
    pub installments: Vec<Duplicata>,
    /// For the note of the whole value of a sale (AC-14).
    pub trips_in_purchases: Vec<TripInPurchase>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputPurchaseDraftResponse {
    pub data: InputPurchaseDraft,
}

pub struct InputPurchaseDraftUseCase {
    deps: PurchaseDraftDeps,
}

impl InputPurchaseDraftUseCase {
    pub fn new(deps: PurchaseDraftDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: InputPurchaseDraftRequest,
    ) -> Result<InputPurchaseDraftResponse, UseCaseError> {
        actor.require("input_purchase:create")?;
        actor.require("invoice:read")?;
        let company_id = actor.company_id();
        let invoices = self.deps.invoices.as_ref();
        let invoice = note_of_another_issuer(&self.deps, actor, request.id).await?;
        let finance = self.deps.finance.as_ref();
        refuse_used(finance, actor, &invoice).await?;
        refuse_tied_note(invoices, self.deps.tickets.as_ref(), actor, invoice.id()).await?;
        invoices.check_month(company_id, invoice.id()).await?;

        let (xml, installments, invoice_note) =
            match kept_xml(&self.deps, company_id, invoice.id()).await? {
                Ok((data, bytes)) => {
                    let storage = self.deps.storage.as_ref();
                    let notes = sale_notes(invoices, storage, company_id, &data, bytes).await?;
                    let installments = duplicatas_of(&data);
                    let xml = XmlFacts {
                        future_delivery: notes.kind,
                        ..XmlFacts::from(data)
                    };
                    (xml, installments, notes.invoice_note)
                }
                Err(items) => {
                    let kept = invoices.duplicatas(company_id, invoice.id()).await?;
                    (XmlFacts::missing(items), kept, None)
                }
            };
        refuse_entry(&xml)?;
        if xml.future_delivery == Some(FutureDelivery::Trip)
            && let Some(sale) = invoice_note
        {
            refuse_bought(invoices, finance, company_id, &sale).await?;
        }
        let trips_in_purchases = if xml.future_delivery == Some(FutureDelivery::Invoice) {
            self.trips_in_purchases(actor, &invoice).await?
        } else {
            Vec::new()
        };

        let labels = labels_of(invoices, &invoice).await?;
        let supplier = issuer_partner(self.deps.partners.as_ref(), &invoice).await?;
        let lines = self.lines(company_id, &xml.items).await?;
        Ok(InputPurchaseDraftResponse {
            data: InputPurchaseDraft {
                invoice,
                labels,
                xml,
                supplier,
                lines,
                installments,
                trips_in_purchases,
            },
        })
    }

    async fn trips_in_purchases(
        &self,
        actor: &Actor,
        sale: &Invoice,
    ) -> Result<Vec<TripInPurchase>, UseCaseError> {
        let (invoices, storage) = (self.deps.invoices.as_ref(), self.deps.storage.as_ref());
        let finance = self.deps.finance.as_ref();
        let mut found = Vec::new();
        for trip in trips_of(invoices, storage, sale).await? {
            let purchases =
                purchases_of(finance, sale.company_id(), trip.id(), trip.operation()).await?;
            let grain = purchases
                .grain
                .map(|purchase| (OperationKind::Purchase, purchase));
            let supplies = purchases
                .supplies
                .map(|purchase| (OperationKind::InputPurchase, purchase));
            let holding = grain.into_iter().chain(supplies);
            for (kind, purchase) in holding.filter(|(_, purchase)| purchase.holds_its_note()) {
                let shown = read_permission(kind).is_some_and(|permission| actor.has(permission));
                found.push(TripInPurchase {
                    note_number: trip.number().to_string(),
                    kind,
                    purchase_id: shown.then_some(purchase.id),
                    purchased_on: purchase.purchased_on,
                });
            }
        }
        Ok(found)
    }

    async fn lines(
        &self,
        company_id: Uuid,
        items: &NoteItems,
    ) -> Result<Vec<DraftLine>, UseCaseError> {
        let NoteItems::Read(items) = items else {
            return Ok(Vec::new());
        };
        let ncm_of = |item: &NoteItem| item.ncm.as_deref().and_then(|ncm| Ncm::new(ncm).ok());
        let mut ncms: Vec<Ncm> = items.iter().filter_map(ncm_of).collect();
        ncms.sort_by(|one, other| one.as_str().cmp(other.as_str()));
        ncms.dedup();
        let products = self.products_by_ncm(company_id, &ncms).await?;
        Ok(items
            .iter()
            .map(|item| {
                let found = ncm_of(item)
                    .and_then(|ncm| products.get(&ncm))
                    .map_or(&[][..], Vec::as_slice);
                let mut supplies = found.iter().filter(|product| product.category != GRAIN);
                let first = supplies.next();
                DraftLine {
                    item: item.clone(),
                    is_grain: first.is_none() && !found.is_empty(),
                    product: first.filter(|_| supplies.next().is_none()).cloned(),
                    quantities: StockQuantities::from(item),
                    cost: item_cost(item),
                }
            })
            .collect())
    }

    async fn products_by_ncm(
        &self,
        company_id: Uuid,
        ncms: &[Ncm],
    ) -> Result<HashMap<Ncm, Vec<ProductInfo>>, UseCaseError> {
        let mut by_ncm: HashMap<Ncm, Vec<ProductInfo>> = HashMap::new();
        if ncms.is_empty() {
            return Ok(by_ncm);
        }
        let taxes = self
            .deps
            .product_taxes
            .products_with_ncms(company_id, ncms)
            .await?;
        let ids: Vec<Uuid> = taxes.iter().map(|(id, _)| *id).collect();
        let mut products: HashMap<Uuid, ProductInfo> = self
            .deps
            .catalog
            .find(company_id, &ids)
            .await?
            .into_iter()
            .map(|product| (product.id, product))
            .collect();
        for (id, ncm) in taxes {
            if let Some(product) = products.remove(&id) {
                by_ncm.entry(ncm).or_default().push(product);
            }
        }
        Ok(by_ncm)
    }
}

/// What a note refuses, besides its own use, when `finance` registers the purchase of supplies it
/// opens (AC-12 and AC-14), and what it says of its sale. It reads the file storage.
pub async fn refuse_supplies(
    invoices: &dyn InvoiceRepository,
    storage: &dyn FileStorage,
    finance: &dyn FinanceDirectory,
    tickets: &dyn TicketDirectory,
    actor: &Actor,
    invoice_id: Uuid,
) -> Result<SaleOfNote, UseCaseError> {
    let company_id = actor.company_id();
    let invoice = invoices
        .find_by_id(company_id, invoice_id)
        .await?
        .ok_or(UseCaseError::NotFound("invoice"))?;
    ensure_visible(finance, actor, &invoice).await?;
    refuse_tied_note(invoices, tickets, actor, invoice_id).await?;
    let Some((note, xml)) = kept_note(invoices, storage, company_id, invoice_id).await? else {
        return Ok(SaleOfNote::default());
    };
    if note.direction == NoteDirection::Inbound {
        return Ok(SaleOfNote::default());
    }
    if note.future_delivery == Some(FutureDelivery::Invoice) {
        let trips = trips_of(invoices, storage, &invoice).await?;
        return Ok(SaleOfNote {
            keys: invoice.access_key().cloned().into_iter().collect(),
            sale: None,
            trips: trips.iter().map(Invoice::id).collect(),
        });
    }
    let keys = own_named_notes(&note, xml.clone()).await?;
    let notes = sale_notes(invoices, storage, company_id, &note, xml).await?;
    let sale = notes
        .invoice_note
        .filter(|_| notes.kind == Some(FutureDelivery::Trip));
    if let Some(sale) = &sale {
        refuse_bought(invoices, finance, company_id, sale).await?;
    }
    Ok(SaleOfNote {
        keys,
        sale: sale.map(|sale| sale.key),
        trips: Vec::new(),
    })
}

/// `refuse_bought` as it is now, for the sale's note of this key, which may have arrived since
/// `refuse_supplies` was asked.
pub async fn refuse_bought_sale(
    invoices: &dyn InvoiceRepository,
    finance: &dyn FinanceDirectory,
    company_id: Uuid,
    sale: AccessKey,
) -> Result<(), UseCaseError> {
    let kept = invoices
        .notes_by_keys(company_id, std::slice::from_ref(&sale))
        .await?;
    let sale = InvoiceNote {
        id: kept
            .iter()
            .find(|note| !note.is_removed())
            .map(|note| note.invoice_id),
        number: sale.parts().number.to_string(),
        key: sale,
    };
    refuse_bought(invoices, finance, company_id, &sale).await
}

/// The ticket already puts the load in the stock (AC-12).
pub async fn refuse_tied_note(
    invoices: &dyn InvoiceRepository,
    tickets: &dyn TicketDirectory,
    actor: &Actor,
    invoice_id: Uuid,
) -> Result<(), UseCaseError> {
    let company_id = actor.company_id();
    let Some(ticket) = invoices.ticket(company_id, invoice_id).await? else {
        return Ok(());
    };
    let removed = tickets.weighed(company_id, ticket.id).await?.is_none();
    Err(has_ticket(actor, &ticket, removed, "registrar a compra"))
}

/// The value of a trip note is in the purchase of its sale's note (AC-14).
async fn refuse_bought(
    invoices: &dyn InvoiceRepository,
    finance: &dyn FinanceDirectory,
    company_id: Uuid,
    sale: &InvoiceNote,
) -> Result<(), UseCaseError> {
    let Some(id) = sale.id else {
        return Ok(());
    };
    let Some(note) = invoices.find_by_id(company_id, id).await? else {
        return Ok(());
    };
    if holding_purchase(finance, company_id, id, note.operation())
        .await?
        .is_none()
    {
        return Ok(());
    }
    Err(rule(
        "invoice_sale_has_purchase",
        &format!(
            "O valor desta nota já está na compra da nota {}. Ligue esta nota à mesma compra.",
            sale.number
        ),
    ))
}

/// Its number and its id are for who reads tickets. One removed has no posting left to undo and no
/// page to open, so its id stays out.
pub(super) fn has_ticket(
    actor: &Actor,
    ticket: &NoteTicket,
    removed: bool,
    purpose: &str,
) -> UseCaseError {
    let reads = actor.has("ticket:read");
    let named = if reads {
        format!("ao ticket {}", ticket.code)
    } else {
        "a um ticket da balança".to_string()
    };
    let (state, undo) = if removed {
        ("foi excluído", "")
    } else {
        (
            "já dá entrada da carga no estoque",
            "tire o ticket do estoque (na página dele, “Desfazer lançamento”) e ",
        )
    };
    let refusal = Detailed::new(
        DetailedStatus::UnprocessableEntity,
        "invoice_has_ticket",
        format!(
            "Esta nota está ligada {named}, que {state}. Para {purpose}, {undo}desligue a nota dele (na página da nota, “Mais ações” e “Desligar do ticket”)."
        ),
    );
    if reads && !removed {
        refusal.with_ticket(ticket.id)
    } else {
        refusal
    }
    .into()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::DomainError;
    use shared_kernel::storage::InMemoryFileStorage;
    use shared_kernel::value_objects::PAYROLL_READ;

    use super::*;
    use crate::application::gateways::fakes::note_reader::FakeNoteReader;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
    use crate::application::ports::fakes::ticket_directory::FakeTicketDirectory;
    use crate::application::ports::finance_directory::{TitleKind, TitleRef};
    use crate::application::ports::ticket_directory::WeighedTicket;
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::repositories::fakes::product_tax_repository::FakeProductTaxRepository;
    use crate::application::usecases::fixtures::{
        COMPANY_CNPJ, date, document, member, product_tax, purchase, received_data,
    };
    use crate::application::usecases::import::tests::{SUPPLIER_CNPJ, nfe_key, xml};
    use crate::enterprise::entities::invoice::ReceivedData;
    use crate::enterprise::value_objects::invoice::{FileKind, InvoiceKind, InvoiceOperation};

    const BOTH: [&str; 2] = ["input_purchase:create", "invoice:read"];
    const FERTILIZER: &str = "31052000";
    const DIESEL: &str = "27101921";
    const NOTE: u32 = 5120;
    const SALE: u32 = 1234;
    const DUPLICATAS: &str = "<cobr><dup><nDup>001</nDup><dVenc>2026-12-12</dVenc><vDup>15750.00</vDup></dup><dup><nDup>002</nDup><dVenc>2027-01-12</dVenc><vDup>15750.00</vDup></dup></cobr>";

    fn item(name: &str, ncm: &str, unit: &str, quantity: &str, price: &str) -> String {
        format!(
            "<det><prod><xProd>{name}</xProd><NCM>{ncm}</NCM><CFOP>5101</CFOP><uCom>{unit}</uCom><qCom>{quantity}</qCom><vUnCom>{price}</vUnCom><uTrib>{unit}</uTrib><qTrib>{quantity}</qTrib></prod></det>"
        )
    }

    /// 10 TON of fertilizer at R$ 2.500,00 and 1.000 L of diesel at R$ 6,00.
    fn supplies() -> String {
        item(
            "FERTILIZANTE 04-14-08",
            FERTILIZER,
            "TON",
            "10.0000",
            "2500.00",
        ) + &item("OLEO DIESEL S10", DIESEL, "L", "1000.0000", "6.00")
    }

    fn note_xml(number: u32, extra: &str) -> Vec<u8> {
        xml(
            &nfe_key(SUPPLIER_CNPJ, number),
            SUPPLIER_CNPJ,
            COMPANY_CNPJ,
            "31500.00",
            1,
            extra,
        )
    }

    fn data(number: u32) -> ReceivedData {
        ReceivedData {
            access_key: Some(nfe_key(SUPPLIER_CNPJ, number)),
            number: number.to_string(),
            issuer_document: document(SUPPLIER_CNPJ),
            issuer_name: "FORNECEDOR EXEMPLO LTDA".to_string(),
            total: 3_150_000,
            ..received_data(1)
        }
    }

    fn note(operation: Option<InvoiceOperation>) -> Invoice {
        Invoice::received(Uuid::now_v7(), data(NOTE), operation).unwrap()
    }

    fn product(id: Uuid, category: &str, unit: &str) -> ProductInfo {
        ProductInfo {
            id,
            name: "Insumo".to_string(),
            category: category.to_string(),
            subcategory: None,
            unit: unit.to_string(),
        }
    }

    struct World {
        note: Invoice,
        deps: PurchaseDraftDeps,
    }

    impl World {
        /// The note kept with this XML and its issuer registered; no product has an NCM.
        fn new(note: Invoice, bytes: &[u8]) -> Self {
            let company_id = note.company_id();
            let supplier = PartnerRef {
                id: Uuid::now_v7(),
                name: "Fornecedor Exemplo".to_string(),
                document: document(SUPPLIER_CNPJ),
                removed: false,
            };
            let deps = PurchaseDraftDeps {
                invoices: Arc::new(FakeInvoiceRepository::with(vec![note.clone()]).with_file(
                    note.id(),
                    FileKind::ReceivedXml,
                    bytes,
                )),
                product_taxes: Arc::new(FakeProductTaxRepository::default()),
                partners: Arc::new(FakePartnerDirectory::default().with_ref(company_id, supplier)),
                finance: Arc::new(FakeFinanceDirectory::default()),
                companies: Arc::new(FakeCompanyDirectory::default().with(company_id, COMPANY_CNPJ)),
                catalog: Arc::new(FakeProductCatalog::default()),
                tickets: Arc::new(FakeTicketDirectory::default()),
                reader: Arc::new(FakeNoteReader::default()),
                storage: Arc::new(InMemoryFileStorage::default()),
            };
            Self { note, deps }
        }

        fn with_products(mut self, products: &[(&str, &ProductInfo)]) -> Self {
            let company_id = self.note.company_id();
            let mut catalog = FakeProductCatalog::default();
            let mut taxes = Vec::new();
            for (ncm, product) in products {
                let mut tax = product_tax(company_id, product.id);
                tax.change(Some(Ncm::new(ncm).unwrap()), None);
                taxes.push(tax);
                catalog = catalog.with_product(company_id, (*product).clone());
            }
            self.deps.catalog = Arc::new(catalog);
            self.deps.product_taxes = Arc::new(FakeProductTaxRepository::with(taxes));
            self
        }

        fn with_finance(mut self, finance: FakeFinanceDirectory) -> Self {
            self.deps.finance = Arc::new(finance);
            self
        }

        async fn open_as(self, actor: &Actor) -> Result<InputPurchaseDraft, UseCaseError> {
            InputPurchaseDraftUseCase::new(self.deps)
                .handle(actor, InputPurchaseDraftRequest { id: self.note.id() })
                .await
                .map(|response| response.data)
        }

        async fn open(self) -> Result<InputPurchaseDraft, UseCaseError> {
            let actor = member(self.note.company_id(), &BOTH);
            self.open_as(&actor).await
        }
    }

    /// The code of a refusal, or the field of an `invalid`, its text, and the purchase it names.
    /// The text of one that names a purchase is left out.
    fn refusal(
        result: Result<InputPurchaseDraft, UseCaseError>,
    ) -> (&'static str, String, Option<Uuid>) {
        match result {
            Err(UseCaseError::Detailed(refusal)) if refusal.code == "invoice_has_ticket" => {
                (refusal.code, refusal.message, refusal.ticket_id)
            }
            Err(UseCaseError::Detailed(detailed)) => {
                let named = detailed.purchase_id.or(detailed.input_purchase_id);
                (detailed.code, String::new(), named)
            }
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => (code, message, None),
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                (field, message, None)
            }
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn each_item_fills_a_line_and_the_duplicatas_the_installments() {
        let fertilizer = product(Uuid::now_v7(), "fertilizer", "kilogram");
        let diesel = product(Uuid::now_v7(), "fuel", "liter");
        let bytes = note_xml(NOTE, &(supplies() + DUPLICATAS));

        let draft = World::new(note(None), &bytes)
            .with_products(&[(DIESEL, &diesel), (FERTILIZER, &fertilizer)])
            .open()
            .await
            .unwrap();

        assert_eq!(draft.supplier.unwrap().name, "Fornecedor Exemplo");
        let [first, second] = &draft.lines[..] else {
            panic!("{:?}", draft.lines);
        };
        assert_eq!(first.item.description, "FERTILIZANTE 04-14-08");
        assert_eq!(first.product, Some(fertilizer));
        assert_eq!(first.quantities.kilogram, Some(10_000_000));
        assert_eq!(first.cost, Some(2_500_000));
        assert_eq!(second.product, Some(diesel));
        assert_eq!(second.quantities.liter, Some(1_000_000));
        assert_eq!(second.cost, Some(600_000));
        let due: Vec<_> = draft
            .installments
            .iter()
            .map(|installment| (installment.due_on, installment.amount))
            .collect();
        assert_eq!(
            due,
            [
                (date("2026-12-12"), 1_575_000),
                (date("2027-01-12"), 1_575_000)
            ]
        );
    }

    #[tokio::test]
    async fn only_one_product_outside_grain_with_the_ncm_is_chosen() {
        let (one, other) = (
            product(Uuid::now_v7(), "fertilizer", "kilogram"),
            product(Uuid::now_v7(), "fertilizer", "kilogram"),
        );
        let grain = product(Uuid::now_v7(), "grain", "kilogram");
        for (products, chosen, is_grain) in [
            (vec![], None, false),
            (vec![(FERTILIZER, &one)], Some(&one), false),
            (vec![(FERTILIZER, &one), (FERTILIZER, &other)], None, false),
            (
                vec![(FERTILIZER, &one), (FERTILIZER, &grain)],
                Some(&one),
                false,
            ),
            (vec![(FERTILIZER, &grain)], None, true),
            (vec![(DIESEL, &one)], None, false),
        ] {
            let bytes = note_xml(NOTE, &item("ADUBO", FERTILIZER, "KG", "10.0000", "2.00"));

            let draft = World::new(note(None), &bytes)
                .with_products(&products)
                .open()
                .await
                .unwrap();

            assert_eq!(draft.lines[0].product.as_ref(), chosen, "{products:?}");
            assert_eq!(draft.lines[0].is_grain, is_grain, "{products:?}");
            assert_eq!(draft.lines[0].quantities.kilogram, Some(10_000));
        }

        let without_ncm = note_xml(NOTE, &item("ADUBO", "0", "KG", "10.0000", "2.00"));
        let draft = World::new(note(None), &without_ncm)
            .with_products(&[(FERTILIZER, &one)])
            .open()
            .await
            .unwrap();

        assert_eq!(draft.lines[0].product, None);
    }

    #[tokio::test]
    async fn a_bag_of_seed_without_its_kilograms_leaves_the_quantity_empty() {
        let seed = product(Uuid::now_v7(), "seed", "kilogram");
        let bytes = note_xml(
            NOTE,
            &item("SEMENTE DE MILHO", "10051000", "SC", "40.0000", "500.00"),
        );

        let draft = World::new(note(None), &bytes)
            .with_products(&[("10051000", &seed)])
            .open()
            .await
            .unwrap();

        let line = &draft.lines[0];
        assert_eq!(line.product, Some(seed));
        assert_eq!(
            line.quantities,
            StockQuantities {
                kilogram: None,
                liter: None,
                unit: None
            }
        );
        assert_eq!(line.cost, Some(2_000_000));
    }

    #[tokio::test]
    async fn a_note_without_its_xml_or_its_items_still_opens() {
        let mut only_pdf = World::new(note(None), b"");
        only_pdf.deps.invoices = Arc::new(FakeInvoiceRepository::with(vec![only_pdf.note.clone()]));
        let odd_item = supplies().replace("<uCom>TON</uCom>", "") + DUPLICATAS;
        for (world, state, installments) in [
            (only_pdf, NoteItems::None, 0),
            (World::new(note(None), b"<NFe/>"), NoteItems::Unreadable, 0),
            (
                World::new(note(None), &note_xml(NOTE, &odd_item)),
                NoteItems::Unreadable,
                2,
            ),
        ] {
            let draft = world.open().await.unwrap();

            assert!(draft.supplier.is_some());
            assert_eq!(draft.invoice.total(), 3_150_000);
            assert_eq!(draft.xml.items, state);
            assert!(draft.lines.is_empty());
            assert_eq!(draft.installments.len(), installments);
        }
    }

    #[tokio::test]
    async fn without_a_readable_xml_the_installments_are_the_ones_kept_with_the_note() {
        let kept = vec![Duplicata {
            position: 1,
            number: Some("001".to_string()),
            due_on: date("2026-12-12"),
            amount: 3_150_000,
        }];
        for (unreadable, state) in [(false, NoteItems::None), (true, NoteItems::Unreadable)] {
            let mut world = World::new(note(None), b"");
            let id = world.note.id();
            let mut invoices = FakeInvoiceRepository::with(vec![world.note.clone()])
                .with_duplicatas(id, kept.clone());
            if unreadable {
                invoices = invoices.with_file(id, FileKind::ReceivedXml, b"<NFe/>");
            }
            world.deps.invoices = Arc::new(invoices);

            let draft = world.open().await.unwrap();

            assert_eq!(draft.xml.items, state);
            assert_eq!(draft.installments, kept);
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
            let note = note(operation);
            let mut finance = FakeFinanceDirectory::default();
            if has_title {
                let bill = TitleRef {
                    id,
                    kind: TitleKind::Payable,
                    description: "NF-e 5120".to_string(),
                    payroll: false,
                };
                finance = finance.with_title_from_note(note.company_id(), note.id(), bill);
            }

            let refused = World::new(note, &note_xml(NOTE, &supplies()))
                .with_finance(finance)
                .open()
                .await;

            assert_eq!(refusal(refused).0, code);
        }
    }

    #[tokio::test]
    async fn a_purchase_in_force_of_grain_or_of_supplies_holds_the_note() {
        let id = Uuid::now_v7();
        let xml = note_xml(NOTE, &supplies());
        for (status, refused) in [("pending", true), ("canceled", false)] {
            for (granted, named) in [(None, None), (Some("purchase:read"), Some(id))] {
                let note = note(Some(InvoiceOperation::Purchase(id)));
                let company_id = note.company_id();
                let finance = FakeFinanceDirectory::default().with_purchase(
                    company_id,
                    None,
                    purchase(id, status, false),
                );
                let granted: Vec<&str> = BOTH.into_iter().chain(granted).collect();

                let opened = World::new(note, &xml)
                    .with_finance(finance)
                    .open_as(&member(company_id, &granted))
                    .await;

                if refused {
                    let (code, _, purchase) = refusal(opened);
                    assert_eq!((code, purchase), ("invoice_has_purchase", named));
                } else {
                    assert_eq!(opened.unwrap().lines.len(), 2);
                }
            }
        }

        let linked = Some(InvoiceOperation::InputPurchase(id));
        for (operation, opened_from_note, status, refused) in [
            (None, true, "registered", true),
            (linked, false, "registered", true),
            (linked, true, "reverted", true),
            (linked, true, "canceled", false),
        ] {
            for (granted, named) in [(None, None), (Some("input_purchase:read"), Some(id))] {
                let note = note(operation);
                let company_id = note.company_id();
                let finance = FakeFinanceDirectory::default().with_input_purchase(
                    company_id,
                    opened_from_note.then_some(note.id()),
                    purchase(id, status, opened_from_note),
                );
                let granted: Vec<&str> = BOTH.into_iter().chain(granted).collect();

                let opened = World::new(note, &xml)
                    .with_finance(finance)
                    .open_as(&member(company_id, &granted))
                    .await;

                if refused {
                    let (code, _, purchase) = refusal(opened);
                    assert_eq!((code, purchase), ("invoice_has_purchase", named));
                } else {
                    assert_eq!(opened.unwrap().lines.len(), 2);
                }
            }
        }
    }

    #[tokio::test]
    async fn the_payroll_bill_of_a_note_is_told_only_to_who_reads_payroll() {
        for (granted, hidden) in [(None, true), (Some(PAYROLL_READ), false)] {
            let note = note(None);
            let company_id = note.company_id();
            let bill = TitleRef {
                id: Uuid::now_v7(),
                kind: TitleKind::Payable,
                description: "NF-e 5120".to_string(),
                payroll: true,
            };
            let finance =
                FakeFinanceDirectory::default().with_title_from_note(company_id, note.id(), bill);
            let granted: Vec<&str> = BOTH.into_iter().chain(granted).collect();

            let refused = World::new(note, &note_xml(NOTE, &supplies()))
                .with_finance(finance)
                .open_as(&member(company_id, &granted))
                .await;

            if hidden {
                assert!(matches!(refused, Err(UseCaseError::NotFound("invoice"))));
            } else {
                assert_eq!(refusal(refused).0, "invoice_has_title");
            }
        }
    }

    #[tokio::test]
    async fn a_note_tied_to_a_ticket_is_refused_and_the_number_is_for_who_reads_tickets() {
        for (granted, named, removed) in [
            (None, false, false),
            (Some("ticket:read"), true, false),
            (Some("ticket:read"), true, true),
        ] {
            let mut world = World::new(note(None), b"");
            let ticket = Uuid::now_v7();
            if !removed {
                world.deps.tickets = Arc::new(FakeTicketDirectory::default().with_weighed(
                    world.note.company_id(),
                    WeighedTicket {
                        id: ticket,
                        code: "48250".to_string(),
                        inbound: true,
                        weighed_at: "2026-10-29T01:30:00Z".parse().unwrap(),
                        final_weight_grams: Some(29_700_000),
                    },
                ));
            }
            world.deps.invoices = Arc::new(
                FakeInvoiceRepository::with(vec![world.note.clone()]).with_ticket(
                    world.note.id(),
                    NoteTicket {
                        id: ticket,
                        code: "48250".to_string(),
                    },
                ),
            );
            let granted: Vec<&str> = BOTH.into_iter().chain(granted).collect();
            let actor = member(world.note.company_id(), &granted);

            let (code, message, id) = refusal(world.open_as(&actor).await);

            assert_eq!(code, "invoice_has_ticket");
            assert_eq!(id, (named && !removed).then_some(ticket));
            assert_eq!(message.contains("48250"), named, "{message}");
            assert_eq!(message.contains("foi excluído"), removed, "{message}");
            assert_eq!(message.contains("“Desfazer lançamento”"), !removed);
            assert!(message.contains("“Desligar do ticket”"));
        }
    }

    /// A trip note and the sale's note it names, when the company has it, with this link.
    fn trip(sale: Option<Option<InvoiceOperation>>) -> World {
        let trip = note(None);
        let named = format!(
            "<finNFe>1</finNFe><NFref><refNFe>{}</refNFe></NFref></ide>",
            nfe_key(SUPPLIER_CNPJ, SALE).as_str()
        );
        let bytes = String::from_utf8(note_xml(NOTE, &supplies().replace("5101", "5117")))
            .unwrap()
            .replace("</ide>", &named);
        let company_id = trip.company_id();
        let sale = sale.map(|link| Invoice::received(company_id, data(SALE), link).unwrap());
        let mut world = World::new(trip.clone(), b"");
        let mut invoices =
            FakeInvoiceRepository::with(sale.iter().cloned().chain([trip.clone()]).collect())
                .with_file(trip.id(), FileKind::ReceivedXml, bytes.as_bytes());
        if let Some(sale) = &sale {
            let whole = note_xml(SALE, &supplies().replace("5101", "5922"));
            invoices = invoices.with_file(sale.id(), FileKind::ReceivedXml, &whole);
        }
        world.deps.invoices = Arc::new(invoices);
        world
    }

    #[tokio::test]
    async fn a_trip_opens_no_purchase_while_its_sale_is_in_one() {
        let id = Uuid::now_v7();
        for (link, in_force) in [
            (InvoiceOperation::InputPurchase(id), true),
            (InvoiceOperation::InputPurchase(id), false),
            (InvoiceOperation::Purchase(id), true),
            (InvoiceOperation::Purchase(id), false),
        ] {
            let world = trip(Some(Some(link)));
            let company_id = world.note.company_id();
            let finance = FakeFinanceDirectory::default();
            let status = if in_force { "reverted" } else { "canceled" };
            let bought = purchase(id, status, false);
            let finance = match link {
                InvoiceOperation::Purchase(_) => finance.with_purchase(company_id, None, bought),
                _ => finance.with_input_purchase(company_id, None, bought),
            };

            let opened = world.with_finance(finance).open().await;

            if in_force {
                assert_eq!(
                    refusal(opened),
                    (
                        "invoice_sale_has_purchase",
                        "O valor desta nota já está na compra da nota 1234. Ligue esta nota à mesma compra."
                            .to_string(),
                        None
                    )
                );
            } else {
                let kind = opened.unwrap().xml.future_delivery;
                assert_eq!(kind, Some(FutureDelivery::Trip));
            }
        }
    }

    /// What `finance` hears of the note when it registers its purchase.
    async fn told_to_finance(world: World, granted: &[&str]) -> Result<SaleOfNote, UseCaseError> {
        let deps = world.deps;
        refuse_supplies(
            deps.invoices.as_ref(),
            deps.storage.as_ref(),
            deps.finance.as_ref(),
            deps.tickets.as_ref(),
            &member(world.note.company_id(), granted),
            world.note.id(),
        )
        .await
    }

    #[tokio::test]
    async fn the_register_hears_the_refusals_of_the_draft() {
        let id = Uuid::now_v7();
        let tied = || {
            let mut world = World::new(note(None), b"");
            let ticket = NoteTicket {
                id: Uuid::now_v7(),
                code: "48250".to_string(),
            };
            world.deps.invoices = Arc::new(
                FakeInvoiceRepository::with(vec![world.note.clone()])
                    .with_ticket(world.note.id(), ticket),
            );
            world
        };
        let bought = || {
            let world = trip(Some(Some(InvoiceOperation::InputPurchase(id))));
            let company_id = world.note.company_id();
            let finance = FakeFinanceDirectory::default().with_input_purchase(
                company_id,
                None,
                purchase(id, "registered", false),
            );
            world.with_finance(finance)
        };
        for (world, draft) in [(tied(), tied()), (bought(), bought())] {
            let told = told_to_finance(world, &BOTH).await.unwrap_err();

            assert_eq!(refusal(Err(told)), refusal(draft.open().await));
        }
        for free in [
            World::new(note(None), &note_xml(NOTE, &supplies())),
            World::new(note(None), b"<NFe/>"),
            trip(None),
            trip(Some(None)),
        ] {
            assert!(told_to_finance(free, &BOTH).await.is_ok());
        }
    }

    /// The sale's note with the notes of other deliveries: one that names it, linked so, and one that
    /// names nothing.
    fn sale_with_trips(link: InvoiceOperation) -> (World, [Invoice; 2]) {
        let company_id = Uuid::now_v7();
        let sale = Invoice::received(company_id, data(SALE), None).unwrap();
        let naming = Invoice::received(company_id, data(NOTE), Some(link)).unwrap();
        let silent = Invoice::received(company_id, data(NOTE + 1), Some(link)).unwrap();
        let named = format!(
            "<finNFe>1</finNFe><NFref><refNFe>{}</refNFe></NFref></ide>",
            nfe_key(SUPPLIER_CNPJ, SALE).as_str()
        );
        let trip = |number| note_xml(number, &supplies().replace("5101", "5117"));
        let its = String::from_utf8(trip(NOTE))
            .unwrap()
            .replace("</ide>", &named);
        let mut world = World::new(sale.clone(), b"");
        let whole = note_xml(SALE, &supplies().replace("5101", "5922"));
        world.deps.invoices = Arc::new(
            FakeInvoiceRepository::with(vec![sale.clone(), naming.clone(), silent.clone()])
                .with_file(sale.id(), FileKind::ReceivedXml, &whole)
                .with_file(naming.id(), FileKind::ReceivedXml, its.as_bytes())
                .with_file(silent.id(), FileKind::ReceivedXml, &trip(NOTE + 1)),
        );
        (world, [naming, silent])
    }

    #[tokio::test]
    async fn the_note_of_the_sale_tells_the_purchases_in_force_of_the_trips_that_name_it() {
        let id = Uuid::now_v7();
        for (status, granted, expected) in [
            ("registered", Some("input_purchase:read"), Some(Some(id))),
            ("registered", None, Some(None)),
            ("reverted", Some("input_purchase:read"), Some(Some(id))),
            ("canceled", Some("input_purchase:read"), None),
        ] {
            let (world, [naming, _]) = sale_with_trips(InvoiceOperation::InputPurchase(id));
            let company_id = world.note.company_id();
            let bought = purchase(id, status, false);
            let purchased_on = bought.purchased_on;
            let finance =
                FakeFinanceDirectory::default().with_input_purchase(company_id, None, bought);
            let granted: Vec<&str> = BOTH.into_iter().chain(granted).collect();
            let actor = member(company_id, &granted);

            let draft = world.with_finance(finance).open_as(&actor).await.unwrap();

            let expected: Vec<TripInPurchase> = expected
                .into_iter()
                .map(|purchase_id| TripInPurchase {
                    note_number: naming.number().to_string(),
                    kind: OperationKind::InputPurchase,
                    purchase_id,
                    purchased_on,
                })
                .collect();
            assert_eq!(draft.trips_in_purchases, expected, "{status}");
        }
    }

    #[tokio::test]
    async fn finance_hears_which_notes_are_of_the_same_sale() {
        let sale_key = nfe_key(SUPPLIER_CNPJ, SALE);
        let (world, [naming, _]) = sale_with_trips(InvoiceOperation::InputPurchase(Uuid::now_v7()));

        let whole = told_to_finance(world, &BOTH).await.unwrap();
        let alone = told_to_finance(trip(None), &BOTH).await.unwrap();
        let ordinary = World::new(note(None), &note_xml(NOTE, &supplies()));
        let ordinary = told_to_finance(ordinary, &BOTH).await.unwrap();

        assert_eq!(
            whole,
            SaleOfNote {
                keys: vec![sale_key.clone()],
                sale: None,
                trips: vec![naming.id()],
            }
        );
        assert_eq!(
            alone,
            SaleOfNote {
                keys: vec![sale_key.clone()],
                sale: Some(sale_key),
                trips: Vec::new(),
            }
        );
        assert_eq!(ordinary, SaleOfNote::default());
    }

    #[tokio::test]
    async fn the_note_of_the_whole_value_and_a_trip_without_its_sale_open() {
        let whole = note_xml(NOTE, &supplies().replace("5101", "5922"));
        for (world, kind) in [
            (World::new(note(None), &whole), FutureDelivery::Invoice),
            (trip(None), FutureDelivery::Trip),
            (trip(Some(None)), FutureDelivery::Trip),
        ] {
            let draft = world.open().await.unwrap();

            assert_eq!(draft.xml.future_delivery, Some(kind));
            assert_eq!(draft.lines.len(), 2);
        }
    }

    #[tokio::test]
    async fn only_a_note_of_another_issuer_opens_a_purchase() {
        let company_id = Uuid::now_v7();
        let received = |data| Invoice::received(company_id, data, None).unwrap();
        let cte = received(ReceivedData {
            kind: InvoiceKind::Cte,
            ..data(NOTE)
        });
        let own = received(ReceivedData {
            issuer_document: document(COMPANY_CNPJ),
            ..data(NOTE)
        });
        let xml = note_xml(NOTE, &supplies());
        for note in [cte, own] {
            let refused = World::new(note, &xml).open().await;

            assert_eq!(refusal(refused).0, "fiscal_invoice_id");
        }

        let entry = String::from_utf8(xml)
            .unwrap()
            .replace("<tpNF>1</tpNF>", "<tpNF>0</tpNF>");
        let refused = World::new(note(None), entry.as_bytes()).open().await;

        assert_eq!(refusal(refused).0, "fiscal_note_is_entry");
    }

    #[tokio::test]
    async fn opening_needs_both_permissions() {
        for granted in [
            vec!["input_purchase:create"],
            vec!["invoice:read"],
            vec!["purchase:create", "invoice:read"],
        ] {
            let world = World::new(note(None), &note_xml(NOTE, &supplies()));
            let actor = member(world.note.company_id(), &granted);

            let refused = world.open_as(&actor).await;

            assert!(
                matches!(refused, Err(UseCaseError::Forbidden(_))),
                "{granted:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_removed_note_another_companys_and_a_hidden_one_are_not_found() {
        let xml = note_xml(NOTE, &supplies());
        let mut removed = note(None);
        removed.remove().unwrap();
        let bill = Uuid::now_v7();
        let of_a_salary = || {
            let note = note(Some(InvoiceOperation::Title(bill)));
            let finance =
                FakeFinanceDirectory::default().with_payroll_title(note.company_id(), bill);
            World::new(note, &xml).with_finance(finance)
        };
        let other_company = member(Uuid::now_v7(), &BOTH);

        for refused in [
            World::new(removed, &xml).open().await,
            World::new(note(None), &xml).open_as(&other_company).await,
            of_a_salary().open().await,
        ] {
            assert!(
                matches!(refused, Err(UseCaseError::NotFound("invoice"))),
                "{refused:?}"
            );
        }

        let shown = of_a_salary();
        let who_sees = member(
            shown.note.company_id(),
            &["input_purchase:create", "invoice:read", PAYROLL_READ],
        );
        assert_eq!(
            refusal(shown.open_as(&who_sees).await).0,
            "invoice_linked_to_title"
        );
    }
}
