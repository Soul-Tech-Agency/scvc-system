import { describe, expect, it } from "vitest";

import type { Membership } from "@/lib/permissions";

import { NAV_ITEMS, homeHref, visibleNavigation } from "./navigation";

const owner: Membership = { role: "owner", permissions: [] };
const restricted = (...permissions: string[]): Membership => ({ role: "restricted", permissions });

function labelsOf(kind: "farm" | "grain_merchant", membership: Membership): string[] {
  return visibleNavigation(kind, membership, NAV_ITEMS).flatMap((section) => section.items.map((item) => item.label));
}

describe("the Resumo entry of the sidebar", () => {
  it("is the first entry for who can read contracts, in both company kinds", () => {
    expect(labelsOf("farm", restricted("contract:read"))[0]).toBe("Resumo");
    expect(labelsOf("grain_merchant", owner)[0]).toBe("Resumo");
    expect(visibleNavigation("farm", owner, NAV_ITEMS)[0].items[0].href).toBe("/");
  });

  it("is hidden for who cannot read contracts", () => {
    expect(labelsOf("farm", restricted("partner:read"))).not.toContain("Resumo");
    expect(labelsOf("grain_merchant", restricted())).not.toContain("Resumo");
  });

  it("never becomes the target of the redirect from /", () => {
    expect(homeHref("farm", restricted("contract:read"), NAV_ITEMS)).not.toBe("/");
    expect(homeHref("grain_merchant", owner, NAV_ITEMS)).not.toBe("/");
  });
});
