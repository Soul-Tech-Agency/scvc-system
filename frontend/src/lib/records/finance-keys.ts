export const FINANCE_SCOPE = "finance";

export const defaultDueKey = [FINANCE_SCOPE, "settings", "default-due"] as const;

export const harvestClosingKeys = {
  all: [FINANCE_SCOPE, "harvest-closings"] as const,
  inForce: () => [FINANCE_SCOPE, "harvest-closings", "in-force"] as const,
  preview: (harvestId: string) => [FINANCE_SCOPE, "harvest-closings", "preview", harvestId] as const,
  detail: (id: string) => [FINANCE_SCOPE, "harvest-closings", "detail", id] as const,
  page: (page: number, perPage: number) => [FINANCE_SCOPE, "harvest-closings", "page", page, perPage] as const,
  list: (harvestId: string, perPage: number) => [FINANCE_SCOPE, "harvest-closings", "list", harvestId, perPage] as const,
};
