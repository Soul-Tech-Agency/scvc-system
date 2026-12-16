import { describe, expect, it } from "vitest";

import { anIncompletePartner, aPartnerListItem } from "@/test/factories";

import { matchingPartners } from "./link-farm-dialog";

describe("matchingPartners", () => {
  it("skips a partner without document and keeps the one with the farm's document", () => {
    const withDocument = aPartnerListItem({ id: "p1", document: "52998224725" });
    const page = {
      data: [aPartnerListItem(anIncompletePartner()), withDocument],
      meta: { page: 1, per_page: 20, total: 2 },
    };
    expect(matchingPartners(page, "529.982.247-25")).toEqual([withDocument]);
  });
});
