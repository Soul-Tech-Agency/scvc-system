import { describe, expect, it } from "vitest";

import { prefillOf } from "./partner-contract-form";

describe("prefillOf", () => {
  it("takes the harvest alone from ?safra=", () => {
    expect(prefillOf(new URLSearchParams("safra=h1"))).toEqual({ harvest: "h1" });
  });

  it("takes sócio, product and harvest together", () => {
    expect(prefillOf(new URLSearchParams("socio=s1&produto=p1&safra=h1"))).toEqual({
      seller: "s1",
      product: "p1",
      harvest: "h1",
    });
  });

  it("is empty without parameters", () => {
    expect(prefillOf(new URLSearchParams(""))).toEqual({});
  });
});
