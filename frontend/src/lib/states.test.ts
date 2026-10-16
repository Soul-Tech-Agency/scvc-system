import { describe, expect, it } from "vitest";

import { BRAZILIAN_STATES, isBrazilianState, stateLabel } from "./states";

describe("Brazilian states", () => {
  it("lists the 27 UFs once each", () => {
    expect(BRAZILIAN_STATES).toHaveLength(27);
    expect(new Set(BRAZILIAN_STATES.map((state) => state.code)).size).toBe(27);
  });

  it("writes a UF with its name, and an unknown code as it is", () => {
    expect(stateLabel("SP")).toBe("SP · São Paulo");
    expect(stateLabel("DF")).toBe("DF · Distrito Federal");
    expect(stateLabel("XX")).toBe("XX");
    expect(isBrazilianState("MT")).toBe(true);
    expect(isBrazilianState("sp")).toBe(false);
  });
});
