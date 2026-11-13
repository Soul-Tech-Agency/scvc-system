import { describe, expect, it } from "vitest";

import { SHARING_KEY } from "@/lib/sharing-links";

import { FINANCE_SCOPE } from "../../api/keys";
import { SHARING_KEY as FINANCE_SHARING_KEY } from "./shared-accounts";

describe("sharing links cache key", () => {
  it("keeps the lib literal equal to the finance scope, and finance re-exports the same key", () => {
    expect(SHARING_KEY[0]).toBe(FINANCE_SCOPE);
    expect(FINANCE_SHARING_KEY).toBe(SHARING_KEY);
  });
});
