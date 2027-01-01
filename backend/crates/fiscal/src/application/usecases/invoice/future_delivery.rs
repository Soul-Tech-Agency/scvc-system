use std::slice;
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::try_join_all;
use shared_kernel::nfe::{self, AccessKey, CompanyRole, FutureDelivery, NfeData, NoteDirection};
use shared_kernel::storage::FileStorage;
use shared_kernel::value_objects::Document;
use shared_kernel::{Actor, PageRequest, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::detail::holding_purchase;
use super::file_content::file_bytes;
use super::payroll::{ensure_visible, hidden_by_payroll};
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::repositories::traits::invoice_repository::{
    InvoiceFilter, InvoiceRepository,
};
use crate::application::usecases::link_suggestion::read_permission;
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::value_objects::invoice::{
    FileKind, InvoiceDirection, InvoiceKind, InvoiceOperation,
};

/// How many of the notes that a note names are looked for: each one kept costs reading its file.
/// A note that names more is a trip only by its own codes.
const MAX_LOOKED_FOR: usize = 20;

/// shortcut: the last notes of the issuer since the sale, each costing the read of its file; a
/// company with more of them from one supplier needs the named keys kept in a table.
const MAX_LATER_NOTES: u32 = 100;

/// As many as the connections `finance` asks through (`connections_apart`, in `app`).
const READS_AT_ONCE: usize = 4;

/// For all of them, well inside the time a request has.
const READ_AT_MOST: Duration = Duration::from_secs(10);

/// The note of the whole value of a sale for future delivery; without `id` when the company doesn't
/// have it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvoiceNote {
    pub id: Option<Uuid>,
    pub number: String,
    pub key: AccessKey,
}

/// Which note of a sale for future delivery a note is, and the invoice note of a trip.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaleNotes {
    pub kind: Option<FutureDelivery>,
    pub invoice_note: Option<InvoiceNote>,
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, UseCaseError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| UseCaseError::Repository(RepositoryError::Unexpected(Box::new(error))))
}

/// What the kept XML of a received note says, and the XML; `None` without one, or with one gone,
/// altered or unreadable. A storage outage is an error.
pub async fn kept_note(
    invoices: &dyn InvoiceRepository,
    storage: &dyn FileStorage,
    company_id: Uuid,
    invoice_id: Uuid,
) -> Result<Option<(NfeData, Vec<u8>)>, UseCaseError> {
    let Some(file) = invoices
        .file(company_id, invoice_id, FileKind::ReceivedXml)
        .await?
    else {
        return Ok(None);
    };
    let xml = match file_bytes(storage, invoice_id, file).await {
        Ok(file) => file.bytes,
        Err(UseCaseError::Repository(_)) => return Ok(None),
        Err(error) => return Err(error),
    };
    blocking(move || nfe::read(&xml).ok().map(|note| (note, xml))).await
}

/// The notes of its own issuer that `note`, read from `xml`, names.
pub async fn own_named_notes(note: &NfeData, xml: Vec<u8>) -> Result<Vec<AccessKey>, UseCaseError> {
    let mut named = blocking(move || nfe::named_notes(&xml)).await?;
    named.retain(|key| {
        let issuer = key.parts().issuer_document();
        issuer.names(&note.issuer.document)
    });
    Ok(named)
}

/// The received notes that name `sale`, the note of the whole value, as its trips (#184, AC-14),
/// whatever their own codes, and the removed ones too: a purchase outlives its note. One that names
/// no note can't be told. When they can't all be read in time it is an error, as an outage of the
/// storage is, never fewer trips.
pub async fn trips_of(
    invoices: &dyn InvoiceRepository,
    storage: &dyn FileStorage,
    sale: &Invoice,
) -> Result<Vec<Invoice>, UseCaseError> {
    tokio::time::timeout(READ_AT_MOST, read_trips(invoices, storage, sale))
        .await
        .map_err(|late| UseCaseError::Gateway {
            service: "file_storage",
            source: Box::new(late),
        })?
}

async fn read_trips(
    invoices: &dyn InvoiceRepository,
    storage: &dyn FileStorage,
    sale: &Invoice,
) -> Result<Vec<Invoice>, UseCaseError> {
    let Some(key) = sale.access_key() else {
        return Ok(Vec::new());
    };
    let company_id = sale.company_id();
    let filter = InvoiceFilter {
        direction: Some(InvoiceDirection::Received),
        kind: Some(InvoiceKind::Nfe),
        document: Some(sale.issuer_document().as_str().to_string()),
        from: Some(sale.issued_on()),
        with_removed: true,
        ..InvoiceFilter::default()
    };
    let page = PageRequest::new(None, Some(MAX_LATER_NOTES))?;
    let later = invoices.list(company_id, &filter, &page).await?.items;
    let mut named = Vec::with_capacity(later.len());
    for notes in later.chunks(READS_AT_ONCE) {
        let mut reads = Vec::with_capacity(notes.len());
        for note in notes {
            reads.push(is_trip_of(invoices, storage, note, key));
        }
        named.extend(try_join_all(reads).await?);
    }
    let trips = later.into_iter().zip(named);
    Ok(trips
        .filter_map(|(note, named)| named.then_some(note))
        .collect())
}

async fn is_trip_of(
    invoices: &dyn InvoiceRepository,
    storage: &dyn FileStorage,
    note: &Invoice,
    sale: &AccessKey,
) -> Result<bool, UseCaseError> {
    let kept = kept_note(invoices, storage, note.company_id(), note.id()).await?;
    let Some((read, xml)) = kept else {
        return Ok(false);
    };
    Ok(read.direction == NoteDirection::Outbound
        && read.future_delivery != Some(FutureDelivery::Invoice)
        && own_named_notes(&read, xml).await?.contains(sale))
}

/// Which note `note`, read from `xml`, is: by the codes of its items, or, for a normal note with
/// other codes, a trip note when it names an invoice note of its issuer that the company has (#109,
/// AC-10). A trip's invoice note is the one it names; of several, the first that the company has.
pub async fn sale_notes(
    invoices: &dyn InvoiceRepository,
    storage: &dyn FileStorage,
    company_id: Uuid,
    note: &NfeData,
    xml: Vec<u8>,
) -> Result<SaleNotes, UseCaseError> {
    let kind = note.future_delivery;
    if kind == Some(FutureDelivery::Invoice) || note.direction == NoteDirection::Inbound {
        return Ok(SaleNotes {
            kind,
            invoice_note: None,
        });
    }
    let mut named = own_named_notes(note, xml).await?;
    if kind.is_none() && named.len() > MAX_LOOKED_FOR {
        return Ok(SaleNotes::default());
    }
    named.truncate(MAX_LOOKED_FOR);
    let live = invoices.notes_by_keys(company_id, &named).await?;
    let (mut unread, mut missing) = (None, None);
    for key in named {
        let id = live
            .iter()
            .find(|kept| !kept.is_removed() && kept.access_key == key)
            .map(|kept| kept.invoice_id);
        let found = InvoiceNote {
            id,
            number: key.parts().number.to_string(),
            key,
        };
        let Some(id) = id else {
            missing.get_or_insert(found);
            continue;
        };
        match kept_note(invoices, storage, company_id, id).await? {
            Some((kept, _)) if kept.future_delivery == Some(FutureDelivery::Invoice) => {
                return Ok(SaleNotes {
                    kind: Some(FutureDelivery::Trip),
                    invoice_note: Some(found),
                });
            }
            Some(_) => {}
            None => {
                unread.get_or_insert(found);
            }
        }
    }
    Ok(SaleNotes {
        kind,
        invoice_note: unread.or(missing).filter(|_| kind.is_some()),
    })
}

/// The kind alone: the notes that `note` names are read only when its own codes don't tell.
pub async fn sale_note_kind(
    invoices: &dyn InvoiceRepository,
    storage: &dyn FileStorage,
    company_id: Uuid,
    note: &NfeData,
    xml: Vec<u8>,
) -> Result<Option<FutureDelivery>, UseCaseError> {
    if note.future_delivery.is_some() {
        return Ok(note.future_delivery);
    }
    let notes = sale_notes(invoices, storage, company_id, note, xml).await?;
    Ok(notes.kind)
}

pub struct FutureDeliveryRequest {
    pub id: Uuid,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FutureDeliveryView {
    pub notes: SaleNotes,
    /// The company's side, by the documents in the XML of any note.
    pub company_role: Option<CompanyRole>,
    /// The purchase that the invoice note is in, for a trip note that is in none.
    pub link_suggestion: Option<InvoiceOperation>,
    /// The two notes are in different purchases of inputs.
    pub another_input_purchase: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FutureDeliveryResponse {
    pub data: FutureDeliveryView,
}

pub struct FutureDeliveryUseCase {
    invoices: Arc<dyn InvoiceRepository>,
    finance: Arc<dyn FinanceDirectory>,
    companies: Arc<dyn CompanyDirectory>,
    storage: Arc<dyn FileStorage>,
}

impl FutureDeliveryUseCase {
    pub fn new(
        invoices: Arc<dyn InvoiceRepository>,
        finance: Arc<dyn FinanceDirectory>,
        companies: Arc<dyn CompanyDirectory>,
        storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            invoices,
            finance,
            companies,
            storage,
        }
    }

    /// The sale for future delivery that a received note belongs to (#109, AC-9 to AC-13).
    pub async fn handle(
        &self,
        actor: &Actor,
        request: FutureDeliveryRequest,
    ) -> Result<FutureDeliveryResponse, UseCaseError> {
        actor.require("invoice:read")?;
        let company_id = actor.company_id();
        let (invoices, finance) = (self.invoices.as_ref(), self.finance.as_ref());
        let storage = self.storage.as_ref();
        let note = invoices
            .find_by_id(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("invoice"))?;
        ensure_visible(finance, actor, &note).await?;
        let mut data = FutureDeliveryView::default();
        if let Some((read, xml)) = kept_note(invoices, storage, company_id, note.id()).await? {
            let documents = self.companies.documents(&[company_id]).await?;
            let documents: Vec<Document> = documents.into_values().collect();
            data.company_role = nfe::company_role(&read, &documents);
            data.notes = sale_notes(invoices, storage, company_id, &read, xml).await?;
        }
        let named = match data.notes.invoice_note.as_ref().and_then(|found| found.id) {
            Some(id) => invoices.find_by_id(company_id, id).await?,
            None => None,
        };
        if let Some(named) = named {
            let hidden = hidden_by_payroll(finance, actor, slice::from_ref(&named)).await?;
            if hidden.is_empty() {
                data.link_suggestion = self.suggestion(actor, &note, &named).await?;
                data.another_input_purchase = in_other_inputs(&note, &named);
            } else {
                data.notes.invoice_note = None;
            }
        }
        Ok(FutureDeliveryResponse { data })
    }

    /// The purchase that `named` is in, for who may link `note`, which has no link, no purchase and
    /// no bill (AC-11).
    async fn suggestion(
        &self,
        actor: &Actor,
        note: &Invoice,
        named: &Invoice,
    ) -> Result<Option<InvoiceOperation>, UseCaseError> {
        if note.operation().is_some() || !actor.has("invoice:update") {
            return Ok(None);
        }
        let purchase = self.purchase_with(named).await?.filter(|purchase| {
            read_permission(purchase.kind()).is_some_and(|permission| actor.has(permission))
        });
        if purchase.is_none() || self.purchase_with(note).await?.is_some() {
            return Ok(None);
        }
        let title = self
            .finance
            .title_by_fiscal_invoice(actor.company_id(), note.id())
            .await?;
        Ok(purchase.filter(|_| title.is_none()))
    }

    /// The one that holds the note.
    async fn purchase_with(
        &self,
        note: &Invoice,
    ) -> Result<Option<InvoiceOperation>, UseCaseError> {
        holding_purchase(
            self.finance.as_ref(),
            note.company_id(),
            note.id(),
            note.operation(),
        )
        .await
    }
}

/// AC-12: each load of grain has its own purchase, so grain isn't compared.
fn in_other_inputs(note: &Invoice, named: &Invoice) -> bool {
    match (note.operation(), named.operation()) {
        (
            Some(InvoiceOperation::InputPurchase(own)),
            Some(InvoiceOperation::InputPurchase(its)),
        ) => own != its,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use shared_kernel::storage::{ByteStream, InMemoryFileStorage, StoredFile};
    use shared_kernel::value_objects::PAYROLL_READ;

    use super::*;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::ports::finance_directory::{OperationRef, TitleKind, TitleRef};
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::usecases::fixtures::{
        COMPANY_CNPJ, date, document, member, purchase, received_data,
    };
    use crate::application::usecases::import::tests::{OTHER_CNPJ, SUPPLIER_CNPJ, nfe_key, xml};
    use crate::enterprise::entities::invoice::ReceivedData;
    use crate::enterprise::value_objects::invoice::OperationKind;

    /// The invoice note.
    const N: u32 = 1234;
    /// The trip note.
    const T: u32 = 1301;
    const LINKS: [&str; 4] = [
        "invoice:read",
        "invoice:update",
        "purchase:read",
        "input_purchase:read",
    ];
    const TRIP: Option<FutureDelivery> = Some(FutureDelivery::Trip);

    fn key(number: u32) -> AccessKey {
        nfe_key(SUPPLIER_CNPJ, number)
    }

    /// The supplier's normal exit note of an item with this code, naming these notes.
    fn file(number: u32, cfop: &str, named: &[AccessKey]) -> Vec<u8> {
        let items = format!("<det><prod><CFOP>{cfop}</CFOP></prod></det>");
        let named: String = named
            .iter()
            .map(|key| format!("<NFref><refNFe>{}</refNFe></NFref>", key.as_str()))
            .collect();
        let bytes = xml(
            &key(number),
            SUPPLIER_CNPJ,
            COMPANY_CNPJ,
            "10000.00",
            1,
            &items,
        );
        String::from_utf8(bytes)
            .unwrap()
            .replace("</ide>", &format!("<finNFe>1</finNFe>{named}</ide>"))
            .into_bytes()
    }

    fn note(company_id: Uuid, number: u32, operation: Option<InvoiceOperation>) -> Invoice {
        let data = ReceivedData {
            access_key: Some(key(number)),
            number: number.to_string(),
            issuer_document: document(SUPPLIER_CNPJ),
            ..received_data(1)
        };
        Invoice::received(company_id, data, operation).unwrap()
    }

    /// The notes a company has, each with its XML, or with only its PDF.
    struct World {
        trip: Invoice,
        invoices: FakeInvoiceRepository,
        finance: FakeFinanceDirectory,
    }

    impl World {
        fn new(trip: Invoice, xml: &[u8], others: &[(&Invoice, Option<Vec<u8>>)]) -> Self {
            let notes = others.iter().map(|(note, _)| (*note).clone());
            let invoices = FakeInvoiceRepository::with(notes.chain([trip.clone()]).collect())
                .with_file(trip.id(), FileKind::ReceivedXml, xml);
            let invoices = others
                .iter()
                .fold(invoices, |invoices, (note, xml)| match xml {
                    Some(xml) => invoices.with_file(note.id(), FileKind::ReceivedXml, xml),
                    None => invoices,
                });
            Self {
                trip,
                invoices,
                finance: FakeFinanceDirectory::default(),
            }
        }

        /// T, a trip note by its code that names N, with these links; the purchases of supplies
        /// among them are in force.
        fn linked(own: Option<InvoiceOperation>, its: Option<InvoiceOperation>) -> (Self, Uuid) {
            let company_id = Uuid::now_v7();
            let invoice_note = note(company_id, N, its);
            let mut world = Self::new(
                note(company_id, T, own),
                &file(T, "5117", &[key(N)]),
                &[(&invoice_note, Some(file(N, "5922", &[])))],
            );
            for link in [own, its].into_iter().flatten() {
                if let InvoiceOperation::InputPurchase(id) = link {
                    world.finance = world.finance.with_input_purchase(
                        company_id,
                        None,
                        purchase(id, "registered", false),
                    );
                }
            }
            (world, invoice_note.id())
        }

        async fn seen_by(self, actor: &Actor) -> Result<FutureDeliveryView, UseCaseError> {
            FutureDeliveryUseCase::new(
                Arc::new(self.invoices),
                Arc::new(self.finance),
                Arc::new(
                    FakeCompanyDirectory::default().with(self.trip.company_id(), COMPANY_CNPJ),
                ),
                Arc::new(InMemoryFileStorage::default()),
            )
            .handle(actor, FutureDeliveryRequest { id: self.trip.id() })
            .await
            .map(|response| response.data)
        }

        async fn seen(self) -> FutureDeliveryView {
            let actor = member(self.trip.company_id(), &LINKS);
            self.seen_by(&actor).await.unwrap()
        }
    }

    fn named(id: Option<Uuid>) -> Option<InvoiceNote> {
        Some(InvoiceNote {
            id,
            number: N.to_string(),
            key: key(N),
        })
    }

    /// What a note with this `finNFe` and this code, naming N, says, when the company has N.
    async fn of_purpose(purpose: u8, cfop: &str) -> SaleNotes {
        let company_id = Uuid::now_v7();
        let kept = note(company_id, N, None);
        let xml = String::from_utf8(file(T, cfop, &[key(N)]))
            .unwrap()
            .replace("<finNFe>1</finNFe>", &format!("<finNFe>{purpose}</finNFe>"));
        let others = [(&kept, Some(file(N, "5922", &[])))];
        World::new(note(company_id, T, None), xml.as_bytes(), &others)
            .seen()
            .await
            .notes
    }

    /// What a note with this code, naming N, says, when the company has these notes.
    async fn naming_n(
        cfop: &str,
        company_id: Uuid,
        others: &[(&Invoice, Option<Vec<u8>>)],
    ) -> SaleNotes {
        let trip = note(company_id, T, None);
        World::new(trip, &file(T, cfop, &[key(N)]), others)
            .seen()
            .await
            .notes
    }

    #[tokio::test]
    async fn a_trip_note_shows_the_invoice_note_it_names() {
        let company_id = Uuid::now_v7();
        let kept = note(company_id, N, None);
        let id = Some(kept.id());

        for (others, expected) in [
            (vec![(&kept, Some(file(N, "5922", &[])))], named(id)),
            (vec![(&kept, None)], named(id)),
            (vec![(&kept, Some(b"another file".to_vec()))], named(id)),
            (vec![(&kept, Some(file(N, "5102", &[])))], None),
            (vec![], named(None)),
        ] {
            let notes = naming_n("5117", company_id, &others).await;

            assert_eq!(notes.kind, TRIP);
            assert_eq!(notes.invoice_note, expected, "{others:?}");
        }
    }

    #[tokio::test]
    async fn a_note_with_another_code_is_a_trip_only_by_an_invoice_note_the_company_has() {
        let company_id = Uuid::now_v7();
        let kept = note(company_id, N, None);

        let trip = naming_n("6107", company_id, &[(&kept, Some(file(N, "6922", &[])))]).await;
        assert_eq!(
            (trip.kind, trip.invoice_note),
            (TRIP, named(Some(kept.id())))
        );

        for others in [
            vec![],
            vec![(&kept, None)],
            vec![(&kept, Some(file(N, "5102", &[])))],
            vec![(&kept, Some(file(N, "5117", &[])))],
        ] {
            let notes = naming_n("6107", company_id, &others).await;

            assert_eq!(notes, SaleNotes::default(), "{others:?}");
        }
    }

    #[tokio::test]
    async fn a_complementary_note_is_neither_note_of_the_sale() {
        for cfop in ["5949", "6107", "5117", "5922"] {
            assert_eq!(of_purpose(2, cfop).await, SaleNotes::default(), "{cfop}");
        }
    }

    #[tokio::test]
    async fn a_return_note_is_no_trip_by_the_note_it_names() {
        assert_eq!(of_purpose(4, "5949").await, SaleNotes::default());
    }

    #[tokio::test]
    async fn an_entry_note_and_one_that_names_another_issuer_s_are_no_trip() {
        let company_id = Uuid::now_v7();
        let kept = note(company_id, N, None);
        let others = [(&kept, Some(file(N, "5922", &[])))];
        let entry = String::from_utf8(file(T, "6107", &[key(N)]))
            .unwrap()
            .replace("<tpNF>1</tpNF>", "<tpNF>0</tpNF>")
            .into_bytes();
        let foreign = [nfe_key(OTHER_CNPJ, N)];

        for (xml, kind) in [
            (entry, None),
            (file(T, "6107", &foreign), None),
            (file(T, "5117", &foreign), TRIP),
            (file(T, "5117", &[]), TRIP),
            (file(T, "5102", &[]), None),
        ] {
            let trip = note(company_id, T, None);
            let notes = World::new(trip, &xml, &others).seen().await.notes;

            assert_eq!((notes.kind, notes.invoice_note), (kind, None));
        }
    }

    #[tokio::test]
    async fn an_invoice_note_removed_or_of_another_company_is_not_in_the_system() {
        let company_id = Uuid::now_v7();
        let mut removed = note(company_id, N, None);
        removed.remove().unwrap();
        let foreign = note(Uuid::now_v7(), N, None);

        for invoice_note in [&removed, &foreign] {
            let others = [(invoice_note, Some(file(N, "5922", &[])))];

            let by_code = naming_n("5117", company_id, &others).await;
            let by_name = naming_n("6107", company_id, &others).await;

            assert_eq!(by_code.invoice_note, named(None));
            assert_eq!(by_name, SaleNotes::default());
        }
    }

    #[tokio::test]
    async fn an_invoice_note_names_no_other() {
        let company_id = Uuid::now_v7();
        let kept = note(company_id, N, None);

        let notes = naming_n("5922", company_id, &[(&kept, Some(file(N, "5922", &[])))]).await;

        assert_eq!(notes.kind, Some(FutureDelivery::Invoice));
        assert_eq!(notes.invoice_note, None);
    }

    #[tokio::test]
    async fn of_several_notes_named_the_first_invoice_note_the_company_has_is_shown() {
        let company_id = Uuid::now_v7();
        let (paper, ordinary) = (note(company_id, 2, None), note(company_id, 3, None));
        let (first, second) = (note(company_id, N, None), note(company_id, 5, None));
        let trip = note(company_id, T, None);
        let xml = file(T, "6107", &[key(1), key(2), key(3), key(N), key(5)]);

        let notes = World::new(
            trip,
            &xml,
            &[
                (&paper, None),
                (&ordinary, Some(file(3, "5102", &[]))),
                (&first, Some(file(N, "5922", &[]))),
                (&second, Some(file(5, "5922", &[]))),
            ],
        )
        .seen()
        .await
        .notes;

        assert_eq!(
            (notes.kind, notes.invoice_note),
            (TRIP, named(Some(first.id())))
        );
    }

    #[tokio::test]
    async fn a_note_that_names_too_many_is_a_trip_only_by_its_own_codes() {
        let company_id = Uuid::now_v7();
        let kept = note(company_id, N, None);
        let others = [(&kept, Some(file(N, "5922", &[])))];
        let keys: Vec<AccessKey> = (N..).take(MAX_LOOKED_FOR + 1).map(key).collect();
        let found = named(Some(kept.id()));

        for (cfop, named, kind, invoice_note) in [
            ("6107", &keys[1..], None, None),
            ("6107", &keys[..MAX_LOOKED_FOR], TRIP, found.clone()),
            ("6107", &keys[..], None, None),
            ("5117", &keys[..], TRIP, found),
        ] {
            let trip = note(company_id, T, None);
            let notes = World::new(trip, &file(T, cfop, named), &others)
                .seen()
                .await
                .notes;

            assert_eq!((notes.kind, notes.invoice_note), (kind, invoice_note));
        }
    }

    #[tokio::test]
    async fn the_purchase_of_the_invoice_note_is_suggested() {
        let id = Uuid::now_v7();
        let (grain, inputs) = (
            InvoiceOperation::Purchase(id),
            InvoiceOperation::InputPurchase(id),
        );
        for (its, purchase, suggested) in [
            (Some(inputs), None, Some(inputs)),
            (
                Some(grain),
                Some((purchase(id, "priced", false), false)),
                Some(grain),
            ),
            (
                None,
                Some((purchase(id, "pending", true), true)),
                Some(grain),
            ),
            (
                Some(grain),
                Some((purchase(id, "canceled", false), false)),
                None,
            ),
            (Some(InvoiceOperation::Sale(id)), None, None),
            (Some(InvoiceOperation::Freight(id)), None, None),
            (Some(InvoiceOperation::Title(id)), None, None),
            (None, None, None),
        ] {
            let (mut world, invoice_note) = World::linked(None, its);
            if let Some((purchase, opened)) = purchase {
                world.finance = world.finance.with_purchase(
                    world.trip.company_id(),
                    opened.then_some(invoice_note),
                    purchase,
                );
            }

            let seen = world.seen().await;

            assert_eq!(seen.link_suggestion, suggested, "{its:?}");
            assert_eq!(seen.notes.invoice_note, named(Some(invoice_note)));
        }
    }

    #[tokio::test]
    async fn the_purchase_of_supplies_is_suggested_before_its_link_arrives_and_not_once_canceled() {
        let id = Uuid::now_v7();
        let inputs = InvoiceOperation::InputPurchase(id);
        for (its, status, suggested) in [
            (None, "registered", Some(inputs)),
            (Some(inputs), "reverted", Some(inputs)),
            (Some(inputs), "canceled", None),
        ] {
            let (mut world, invoice_note) = World::linked(None, its);
            world.finance = FakeFinanceDirectory::default().with_input_purchase(
                world.trip.company_id(),
                Some(invoice_note),
                purchase(id, status, true),
            );

            assert_eq!(world.seen().await.link_suggestion, suggested, "{status}");
        }
    }

    #[tokio::test]
    async fn a_trip_note_with_a_link_a_purchase_or_a_bill_of_its_own_gets_no_suggestion() {
        let inputs = InvoiceOperation::InputPurchase(Uuid::now_v7());
        let (with_link, _) =
            World::linked(Some(InvoiceOperation::Sale(Uuid::now_v7())), Some(inputs));
        let (mut with_purchase, _) = World::linked(None, Some(inputs));
        let (company_id, id) = (with_purchase.trip.company_id(), with_purchase.trip.id());
        with_purchase.finance = with_purchase.finance.with_purchase(
            company_id,
            Some(id),
            purchase(Uuid::now_v7(), "pending", true),
        );
        let (mut with_bill, _) = World::linked(None, Some(inputs));
        let (company_id, id) = (with_bill.trip.company_id(), with_bill.trip.id());
        with_bill.finance = with_bill.finance.with_title_from_note(
            company_id,
            id,
            TitleRef {
                id: Uuid::now_v7(),
                kind: TitleKind::Payable,
                description: "NF-e 1301".to_string(),
                payroll: false,
            },
        );

        for world in [with_link, with_purchase, with_bill] {
            assert_eq!(world.seen().await.link_suggestion, None);
        }
    }

    #[tokio::test]
    async fn the_suggestion_is_for_who_links_notes_and_reads_that_purchase() {
        for (granted, suggested) in [
            (
                vec!["invoice:read", "invoice:update", "input_purchase:read"],
                true,
            ),
            (
                vec!["invoice:read", "invoice:update", "purchase:read"],
                false,
            ),
            (vec!["invoice:read", "input_purchase:read"], false),
        ] {
            let inputs = InvoiceOperation::InputPurchase(Uuid::now_v7());
            let (world, invoice_note) = World::linked(None, Some(inputs));
            let actor = member(world.trip.company_id(), &granted);

            let seen = world.seen_by(&actor).await.unwrap();

            assert_eq!(
                seen.link_suggestion,
                suggested.then_some(inputs),
                "{granted:?}"
            );
            assert_eq!(seen.notes.invoice_note, named(Some(invoice_note)));
        }
    }

    #[tokio::test]
    async fn two_purchases_of_inputs_are_told_and_two_of_grain_are_not() {
        let (one, other) = (Uuid::now_v7(), Uuid::now_v7());
        let inputs = InvoiceOperation::InputPurchase;
        let grain = InvoiceOperation::Purchase;
        for (own, its, told) in [
            (Some(inputs(one)), Some(inputs(other)), true),
            (Some(inputs(one)), Some(inputs(one)), false),
            (Some(grain(one)), Some(grain(other)), false),
            (Some(inputs(one)), Some(grain(other)), false),
            (None, Some(inputs(other)), false),
            (Some(inputs(one)), None, false),
        ] {
            let (world, _) = World::linked(own, its);

            let seen = world.seen().await;

            assert_eq!(seen.another_input_purchase, told, "{own:?} {its:?}");
        }
    }

    #[tokio::test]
    async fn the_side_of_the_company_comes_from_the_xml_of_any_note() {
        let company_id = Uuid::now_v7();
        for (issuer, recipient, role) in [
            (SUPPLIER_CNPJ, COMPANY_CNPJ, Some(CompanyRole::Recipient)),
            (COMPANY_CNPJ, SUPPLIER_CNPJ, Some(CompanyRole::Issuer)),
            (SUPPLIER_CNPJ, OTHER_CNPJ, None),
        ] {
            let bytes = xml(&nfe_key(issuer, T), issuer, recipient, "10000.00", 1, "");

            let seen = World::new(note(company_id, T, None), &bytes, &[])
                .seen()
                .await;

            assert_eq!(seen.company_role, role, "{issuer} {recipient}");
            assert_eq!(seen.notes, SaleNotes::default());
        }
    }

    #[tokio::test]
    async fn a_note_of_a_salary_is_only_shown_to_who_sees_salaries() {
        let salary = Uuid::now_v7();
        let bill = Some(InvoiceOperation::Title(salary));
        for (own, its) in [(bill, None), (None, bill)] {
            for (granted, sees) in [
                (vec!["invoice:read", PAYROLL_READ], true),
                (vec!["invoice:read"], false),
            ] {
                let (mut world, invoice_note) = World::linked(own, its);
                let company_id = world.trip.company_id();
                let title = OperationRef {
                    kind: OperationKind::Title,
                    id: salary,
                    date: date("2026-10-01"),
                    label: "Folha outubro".to_string(),
                };
                world.finance =
                    world
                        .finance
                        .with_candidate(company_id, Uuid::now_v7(), 1, title, true);

                let seen = world.seen_by(&member(company_id, &granted)).await;

                match (sees, own.is_some()) {
                    (true, _) => {
                        assert_eq!(seen.unwrap().notes.invoice_note, named(Some(invoice_note)))
                    }
                    (false, true) => {
                        assert!(matches!(seen, Err(UseCaseError::NotFound("invoice"))));
                    }
                    (false, false) => assert_eq!(seen.unwrap().notes.invoice_note, None),
                }
            }
        }
    }

    #[tokio::test]
    async fn it_needs_the_permission_and_a_note_of_the_company() {
        let (world, _) = World::linked(None, None);
        let actor = member(
            world.trip.company_id(),
            &["invoice:update", "purchase:read"],
        );
        let refused = world.seen_by(&actor).await;
        let (world, _) = World::linked(None, None);
        let foreign = world.seen_by(&member(Uuid::now_v7(), &LINKS)).await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Forbidden("invoice:read"))
        ));
        assert!(matches!(foreign, Err(UseCaseError::NotFound("invoice"))));
    }

    #[tokio::test]
    async fn a_note_without_a_readable_xml_says_nothing_and_a_storage_outage_is_an_error() {
        let company_id = Uuid::now_v7();
        let trip = note(company_id, T, None);
        let storage = InMemoryFileStorage::default();
        storage.insert("trip", &file(T, "5117", &[]));
        let storage = Arc::new(storage);
        let ask = |invoices: FakeInvoiceRepository| {
            let usecase = FutureDeliveryUseCase::new(
                Arc::new(invoices),
                Arc::new(FakeFinanceDirectory::default()),
                Arc::new(FakeCompanyDirectory::default()),
                storage.clone(),
            );
            let id = trip.id();
            async move {
                usecase
                    .handle(&member(company_id, &LINKS), FutureDeliveryRequest { id })
                    .await
                    .map(|response| response.data)
            }
        };
        let kept = || FakeInvoiceRepository::with(vec![trip.clone()]);
        let in_bucket = |key: &str| {
            kept().with_stored_file(trip.id(), FileKind::ReceivedXml, key, &file(T, "5117", &[]))
        };

        let only_pdf = ask(kept()).await.unwrap();
        let unreadable = ask(kept().with_file(trip.id(), FileKind::ReceivedXml, b"another file"))
            .await
            .unwrap();
        let gone = ask(in_bucket("gone")).await.unwrap();
        let read = ask(in_bucket("trip")).await.unwrap();
        storage.fail_gets(true);
        let outage = ask(in_bucket("trip")).await;

        for says_nothing in [only_pdf, unreadable, gone] {
            assert_eq!(says_nothing, FutureDeliveryView::default());
        }
        assert_eq!(read.notes.kind, TRIP);
        assert!(matches!(outage, Err(UseCaseError::Gateway { .. })));
    }
    struct StalledStorage(InMemoryFileStorage);

    #[async_trait]
    impl FileStorage for StalledStorage {
        async fn put(&self, key: &str, body: ByteStream) -> Result<(), UseCaseError> {
            self.0.put(key, body).await
        }

        async fn get(&self, _key: &str) -> Result<Option<StoredFile>, UseCaseError> {
            std::future::pending().await
        }

        async fn delete(&self, key: &str) -> Result<(), UseCaseError> {
            self.0.delete(key).await
        }

        async fn delete_prefix(&self, prefix: &str) -> Result<u64, UseCaseError> {
            self.0.delete_prefix(prefix).await
        }
    }

    #[tokio::test]
    async fn every_note_that_names_the_sale_is_its_trip_also_a_removed_one() {
        let company_id = Uuid::now_v7();
        let sale = note(company_id, N, None);
        let mut notes: Vec<Invoice> = (T..)
            .take(READS_AT_ONCE * 2 + 1)
            .map(|number| note(company_id, number, None))
            .collect();
        notes[0].remove().unwrap();
        let silent = notes[1].id();
        let invoices = notes.iter().zip(T..).fold(
            FakeInvoiceRepository::with([&notes[..], slice::from_ref(&sale)].concat()),
            |invoices, (kept, number)| {
                let named = if kept.id() == silent { N + 1 } else { N };
                let xml = file(number, "5117", &[key(named)]);
                invoices.with_file(kept.id(), FileKind::ReceivedXml, &xml)
            },
        );

        let trips = trips_of(&invoices, &InMemoryFileStorage::default(), &sale)
            .await
            .unwrap();

        let mut found: Vec<Uuid> = trips.iter().map(Invoice::id).collect();
        let mut expected: Vec<Uuid> = notes.iter().map(Invoice::id).collect();
        expected.retain(|id| *id != silent);
        found.sort();
        expected.sort();
        assert_eq!(found, expected);
    }

    #[tokio::test(start_paused = true)]
    async fn trips_that_cannot_all_be_read_are_an_error_and_never_fewer_trips() {
        let company_id = Uuid::now_v7();
        let (sale, trip) = (note(company_id, N, None), note(company_id, T, None));
        let invoices = FakeInvoiceRepository::with(vec![sale.clone(), trip.clone()])
            .with_stored_file(
                trip.id(),
                FileKind::ReceivedXml,
                "trip",
                &file(T, "5117", &[key(N)]),
            );
        let down = InMemoryFileStorage::default();
        down.fail_gets(true);
        let stalled = StalledStorage(InMemoryFileStorage::default());

        for storage in [&down as &dyn FileStorage, &stalled] {
            let unread = trips_of(&invoices, storage, &sale).await;

            assert!(matches!(unread, Err(UseCaseError::Gateway { .. })));
        }
    }
}
