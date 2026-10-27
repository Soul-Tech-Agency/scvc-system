import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aCompany } from "@/test/factories";
import { resetNavigation } from "@/test/navigation";

import { CONTRACT_ID, SALE_CONTRACT_ID, aContract, aSaleContract } from "../test/factories";
import { STEP_NAMES, choose, continueTo, fillFixedPrice, setupContractForm, stepHeading } from "../test/contract-form";
import { renderPage, serveContract, serveContractLinks, serveFixations, serveSales } from "../test/helpers";
import { ContractCreatePage, ContractEditPage } from "./contract-form";
import { ContractPage } from "./contract-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => resetNavigation());

const farm = () => ({ company: aCompany({ kind: "farm" }) });
const NOT_AVAILABLE = "Esta área não existe para a sua companhia";

describe("QA #58: contract form on a farm", () => {
  it("draws no Tipo radio, ignores ?tipo=compra, and sends a sale", async () => {
    const { bodies } = setupContractForm();
    renderPage(<ContractCreatePage />, { ...farm(), searchParams: "tipo=compra" });

    await stepHeading(STEP_NAMES.about);
    expect(screen.queryByRole("radio", { name: "Compra" })).not.toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "Venda" })).not.toBeInTheDocument();
    expect(screen.queryByText("Tipo de contrato")).not.toBeInTheDocument();

    await choose("Comprador", "Empresa B");
    await choose("Produto", "Soja");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
    await continueTo(STEP_NAMES.price);
    await fillFixedPrice("500", "6000");
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.saleExtras);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ kind: "sale" });
  });

  it("keeps the Tipo radio for a grain merchant", async () => {
    setupContractForm();
    renderPage(<ContractCreatePage />, { company: aCompany({ kind: "grain_merchant" }) });
    await stepHeading(STEP_NAMES.about);
    expect(screen.getByRole("radio", { name: "Compra" })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Venda" })).toBeInTheDocument();
  });
});

describe("QA #58: a purchase contract by id on a farm", () => {
  it("is not available on the detail page", async () => {
    serveContract(() => aContract({ id: CONTRACT_ID, kind: "purchase" }));
    serveFixations(() => []);
    serveContractLinks(() => []);
    serveSales(() => []);
    renderPage(<ContractPage id={CONTRACT_ID} />, farm());
    expect(await screen.findByText(NOT_AVAILABLE)).toBeInTheDocument();
  });

  it("is not available on the edit page", async () => {
    setupContractForm();
    serveContract(() => aContract({ id: CONTRACT_ID, kind: "purchase" }));
    renderPage(<ContractEditPage id={CONTRACT_ID} />, farm());
    expect(await screen.findByText(NOT_AVAILABLE)).toBeInTheDocument();
  });

  it("still opens for a grain merchant", async () => {
    serveContract(() => aContract({ id: CONTRACT_ID, kind: "purchase" }));
    serveFixations(() => []);
    serveContractLinks(() => []);
    serveSales(() => []);
    renderPage(<ContractPage id={CONTRACT_ID} />, { company: aCompany({ kind: "grain_merchant" }) });
    expect(await screen.findByRole("heading", { level: 2, name: "Ligações" })).toBeInTheDocument();
    expect(screen.queryByText(NOT_AVAILABLE)).not.toBeInTheDocument();
  });
});

describe("QA #58: a sale contract detail on a farm", () => {
  it("hides coverage and the links section, and does not fetch the links", async () => {
    serveContract(() => aSaleContract({ id: SALE_CONTRACT_ID }));
    serveFixations(() => []);
    const links = serveContractLinks(() => []);
    serveSales(() => []);
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />, farm());

    await screen.findByRole("heading", { level: 2, name: "Andamento" });
    expect(screen.queryByText("Coberto")).not.toBeInTheDocument();
    expect(screen.queryByText("Descoberto")).not.toBeInTheDocument();
    expect(screen.queryByRole("heading", { level: 2, name: "Ligações" })).not.toBeInTheDocument();
    expect(links.queries).toHaveLength(0);
  });

  it("shows coverage and the links section to a grain merchant", async () => {
    serveContract(() => aSaleContract({ id: SALE_CONTRACT_ID }));
    serveFixations(() => []);
    serveContractLinks(() => []);
    serveSales(() => []);
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />, { company: aCompany({ kind: "grain_merchant" }) });
    expect(await screen.findByRole("heading", { level: 2, name: "Ligações" })).toBeInTheDocument();
    expect(screen.getByText("Coberto")).toBeInTheDocument();
  });
});
