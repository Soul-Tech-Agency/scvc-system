import { configure, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { aProduct } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { CHIP_NAME_HIDDEN, CHIP_NAME_LOADING, CHIP_NAME_UNKNOWN, chipNameOf } from "../lib/filter-names";
import { aPurchase } from "../test/factories";
import { renderPage, servePartners, servePurchases, serveHarvests, serveProducts } from "../test/helpers";
import { PurchasesPage } from "./purchases-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const PRODUCT_ID = "01960000-0000-7000-8000-0000000000d1";

describe("chipNameOf", () => {
  const settled = { data: undefined, isPending: false };
  it("never returns the id", () => {
    expect(chipNameOf(null, true, false, settled)).toBeNull();
    expect(chipNameOf("x", true, false, { data: undefined, isPending: true })).toBe(CHIP_NAME_LOADING);
    expect(chipNameOf("x", true, false, settled)).toBe(CHIP_NAME_UNKNOWN);
    expect(chipNameOf("x", true, true, settled)).toBe(CHIP_NAME_UNKNOWN);
    expect(chipNameOf("x", false, false, { data: undefined, isPending: true })).toBe(CHIP_NAME_HIDDEN);
    expect(chipNameOf("x", true, false, { data: { name: "Soja" }, isPending: false })).toBe("Soja");
  });
});

function chips() {
  return within(screen.getByRole("list", { name: "Filtros aplicados" }));
}

describe("the names in the chips of the hidden filters", () => {
  it("shows an ellipsis while the product loads", async () => {
    servePurchases(() => [aPurchase()]);
    servePartners([]);
    serveHarvests([]);
    server.use(http.get("/products/{id}", () => new Promise(() => undefined)));
    renderPage(<PurchasesPage />, { searchParams: `?produto=${PRODUCT_ID}` });
    await screen.findByRole("table", { name: "Lista de compras de grão" });
    expect(chips().getByRole("button", { name: `Produto: ${CHIP_NAME_LOADING} (remover filtro)` })).toBeInTheDocument();
  });

  it("says it was not found when the product no longer exists", async () => {
    servePurchases(() => [aPurchase()]);
    servePartners([]);
    serveHarvests([]);
    serveProducts([aProduct({ id: "01960000-0000-7000-8000-0000000000e9" })]);
    renderPage(<PurchasesPage />, { searchParams: `?produto=${PRODUCT_ID}` });
    await screen.findByRole("table", { name: "Lista de compras de grão" });
    expect(
      await chips().findByRole("button", { name: /^Produto: .* \(remover filtro\)$/ }),
    ).toHaveAccessibleName(`Produto: ${CHIP_NAME_UNKNOWN} (remover filtro)`);
  });

  it("uses a neutral word, not the id, without permission to read the records", async () => {
    servePurchases(() => [aPurchase()]);
    servePartners([]);
    renderPage(<PurchasesPage />, {
      searchParams: `?produto=${PRODUCT_ID}`,
      membership: restrictedTo("purchase:read"),
    });
    await screen.findByRole("table", { name: "Lista de compras de grão" });
    const chip = chips().getByRole("button", { name: /^Produto: / });
    expect(chip).toHaveAccessibleName(`Produto: ${CHIP_NAME_HIDDEN} (remover filtro)`);
    expect(chip.textContent).not.toContain(PRODUCT_ID);
  });
});
