import type { components, operations } from "@/lib/api/schema";

type Schemas = components["schemas"];

export type ServiceContract = Schemas["ServiceContractData"];
export type ServiceLine = Schemas["ServiceLineData"];
export type ServiceLineBody = Schemas["ServiceLineBody"];
export type ServiceFigures = Schemas["ServiceFiguresData"];
export type ServiceContractList = Schemas["ServiceContractListBody"];
export type ServiceTicketLink = Schemas["ServiceTicketLinkData"];
export type ServiceTicketLinkList = Schemas["ServiceTicketLinkListBody"];
export type TicketSummary = Schemas["TicketSummaryData"];
export type FlaggedTicket = Schemas["FlaggedTicketData"];
export type ServiceStatement = Schemas["StatementData"];
export type ServiceStatementList = Schemas["StatementListBody"];
export type StatementItem = Schemas["StatementItemData"];
export type StatementFlag = Schemas["StatementFlagData"];
export type StatementPreview = Schemas["StatementPreviewData"];
export type ServiceContractAttachment = Schemas["ContractAttachmentData"];

export type RegisterServiceContractBody = Schemas["RegisterServiceContractBody"];
export type UpdateServiceContractBody = Schemas["UpdateServiceContractBody"];
export type PreviewStatementBody = Schemas["PreviewServiceStatementBody"];
export type RegisterStatementBody = Schemas["RegisterServiceStatementBody"];

export type ServiceContractListParams = NonNullable<operations["finance_service_contract_list"]["parameters"]["query"]>;
export type TicketLinkListParams = NonNullable<operations["finance_service_ticket_link_list"]["parameters"]["query"]>;
export type StatementListParams = NonNullable<operations["finance_service_statement_list"]["parameters"]["query"]>;

export type ServiceType = "cleaning" | "drying";
export type ServicePricing = "per_sack" | "per_ton" | "per_sack_per_moisture_point";
export type BillingBasis = "net_before_discounts" | "final_after_discounts";
export type ServicePaymentModality = "term" | "on_delivery";

export type ShortfallCharge = Schemas["ShortfallChargeData"];
export type ShortfallChargeList = Schemas["ShortfallChargeListBody"];
export type ShortfallReduction = Schemas["ShortfallReductionData"];
export type ApproveShortfallChargeBody = Schemas["ApproveShortfallChargeBody"];
export type DismissShortfallChargeBody = Schemas["DismissShortfallChargeBody"];
export type WaiverBalance = Schemas["WaiverBalanceData"];
export type TicketLinksResult = Schemas["ServiceTicketLinksBody"];
export type ShortfallChargeListParams = NonNullable<operations["finance_waiver_shortfall_charge_list"]["parameters"]["query"]>;
