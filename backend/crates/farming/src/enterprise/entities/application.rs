use std::sync::LazyLock;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::field::Field;
use crate::enterprise::entities::machine::Machine;
use crate::enterprise::entities::planting::Planting;
use crate::enterprise::value_objects::area_unit::AreaUnit;
use crate::enterprise::value_objects::field_operation::FieldOperation;
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::enterprise::value_objects::text::NOTES;

pub const MAX_ITEMS: usize = 50;

const PRODUCT_ID: usize = 0;
const DOSE_PER_AREA: usize = 1;
const QUANTITY: usize = 2;

fn leak(text: String) -> &'static str {
    text.leak()
}

fn item_field(index: usize, field: usize) -> &'static str {
    static FIELDS: LazyLock<Vec<[&'static str; 3]>> = LazyLock::new(|| {
        (0..MAX_ITEMS)
            .map(|index| {
                [
                    leak(format!("items.{index}.product_id")),
                    leak(format!("items.{index}.dose_per_area")),
                    leak(format!("items.{index}.quantity")),
                ]
            })
            .collect()
    });
    FIELDS.get(index).map_or("items", |fields| fields[field])
}

pub fn product_field(index: usize) -> &'static str {
    item_field(index, PRODUCT_ID)
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn rule(code: &'static str, message: &str) -> DomainError {
    DomainError::Rule {
        code,
        message: message.to_string(),
    }
}

fn rounded(numerator: i128, denominator: i128) -> i64 {
    let value = (numerator * 2 + denominator) / (denominator * 2);
    i64::try_from(value).unwrap_or(i64::MAX)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplicationItem {
    product_id: Uuid,
    dose_per_area: i64,
    dose_area_unit: AreaUnit,
    quantity: i64,
    movement_id: Option<Uuid>,
    cost: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewItem {
    pub product_id: Uuid,
    pub dose_per_area: i64,
    pub dose_area_unit: AreaUnit,
    pub quantity: i64,
}

pub struct ItemRecord {
    pub product_id: Uuid,
    pub dose_per_area: i64,
    pub dose_area_unit: AreaUnit,
    pub quantity: i64,
    pub movement_id: Option<Uuid>,
    pub cost: Option<i64>,
}

impl ApplicationItem {
    pub fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub fn dose_per_area(&self) -> i64 {
        self.dose_per_area
    }

    pub fn dose_area_unit(&self) -> AreaUnit {
        self.dose_area_unit
    }

    pub fn quantity(&self) -> i64 {
        self.quantity
    }

    pub fn movement_id(&self) -> Option<Uuid> {
        self.movement_id
    }

    pub fn cost(&self) -> Option<i64> {
        self.cost
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Application {
    id: Uuid,
    company_id: Uuid,
    planting_id: Uuid,
    started_on: NaiveDate,
    ended_on: Option<NaiveDate>,
    applied_area_m2: i64,
    area_per_pump_m2: Option<i64>,
    operation: Option<FieldOperation>,
    machine_id: Option<Uuid>,
    notes: Option<String>,
    items: Vec<ApplicationItem>,
    stock_status: StockStatus,
    stock_rejection: Option<String>,
    rejected_product_id: Option<Uuid>,
    version: i64,
    created_at: DateTime<Utc>,
}

pub struct NewApplication<'a> {
    pub planting: &'a Planting,
    pub field: &'a Field,
    pub today: NaiveDate,
    pub started_on: NaiveDate,
    pub ended_on: Option<NaiveDate>,
    pub applied_area_m2: Option<i64>,
    pub area_per_pump_m2: Option<i64>,
    pub operation: Option<FieldOperation>,
    pub machine: Option<&'a Machine>,
    pub notes: Option<&'a str>,
    pub items: &'a [NewItem],
}

pub struct ApplicationRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub planting_id: Uuid,
    pub started_on: NaiveDate,
    pub ended_on: Option<NaiveDate>,
    pub applied_area_m2: i64,
    pub area_per_pump_m2: Option<i64>,
    pub operation: Option<FieldOperation>,
    pub machine_id: Option<Uuid>,
    pub notes: Option<String>,
    pub items: Vec<ItemRecord>,
    pub stock_status: StockStatus,
    pub stock_rejection: Option<String>,
    pub rejected_product_id: Option<Uuid>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PostedItem {
    pub product_id: Uuid,
    pub movement_id: Uuid,
    pub cost: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cancellation {
    Requested,
    Done,
}

fn dates(
    today: NaiveDate,
    started_on: NaiveDate,
    ended_on: Option<NaiveDate>,
) -> Result<(), DomainError> {
    const FUTURE: &str = "A data não pode ser no futuro.";
    if started_on > today {
        return Err(invalid("started_on", FUTURE));
    }
    if let Some(ended_on) = ended_on {
        if ended_on < started_on {
            return Err(invalid(
                "ended_on",
                "A data final não pode ser antes da inicial.",
            ));
        }
        if ended_on > today {
            return Err(invalid("ended_on", FUTURE));
        }
    }
    Ok(())
}

fn items(new: &[NewItem]) -> Result<Vec<ApplicationItem>, DomainError> {
    if new.is_empty() {
        return Err(invalid("items", "Informe ao menos um produto."));
    }
    if new.len() > MAX_ITEMS {
        return Err(invalid("items", "Informe no máximo 50 produtos."));
    }
    let mut items: Vec<ApplicationItem> = Vec::with_capacity(new.len());
    for (index, item) in new.iter().enumerate() {
        if items.iter().any(|seen| seen.product_id == item.product_id) {
            return Err(invalid(
                item_field(index, PRODUCT_ID),
                "Este produto já está na aplicação.",
            ));
        }
        if item.dose_per_area <= 0 {
            return Err(invalid(item_field(index, DOSE_PER_AREA), "Informe a dose."));
        }
        if item.quantity <= 0 {
            return Err(invalid(
                item_field(index, QUANTITY),
                "Informe a quantidade.",
            ));
        }
        items.push(ApplicationItem {
            product_id: item.product_id,
            dose_per_area: item.dose_per_area,
            dose_area_unit: item.dose_area_unit,
            quantity: item.quantity,
            movement_id: None,
            cost: None,
        });
    }
    Ok(items)
}

impl Application {
    pub fn new(new: NewApplication<'_>) -> Result<Self, DomainError> {
        if new.field.is_removed() {
            return Err(Field::removed_error());
        }
        dates(new.today, new.started_on, new.ended_on)?;
        let applied_area_m2 = new
            .applied_area_m2
            .unwrap_or(new.planting.planted_area_m2());
        if applied_area_m2 <= 0 {
            return Err(invalid("applied_area_m2", "Informe a área aplicada."));
        }
        if applied_area_m2 > new.planting.planted_area_m2() {
            return Err(invalid(
                "applied_area_m2",
                "A área aplicada não pode passar da área plantada.",
            ));
        }
        if new.area_per_pump_m2.is_some_and(|area| area <= 0) {
            return Err(invalid(
                "area_per_pump_m2",
                "Informe a área que uma bomba cobre.",
            ));
        }
        if new.machine.is_some_and(|machine| !machine.is_active()) {
            return Err(invalid(
                "machine_id",
                "Esta máquina está desativada. Escolha outra.",
            ));
        }
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: new.planting.company_id(),
            planting_id: new.planting.id(),
            started_on: new.started_on,
            ended_on: new.ended_on,
            applied_area_m2,
            area_per_pump_m2: new.area_per_pump_m2,
            operation: new.operation,
            machine_id: new.machine.map(Machine::id),
            notes: NOTES.optional(new.notes)?,
            items: items(new.items)?,
            stock_status: StockStatus::Requested,
            stock_rejection: None,
            rejected_product_id: None,
            version: 0,
            created_at: Utc::now(),
        })
    }

    pub fn restore(record: ApplicationRecord) -> Result<Self, DomainError> {
        if record.items.is_empty() || record.applied_area_m2 <= 0 {
            return Err(invalid("items", "Aplicação sem produtos ou sem área."));
        }
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            planting_id: record.planting_id,
            started_on: record.started_on,
            ended_on: record.ended_on,
            applied_area_m2: record.applied_area_m2,
            area_per_pump_m2: record.area_per_pump_m2,
            operation: record.operation,
            machine_id: record.machine_id,
            notes: record.notes,
            items: record
                .items
                .into_iter()
                .map(|item| ApplicationItem {
                    product_id: item.product_id,
                    dose_per_area: item.dose_per_area,
                    dose_area_unit: item.dose_area_unit,
                    quantity: item.quantity,
                    movement_id: item.movement_id,
                    cost: item.cost,
                })
                .collect(),
            stock_status: record.stock_status,
            stock_rejection: record.stock_rejection,
            rejected_product_id: record.rejected_product_id,
            version: record.version,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn planting_id(&self) -> Uuid {
        self.planting_id
    }

    pub fn started_on(&self) -> NaiveDate {
        self.started_on
    }

    pub fn ended_on(&self) -> Option<NaiveDate> {
        self.ended_on
    }

    pub fn applied_area_m2(&self) -> i64 {
        self.applied_area_m2
    }

    pub fn area_per_pump_m2(&self) -> Option<i64> {
        self.area_per_pump_m2
    }

    pub fn operation(&self) -> Option<FieldOperation> {
        self.operation
    }

    pub fn machine_id(&self) -> Option<Uuid> {
        self.machine_id
    }

    pub fn notes(&self) -> Option<&str> {
        self.notes.as_deref()
    }

    pub fn items(&self) -> &[ApplicationItem] {
        &self.items
    }

    pub fn stock_status(&self) -> StockStatus {
        self.stock_status
    }

    pub fn stock_rejection(&self) -> Option<&str> {
        self.stock_rejection.as_deref()
    }

    pub fn rejected_product_id(&self) -> Option<Uuid> {
        self.rejected_product_id
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn pumps(&self) -> Option<i64> {
        self.area_per_pump_m2
            .map(|area| rounded(i128::from(self.applied_area_m2) * 100, i128::from(area)))
    }

    pub fn dose_per_pump(&self, item: &ApplicationItem) -> Option<i64> {
        self.area_per_pump_m2.map(|area| {
            rounded(
                i128::from(item.dose_per_area) * i128::from(area),
                i128::from(item.dose_area_unit.square_meters()),
            )
        })
    }

    pub fn cost(&self) -> Result<i64, DomainError> {
        self.items
            .iter()
            .filter_map(|item| item.cost)
            .try_fold(0_i64, i64::checked_add)
            .ok_or_else(|| {
                rule(
                    "application_cost_overflow",
                    "O custo da aplicação passa do limite suportado.",
                )
            })
    }

    /// The application as `new` made it, without what the stock answered since.
    pub fn without_stock_answers(mut self) -> Self {
        self.stock_status = StockStatus::Requested;
        self.stock_rejection = None;
        self.rejected_product_id = None;
        for item in &mut self.items {
            item.movement_id = None;
            item.cost = None;
        }
        self
    }

    pub fn resend(&mut self) -> Result<(), DomainError> {
        if self.stock_status != StockStatus::Rejected {
            return Err(rule(
                "application_not_resendable",
                "Só uma aplicação recusada pelo estoque pode ser lançada de novo.",
            ));
        }
        self.stock_status = StockStatus::Requested;
        self.stock_rejection = None;
        self.rejected_product_id = None;
        Ok(())
    }

    pub fn cancel(&mut self) -> Result<Cancellation, DomainError> {
        let cancellation = match self.stock_status {
            StockStatus::Posted => {
                self.stock_status = StockStatus::ReversalRequested;
                Cancellation::Requested
            }
            StockStatus::Rejected => {
                self.stock_status = StockStatus::Canceled;
                Cancellation::Done
            }
            StockStatus::Requested | StockStatus::ReversalRequested => {
                return Err(rule(
                    "application_awaiting_stock",
                    "Aguarde o estoque responder antes de cancelar a aplicação.",
                ));
            }
            StockStatus::Canceled => {
                return Err(rule(
                    "application_canceled",
                    "Esta aplicação já foi cancelada.",
                ));
            }
        };
        self.stock_rejection = None;
        self.rejected_product_id = None;
        Ok(cancellation)
    }

    pub fn posted(&mut self, posted: &[PostedItem]) -> bool {
        if self.stock_status != StockStatus::Requested
            || posted.len() != self.items.len()
            || !self.items.iter().all(|item| {
                posted
                    .iter()
                    .any(|found| found.product_id == item.product_id)
            })
            || !posted.iter().all(|found| {
                self.items
                    .iter()
                    .any(|item| item.product_id == found.product_id)
            })
            || posted
                .iter()
                .try_fold(0_i64, |total, found| total.checked_add(found.cost))
                .is_none()
        {
            return false;
        }
        for item in &mut self.items {
            if let Some(found) = posted
                .iter()
                .find(|found| found.product_id == item.product_id)
            {
                item.movement_id = Some(found.movement_id);
                item.cost = Some(found.cost);
            }
        }
        self.stock_status = StockStatus::Posted;
        self.stock_rejection = None;
        self.rejected_product_id = None;
        true
    }

    pub fn rejected(&mut self, code: &str, product_id: Option<Uuid>) -> bool {
        if self.stock_status != StockStatus::Requested {
            return false;
        }
        self.stock_status = StockStatus::Rejected;
        self.stock_rejection = Some(code.to_string());
        self.rejected_product_id = product_id;
        true
    }

    pub fn reversed(&mut self) -> bool {
        if self.stock_status != StockStatus::ReversalRequested {
            return false;
        }
        self.stock_status = StockStatus::Canceled;
        true
    }

    pub fn reversal_rejected(&mut self, code: &str) -> bool {
        if self.stock_status != StockStatus::ReversalRequested {
            return false;
        }
        self.stock_status = StockStatus::Posted;
        self.stock_rejection = Some(code.to_string());
        true
    }

    #[cfg(test)]
    pub fn bump_version(&mut self) {
        self.version += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::planting::NewPlanting;
    use crate::enterprise::value_objects::machine_kind::MachineKind;

    const ALQUEIRE: i64 = 24_200;

    fn field() -> Field {
        Field::new(Uuid::now_v7(), None, "Talhão A", 100 * ALQUEIRE).unwrap()
    }

    fn planting(field: &Field) -> Planting {
        Planting::new(NewPlanting {
            field,
            harvest_id: Uuid::now_v7(),
            planted_area_m2: None,
            planted_on: None,
            cultivar: None,
        })
        .unwrap()
    }

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn disperse(quantity: i64) -> NewItem {
        NewItem {
            product_id: Uuid::now_v7(),
            dose_per_area: 100,
            dose_area_unit: AreaUnit::AlqueirePaulista,
            quantity,
        }
    }

    fn new<'a>(
        field: &'a Field,
        planting: &'a Planting,
        items: &'a [NewItem],
    ) -> NewApplication<'a> {
        NewApplication {
            planting,
            field,
            today: date("2025-11-20"),
            started_on: date("2025-11-10"),
            ended_on: Some(date("2025-11-11")),
            applied_area_m2: None,
            area_per_pump_m2: Some(10 * ALQUEIRE),
            operation: Some(FieldOperation::Spraying),
            machine: None,
            notes: Some(" Vento fraco "),
            items,
        }
    }

    fn invalid_field(result: Result<Application, DomainError>) -> (&'static str, String) {
        match result {
            Err(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn the_sheets_example_gives_one_liter_per_bomba_and_ten_bombas() {
        let field = field();
        let planting = planting(&field);
        let items = [disperse(10_000)];

        let application = Application::new(new(&field, &planting, &items)).unwrap();

        assert_eq!(application.applied_area_m2(), 100 * ALQUEIRE);
        assert_eq!(application.pumps(), Some(1_000));
        assert_eq!(
            application.dose_per_pump(&application.items()[0]),
            Some(1_000)
        );
        assert_eq!(application.items()[0].quantity(), 10_000);
        assert_eq!(application.stock_status(), StockStatus::Requested);
        assert_eq!(application.notes(), Some("Vento fraco"));
        assert_eq!(application.company_id(), planting.company_id());
    }

    #[test]
    fn without_alqueires_per_bomba_there_are_no_bombas() {
        let field = field();
        let planting = planting(&field);
        let items = [disperse(9_500)];
        let application = Application::new(NewApplication {
            area_per_pump_m2: None,
            ..new(&field, &planting, &items)
        })
        .unwrap();

        assert_eq!(application.pumps(), None);
        assert_eq!(application.dose_per_pump(&application.items()[0]), None);
        assert_eq!(application.items()[0].quantity(), 9_500);
    }

    #[test]
    fn only_an_active_machine_is_kept() {
        let field = field();
        let planting = planting(&field);
        let items = [disperse(9_500)];
        let company_id = field.company_id();
        let mut machine =
            Machine::new(company_id, "Trator azul", MachineKind::Tractor, None).unwrap();
        let register = |machine: &Machine| {
            Application::new(NewApplication {
                machine: Some(machine),
                ..new(&field, &planting, &items)
            })
        };

        let kept = register(&machine).unwrap();
        machine.set_active(false);
        let refused = register(&machine);

        assert_eq!(kept.machine_id(), Some(machine.id()));
        assert_eq!(invalid_field(refused).0, "machine_id");
    }

    #[test]
    fn dates_in_the_future_or_an_end_before_the_start_are_invalid() {
        let field = field();
        let planting = planting(&field);
        let items = [disperse(10)];

        let cases = [
            (
                date("2025-11-21"),
                None,
                "started_on",
                "A data não pode ser no futuro.",
            ),
            (
                date("2025-11-10"),
                Some(date("2025-11-09")),
                "ended_on",
                "A data final não pode ser antes da inicial.",
            ),
            (
                date("2025-11-10"),
                Some(date("2025-11-21")),
                "ended_on",
                "A data não pode ser no futuro.",
            ),
        ];
        for (started_on, ended_on, expected_field, message) in cases {
            let (field_name, text) = invalid_field(Application::new(NewApplication {
                started_on,
                ended_on,
                ..new(&field, &planting, &items)
            }));
            assert_eq!(field_name, expected_field);
            assert_eq!(text, message);
        }
    }

    #[test]
    fn the_applied_area_is_positive_and_at_most_the_planted_area() {
        let field = field();
        let planting = planting(&field);
        let items = [disperse(10)];

        let (name, message) = invalid_field(Application::new(NewApplication {
            applied_area_m2: Some(100 * ALQUEIRE + 1),
            ..new(&field, &planting, &items)
        }));
        assert_eq!(name, "applied_area_m2");
        assert_eq!(message, "A área aplicada não pode passar da área plantada.");
        assert!(
            Application::new(NewApplication {
                applied_area_m2: Some(0),
                ..new(&field, &planting, &items)
            })
            .is_err()
        );
        assert!(
            Application::new(NewApplication {
                area_per_pump_m2: Some(0),
                ..new(&field, &planting, &items)
            })
            .is_err()
        );
    }

    #[test]
    fn items_are_one_to_fifty_each_product_once_with_positive_dose_and_quantity() {
        let field = field();
        let planting = planting(&field);
        let twice = disperse(10);
        let cases: Vec<(Vec<NewItem>, &str, &str)> = vec![
            (vec![], "items", "Informe ao menos um produto."),
            (
                vec![disperse(10); 51],
                "items",
                "Informe no máximo 50 produtos.",
            ),
            (
                vec![twice, twice],
                "items.1.product_id",
                "Este produto já está na aplicação.",
            ),
            (
                vec![NewItem {
                    dose_per_area: 0,
                    ..disperse(10)
                }],
                "items.0.dose_per_area",
                "Informe a dose.",
            ),
            (
                vec![disperse(10), disperse(0)],
                "items.1.quantity",
                "Informe a quantidade.",
            ),
        ];

        for (items, expected_field, expected_message) in cases {
            let (name, message) = invalid_field(Application::new(new(&field, &planting, &items)));
            assert_eq!(name, expected_field);
            assert_eq!(message, expected_message);
        }
    }

    #[test]
    fn a_removed_field_takes_no_application() {
        let mut field = field();
        let planting = planting(&field);
        field.remove(Utc::now());
        let items = [disperse(10)];

        assert!(matches!(
            Application::new(new(&field, &planting, &items)),
            Err(DomainError::Rule {
                code: "field_removed",
                ..
            })
        ));
    }

    fn requested() -> Application {
        let field = field();
        let planting = planting(&field);
        let items = [disperse(10_000)];
        Application::new(new(&field, &planting, &items)).unwrap()
    }

    fn rule_code(result: Result<Cancellation, DomainError>) -> &'static str {
        match result {
            Err(DomainError::Rule { code, .. }) => code,
            other => panic!("expected a rule, got {other:?}"),
        }
    }

    #[test]
    fn the_stock_answers_move_the_status_only_from_the_one_waiting_for_them() {
        let mut application = requested();
        let product_id = application.items()[0].product_id();
        let posted = [PostedItem {
            product_id,
            movement_id: Uuid::now_v7(),
            cost: 50_000,
        }];

        assert!(!application.reversed());
        assert!(!application.reversal_rejected("invalid"));
        assert!(application.posted(&posted));
        assert_eq!(application.stock_status(), StockStatus::Posted);
        assert_eq!(application.items()[0].cost(), Some(50_000));
        assert_eq!(
            application.items()[0].movement_id(),
            Some(posted[0].movement_id)
        );
        assert_eq!(application.cost().unwrap(), 50_000);
        assert!(!application.posted(&posted));
        assert!(!application.rejected("insufficient_stock", None));

        assert_eq!(application.cancel().unwrap(), Cancellation::Requested);
        assert_eq!(application.stock_status(), StockStatus::ReversalRequested);
        assert!(application.reversal_rejected("movement_not_found"));
        assert_eq!(application.stock_status(), StockStatus::Posted);
        assert_eq!(application.stock_rejection(), Some("movement_not_found"));

        assert_eq!(application.cancel().unwrap(), Cancellation::Requested);
        assert_eq!(application.stock_rejection(), None);
        assert!(application.reversed());
        assert_eq!(application.stock_status(), StockStatus::Canceled);
        assert_eq!(application.items()[0].cost(), Some(50_000));
    }

    #[test]
    fn a_posted_answer_that_does_not_match_the_items_is_ignored() {
        let field = field();
        let planting = planting(&field);
        let items = [disperse(10_000), disperse(5_000)];
        let mut application = Application::new(new(&field, &planting, &items)).unwrap();
        let first = application.items()[0].product_id();
        let second = application.items()[1].product_id();
        let item = |product_id| PostedItem {
            product_id,
            movement_id: Uuid::now_v7(),
            cost: 50_000,
        };

        assert!(!application.posted(&[item(first)]));
        assert!(!application.posted(&[item(first), item(Uuid::now_v7())]));
        assert!(!application.posted(&[item(first), item(second), item(Uuid::now_v7())]));
        assert_eq!(application.stock_status(), StockStatus::Requested);
        assert_eq!(application.items()[0].movement_id(), None);

        assert!(application.posted(&[item(second), item(first)]));
        assert_eq!(application.cost().unwrap(), 100_000);
    }

    #[test]
    fn a_posted_answer_whose_total_cost_overflows_is_ignored() {
        let field = field();
        let planting = planting(&field);
        let items = [disperse(10_000), disperse(5_000)];
        let mut application = Application::new(new(&field, &planting, &items)).unwrap();
        let posted: Vec<PostedItem> = application
            .items()
            .iter()
            .map(|item| PostedItem {
                product_id: item.product_id(),
                movement_id: Uuid::now_v7(),
                cost: i64::MAX,
            })
            .collect();

        assert!(!application.posted(&posted));
        assert_eq!(application.stock_status(), StockStatus::Requested);
    }

    #[test]
    fn a_rejected_application_is_resent_or_canceled_at_once() {
        let mut application = requested();
        let product_id = application.items()[0].product_id();

        assert!(application.rejected("insufficient_stock", Some(product_id)));
        assert_eq!(application.stock_rejection(), Some("insufficient_stock"));
        assert_eq!(application.rejected_product_id(), Some(product_id));
        application.resend().unwrap();
        assert_eq!(application.stock_status(), StockStatus::Requested);
        assert_eq!(application.stock_rejection(), None);
        assert_eq!(application.rejected_product_id(), None);

        assert!(application.rejected("insufficient_stock", Some(product_id)));
        assert_eq!(application.cancel().unwrap(), Cancellation::Done);
        assert_eq!(application.stock_status(), StockStatus::Canceled);
        assert_eq!(application.stock_rejection(), None);
    }

    #[test]
    fn cancel_waits_for_the_stock_and_happens_once_and_resend_is_only_for_rejected() {
        let mut application = requested();

        assert_eq!(
            rule_code(application.cancel()),
            "application_awaiting_stock"
        );
        assert!(matches!(
            application.resend(),
            Err(DomainError::Rule {
                code: "application_not_resendable",
                ..
            })
        ));
        application.rejected("invalid", None);
        application.cancel().unwrap();
        assert_eq!(rule_code(application.cancel()), "application_canceled");
    }
}
