import { ACCOUNT_SCOPE } from "@/lib/account/keys";
import { integrationKeyScopeKeys } from "@/lib/integration-key-keys";

export const sessionKeys = {
  all: [ACCOUNT_SCOPE, "sessions"] as const,
  list: (page: number) => [ACCOUNT_SCOPE, "sessions", { page }] as const,
};

export const integrationKeyKeys = {
  all: integrationKeyScopeKeys.all,
  lists: () => [...integrationKeyKeys.all, "list"] as const,
  list: (page: number) => [...integrationKeyKeys.lists(), { page }] as const,
  details: () => [...integrationKeyKeys.all, "detail"] as const,
  detail: (id: string) => [...integrationKeyKeys.details(), id] as const,
};
