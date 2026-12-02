import type {
  ServiceContractListParams,
  ShortfallChargeListParams,
  StatementListParams,
  TicketLinkListParams,
} from "./types";

const all = ["finance", "service-contracts"] as const;

export const serviceContractKeys = {
  all,
  lists: () => [...all, "list"] as const,
  list: (params: ServiceContractListParams) => [...all, "list", params] as const,
  details: () => [...all, "detail"] as const,
  detail: (id: string) => [...all, "detail", id] as const,
  nextNumber: () => [...all, "next-number"] as const,
  links: (id: string) => [...all, "links", id] as const,
  linkList: (id: string, params: TicketLinkListParams) => [...all, "links", id, params] as const,
  suggestions: (id: string) => [...all, "suggestions", id] as const,
};

const statements = ["finance", "service-statements"] as const;

export const serviceStatementKeys = {
  all: statements,
  lists: () => [...statements, "list"] as const,
  list: (params: StatementListParams) => [...statements, "list", params] as const,
  detail: (id: string) => [...statements, "detail", id] as const,
};

const shortfallCharges = ["finance", "waiver-shortfall-charges"] as const;

export const shortfallChargeKeys = {
  all: shortfallCharges,
  lists: () => [...shortfallCharges, "list"] as const,
  list: (params: ShortfallChargeListParams) => [...shortfallCharges, "list", params] as const,
  detail: (id: string) => [...shortfallCharges, "detail", id] as const,
};
