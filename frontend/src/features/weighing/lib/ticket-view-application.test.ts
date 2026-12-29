import { describe, expect, it } from "vitest";

import { rejectionCause } from "./ticket-view";

describe("application_required", () => {
  it("says why the ticket stayed out, with no unknown code", () => {
    const cause = rejectionCause("application_required");
    expect(cause.text).toContain("só saem por aplicação no talhão");
    expect(cause.code).toBeNull();
  });
});
