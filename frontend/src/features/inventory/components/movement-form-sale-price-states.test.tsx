import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aCompany, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { financeSettings } from "../test/finance-factories";
import { renderPage } from "../test/helpers";
import {
  chooseProduct,
  continueStep,
  quantityBox,
  serveMovementForm,
  stepHeading,
  type FormHarness,
} from "../test/movement-form-harness";
import { MovementFormPage } from "./movement-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const TAIL = "Se não houver nenhuma lousa, a venda fica sem preço até alguém que pode editar vendas informar.";
const PRODUCT_STEP = "Produto e quantidade";
const DESTINATION_STEP = "Para onde";

let harness: FormHarness;
let settingsReads: number;

type Reply = { markup: number } | { status: 403 | 404 | 500 } | "network";

function gate() {
  let open: () => void = () => undefined;
  const promise = new Promise<void>((resolve) => {
    open = resolve;
  });
  return { promise, open };
}

function serveSettings(reply: Reply = { markup: 1_000 }, hold?: Promise<void>) {
  settingsReads = 0;
  server.use(
    http.get("/finance/settings", async () => {
      settingsReads += 1;
      if (hold) await hold;
      if (reply === "network") return HttpResponse.error();
      if ("status" in reply) {
        return HttpResponse.json(errorBody("internal", "Falha."), { status: reply.status });
      }
      return HttpResponse.json({
        data: financeSettings({ withdrawal_markup_per_sack: reply.markup }),
      });
    }),
  );
}

const para = () => screen.getByRole("group", { name: "Para" });
const buyerBox = () => within(para()).getByRole("combobox", { name: "Dono" });

async function reachDestination() {
  await continueStep(PRODUCT_STEP);
  await chooseProduct(/^Diesel S10/);
  await userEvent.type(quantityBox(), "50");
  await continueStep(DESTINATION_STEP);
}

async function backToKind() {
  await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
  await stepHeading(PRODUCT_STEP);
  await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
  await stepHeading("Tipo");
}

async function forwardToDestination() {
  await continueStep(PRODUCT_STEP);
  await continueStep(DESTINATION_STEP);
}

async function openSale(options: Parameters<typeof renderPage>[1] = {}) {
  renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer", ...options });
  await userEvent.click(await screen.findByRole("radio", { name: "Venda" }));
  await reachDestination();
}

describe("MovementFormPage, the price line of a Venda, with the markup", () => {
  beforeEach(() => {
    resetNavigation();
    harness = serveMovementForm();
  });

  it.each([
    [1_000, "R$ 10,00"],
    [1_550, "R$ 15,50"],
    [123_456, "R$ 1.234,56"],
    [0, "R$ 0,00"],
  ])("writes %i cents as %s", async (markup, shown) => {
    serveSettings({ markup });
    await openSale();

    const line = await within(para()).findByText(/O financeiro cobra/);

    expect(line).toHaveTextContent(`O financeiro cobra a última lousa lançada mais ${shown} por saca. ${TAIL}`);
  });

  it("puts the link to the finance settings right after the sentence", async () => {
    serveSettings();
    await openSale();

    const line = await within(para()).findByText(/O financeiro cobra/);

    const link = within(line).getByRole("link", { name: "Ver as configurações (abre em outra aba)" });
    expect(link).toHaveAttribute("href", "/financeiro/configuracoes");
    expect(link).toHaveAttribute("target", "_blank");
    expect(line.textContent?.endsWith("Ver as configurações (abre em outra aba)")).toBe(true);
  });
});

describe("MovementFormPage, the price line of a Venda, only in a Venda", () => {
  beforeEach(() => {
    resetNavigation();
    harness = serveMovementForm();
  });

  it.each([
    ["entry", "Entrada"],
    ["exit", "Saída"],
    ["adjustment", "Ajuste"],
    ["loss", "Perda"],
  ])("makes no read and draws no line for %s", async (kind) => {
    serveSettings();
    renderPage(<MovementFormPage />, { searchParams: `?tipo=${kind}` });

    expect(await screen.findByRole("heading", { level: 2 })).toBeInTheDocument();
    await new Promise((resolve) => setTimeout(resolve, 60));

    expect(settingsReads).toBe(0);
    expect(screen.queryByText(/O financeiro cobra/)).toBeNull();
    expect(screen.queryByRole("link", { name: "Ver as configurações (abre em outra aba)" })).toBeNull();
  });

  it("makes no read and draws no line for a transfer to another company", async () => {
    harness = serveMovementForm({
      companies: [aCompany(), aCompany({ id: "c2", name: "Cerealista Filial", document: "11222333000262" })],
    });
    serveSettings();
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    await userEvent.click(await screen.findByRole("radio", { name: "Para outra companhia" }));
    await reachDestination();
    expect(await screen.findByRole("combobox", { name: "Companhia de destino" })).toBeInTheDocument();
    await new Promise((resolve) => setTimeout(resolve, 60));

    expect(settingsReads).toBe(0);
    expect(screen.queryByText(/O financeiro cobra/)).toBeNull();
  });

  it("draws the line only while Venda is the chosen type of transfer", async () => {
    serveSettings();
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    await userEvent.click(await screen.findByRole("radio", { name: "Correção de dono ou safra" }));
    await reachDestination();
    expect(screen.queryByText(/O financeiro cobra/)).toBeNull();

    await backToKind();
    await userEvent.click(screen.getByRole("radio", { name: "Venda" }));
    await forwardToDestination();
    expect(await screen.findByText(/O financeiro cobra/)).toBeInTheDocument();

    await backToKind();
    await userEvent.click(screen.getByRole("radio", { name: "Correção de dono ou safra" }));
    await forwardToDestination();
    await waitFor(() => expect(screen.queryByText(/O financeiro cobra/)).toBeNull());
    expect(screen.queryByRole("link", { name: "Ver as configurações (abre em outra aba)" })).toBeNull();

    await backToKind();
    await userEvent.click(screen.getByRole("radio", { name: "Venda" }));
    await forwardToDestination();
    expect(await screen.findByText(/O financeiro cobra/)).toBeInTheDocument();
  });
});

describe("MovementFormPage, the price line of a Venda, when the read fails", () => {
  beforeEach(() => {
    resetNavigation();
    harness = serveMovementForm();
  });

  it.each<[string, Reply]>([
    ["403", { status: 403 }],
    ["404", { status: 404 }],
    ["500", { status: 500 }],
    ["a network failure", "network"],
  ])("draws no line, no skeleton, and no description after %s, and the sale registers", async (_name, reply) => {
    serveSettings(reply);
    await openSale();
    await waitFor(() => expect(settingsReads).toBe(1));

    await userEvent.click(buyerBox());
    await userEvent.click(await screen.findByRole("option", { name: /João da Silva/ }));

    await waitFor(() => expect(para().querySelector('[data-slot="skeleton"]')).toBeNull());
    expect(screen.queryByText(/O financeiro cobra/)).toBeNull();
    expect(screen.queryByRole("link", { name: "Ver as configurações (abre em outra aba)" })).toBeNull();
    expect(buyerBox()).not.toHaveAttribute("aria-describedby");
    expect(screen.queryByRole("alert")).toBeNull();

    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));
    await waitFor(() => expect(harness.sent).toHaveLength(1));
  });

  it("replaces the skeleton with nothing when a slow read finally fails", async () => {
    const hold = gate();
    serveSettings({ status: 500 }, hold.promise);
    await openSale();

    expect(para().querySelector('[data-slot="skeleton"]')).not.toBeNull();
    hold.open();
    await waitFor(() => expect(para().querySelector('[data-slot="skeleton"]')).toBeNull());
    expect(screen.queryByText(/O financeiro cobra/)).toBeNull();
    expect(buyerBox()).not.toHaveAttribute("aria-describedby");
  });

  it("does not guess an amount while the read is pending", async () => {
    const hold = gate();
    serveSettings({ markup: 1_000 }, hold.promise);
    await openSale();

    expect(screen.queryByText(/O financeiro cobra/)).toBeNull();
    expect(para()).not.toHaveTextContent("R$");
    hold.open();
    expect(await within(para()).findByText(/O financeiro cobra/)).toBeInTheDocument();
  });
});

describe("MovementFormPage, the price line of a Venda, and the buyer field", () => {
  beforeEach(() => {
    resetNavigation();
    harness = serveMovementForm();
  });

  it("describes the buyer by its error and by the price line together", async () => {
    serveSettings({ markup: 1_500 });
    await openSale();
    await within(para()).findByText(/O financeiro cobra/);

    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    expect(await screen.findByText("Escolha o parceiro que comprou.")).toBeInTheDocument();
    expect(buyerBox()).toHaveAttribute("aria-invalid", "true");
    expect(buyerBox()).toHaveAccessibleDescription(
      /Escolha o parceiro que comprou\..*O financeiro cobra a última lousa lançada mais R\$\s15,00 por saca\./,
    );
  });

  it("makes the link reachable with Tab right after the buyer", async () => {
    serveSettings();
    await openSale();
    await within(para()).findByText(/O financeiro cobra/);

    buyerBox().focus();
    await userEvent.tab();

    expect(screen.getByRole("link", { name: "Ver as configurações (abre em outra aba)" })).toHaveFocus();
  });

  it("stops a Venda on the kind step, and says why, when no partner can be listed", async () => {
    serveSettings();
    renderPage(<MovementFormPage />, {
      searchParams: "?tipo=transfer",
      membership: restrictedTo("movement:create", "product:read", "stock_balance:read"),
    });

    await userEvent.click(await screen.findByRole("radio", { name: "Venda" }));

    const next = screen.getByRole("button", { name: "Continuar" });
    expect(next).toBeDisabled();
    expect(next).toHaveAccessibleDescription("Você não tem permissão para ver os parceiros.");
    expect(harness.sent).toEqual([]);
  });
});
