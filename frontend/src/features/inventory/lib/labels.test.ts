import { describe, expect, it } from "vitest";

import { ORIGIN_LABELS } from "./labels";

describe("ORIGIN_LABELS", () => {
  it("names a harvest closing's sobra", () => {
    expect(ORIGIN_LABELS.harvest_closing).toBe("Fechamento de safra");
  });
});
