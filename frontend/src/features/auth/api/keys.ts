import { ACCOUNT_SCOPE } from "@/lib/account/keys";

export const sessionKeys = {
  all: [ACCOUNT_SCOPE, "sessions"] as const,
  list: (page: number) => [ACCOUNT_SCOPE, "sessions", { page }] as const,
};
