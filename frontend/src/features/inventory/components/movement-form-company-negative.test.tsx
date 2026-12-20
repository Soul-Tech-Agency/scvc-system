import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { aCompany, aMovement, aPartner, aStockBalance, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../test/helpers";
import {
  continueStep,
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
const N5 = "O estoque da companhia vai ficar mais negativo";
const N9 =
  "Lançar assim? No fechamento da safra, você escolhe se ele vira sobra técnica ou se cobre com uma entrada.";
const N10 = "Lançar assim? Cubra depois com uma entrada ou um ajuste de «Aumentar o saldo».";
const N12 =
  "O estoque da companhia não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.";
const N13 =
  "O estoque da companhia não tem essa quantidade no saldo sem safra. Se lançar assim, o saldo dele fica negativo.";
const maria = aPartner({ id: "pm", name: "Maria Souza" });

type Sent = Record<string, unknown>;
type Balance = { harvest_id: string | null; current: number | null; resulting: number | null };

function refuseCompany(message: string, balance: Balance) {
  const sent: Sent[] = [];
  server.use(
    http.post("/movements", async ({ request }) => {
      const body = (await request.json()) as Sent;
      sent.push(body);
      if (body.confirm_negative_balance === true) {
        return HttpResponse.json({ negative_balances: [], data: aMovement() }, { status: 201 });
      }
      const { error } = errorBody("negative_balance_unconfirmed", message, "lines.0.quantity");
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

function serveCompanyGrain(quantity: number, harvestId: string | null = "h1") {
  serveMovementForm({
    partners: [joao, maria],
    balances: (query) =>
      query.get("company_stock") === "true" && query.get("product_id") === "p1"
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

const dialog = (name: string) => screen.findByRole("alertdialog", { name });

describe("MovementFormPage — the company's own grain stock may go below zero after a confirmation (#145)", () => {
  beforeEach(() => {
    resetNavigation();
    freezeClock();
  });

  afterEach(() => vi.useRealTimers());

  it("warns under Quantidade with the resulting balance, then confirms with N6 and N9 and resends with the flag", async () => {
    serveCompanyGrain(8_000_000);
    const sent = refuseCompany(N12, { harvest_id: "h1", current: 8_000_000, resulting: -2_000_000 });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=p1&safra=h1" });

    await stepHeading(PRODUCT_STEP);
    await screen.findByText("Disponível: 8.000 kg");
    await userEvent.type(quantityBox(), "10000");
    expect(await screen.findByText("O estoque da companhia vai ficar negativo.")).toBeInTheDocument();
    expect(screen.getByText("Depois deste lançamento: −33,33 sc (−2.000 kg).")).toBeInTheDocument();
    expect(quantityBox()).not.toHaveAttribute("aria-invalid", "true");

    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    const confirm = await dialog(N4);
    expect(
      within(confirm).getByText(
        "Estoque da companhia em Soja, safra Soja 2025/26: hoje 133,33 sc (8.000 kg); depois deste lançamento, −33,33 sc (−2.000 kg).",
      ),
    ).toBeInTheDocument();
    expect(within(confirm).getByText(N9)).toBeInTheDocument();
    await waitFor(() => expect(within(confirm).getByRole("button", { name: "Voltar" })).toHaveFocus());
    expect(sent[0]).not.toHaveProperty("confirm_negative_balance");

    await userEvent.click(within(confirm).getByRole("button", { name: "Lançar assim" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/movimentos"));
    expect(sent).toHaveLength(2);
    expect(sent[1]).toEqual({ ...sent[0], confirm_negative_balance: true });
  });

  it("shows Disponível 0 sc with the current balance, disables Usar tudo, and says «mais negativo» to a farm (N2, N3, N5, N10)", async () => {
    serveCompanyGrain(-2_000_000);
    refuseCompany(N12, { harvest_id: "h1", current: -2_000_000, resulting: -3_000_000 });
    renderPage(<MovementFormPage />, {
      searchParams: "?tipo=adjustment&produto=p1&safra=h1",
      company: aCompany({ kind: "farm" }),
    });

    await userEvent.click(await screen.findByRole("radio", { name: "Diminuir o saldo" }));
    await continueStep(PRODUCT_STEP);
    expect(
      await screen.findByText("Disponível: 0 sc. Saldo atual: −33,33 sc (−2.000 kg)."),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Usar tudo" })).toBeDisabled();
    await userEvent.type(quantityBox(), "1000");
    expect(await screen.findByText("O estoque da companhia vai ficar mais negativo.")).toBeInTheDocument();
    expect(screen.getByText("Depois deste lançamento: −50,00 sc (−3.000 kg).")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Contagem");
    await userEvent.click(screen.getByRole("button", { name: "Registrar ajuste" }));

    const confirm = await dialog(N5);
    expect(
      within(confirm).getByText(
        "Estoque da companhia em Soja, safra Soja 2025/26: hoje −33,33 sc (−2.000 kg); depois deste lançamento, −50,00 sc (−3.000 kg).",
      ),
    ).toBeInTheDocument();
    expect(within(confirm).getByText(N10)).toBeInTheDocument();
    expect(within(confirm).queryByText(N9)).toBeNull();
  });

  it("names the destination's resulting balance on a correction (N8)", async () => {
    serveCompanyGrain(8_000_000);
    refuseCompany(N12, { harvest_id: "h1", current: 8_000_000, resulting: -2_000_000 });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer&produto=p1&safra=h1" });

    await userEvent.click(await screen.findByRole("radio", { name: "Correção de dono ou safra" }));
    await continueStep(PRODUCT_STEP);
    await screen.findByText("Disponível: 8.000 kg");
    await userEvent.type(quantityBox(), "10000");
    await continueStep("Para onde");
    const para = screen.getByRole("group", { name: "Para" });
    await userEvent.click(within(para).getByRole("combobox", { name: "Dono" }));
    await userEvent.click(await screen.findByRole("option", { name: /Maria Souza/ }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    const confirm = await dialog(N4);
    expect(within(confirm).getByText("Maria Souza fica com 166,67 sc (10.000 kg).")).toBeInTheDocument();
  });

  it("keeps the sem safra balance apart and asks with N7 and N10 (AC-8)", async () => {
    serveCompanyGrain(500_000, null);
    refuseCompany(N13, { harvest_id: null, current: 500_000, resulting: -500_000 });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=p1&safra=sem-safra" });

    await stepHeading(PRODUCT_STEP);
    await screen.findByText("Disponível: 500 kg");
    await userEvent.type(quantityBox(), "1000");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    const confirm = await dialog(N4);
    expect(
      within(confirm).getByText(
        "Estoque da companhia em Soja, sem safra: hoje 8,33 sc (500 kg); depois deste lançamento, −8,33 sc (−500 kg).",
      ),
    ).toBeInTheDocument();
    expect(within(confirm).getByText(N10)).toBeInTheDocument();
  });

  it("shows the API's message and only «Lançar assim?» without stock_balance:read (N11)", async () => {
    serveCompanyGrain(8_000_000);
    refuseCompany(N12, { harvest_id: "h1", current: null, resulting: null });
    renderPage(<MovementFormPage />, {
      searchParams: "?tipo=exit&produto=p1&safra=h1",
      membership: restrictedTo("movement:create", "product:read", "harvest:read", "partner:read"),
    });

    await stepHeading(PRODUCT_STEP);
    await userEvent.type(quantityBox(), "10000");
    expect(screen.queryByText(/vai ficar negativo/)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    const confirm = await dialog(N4);
    expect(within(confirm).getByText(N12)).toBeInTheDocument();
    expect(within(confirm).getByText("Lançar assim?")).toBeInTheDocument();
    expect(within(confirm).queryByText(/sc/)).toBeNull();
  });
  it("registers a manual Saída of the company's grain beyond its balance only after the confirmation (AC-3)", async () => {
    serveCompanyGrain(8_000_000);
    const sent = refuseCompany(N12, { harvest_id: "h1", current: 8_000_000, resulting: -2_000_000 });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=p1&safra=h1" });

    await stepHeading(PRODUCT_STEP);
    await screen.findByText("Disponível: 8.000 kg");
    await userEvent.type(quantityBox(), "10000");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    const confirm = await dialog(N4);
    await userEvent.click(within(confirm).getByRole("button", { name: "Lançar assim" }));

    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[0]).toMatchObject({
      kind: "exit",
      lines: [{ product_id: "p1", owner_id: null, harvest_id: "h1", quantity: 10_000_000 }],
    });
    expect(sent[0]).not.toHaveProperty("confirm_negative_balance");
    expect(sent[1]).toMatchObject({ kind: "exit", confirm_negative_balance: true });
  });

  it("keeps the plain Disponível on a Perda of a negative company stock: no N3, no Usar tudo", async () => {
    serveCompanyGrain(-2_000_000);
    renderPage(<MovementFormPage />, { searchParams: "?tipo=loss&produto=p1&safra=h1" });

    await stepHeading(PRODUCT_STEP);
    expect(await screen.findByText("Disponível: −2.000 kg")).toBeInTheDocument();
    expect(screen.queryByText(/Disponível: 0 sc/)).toBeNull();
    expect(screen.queryByRole("button", { name: "Usar tudo" })).toBeNull();
    await userEvent.type(quantityBox(), "1000");
    expect(screen.queryByText(/vai ficar/)).toBeNull();
  });
});
