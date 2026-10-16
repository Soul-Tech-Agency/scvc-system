import { QueryClient } from "@tanstack/react-query";
import { describe, expect, it } from "vitest";

import { INTEGRATION_KEYS_SCOPE, integrationKeyScopeKeys } from "./integration-key-keys";

describe("integrationKeyScopeKeys", () => {
  it("puts the key names under the integration keys' scope, apart from lists and details", () => {
    expect(integrationKeyScopeKeys.all).toEqual([INTEGRATION_KEYS_SCOPE]);
    expect(integrationKeyScopeKeys.names()).toEqual([INTEGRATION_KEYS_SCOPE, "names"]);
  });

  it("lets a change to the keys mark the cached names stale, and only them", async () => {
    const client = new QueryClient();
    client.setQueryData(integrationKeyScopeKeys.names(), [{ id: "1", name: "Balança" }]);
    client.setQueryData([INTEGRATION_KEYS_SCOPE, "detail", "1"], { id: "1" });
    client.setQueryData(["audit-actors", "members"], []);

    await client.invalidateQueries({ queryKey: integrationKeyScopeKeys.names() });

    expect(client.getQueryState(integrationKeyScopeKeys.names())?.isInvalidated).toBe(true);
    expect(client.getQueryState([INTEGRATION_KEYS_SCOPE, "detail", "1"])?.isInvalidated).toBe(false);
    expect(client.getQueryState(["audit-actors", "members"])?.isInvalidated).toBe(false);
  });

  it("is reached by invalidating the whole scope", async () => {
    const client = new QueryClient();
    client.setQueryData(integrationKeyScopeKeys.names(), []);

    await client.invalidateQueries({ queryKey: integrationKeyScopeKeys.all });

    expect(client.getQueryState(integrationKeyScopeKeys.names())?.isInvalidated).toBe(true);
  });
});
