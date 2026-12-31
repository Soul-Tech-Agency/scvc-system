import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aHarvest, aProduct } from "@/test/factories";
import { resetNavigation, setLocation } from "@/test/navigation";

import { renderPage, serveHarvests, serveProducts } from "../../test/helpers";
import { SELLER_ID, PRODUCT_ID, HARVEST_ID } from "../test/factories";
import { serveEligibleSellers, serveNextNumber, serveSellerBalance } from "../test/serve";
import { PartnerContractNewPage } from "./partner-contract-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });

describe("PartnerContractNewPage harvest", () => {
  beforeEach(() => resetNavigation());

  it("suggests the only harvest of the product's crop in progress today", async () => {
    serveEligibleSellers([{ partner_id: SELLER_ID, name: "Magno" }]);
    serveNextNumber("004/2026");
    serveSellerBalance(null);
    serveProducts([aProduct({ id: PRODUCT_ID, name: "Soja" })]);
    serveHarvests([aHarvest({ id: HARVEST_ID, name: "Soja 2025/26", crop: "soybean", starts_on: "2000-01-01", ends_on: "2999-12-31" })]);
    setLocation("/comercial/contratos-de-socios/novo", `socio=${SELLER_ID}&produto=${PRODUCT_ID}`);
    renderPage(<PartnerContractNewPage />);
    expect(await screen.findByText("Sugerida", {}, { timeout: 15000 })).toBeVisible();
    expect(await screen.findAllByText(/Soja 2025\/26/)).not.toHaveLength(0);
  });

  it("leaves the end of the delivery empty for a harvest that ended before it starts", async () => {
    serveEligibleSellers([{ partner_id: SELLER_ID, name: "João" }]);
    serveNextNumber("004/2026");
    serveSellerBalance(null);
    serveProducts([aProduct({ id: PRODUCT_ID, name: "Soja" })]);
    serveHarvests([
      aHarvest({ id: HARVEST_ID, name: "Soja 2000/01", starts_on: "2000-09-01", ends_on: "2001-04-30" }),
      aHarvest({ id: "later", name: "Soja 2998/99", starts_on: "2998-09-01", ends_on: "2999-04-30" }),
    ]);
    setLocation("/comercial/contratos-de-socios/novo", `socio=${SELLER_ID}&produto=${PRODUCT_ID}`);
    renderPage(<PartnerContractNewPage />);
    const choose = async (name: RegExp) => {
      await userEvent.click(await screen.findByRole("combobox", { name: "Safra" }));
      await userEvent.click(await screen.findByRole("option", { name }));
    };

    await choose(/^Soja 2998\/99/);
    const until = screen.getByRole("textbox", { name: "Até" });
    expect(until).toHaveValue("30/04/2999");
    await choose(/^Soja 2000\/01/);
    expect(until).toHaveValue("");
  });

  it("keeps a harvest named in the URL without a product", async () => {
    serveEligibleSellers([{ partner_id: SELLER_ID, name: "Magno" }]);
    serveNextNumber("004/2026");
    serveHarvests([aHarvest({ id: HARVEST_ID, name: "Soja 2025/26" })]);
    setLocation("/comercial/contratos-de-socios/novo", `safra=${HARVEST_ID}`);
    renderPage(<PartnerContractNewPage />);
    expect(await screen.findAllByText(/Soja 2025\/26/)).not.toHaveLength(0);
  });
});
