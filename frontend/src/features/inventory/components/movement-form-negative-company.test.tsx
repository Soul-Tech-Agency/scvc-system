import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aMovement, aPartner, aStockBalance, errorBody } from "@/test/factories";
import { seriousAxeViolations } from "@/test/axe";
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
const COMPANY_HARVEST =
  "O estoque da companhia não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.";
const COMPANY_WITHOUT_HARVEST =
  "O estoque da companhia não tem essa quantidade no saldo sem safra. Se lançar assim, o saldo dele fica negativo.";
const COMPANY_SHORT = "Saldo insuficiente no estoque da companhia.";
const QUESTION_HARVEST =
  "Lançar assim? O saldo negativo vira sobra técnica quando a safra for fechada; ou cubra antes com uma entrada.";
const QUESTION_WITHOUT_HARVEST =
  "Lançar assim? Cubra depois com uma entrada ou um ajuste de «Aumentar o saldo».";
const maria = aPartner({ id: "pm", name: "Maria Souza" });

type Sent = Record<string, unknown>;
type Balance = {
  owner_id: string | null;
  harvest_id: string | null;
  current: number | null;
  resulting: number | null;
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

function serveCompany(quantity: number, harvestId: string | null = "h1") {
  serveMovementForm({
    partners: [joao, maria],
    balances: (query) =>
      query.get("company_stock") === "true"
        ? [
            aStockBalance({
              product_id: "p1",
              harvest_id: harvestId,
              harvest_name: harvestId ? "Soja 2025/26" : null,
              quantity,
              negative: quantity < 0,
            }),
          ]
        : [],
  });
}

async function decrease(quantity: string) {
  await userEvent.click(await screen.findByRole("radio", { name: "Diminuir o saldo" }));
  await continueStep(PRODUCT_STEP);
  await screen.findByText(/^Disponível:/);
  await userEvent.type(quantityBox(), quantity);
}

async function sendDecrease() {
  await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Contagem");
  await userEvent.click(screen.getByRole("button", { name: "Registrar ajuste" }));
}

describe("MovementFormPage — the company's own grain stock may go negative with confirmation (#145)", () => {
  beforeEach(() => {
    resetNavigation();
    freezeClock();
  });

  afterEach(() => vi.useRealTimers());

  it("warns under Quantidade, confirms with the numbers and resends with the flag (AC-3, AC-7, AC-11)", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveCompany(8_000_000);
    const sent = refuse("negative_balance_unconfirmed", COMPANY_HARVEST, {
      owner_id: null,
      harvest_id: "h1",
      current: 8_000_000,
      resulting: -2_000_000,
    });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=adjustment&produto=p1&safra=h1" });

    await decrease("10000");
    expect(await screen.findByText("O estoque da companhia vai ficar negativo.")).toBeInTheDocument();
    const after = await screen.findByText("Depois deste lançamento: −33,33 sc (−2.000 kg).");
    expect(after.closest('[aria-live="polite"]')).toBe(
      screen.getByText("O estoque da companhia vai ficar negativo.").closest('[aria-live="polite"]'),
    );
    expect(after.closest('[aria-live="polite"]')).not.toBeNull();
    expect(quantityBox()).toHaveAccessibleDescription(
      expect.stringContaining("O estoque da companhia vai ficar negativo."),
    );
    expect(quantityBox()).toHaveAccessibleDescription(expect.stringContaining("Depois deste lançamento:"));
    expect(quantityBox()).not.toHaveAttribute("aria-invalid", "true");

    await sendDecrease();

    const confirm = await screen.findByRole("alertdialog", {
      name: "O estoque da companhia vai ficar negativo",
    });
    expect(
      within(confirm).getByText(
        "Estoque da companhia em Soja, safra Soja 2025/26: hoje 133,33 sc (8.000 kg); depois deste lançamento, −33,33 sc (−2.000 kg).",
      ),
    ).toBeInTheDocument();
    expect(within(confirm).getByText(QUESTION_HARVEST)).toBeInTheDocument();
    expect(within(confirm).getByRole("button", { name: "Voltar" })).toHaveFocus();
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    expect(sent[0]).not.toHaveProperty("confirm_negative_balance");

    await userEvent.click(within(confirm).getByRole("button", { name: "Lançar assim" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/movimentos"));
    expect(sent).toHaveLength(2);
    expect(sent[1]).toEqual({ ...sent[0], confirm_negative_balance: true });
    expect(sent[1]).toMatchObject({
      kind: "adjustment",
      direction: "decrease",
      lines: [{ product_id: "p1", owner_id: null, harvest_id: "h1", quantity: 10_000_000 }],
    });
    expect(success).toHaveBeenCalledWith("Ajuste registrado.");
  });

  it("says 'mais negativo' and 'Disponível: 0 sc' when the balance is already below zero, and Voltar keeps the form (AC-9)", async () => {
    serveCompany(-24_414_130);
    const sent = refuse("negative_balance_unconfirmed", COMPANY_HARVEST, {
      owner_id: null,
      harvest_id: "h1",
      current: -24_414_130,
      resulting: -25_414_130,
    });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=adjustment&produto=p1&safra=h1" });

    await decrease("1000");
    expect(
      screen.getByText("Disponível: 0 sc. Saldo atual: −406,90 sc (−24.414,13 kg)."),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Usar tudo" })).toBeDisabled();
    expect(await screen.findByText("O estoque da companhia vai ficar mais negativo.")).toBeInTheDocument();
    expect(await screen.findByText("Depois deste lançamento: −423,57 sc (−25.414,13 kg).")).toBeInTheDocument();

    await sendDecrease();
    const confirm = await screen.findByRole("alertdialog", {
      name: "O estoque da companhia vai ficar mais negativo",
    });
    expect(
      within(confirm).getByText(
        "Estoque da companhia em Soja, safra Soja 2025/26: hoje −406,90 sc (−24.414,13 kg); depois deste lançamento, −423,57 sc (−25.414,13 kg).",
      ),
    ).toBeInTheDocument();

    await userEvent.click(within(confirm).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(quantityBox()).toHaveFocus());
    expect(sent).toHaveLength(1);
    expect(router.push).not.toHaveBeenCalled();
  });

  it("asks for a manual exit without harvest and never nets the harvests (AC-3, AC-8)", async () => {
    serveCompany(0, null);
    const sent = refuse("negative_balance_unconfirmed", COMPANY_WITHOUT_HARVEST, {
      owner_id: null,
      harvest_id: null,
      current: 0,
      resulting: -1_000_000,
    });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=p1&safra=sem-safra" });

    await stepHeading(PRODUCT_STEP);
    await screen.findByText("Disponível: 0 sc.");
    expect(screen.getByRole("button", { name: "Usar tudo" })).toBeDisabled();
    await userEvent.type(quantityBox(), "1000");
    expect(await screen.findByText("O estoque da companhia vai ficar negativo.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    const confirm = await screen.findByRole("alertdialog", {
      name: "O estoque da companhia vai ficar negativo",
    });
    expect(
      within(confirm).getByText(
        "Estoque da companhia em Soja, sem safra: hoje 0,00 sc (0 kg); depois deste lançamento, −16,67 sc (−1.000 kg).",
      ),
    ).toBeInTheDocument();
    expect(within(confirm).getByText(QUESTION_WITHOUT_HARVEST)).toBeInTheDocument();

    await userEvent.click(within(confirm).getByRole("button", { name: "Lançar assim" }));
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1]).toMatchObject({ kind: "exit", confirm_negative_balance: true });
  });

  it("names the destination's resulting balance on a correction from the company (AC-1)", async () => {
    serveCompany(2_000_000);
    refuse("negative_balance_unconfirmed", COMPANY_HARVEST, {
      owner_id: null,
      harvest_id: "h1",
      current: 2_000_000,
      resulting: -3_000_000,
    });
    renderPage(<MovementFormPage />, {
      searchParams: "?tipo=transfer&produto=p1&safra=h1",
    });

    await userEvent.click(await screen.findByRole("radio", { name: "Correção de dono ou safra" }));
    await continueStep(PRODUCT_STEP);
    await screen.findByText(/^Disponível:/);
    await userEvent.type(quantityBox(), "5000");
    expect(await screen.findByText("O estoque da companhia vai ficar negativo.")).toBeInTheDocument();
    await continueStep("Para onde");
    const para = screen.getByRole("group", { name: "Para" });
    await userEvent.click(within(para).getByRole("combobox", { name: "Dono" }));
    await userEvent.click(await screen.findByRole("option", { name: /Maria Souza/ }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    const confirm = await screen.findByRole("alertdialog", {
      name: "O estoque da companhia vai ficar negativo",
    });
    expect(
      within(confirm).getByText("Maria Souza fica com 83,33 sc (5.000 kg)."),
    ).toBeInTheDocument();
    expect(within(confirm).getByText(QUESTION_HARVEST)).toBeInTheDocument();
  });

  it("names the company's destination harvest on an own-to-own correction (N8)", async () => {
    serveCompany(2_000_000);
    refuse("negative_balance_unconfirmed", COMPANY_HARVEST, {
      owner_id: null,
      harvest_id: "h1",
      current: 2_000_000,
      resulting: -3_000_000,
    });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer&produto=p1&safra=h1" });

    await userEvent.click(await screen.findByRole("radio", { name: "Correção de dono ou safra" }));
    await continueStep(PRODUCT_STEP);
    await screen.findByText(/^Disponível:/);
    await userEvent.type(quantityBox(), "5000");
    await continueStep("Para onde");
    const para = screen.getByRole("group", { name: "Para" });
    await waitFor(() =>
      expect(within(para).getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"),
    );
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    const confirm = await screen.findByRole("alertdialog", {
      name: "O estoque da companhia vai ficar negativo",
    });
    expect(
      within(confirm).getByText("Estoque da companhia, safra Soja 2026/27, fica com 83,33 sc (5.000 kg)."),
    ).toBeInTheDocument();
  });

  it("says sem safra for the company's destination without harvest on an own-to-own correction (N8)", async () => {
    serveCompany(2_000_000);
    refuse("negative_balance_unconfirmed", COMPANY_HARVEST, {
      owner_id: null,
      harvest_id: "h1",
      current: 2_000_000,
      resulting: -3_000_000,
    });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer&produto=p1&safra=h1" });

    await userEvent.click(await screen.findByRole("radio", { name: "Correção de dono ou safra" }));
    await continueStep(PRODUCT_STEP);
    await screen.findByText(/^Disponível:/);
    await userEvent.type(quantityBox(), "5000");
    await continueStep("Para onde");
    const again = screen.getByRole("group", { name: "Para" });
    await waitFor(() =>
      expect(within(again).getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"),
    );
    await userEvent.click(within(again).getByRole("combobox", { name: "Safra" }));
    await userEvent.click(await screen.findByRole("option", { name: /Sem safra/ }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    const withoutHarvest = await screen.findByRole("alertdialog", {
      name: "O estoque da companhia vai ficar negativo",
    });
    expect(
      within(withoutHarvest).getByText("Estoque da companhia, sem safra, fica com 83,33 sc (5.000 kg)."),
    ).toBeInTheDocument();
  });

  it("keeps insufficient_stock under Quantidade for a Venda of the company's grain, with no warning and no dialog (AC-6)", async () => {
    serveCompany(2_000_000);
    const sent = refuse("insufficient_stock", COMPANY_SHORT, {
      owner_id: null,
      harvest_id: "h1",
      current: 2_000_000,
      resulting: -8_000_000,
    });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer&produto=p1&safra=h1" });

    await userEvent.click(await screen.findByRole("radio", { name: "Venda" }));
    await continueStep(PRODUCT_STEP);
    await screen.findByText(/^Disponível:/);
    await userEvent.type(quantityBox(), "10000");
    expect(screen.queryByText(/vai ficar negativo/)).not.toBeInTheDocument();
    await continueStep("Para onde");
    const para = screen.getByRole("group", { name: "Para" });
    await userEvent.click(within(para).getByRole("combobox", { name: "Dono" }));
    await userEvent.click(await screen.findByRole("option", { name: /João da Silva/ }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    expect(await screen.findByText(new RegExp(COMPANY_SHORT))).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(sent).toHaveLength(1);
  });

  it("keeps insufficient_stock under Quantidade for a company exit of a product that is not grain (AC-5)", async () => {
    serveMovementForm({
      partners: [joao, maria],
      balances: (query) => (query.get("company_stock") === "true" ? [dieselBalance] : []),
    });
    const sent = refuse("insufficient_stock", COMPANY_SHORT, {
      owner_id: null,
      harvest_id: null,
      current: 3_000_000,
      resulting: -2_000_000,
    });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1" });

    await stepHeading(PRODUCT_STEP);
    await screen.findByText(/^Disponível:/);
    await userEvent.type(quantityBox(), "5000");
    expect(screen.queryByText(/vai ficar negativo/)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    expect(await screen.findByText(new RegExp(COMPANY_SHORT))).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(sent).toHaveLength(1);
  });

  it("without stock_balance:read shows the API's message with no numbers and still confirms (AC-12, N11)", async () => {
    serveCompany(2_000_000);
    const sent = refuse("negative_balance_unconfirmed", COMPANY_HARVEST, {
      owner_id: null,
      harvest_id: "h1",
      current: null,
      resulting: null,
    });
    renderPage(<MovementFormPage />, {
      searchParams: "?tipo=adjustment&produto=p1&safra=h1",
      membership: restrictedTo("movement:create", "product:read", "harvest:read", "partner:read"),
    });

    await userEvent.click(await screen.findByRole("radio", { name: "Diminuir o saldo" }));
    await continueStep(PRODUCT_STEP);
    await userEvent.type(quantityBox(), "5000");
    expect(screen.queryByText(/Disponível/)).not.toBeInTheDocument();
    expect(screen.queryByText(/vai ficar negativo/)).not.toBeInTheDocument();
    await sendDecrease();

    const confirm = await screen.findByRole("alertdialog", {
      name: "O estoque da companhia vai ficar negativo",
    });
    expect(within(confirm).getByText(COMPANY_HARVEST)).toBeInTheDocument();
    expect(within(confirm).getByText("Lançar assim?")).toBeInTheDocument();
    expect(within(confirm).queryByText(/kg/)).not.toBeInTheDocument();

    await userEvent.click(within(confirm).getByRole("button", { name: "Lançar assim" }));
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1]).toEqual({ ...sent[0], confirm_negative_balance: true });
  });

  it("keeps the error under Quantidade for a loss of the company's grain, with no warning and no dialog (AC-6)", async () => {
    serveCompany(2_000_000);
    const sent = refuse("insufficient_stock", COMPANY_SHORT, {
      owner_id: null,
      harvest_id: "h1",
      current: 2_000_000,
      resulting: -8_000_000,
    });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=loss&produto=p1&safra=h1" });

    await stepHeading(PRODUCT_STEP);
    await screen.findByText(/^Disponível:/);
    await userEvent.type(quantityBox(), "10000");
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Quebra");
    expect(screen.queryByText(/vai ficar negativo/)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar perda" }));

    expect(await screen.findByText(new RegExp(COMPANY_SHORT))).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(sent).toHaveLength(1);
  });

  it("does not warn when the company's grain balance covers the quantity", async () => {
    serveCompany(8_000_000);
    renderPage(<MovementFormPage />, { searchParams: "?tipo=adjustment&produto=p1&safra=h1" });

    await decrease("100");
    expect(screen.getByRole("button", { name: "Usar tudo" })).toBeEnabled();
    expect(screen.queryByText(/vai ficar negativo/)).not.toBeInTheDocument();
    expect(screen.queryByText(/Depois deste lançamento/)).not.toBeInTheDocument();
  });
});
