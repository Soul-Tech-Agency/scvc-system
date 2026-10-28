pub const TICKETS: &str = "dbo.Tickets";
pub const TICKET_ID: &str = "Id";
pub const TICKET_CODE: &str = "Codigo";
pub const TICKET_TYPE: &str = "TicketType";
pub const TICKET_GROSS: &str = "PesoBruto";
pub const TICKET_TARE: &str = "PesoTara";
pub const TICKET_NET: &str = "PesoLiquido";
pub const TICKET_PLATE: &str = "PlacaCavalo";
pub const TICKET_PRODUCER: &str = "ProdutorId";
pub const TICKET_CUSTOMER: &str = "ClienteFornecedorId";
pub const TICKET_GROSS_AT: &str = "DataPesoBruto";
pub const TICKET_TARE_AT: &str = "DataPesoTara";

pub const TYPE_INBOUND: i32 = 0;
pub const TYPE_OUTBOUND: i32 = 1;

pub const PRODUCT_LINK: &str = "dbo.ProdutoTicket";
pub const PRODUCT_LINK_ID: &str = "Id";
pub const PRODUCT_LINK_TICKET: &str = "TicketsId";
pub const PRODUCT_LINK_PRODUCT: &str = "ProdutosId";

pub const PRODUCT_NAMES: Option<ProductNames> = Some(ProductNames {
    table: "dbo.Produtos",
    id: "Id",
    name: "Nome",
});

pub struct ProductNames {
    pub table: &'static str,
    pub id: &'static str,
    pub name: &'static str,
}

pub const PEOPLE: &str = "dbo.Pessoas";
pub const PERSON_ID: &str = "Id";
pub const PERSON_NAME: &str = "Nome";

pub const DISCOUNTS: &str = "dbo.DescontoGraoTickets";
pub const DISCOUNT_TICKET: &str = "TicketId";
pub const DISCOUNT_KIND: &str = "DescontoGraoId";
pub const DISCOUNT_PERCENTAGE: &str = "Porcentagem";

pub const DISCOUNT_MOISTURE: i32 = 1;
pub const DISCOUNT_IMPURITY: i32 = 2;

pub const DEFAULT_SKIPPED_PRODUCTS: [&str; 1] = ["2"];
