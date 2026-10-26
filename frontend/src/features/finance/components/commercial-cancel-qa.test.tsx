import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { todayInBrasilia } from "@/lib/period";
import { aHarvest, aPartner, aProduct } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { BUYER_ID, CONTRACT_ID, HARVEST_ID, PRODUCER_ID, SOY_ID, aBoardPrice, aContract, sacks } from "../test/factories";
import {
  renderPage,
  serveBoardPrices,
  serveContract,
  serveContracts,
  serveHarvests,
  servePartners,
  serveProducts,
} from "../test/helpers";
import { ContractCreatePage, ContractEditPage } from "./contract-form";
import { PurchaseFormPage } from "./purchase-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => resetNavigation());

function serveCommon() {
  servePartners([aPartner({ id: BUYER_ID, name: "Empresa B", types: ["customer"] }), aPartner({ id: PRODUCER_ID, name: "Produtor A" })]);
  serveProducts([aProduct({ id: SOY_ID })]);
  serveHarvests([aHarvest({ id: HARVEST_ID })]);
  serveBoardPrices(() => [aBoardPrice({ effective_at: `${todayInBrasilia()}T11:00:00Z` })]);
  server.use(
    http.get("/stock-balances", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } })),
  );
}

describe("Cancelar in the forms of the comercial", () => {
  it("leaves the new contract at once when nothing was typed", async () => {
    serveCommon();
    renderPage(<ContractCreatePage />);
    await screen.findByRole("heading", { level: 2, name: "O contrato" });
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith("/comercial/contratos");
  });

  it("asks before dropping what was typed in the new contract", async () => {
    serveCommon();
    renderPage(<ContractCreatePage />);
    await screen.findByRole("heading", { level: 2, name: "O contrato" });
    await userEvent.type(screen.getByRole("textbox", { name: /Número do contrato/ }), "CT-1");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(router.push).not.toHaveBeenCalled();
    await userEvent.click(within(confirm).getByRole("button", { name: "Continuar editando" }));
    expect(screen.getByRole("textbox", { name: /Número do contrato/ })).toHaveValue("CT-1");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/comercial/contratos"));
  });

  it("goes back to the contract from its edit form, asking when notes were typed", async () => {
    serveCommon();
    serveContract(() => aContract());
    renderPage(<ContractEditPage id={CONTRACT_ID} />);
    const notes = await screen.findByRole("textbox", { name: /Observações/ });
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith(`/comercial/contratos/${CONTRACT_ID}`);
    router.push.mockClear();
    await userEvent.type(notes, "Nova");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/comercial/contratos/${CONTRACT_ID}`));
  });

  it("goes back to the purchases from the purchase form, asking when something was typed", async () => {
    serveCommon();
    serveContracts(() => []);
    renderPage(<PurchaseFormPage />);
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith("/comercial/compras");
    router.push.mockClear();
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "10");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(await screen.findByRole("alertdialog", { name: "Descartar as alterações?" })).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("goes back to the contract from a purchase form that came from it", async () => {
    serveCommon();
    const fixed = aContract({ partner_id: PRODUCER_ID, quantity: sacks(500) });
    serveContracts(() => [fixed]);
    serveContract(() => fixed);
    renderPage(<PurchaseFormPage />, { searchParams: `?contrato=${CONTRACT_ID}` });
    await screen.findByText("Produtor A");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith(`/comercial/contratos/${CONTRACT_ID}`);
  });
});
