import { configure, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../test/helpers";
import { PurchasesPage } from "./purchases-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

describe("PurchasesPage: the purchase tabs", () => {
  it("shows the two tabs to a member who reads both kinds of purchase", async () => {
    renderPage(<PurchasesPage />, { membership: restrictedTo("purchase:read", "purchase_request:read") });
    expect(await screen.findByRole("link", { name: /Pedidos de compra/ })).toHaveAttribute(
      "href",
      "/comercial/compras/pedidos",
    );
  });

  it("sends a member who reads only purchase requests to the requests", async () => {
    renderPage(<PurchasesPage />, { membership: restrictedTo("purchase_request:read") });
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/comercial/compras/pedidos"));
  });

  it("is forbidden without either permission", () => {
    renderPage(<PurchasesPage />, { membership: restrictedTo("sale:read") });
    expect(screen.getByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });
});
