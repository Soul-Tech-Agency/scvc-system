pub mod get;
pub mod list;
pub mod purge;
pub mod register;
pub mod remove;
pub mod update;

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::clock::Clock;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::repositories::traits::{DryerRepository, ShiftRepository, SiloRepository};
use crate::enterprise::entities::dryer::Dryer;
use crate::enterprise::entities::shift::{Reading, ReadingValues, Shift};

pub const PERSONAL_FIELDS: [&str; 2] = ["/helper_name", "/notes"];
const MAX_READINGS: usize = 25;
const READING_FIELDS: [&str; 7] = [
    "read_at",
    "moisture_in",
    "moisture_out",
    "temperatures.0",
    "temperatures.1",
    "temperatures.2",
    "silo_id",
];

#[derive(Clone)]
pub struct ShiftSources {
    pub shift_repository: Arc<dyn ShiftRepository>,
    pub dryer_repository: Arc<dyn DryerRepository>,
    pub silo_repository: Arc<dyn SiloRepository>,
    pub membership_directory: Arc<dyn MembershipDirectory>,
    pub product_catalog: Arc<dyn ProductCatalog>,
    pub clock: Arc<dyn Clock>,
}

#[derive(Debug, Default)]
pub struct ShiftLabels {
    dryers: HashMap<Uuid, Dryer>,
    operators: HashMap<Uuid, String>,
    products: HashMap<Uuid, String>,
    silos: HashMap<Uuid, String>,
}

pub struct ShiftResponse {
    pub data: Shift,
    pub labels: ShiftLabels,
}

impl ShiftLabels {
    pub fn dryer(&self, id: Uuid) -> Option<&Dryer> {
        self.dryers.get(&id)
    }

    pub fn operator_name(&self, id: Uuid) -> Option<&str> {
        self.operators.get(&id).map(String::as_str)
    }

    pub fn product_name(&self, id: Uuid) -> Option<&str> {
        self.products.get(&id).map(String::as_str)
    }

    pub fn silo_name(&self, id: Uuid) -> Option<&str> {
        self.silos.get(&id).map(String::as_str)
    }
}

fn unique(ids: impl Iterator<Item = Uuid>) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = ids.collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

impl ShiftSources {
    pub fn today(&self) -> NaiveDate {
        self.clock.now().with_timezone(&Sao_Paulo).date_naive()
    }

    pub fn now(&self) -> DateTime<Utc> {
        self.clock.now()
    }

    pub async fn labels(
        &self,
        company_id: Uuid,
        shifts: &[&Shift],
    ) -> Result<ShiftLabels, UseCaseError> {
        if shifts.is_empty() {
            return Ok(ShiftLabels::default());
        }
        let dryer_ids = unique(shifts.iter().map(|shift| shift.dryer_id()));
        let operator_ids = unique(shifts.iter().map(|shift| shift.operator_user_id()));
        let product_ids = unique(shifts.iter().filter_map(|shift| shift.product_id()));
        let silo_ids = unique(
            shifts
                .iter()
                .flat_map(|shift| shift.readings())
                .filter_map(|reading| reading.values().silo_id),
        );
        let products = if product_ids.is_empty() {
            Vec::new()
        } else {
            self.product_catalog.find(company_id, &product_ids).await?
        };
        let silos = if silo_ids.is_empty() {
            Vec::new()
        } else {
            self.silo_repository
                .find_many(company_id, &silo_ids)
                .await?
        };
        Ok(ShiftLabels {
            dryers: self
                .dryer_repository
                .find_many(company_id, &dryer_ids)
                .await?
                .into_iter()
                .map(|dryer| (dryer.id(), dryer))
                .collect(),
            operators: self
                .membership_directory
                .names(company_id, &operator_ids)
                .await?,
            products: products
                .into_iter()
                .map(|product| (product.id, product.name))
                .collect(),
            silos: silos
                .into_iter()
                .map(|silo| (silo.id(), silo.name().to_string()))
                .collect(),
        })
    }

    pub async fn respond(&self, shift: Shift) -> Result<ShiftResponse, UseCaseError> {
        let labels = self.labels(shift.company_id(), &[&shift]).await?;
        Ok(ShiftResponse {
            data: shift,
            labels,
        })
    }

    pub async fn active_shift(&self, company_id: Uuid, id: Uuid) -> Result<Shift, UseCaseError> {
        self.shift_repository
            .find(company_id, id)
            .await?
            .filter(|shift| !shift.is_removed())
            .ok_or(UseCaseError::NotFound("shift"))
    }

    pub async fn check_operator(&self, actor: &Actor, user_id: Uuid) -> Result<(), UseCaseError> {
        if actor.user_id() == Some(user_id) {
            return Ok(());
        }
        let names = self
            .membership_directory
            .names(actor.company_id(), &[user_id])
            .await?;
        if names.contains_key(&user_id) {
            Ok(())
        } else {
            Err(UseCaseError::NotFound("member"))
        }
    }

    pub async fn check_product(
        &self,
        company_id: Uuid,
        product_id: Uuid,
    ) -> Result<(), UseCaseError> {
        let product = self
            .product_catalog
            .find(company_id, &[product_id])
            .await?
            .into_iter()
            .find(|product| product.id == product_id)
            .ok_or(UseCaseError::NotFound("product"))?;
        if product.category != "grain" {
            return Err(DomainError::Invalid {
                field: "product_id",
                message: "Escolha um grão.".to_string(),
            }
            .into());
        }
        Ok(())
    }

    pub async fn check_silo(
        &self,
        company_id: Uuid,
        silo_id: Uuid,
        field: &'static str,
    ) -> Result<(), UseCaseError> {
        let silo = self
            .silo_repository
            .find(company_id, silo_id)
            .await?
            .ok_or(UseCaseError::NotFound("silo"))?;
        if silo.is_removed() {
            return Err(DomainError::Invalid {
                field,
                message: "Este silo foi removido.".to_string(),
            }
            .into());
        }
        Ok(())
    }

    pub async fn save(
        &self,
        before: &Shift,
        mut shift: Shift,
        new_silo_ids: &[Uuid],
        action: ActionPerformed,
    ) -> Result<ShiftResponse, UseCaseError> {
        if shift == *before {
            return self.respond(shift).await;
        }
        self.shift_repository
            .save(&shift, new_silo_ids, &action)
            .await?;
        shift.bump_version();
        self.respond(shift).await
    }

    pub async fn new_reading(
        &self,
        actor: &Actor,
        shift: &Shift,
        id: Uuid,
        read_at: DateTime<Utc>,
        values: &ReadingValues,
        index: Option<usize>,
    ) -> Result<Reading, UseCaseError> {
        let field = |name: &'static str| index.map_or(name, |index| reading_field(index, name));
        let reading =
            shift
                .reading(id, read_at, values, self.now())
                .map_err(|error| match error {
                    DomainError::Invalid {
                        field: name,
                        message,
                    } => DomainError::Invalid {
                        field: field(name),
                        message,
                    },
                    other => other,
                })?;
        let previous_silo = shift
            .find_reading(id)
            .and_then(|reading| reading.values().silo_id);
        if let Some(silo_id) = reading
            .values()
            .silo_id
            .filter(|silo| Some(*silo) != previous_silo)
        {
            self.check_silo(actor.company_id(), silo_id, field("silo_id"))
                .await?;
        }
        if shift.slot_taken(reading.read_at(), Some(id)) {
            return Err(reading_exists());
        }
        Ok(reading)
    }
}

fn reading_field(index: usize, field: &str) -> &'static str {
    static FIELDS: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
        (0..MAX_READINGS)
            .flat_map(|index| {
                READING_FIELDS.map(|field| &*format!("readings.{index}.{field}").leak())
            })
            .collect()
    });
    READING_FIELDS
        .iter()
        .position(|name| *name == field)
        .and_then(|position| FIELDS.get(index * READING_FIELDS.len() + position).copied())
        .unwrap_or("readings")
}

pub fn reading_exists() -> UseCaseError {
    UseCaseError::Conflict {
        code: "reading_exists",
        message: "Já há uma leitura neste horário.".to_string(),
    }
}

pub fn reading_state(shift: &Shift, reading: &Reading) -> Value {
    let values = reading.values();
    json!({
        "shift_id": shift.id(),
        "read_at": reading.read_at(),
        "moisture_in": values.moisture_in,
        "moisture_out": values.moisture_out,
        "temperatures": values.temperatures,
        "silo_id": values.silo_id,
    })
}

pub fn shift_state(shift: &Shift) -> Value {
    json!({
        "dryer_id": shift.dryer_id(),
        "date": shift.date(),
        "period": shift.period().as_str(),
        "operator_user_id": shift.operator_user_id(),
        "helper_name": shift.helper_name(),
        "product_id": shift.product_id(),
        "notes": shift.notes(),
        "readings": shift.readings().len(),
        "deleted_at": shift.deleted_at(),
    })
}
