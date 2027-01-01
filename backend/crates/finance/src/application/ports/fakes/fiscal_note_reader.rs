use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::nfe::{AccessKey, FutureDelivery, NoteDirection, NoteReading};
use shared_kernel::{Actor, Detailed, UseCaseError};
use uuid::Uuid;

use crate::application::ports::fiscal_note_reader::{FiscalNoteReader, NoteForTitle, NoteSale};

/// Every note is an ordinary exit until a test says otherwise.
#[derive(Default)]
pub struct FakeFiscalNoteReader {
    notes: Mutex<HashMap<(Uuid, Uuid), NoteForTitle>>,
    readings: Mutex<HashMap<Uuid, Option<NoteReading>>>,
    refused_supplies: Mutex<HashMap<Uuid, Detailed>>,
    tied: Mutex<HashMap<Uuid, Detailed>>,
    sales: Mutex<HashMap<Uuid, NoteSale>>,
    bought: Mutex<HashMap<AccessKey, Detailed>>,
}

impl FakeFiscalNoteReader {
    pub fn insert(&self, company_id: Uuid, note: NoteForTitle) {
        self.notes
            .lock()
            .unwrap()
            .insert((company_id, note.invoice_id), note);
    }

    pub fn change(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
        apply: impl FnOnce(&mut NoteForTitle),
    ) {
        if let Some(note) = self
            .notes
            .lock()
            .unwrap()
            .get_mut(&(company_id, invoice_id))
        {
            apply(note);
        }
    }

    pub fn set_direction(&self, invoice_id: Uuid, direction: Option<NoteDirection>) {
        self.set_reading(invoice_id, direction, None);
    }

    pub fn set_future_delivery(&self, invoice_id: Uuid, kind: FutureDelivery) {
        self.set_reading(invoice_id, Some(NoteDirection::Outbound), Some(kind));
    }

    /// A ticket tied after `refuse_supplies` was asked.
    pub fn tie_late(&self, invoice_id: Uuid, refusal: Detailed) {
        self.tied.lock().unwrap().insert(invoice_id, refusal);
    }

    pub fn of_sale(&self, invoice_id: Uuid, sale: NoteSale) {
        self.sales.lock().unwrap().insert(invoice_id, sale);
    }

    /// The sale's note entered a purchase after `refuse_supplies` was asked.
    pub fn buy_late(&self, sale: AccessKey, refusal: Detailed) {
        self.bought.lock().unwrap().insert(sale, refusal);
    }

    pub fn refuse_supplies_of(&self, invoice_id: Uuid, refusal: Detailed) {
        self.refused_supplies
            .lock()
            .unwrap()
            .insert(invoice_id, refusal);
    }

    fn set_reading(
        &self,
        invoice_id: Uuid,
        direction: Option<NoteDirection>,
        future_delivery: Option<FutureDelivery>,
    ) {
        self.readings.lock().unwrap().insert(
            invoice_id,
            direction.map(|direction| NoteReading {
                direction,
                future_delivery,
            }),
        );
    }
}

#[async_trait]
impl FiscalNoteReader for FakeFiscalNoteReader {
    async fn refuse_tied(&self, _actor: &Actor, invoice_id: Uuid) -> Result<(), UseCaseError> {
        match self.tied.lock().unwrap().get(&invoice_id) {
            Some(refusal) => Err(refusal.clone().into()),
            None => Ok(()),
        }
    }

    async fn refuse_supplies(
        &self,
        _actor: &Actor,
        invoice_id: Uuid,
    ) -> Result<NoteSale, UseCaseError> {
        if let Some(refusal) = self.refused_supplies.lock().unwrap().get(&invoice_id) {
            return Err(refusal.clone().into());
        }
        let sales = self.sales.lock().unwrap();
        Ok(sales.get(&invoice_id).cloned().unwrap_or_default())
    }

    async fn refuse_bought(&self, _company_id: Uuid, sale: &AccessKey) -> Result<(), UseCaseError> {
        match self.bought.lock().unwrap().get(sale) {
            Some(refusal) => Err(refusal.clone().into()),
            None => Ok(()),
        }
    }

    async fn note_for_title(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Option<NoteForTitle>, UseCaseError> {
        Ok(self
            .notes
            .lock()
            .unwrap()
            .get(&(company_id, invoice_id))
            .cloned())
    }

    async fn reading(
        &self,
        _company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Option<NoteReading>, UseCaseError> {
        Ok(self
            .readings
            .lock()
            .unwrap()
            .get(&invoice_id)
            .copied()
            .unwrap_or(Some(NoteReading {
                direction: NoteDirection::Outbound,
                future_delivery: None,
            })))
    }
}
