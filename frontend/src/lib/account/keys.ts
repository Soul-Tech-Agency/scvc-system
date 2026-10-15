export const ACCOUNT_SCOPE = "account";

export const accountKeys = {
  all: [ACCOUNT_SCOPE] as const,
  me: () => [ACCOUNT_SCOPE, "me"] as const,
  companies: () => [ACCOUNT_SCOPE, "companies"] as const,
};

export const companyKeys = {
  all: ["company"] as const,
  detail: (companyId: string) => ["company", companyId] as const,
};

export function isAccountQuery(queryKey: readonly unknown[]): boolean {
  return queryKey[0] === ACCOUNT_SCOPE;
}
