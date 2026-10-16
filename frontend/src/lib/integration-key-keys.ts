export const INTEGRATION_KEYS_SCOPE = "integration-keys";

export const integrationKeyScopeKeys = {
  all: [INTEGRATION_KEYS_SCOPE] as const,
  names: () => [INTEGRATION_KEYS_SCOPE, "names"] as const,
};
