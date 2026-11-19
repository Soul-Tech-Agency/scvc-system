import { describe, expect, it } from "vitest";

import { ApiError } from "@/lib/api/api-error";

import { errorBalanceOf } from "./error-balance";

function refusal(balance: unknown) {
  return new ApiError({
    status: 422,
    code: "negative_balance_unconfirmed",
    message: "x",
    details: { balance },
  });
}

describe("errorBalanceOf", () => {
  it("reads the balance key with its current and resulting quantities", () => {
    expect(
      errorBalanceOf(
        refusal({
          index: 0,
          line: 0,
          product_id: "p1",
          owner_id: "pj",
          harvest_id: null,
          unit: "kilogram",
          current: -139_634_940,
          resulting: -215_560_980,
        }),
      ),
    ).toEqual({
      index: 0,
      line: 0,
      product_id: "p1",
      owner_id: "pj",
      harvest_id: null,
      unit: "kilogram",
      current: -139_634_940,
      resulting: -215_560_980,
    });
  });

  it("keeps the key and nulls the quantities the member may not see", () => {
    expect(
      errorBalanceOf(
        refusal({ index: 0, line: 0, product_id: "p1", owner_id: "pj", unit: "kilogram", current: null }),
      ),
    ).toMatchObject({ current: null, resulting: null, harvest_id: null });
  });

  it("returns null without a usable balance", () => {
    expect(errorBalanceOf(new Error("x"))).toBeNull();
    expect(errorBalanceOf(refusal(null))).toBeNull();
    expect(errorBalanceOf(refusal({ index: 0, line: 0, unit: "kilogram" }))).toBeNull();
    expect(errorBalanceOf(refusal({ index: 0, line: 0, product_id: "p1", unit: "ton" }))).toBeNull();
  });
});
