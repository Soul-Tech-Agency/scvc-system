use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::ticket_directory::{
    TicketDirectory, TicketInfo, TicketVehicles, WeighedTicket,
};

#[derive(Default)]
pub struct FakeTicketDirectory {
    tickets: Vec<(Uuid, TicketInfo)>,
    vehicles: Vec<(Uuid, Uuid, TicketVehicles)>,
    weighed: Vec<(Uuid, WeighedTicket)>,
    out_of_stock: Vec<Uuid>,
}

impl FakeTicketDirectory {
    pub fn with(mut self, company_id: Uuid, id: Uuid, plates: &[&str]) -> Self {
        self.tickets.push((
            company_id,
            TicketInfo {
                id,
                plates: plates.iter().map(|plate| plate.to_string()).collect(),
            },
        ));
        self
    }

    pub fn with_weighed(mut self, company_id: Uuid, ticket: WeighedTicket) -> Self {
        self.weighed.push((company_id, ticket));
        self
    }

    /// The ticket never goes to the stock, or was undone there.
    pub fn out_of_stock(mut self, id: Uuid) -> Self {
        self.out_of_stock.push(id);
        self
    }

    pub fn with_vehicles(
        mut self,
        company_id: Uuid,
        id: Uuid,
        tractor: Option<&str>,
        trailers: &[&str],
    ) -> Self {
        let vehicles = TicketVehicles {
            tractor_plate: tractor.map(str::to_string),
            trailer_plates: trailers.iter().map(|plate| plate.to_string()).collect(),
        };
        self.tickets.push((
            company_id,
            TicketInfo {
                id,
                plates: vehicles
                    .tractor_plate
                    .iter()
                    .chain(&vehicles.trailer_plates)
                    .cloned()
                    .collect(),
            },
        ));
        self.vehicles.push((company_id, id, vehicles));
        self
    }
}

#[async_trait]
impl TicketDirectory for FakeTicketDirectory {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<TicketInfo>, UseCaseError> {
        Ok(self
            .tickets
            .iter()
            .filter(|(company, ticket)| *company == company_id && ids.contains(&ticket.id))
            .map(|(_, ticket)| ticket.clone())
            .collect())
    }

    async fn weighed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<WeighedTicket>, UseCaseError> {
        Ok(self
            .weighed
            .iter()
            .find(|(company, ticket)| *company == company_id && ticket.id == id)
            .map(|(_, ticket)| ticket.clone()))
    }

    async fn puts_in_stock(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<bool>, UseCaseError> {
        if self.out_of_stock.contains(&id) {
            return Ok(Some(false));
        }
        let ticket = self.weighed(company_id, id).await?;
        Ok(ticket.map(|ticket| ticket.inbound))
    }

    async fn vehicles(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TicketVehicles>, UseCaseError> {
        if let Some((_, _, vehicles)) = self
            .vehicles
            .iter()
            .find(|(company, ticket, _)| *company == company_id && *ticket == id)
        {
            return Ok(Some(vehicles.clone()));
        }
        Ok(self
            .find(company_id, &[id])
            .await?
            .into_iter()
            .next()
            .map(|ticket| TicketVehicles::from_plates(ticket.plates)))
    }
}
