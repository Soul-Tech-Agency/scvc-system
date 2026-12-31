import { describe, expect, it } from "vitest";

import type { TicketLink } from "../api/scale-removals";

import { linkChips } from "./scale-removal";

function link(kind: TicketLink["kind"], reference: string | null): TicketLink {
  return { kind, reference, record_id: null, detail: null };
}

describe("linkChips for harvest closings", () => {
  it("names the harvest when the API gives it", () => {
    expect(linkChips(link("harvest_closing", "Soja 2025/26"))).toEqual(["Fechamento da safra Soja 2025/26"]);
    expect(linkChips(link("closed_harvest", "Soja 2025/26"))).toEqual(["Safra Soja 2025/26 fechada"]);
  });

  it("reads without the name when the harvest was removed", () => {
    expect(linkChips(link("harvest_closing", null))).toEqual(["Fechamento de safra"]);
    expect(linkChips(link("closed_harvest", null))).toEqual(["Safra fechada"]);
  });
});
