import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { aMovement, aPartner, aStockBalance, errorBody } from "@/test/factories";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { renderPage } from "../test/helpers";
import {
  chooseKind,
  continueStep,
  dieselBalance,
  freezeClock,
  joao,
  quantityBox,
  serveMovementForm,
  stepHeading,
} from "../test/movement-form-harness";
import { MovementFormPage } from "./movement-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const PRODUCT_STEP = "Produto e quantidade";
const N4 = "O estoque da companhia vai ficar negativo";
const N12 =
  "O estoque da companhia não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.";
const COMPANY_SHORT = "Saldo insuficiente no estoque da companhia.";
const maria = aPartner({ id: "pm", name: "Maria Souza" });

type Sent = Record<string, unknown>;

type Balance = { harvest_id: string | null; current: number | null; resulting: number | null } & {
  product_id?: string;
  unit?: "kilogram" | "liter" | "unit";
};

function refuseWith(code: string, message: string, balance: Balance) {
  const sent: Sent[] = [];
  server.use(
    http.post("/movements", async ({ request }) => {
      const body = (await request.json()) as Sent;
      sent.push(body);
      if (code === "negative_balance_unconfirmed" && body.confirm_negative_balance === true) {
        return HttpResponse.json({ negative_balances: [], data: aMovement() }, { status: 201 });
      }
      const { error } = errorBody(code, message, "lines.0.quantity");
      return HttpResponse.json(
        {
          error: {
            ...error,
            balance: { index: 0, line: 0, product_id: "p1", unit: "kilogram", owner_id: null, ...balance },
          },
        },
        { status: 422 },
      );
    }),
  );
  return sent;
}

function serveCompanySoja(quantity: number | null) {
  serveMovementForm({
    partners: [joao, maria],
    balances: (query) =>
      query.get("company_stock") === "true" && query.get("product_id") === "p1" && quantity !== null
        ? [
            aStockBalance({
              product_id: "p1",
              harvest_id: "h1",
              harvest_name: "Soja 2025/26",
              quantity,
              negative: quantity < 0,
            }),
          ]
        : [],
  });
}

describe("MovementFormPage, QA of the company's own grain stock below zero (#145 AC-3, AC-5, AC-6, AC-11)", () => {
  beforeEach(() => {
    resetNavigation();
    freezeClock();
  });

  afterEach(() => vi.useRealTimers());

  it("does not warn when the typed quantity is exactly the company's balance", async () => {
    serveCompanySoja(8_000_000);
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=p1&safra=h1" });

    await stepHeading(PRODUCT_STEP);
    await screen.findByText("Disponível: 8.000 kg");
    await userEvent.type(quantityBox(), "8000");

    expect(screen.queryByText(/vai ficar/)).not.toBeInTheDocument();
    expect(screen.queryByText(/Depois deste lançamento/)).not.toBeInTheDocument();
  });

  it("treats a company with no balance row as zero and still warns instead of blocking", async () => {
    serveCompanySoja(null);
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=p1&safra=h1" });

    await stepHeading(PRODUCT_STEP);
    expect(await screen.findByText("Disponível: 0 sc.")).toBeInTheDocument();
    await userEvent.type(quantityBox(), "600");

    expect(await screen.findByText("O estoque da companhia vai ficar negativo.")).toBeInTheDocument();
    expect(screen.getByText("Depois deste lançamento: −10,00 sc (−600 kg).")).toBeInTheDocument();
  });

  it("shows no warning and no balance line on an entry into the company's stock", async () => {
    serveCompanySoja(8_000_000);
    renderPage(<MovementFormPage />, { searchParams: "?tipo=entry&produto=p1&safra=h1" });

    await stepHeading(PRODUCT_STEP);
    await userEvent.type(quantityBox(), "10000");

    expect(screen.queryByText(/Disponível/)).not.toBeInTheDocument();
    expect(screen.queryByText(/vai ficar/)).not.toBeInTheDocument();
  });

  it("sends a company grain decrease adjustment without the flag first and with it after Lançar assim", async () => {
    serveCompanySoja(8_000_000);
    const sent = refuseWith("negative_balance_unconfirmed", N12, {
      harvest_id: "h1",
      current: 8_000_000,
      resulting: -2_000_000,
    });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=adjustment&produto=p1&safra=h1" });

    await userEvent.click(await screen.findByRole("radio", { name: "Diminuir o saldo" }));
    await continueStep(PRODUCT_STEP);
    await screen.findByText("Disponível: 8.000 kg");
    await userEvent.type(quantityBox(), "10000");
    expect(await screen.findByText("O estoque da companhia vai ficar negativo.")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Contagem");
    await userEvent.click(screen.getByRole("button", { name: "Registrar ajuste" }));

    const confirm = await screen.findByRole("alertdialog", { name: N4 });
    await userEvent.click(within(confirm).getByRole("button", { name: "Lançar assim" }));

    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[0]).toMatchObject({ kind: "adjustment", direction: "decrease" });
    expect(sent[0]).not.toHaveProperty("confirm_negative_balance");
    expect(sent[1]).toEqual({ ...sent[0], confirm_negative_balance: true });
  });

  it("keeps the form, sends nothing more, and returns the focus to Quantidade on Voltar", async () => {
    serveCompanySoja(8_000_000);
    const sent = refuseWith("negative_balance_unconfirmed", N12, {
      harvest_id: "h1",
      current: 8_000_000,
      resulting: -2_000_000,
    });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=p1&safra=h1" });

    await stepHeading(PRODUCT_STEP);
    await screen.findByText("Disponível: 8.000 kg");
    await userEvent.type(quantityBox(), "10000");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    const confirm = await screen.findByRole("alertdialog", { name: N4 });

    await userEvent.click(within(confirm).getByRole("button", { name: "Voltar" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(quantityBox()).toHaveFocus());
    expect(quantityBox()).toHaveValue("10000");
    expect(sent).toHaveLength(1);
  });

  it("has no serious accessibility violation with the confirmation open, and Esc leaves the form as it was", async () => {
    serveCompanySoja(8_000_000);
    refuseWith("negative_balance_unconfirmed", N12, { harvest_id: "h1", current: 8_000_000, resulting: -2_000_000 });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=p1&safra=h1" });

    await stepHeading(PRODUCT_STEP);
    await screen.findByText("Disponível: 8.000 kg");
    await userEvent.type(quantityBox(), "10000");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    await screen.findByRole("alertdialog", { name: N4 });

    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(quantityBox()).toHaveValue("10000");
  });

  it("keeps blocking the company's exit of a product that is not grain, with the error under Quantidade (AC-5)", async () => {
    serveMovementForm({
      partners: [joao, maria],
      balances: (query) =>
        query.get("company_stock") === "true" ? [{ ...dieselBalance, quantity: 2_000_000 }] : [],
    });
    const sent = refuseWith("insufficient_stock", COMPANY_SHORT, {
      harvest_id: null,
      current: 2_000_000,
      resulting: -8_000_000,
      product_id: "d1",
      unit: "liter",
    });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1" });

    await stepHeading(PRODUCT_STEP);
    await screen.findByText(/Disponível: 2\.000/);
    await userEvent.type(quantityBox(), "10000");
    expect(screen.queryByText(/vai ficar negativo/)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    expect(await screen.findByText(new RegExp(COMPANY_SHORT))).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(sent).toHaveLength(1);
    expect(sent[0]).not.toHaveProperty("confirm_negative_balance");
  });

  it("keeps blocking a Perda from the company's grain stock: no warning, no dialog, the error under Quantidade (AC-6)", async () => {
    serveCompanySoja(8_000_000);
    const sent = refuseWith("insufficient_stock", COMPANY_SHORT, {
      harvest_id: "h1",
      current: 8_000_000,
      resulting: -2_000_000,
    });
    renderPage(<MovementFormPage />, { searchParams: "?produto=p1&safra=h1" });

    await chooseKind("Perda");
    await continueStep(PRODUCT_STEP);
    await screen.findByText("Disponível: 8.000 kg");
    await userEvent.type(quantityBox(), "10000");
    expect(screen.queryByText(/vai ficar negativo/)).not.toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Quebra");
    await userEvent.click(screen.getByRole("button", { name: "Registrar perda" }));

    expect(await screen.findByText(new RegExp(COMPANY_SHORT))).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(sent[0]).not.toHaveProperty("confirm_negative_balance");
  });
});
