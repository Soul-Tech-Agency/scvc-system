import { describe, expect, it } from "vitest";

import { ticketRemainder } from "./ticket-remainder";

const use = (id: string, net_grams: number, final_grams: number) => ({
  harvest_record_id: id,
  harvested_on: "2026-03-10",
  field_name: "Talhão A",
  harvest_name: "Soja 2025/26",
  net_grams,
  final_grams,
});
const ticket = (uses: ReturnType<typeof use>[], net_grams = 30_000_000, final_grams = 29_000_000) => ({
  net_grams,
  final_grams,
  used: uses.length > 0,
  uses,
});

describe("ticketRemainder", () => {
  it("is the whole ticket when no other colheita took of it", () => {
    expect(ticketRemainder(ticket([]))).toEqual({ uses: [], net: 30_000_000, final: 29_000_000 });
    expect(ticketRemainder(ticket([use("own", 30_000_000, 29_000_000)]), "own")).toEqual({
      uses: [],
      net: 30_000_000,
      final: 29_000_000,
    });
  });

  it("is what the other colheitas left, and nothing after they took it all", () => {
    const half = use("a", 10_000_000, 9_500_000);
    const rest = use("b", 20_000_000, 19_500_000);
    expect(ticketRemainder(ticket([half]))).toEqual({ uses: [half], net: 20_000_000, final: 19_500_000 });
    expect(ticketRemainder(ticket([half, rest]))).toMatchObject({ net: null, final: null });
    expect(ticketRemainder(ticket([half, rest]), "b")).toMatchObject({ net: 20_000_000, final: 19_500_000 });
  });

  it("follows a ticket corrected to a lower weight, never below zero", () => {
    const taken = use("a", 20_000_000, 19_000_000);
    expect(ticketRemainder(ticket([taken], 25_000_000, 24_000_000))).toMatchObject({ net: 5_000_000, final: 5_000_000 });
    expect(ticketRemainder(ticket([taken], 18_000_000, 17_000_000))).toMatchObject({ net: null, final: null });
  });

  it("never passes the final above the net", () => {
    const taken = use("a", 20_000_000, 15_000_000);
    expect(ticketRemainder(ticket([taken]))).toMatchObject({ net: 10_000_000, final: 10_000_000 });
  });

  it("is unknown when the ticket is used and the uses cannot be read", () => {
    expect(ticketRemainder({ ...ticket([]), used: true })).toEqual({ uses: [], net: null, final: null });
  });
});
