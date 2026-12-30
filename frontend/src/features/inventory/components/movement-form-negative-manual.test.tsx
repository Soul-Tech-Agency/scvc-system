import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { formatQuantity as formatUnit, type MeasureUnit, type ProductUnit } from "@/lib/units";
import { aMovement, aPartner, aStockBalance, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../test/helpers";
import {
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
const formatQuantity = (amount: number, unit: MeasureUnit) =>
  formatUnit(amount, unit).replace(/\u00a0/g, " ");
const UNCONFIRMED =
  "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.";
const COMPANY_SHORT = "Saldo insuficiente no estoque da companhia.";
const maria = aPartner({ id: "pm", name: "Maria Souza" });

type Sent = Record<string, unknown>;
type Balance = {
  owner_id: string | null;
  harvest_id: string | null;
  current: number | null;
  resulting: number | null;
  unit?: ProductUnit;
  product_id?: string;
};

function refuse(code: string, message: string, balance: Balance) {
  const sent: Sent[] = [];
  server.use(
    http.post("/movements", async ({ request }) => {
      const body = (await request.json()) as Sent;
      sent.push(body);
      if (code === "negative_balance_unconfirmed" && body.confirm_negative_balance === true) {
        return HttpResponse.json({ negative_balances: [], data: aMovement() }, { status: 201 });
      }
      const error = errorBody(code, message, "lines.0.quantity");
      return HttpResponse.json(
        {
          error: {
            ...error.error,
            balance: { index: 0, line: 0, product_id: "p1", unit: "kilogram", ...balance },
          },
        },
        { status: 422 },
      );
    }),
  );
  return sent;
}

const milhoNegative = aStockBalance({
  product_id: "p1",
  owner_id: "pj",
  owner_name: "João da Silva",
  harvest_id: "h1",
  harvest_name: "Soja 2025/26",
  quantity: -131_234_940,
  negative: true,
});

function serveNegativePartner() {
  serveMovementForm({
    partners: [joao, maria],
    balances: (query) => {
      if (query.get("owner_id") === "pj") {
        return query.get("product_id") === "d1"
          ? [{ ...dieselBalance, owner_id: "pj" }]
          : [milhoNegative];
      }
      return [];
    },
  });
}

async function fillCorrection(quantity: string) {
  await userEvent.click(await screen.findByRole("radio", { name: "Correção de dono ou safra" }));
  await continueStep(PRODUCT_STEP);
  await screen.findByText(`Disponível: ${formatQuantity(-131_234_940, "kg")}`);
  await userEvent.type(quantityBox(), quantity);
}

async function sendCorrectionToMaria() {
  await continueStep("Para onde");
  const para = screen.getByRole("group", { name: "Para" });
  await userEvent.click(within(para).getByRole("combobox", { name: "Dono" }));
  await userEvent.click(await screen.findByRole("option", { name: /Maria Souza/ }));
  await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));
}

describe("MovementFormPage — a correction or a decrease may take a partner below zero (#82 S1)", () => {
  beforeEach(() => {
    resetNavigation();
    serveNegativePartner();
    freezeClock();
  });

  afterEach(() => vi.useRealTimers());

  it("warns before sending, then confirms with the current and resulting balance and resends with the flag (AC-1, AC-11, AC-12)", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const sent = refuse("negative_balance_unconfirmed", UNCONFIRMED, {
      owner_id: "pj",
      harvest_id: "h1",
      current: -131_234_940,
      resulting: -202_460_980,
    });
    renderPage(<MovementFormPage />, {
      searchParams: "?tipo=transfer&produto=p1&dono=pj&safra=h1",
    });

    await fillCorrection("71226,04");
    expect(
      await screen.findByText("O saldo de João da Silva vai ficar negativo."),
    ).toBeInTheDocument();
    expect(screen.getByText("Disponível: −131.234,94 kg")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Usar tudo" })).not.toBeInTheDocument();

    await sendCorrectionToMaria();

    const confirm = await screen.findByRole("alertdialog", {
      name: "O saldo de João da Silva vai ficar mais negativo",
    });
    expect(
      within(confirm).getByText(
        "Saldo de João da Silva em Soja, safra Soja 2025/26: hoje −131.234,94 kg; depois deste lançamento, −202.460,98 kg.",
      ),
    ).toBeInTheDocument();
    expect(
      within(confirm).getByText("Quantidade deste lançamento: 71.226,04 kg."),
    ).toBeInTheDocument();
    expect(
      within(confirm).getByText("Destino: Maria Souza, safra Soja 2026/27, que fica com 71.226,04 kg."),
    ).toBeInTheDocument();
    expect(sent).toHaveLength(1);
    expect(sent[0]).not.toHaveProperty("confirm_negative_balance");

    await userEvent.click(within(confirm).getByRole("button", { name: "Lançar assim" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/movimentos"));
    expect(sent).toHaveLength(2);
    expect(sent[1]).toEqual({ ...sent[0], confirm_negative_balance: true });
    expect(sent[1]).toMatchObject({
      kind: "transfer",
      transfer_purpose: "correction",
      lines: [
        { product_id: "p1", owner_id: "pj", harvest_id: "h1", quantity: 71_226_040 },
        { product_id: "p1", owner_id: "pm", quantity: 71_226_040 },
      ],
    });
    expect(success).toHaveBeenCalled();
  });

  it("names the destination harvest on a correction between two harvests of the same partner (AC-1, L-2)", async () => {
    refuse("negative_balance_unconfirmed", UNCONFIRMED, {
      owner_id: "pj",
      harvest_id: "h1",
      current: -131_234_940,
      resulting: -202_460_980,
    });
    renderPage(<MovementFormPage />, {
      searchParams: "?tipo=transfer&produto=p1&dono=pj&safra=h1",
    });

    await fillCorrection("71226,04");
    await continueStep("Para onde");
    const para = screen.getByRole("group", { name: "Para" });
    await userEvent.click(within(para).getByRole("combobox", { name: "Dono" }));
    await userEvent.click(await screen.findByRole("option", { name: /João da Silva/ }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    const confirm = await screen.findByRole("alertdialog", {
      name: "O saldo de João da Silva vai ficar mais negativo",
    });
    expect(
      within(confirm).getByText(
        "Destino: João da Silva, safra Soja 2026/27, que fica com 71.226,04 kg.",
      ),
    ).toBeInTheDocument();
  });

  it("names the partner from the balances without partner:read (L-4)", async () => {
    refuse("negative_balance_unconfirmed", UNCONFIRMED, {
      owner_id: "pj",
      harvest_id: "h1",
      current: -131_234_940,
      resulting: -132_234_940,
    });
    renderPage(<MovementFormPage />, {
      searchParams: "?tipo=adjustment&produto=p1&dono=pj&safra=h1",
      membership: restrictedTo(
        "movement:create",
        "product:read",
        "harvest:read",
        "stock_balance:read",
      ),
    });

    await userEvent.click(await screen.findByRole("radio", { name: "Diminuir o saldo" }));
    await continueStep(PRODUCT_STEP);
    await userEvent.type(quantityBox(), "1000");
    expect(
      await screen.findByText("O saldo de João da Silva vai ficar negativo."),
    ).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Troca");
    await userEvent.click(screen.getByRole("button", { name: "Registrar ajuste" }));

    expect(
      await screen.findByRole("alertdialog", {
        name: "O saldo de João da Silva vai ficar mais negativo",
      }),
    ).toBeInTheDocument();
  });

  it("names 'sem safra' for grain without harvest and keeps the balances apart (AC-8)", async () => {
    refuse("negative_balance_unconfirmed", UNCONFIRMED, {
      owner_id: "pj",
      harvest_id: null,
      current: 0,
      resulting: -1_000_000,
    });
    renderPage(<MovementFormPage />, {
      searchParams: "?tipo=transfer&produto=p1&dono=pj&safra=sem-safra",
    });

    await userEvent.click(await screen.findByRole("radio", { name: "Correção de dono ou safra" }));
    await continueStep(PRODUCT_STEP);
    await userEvent.type(quantityBox(), "1000");
    await sendCorrectionToMaria();

    const confirm = await screen.findByRole("alertdialog", {
      name: "O saldo de João da Silva vai ficar negativo",
    });
    expect(
      within(confirm).getByText(
        "Saldo de João da Silva em Soja, sem safra: hoje 0 kg; depois deste lançamento, −1.000 kg.",
      ),
    ).toBeInTheDocument();
  });

  it("asks for a decrease adjustment of a non-grain product, and Voltar keeps the form and sends nothing (AC-2, AC-9, AC-12)", async () => {
    const sent = refuse(
      "negative_balance_unconfirmed",
      "O produtor não tem essa quantidade deste produto no estoque. Se lançar assim, o saldo dele fica negativo.",
      {
        owner_id: "pj",
        harvest_id: null,
        current: 3_000_000,
        resulting: -2_000_000,
        unit: "liter",
        product_id: "d1",
      },
    );
    renderPage(<MovementFormPage />, { searchParams: "?tipo=adjustment&produto=d1&dono=pj" });

    await userEvent.click(await screen.findByRole("radio", { name: "Diminuir o saldo" }));
    await continueStep(PRODUCT_STEP);
    await userEvent.type(quantityBox(), "5000");
    expect(
      await screen.findByText("O saldo de João da Silva vai ficar negativo."),
    ).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Troca entre parceiros");
    await userEvent.click(screen.getByRole("button", { name: "Registrar ajuste" }));

    const confirm = await screen.findByRole("alertdialog", {
      name: "O saldo de João da Silva vai ficar negativo",
    });
    expect(
      within(confirm).getByText(
        `Saldo de João da Silva em Diesel S10: hoje ${formatQuantity(3_000_000, "L")}; depois deste lançamento, ${formatQuantity(-2_000_000, "L")}.`,
      ),
    ).toBeInTheDocument();
    expect(within(confirm).queryByText(/^Destino:/)).not.toBeInTheDocument();

    await userEvent.click(within(confirm).getByRole("button", { name: "Voltar" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(quantityBox()).toHaveFocus());
    expect(quantityBox()).toHaveValue("5000");
    expect(sent).toHaveLength(1);
    expect(router.push).not.toHaveBeenCalled();
  });

  it("without stock_balance:read shows no numbers and still lets the member confirm (AC-3, AC-12)", async () => {
    const sent = refuse("negative_balance_unconfirmed", UNCONFIRMED, {
      owner_id: "pj",
      harvest_id: "h1",
      current: null,
      resulting: null,
    });
    renderPage(<MovementFormPage />, {
      searchParams: "?tipo=transfer&produto=p1&dono=pj&safra=h1",
      membership: restrictedTo(
        "movement:create",
        "product:read",
        "harvest:read",
        "partner:read",
      ),
    });

    await userEvent.click(await screen.findByRole("radio", { name: "Correção de dono ou safra" }));
    await continueStep(PRODUCT_STEP);
    await userEvent.type(quantityBox(), "71226,04");
    expect(screen.queryByText(/Disponível/)).not.toBeInTheDocument();
    expect(screen.queryByText(/vai ficar negativo\./)).not.toBeInTheDocument();
    await sendCorrectionToMaria();

    const confirm = await screen.findByRole("alertdialog", {
      name: "O saldo do produtor vai ficar negativo",
    });
    expect(within(confirm).getByText(UNCONFIRMED)).toBeInTheDocument();
    expect(within(confirm).queryByText(/kg/)).not.toBeInTheDocument();

    await userEvent.click(within(confirm).getByRole("button", { name: "Lançar assim" }));
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1]).toEqual({ ...sent[0], confirm_negative_balance: true });
  });

  it("keeps blocking the company's own stock: no warning, no dialog, the error under Quantidade (AC-4, AC-11)", async () => {
    serveMovementForm({
      partners: [joao, maria],
      balances: (query) =>
        query.get("company_stock") === "true"
          ? [aStockBalance({ product_id: "p1", harvest_id: "h1", quantity: 2_000_000 })]
          : [],
    });
    const sent = refuse("insufficient_stock", COMPANY_SHORT, {
      owner_id: null,
      harvest_id: "h1",
      current: 2_000_000,
      resulting: -8_000_000,
    });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=adjustment&produto=p1&safra=h1" });

    await userEvent.click(await screen.findByRole("radio", { name: "Diminuir o saldo" }));
    await continueStep(PRODUCT_STEP);
    await screen.findByText(`Disponível: ${formatQuantity(2_000_000, "kg")}`);
    await userEvent.type(quantityBox(), "10000");
    expect(screen.queryByText(/vai ficar negativo/)).not.toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Contagem");
    await userEvent.click(screen.getByRole("button", { name: "Registrar ajuste" }));

    expect(await screen.findByText(new RegExp(COMPANY_SHORT))).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(sent).toHaveLength(1);
    expect(sent[0]).not.toHaveProperty("confirm_negative_balance");
  });

  it.each([
    [
      "with the numbers",
      { current: 2_000_000, resulting: -8_000_000 },
      "Saldo do estoque da companhia em Soja, safra Soja 2025/26: hoje 2.000 kg; depois deste lançamento, −8.000 kg.",
    ],
    [
      "without them",
      { current: null, resulting: null },
      "O estoque da companhia não tem essa quantidade nesse saldo. Se lançar assim, ele fica negativo.",
    ],
  ])("names the company's stock when the API asks about a loss of its grain, %s", async (_, numbers, text) => {
    const sent = refuse("negative_balance_unconfirmed", "", {
      owner_id: null,
      harvest_id: "h1",
      ...numbers,
    });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=loss&produto=p1&safra=h1" });

    await stepHeading(PRODUCT_STEP);
    await userEvent.type(quantityBox(), "10000");
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Quebra");
    await userEvent.click(screen.getByRole("button", { name: "Registrar perda" }));

    const confirm = await screen.findByRole("alertdialog", {
      name: "O saldo do estoque da companhia vai ficar negativo",
    });
    expect(within(confirm).getByText(text)).toBeInTheDocument();
    await userEvent.click(within(confirm).getByRole("button", { name: "Lançar assim" }));

    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1]).toEqual({ ...sent[0], confirm_negative_balance: true });
  });

  it("does not warn when the partner's balance covers the quantity", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=adjustment&produto=d1&dono=pj" });

    await stepHeading("Tipo");
    await userEvent.click(await screen.findByRole("radio", { name: "Diminuir o saldo" }));
    await continueStep(PRODUCT_STEP);
    await userEvent.type(quantityBox(), "10");
    await screen.findByText(`Disponível: ${formatQuantity(3_000_000, "L")}`);
    expect(screen.queryByText(/vai ficar negativo/)).not.toBeInTheDocument();
  });
});

describe("MovementFormPage — only the owner adds to a negative partner balance (AC-14a)", () => {
  beforeEach(() => {
    resetNavigation();
    serveNegativePartner();
    freezeClock();
  });

  afterEach(() => vi.useRealTimers());

  it("says it before sending to a member who increases that balance", async () => {
    renderPage(<MovementFormPage />, {
      searchParams: "?tipo=adjustment&produto=p1&dono=pj&safra=h1",
      membership: restrictedTo("movement:create", "product:read", "harvest:read", "stock_balance:read"),
    });

    await userEvent.click(await screen.findByRole("radio", { name: "Aumentar o saldo" }));

    expect(
      await screen.findByText("Só o dono pode lançar entrada em saldo negativo de parceiro. Use Cobrar, Abater com o saldo ou Deixar de cobrar."),
    ).toBeInTheDocument();
  });
});
