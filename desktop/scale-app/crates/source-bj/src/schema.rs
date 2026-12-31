pub const TICKETS: &str = "dbo.Tickets";
pub const TICKET_ID: &str = "Id";
pub const TICKET_CODE: &str = "Codigo";
pub const TICKET_TYPE: &str = "TicketType";
pub const TICKET_GROSS: &str = "PesoBruto";
pub const TICKET_TARE: &str = "PesoTara";
pub const TICKET_NET: &str = "PesoLiquido";
pub const TICKET_FINAL_TOTAL: &str = "PesoFinalTotal";
pub const TICKET_PLATE: &str = "PlacaCavalo";
pub const TICKET_TRAILER_1: &str = "PlacaCarreta";
pub const TICKET_TRAILER_2: &str = "PlacaCarreta2";
pub const TICKET_PRODUCER: &str = "ProdutorId";
pub const TICKET_CUSTOMER: &str = "ClienteFornecedorId";
pub const TICKET_GROSS_AT: &str = "DataPesoBruto";
pub const TICKET_TARE_AT: &str = "DataPesoTara";
pub const TICKET_DRIVER: &str = "MotoristaId";
pub const TICKET_CARRIER: &str = "TransportadoraId";
/// Columns of `TICKETS` apart from `read_columns()`: a login without the permission on them is
/// refused every query that names them, so they are read only when `transport_probe` passes.
pub const TRANSPORT_COLUMNS: [&str; 2] = [TICKET_DRIVER, TICKET_CARRIER];

pub const TYPE_INBOUND: i32 = 0;
pub const TYPE_OUTBOUND: i32 = 1;
/// Types 3 and 4 exist in the BJ database (other flows); they are skipped, never sent.
pub const SKIPPED_TYPES: [i32; 2] = [3, 4];

/// Only for tickets weighed before the exact final weight: `PesoFinalTotal` may differ from the
/// expected value by at most this many kg.
pub const OLD_FINAL_TOTAL_TOLERANCE_KG: i32 = 1;

pub const PRODUCT_LINK: &str = "dbo.ProdutoTicket";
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
pub const DISCOUNT_BURNT: i32 = 3;
pub const DISCOUNT_BROKEN: i32 = 4;
pub const DISCOUNT_DAMAGED: i32 = 5;

/// The change log (ADR 0006, Decision 16): only these three columns are read and granted.
pub const LOG: &str = "dbo.TicketsLog";
pub const LOG_ID: &str = "Id";
pub const LOG_OPERATION: &str = "Operacao";
pub const LOG_AT: &str = "DataAlteracao";
/// `Operacao` values, written as code points (`Ç` U+00C7, `Ã` U+00C3); compared by exact equality.
pub const LOG_OP_UPDATED: &str = "ATUALIZA\u{C7}\u{C3}O";
pub const LOG_OP_DELETED: &str = "EXCLUS\u{C3}O";
/// Each cycle's first page starts this far before the cursor to catch late commits and small clock steps.
/// A series of rows with one key longer than this fails the call (`SourceError::Query`); it is never cut.
pub const LOG_SERIES_CAP: i64 = 1000;
pub const LOG_OVERLAP_MINUTES: i64 = 10;

pub const DEFAULT_SKIPPED_PRODUCTS: [&str; 1] = ["2"];

pub const OPEN_LOOKBACK_DAYS: i32 = 2;

pub fn read_columns() -> Vec<(&'static str, Vec<&'static str>)> {
    let mut tables = vec![
        (
            TICKETS,
            vec![
                TICKET_ID,
                TICKET_CODE,
                TICKET_TYPE,
                TICKET_GROSS,
                TICKET_TARE,
                TICKET_NET,
                TICKET_FINAL_TOTAL,
                TICKET_PLATE,
                TICKET_TRAILER_1,
                TICKET_TRAILER_2,
                TICKET_PRODUCER,
                TICKET_CUSTOMER,
                TICKET_GROSS_AT,
                TICKET_TARE_AT,
            ],
        ),
        (
            PRODUCT_LINK,
            vec![PRODUCT_LINK_TICKET, PRODUCT_LINK_PRODUCT],
        ),
        (PEOPLE, vec![PERSON_ID, PERSON_NAME]),
        (
            DISCOUNTS,
            vec![DISCOUNT_TICKET, DISCOUNT_KIND, DISCOUNT_PERCENTAGE],
        ),
    ];
    tables.push((LOG, vec![LOG_ID, LOG_OPERATION, LOG_AT]));
    if let Some(names) = PRODUCT_NAMES {
        tables.push((names.table, vec![names.id, names.name]));
    }
    tables
}

/// Confirmed on the scale computer (2026-10-29): TCP on a fixed port of the named instance, no SQL Browser.
pub const DEFAULT_HOST: &str = "127.0.0.1";
pub const DEFAULT_PORT: u16 = 6000;
pub const DEFAULT_DATABASE: &str = "gerenciamentodepesagem";
