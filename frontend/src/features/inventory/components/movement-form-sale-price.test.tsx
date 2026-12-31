import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { aCompany, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { financeSettings } from "../test/finance-factories";
import { serveBoardPrice } from "../test/grain-debts";
import { renderPage } from "../test/helpers";
import {
  chooseProduct,
  continueStep,
  freezeClock,
  quantityBox,
  serveMovementForm,
  type FormHarness,
} from "../test/movement-form-harness";
import { MovementFormPage } from "./movement-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const PRICE_LINE =
  "O financeiro cobra a última lousa lançada mais R$ 15,00 por saca. Se não houver nenhuma lousa, a venda fica sem preço até alguém que pode editar vendas informar.";

const SETTINGS_LINK = "Ver as configurações (abre em outra aba)";

let harness: FormHarness;
let settingsReads: number;

function serveSettings(reply: "ok" | "forbidden" = "ok", hold?: Promise<void>) {
  settingsReads = 0;
  server.use(
    http.get("/finance/settings", async ({ response }) => {
      settingsReads += 1;
      if (hold) await hold;
      if (reply === "forbidden") {
        return response(403).json(errorBody("forbidden", "Você não tem permissão."));
      }
      return response(200).json({ data: financeSettings({ withdrawal_markup_per_sack: 1_500 }) });
    }),
  );
}

function buyerBox() {
  return within(screen.getByRole("group", { name: "Para" })).getByRole("combobox", { name: "Dono" });
}

async function reachDestination() {
  await continueStep("Produto e quantidade");
  await chooseProduct(/^Diesel S10/);
  await userEvent.type(quantityBox(), "50");
  await continueStep("Para onde");
}

describe("MovementFormPage, the price line of a Venda", () => {
  beforeEach(() => {
    resetNavigation();
    harness = serveMovementForm();
  });

  it("reads the finance settings only when Venda is chosen and ties the line to the buyer", async () => {
    serveSettings();
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    await userEvent.click(await screen.findByRole("radio", { name: "Correção de dono ou safra" }));
    expect(settingsReads).toBe(0);
    expect(screen.queryByText(/O financeiro cobra/)).toBeNull();

    await userEvent.click(screen.getByRole("radio", { name: "Venda" }));
    await waitFor(() => expect(settingsReads).toBe(1));
    await reachDestination();

    const para = screen.getByRole("group", { name: "Para" });
    expect(await within(para).findByText(/O financeiro cobra/)).toHaveTextContent(PRICE_LINE);
    const link = within(para).getByRole("link", { name: SETTINGS_LINK });
    expect(link).toHaveAttribute("href", "/financeiro/configuracoes");
    expect(link).toHaveAttribute("target", "_blank");
    expect(link).toHaveAttribute("rel", "noopener");
    expect(buyerBox()).toHaveAccessibleDescription(
      /^O financeiro cobra a última lousa lançada mais R\$\s15,00 por saca\. .* Ver as configurações \(abre em outra aba\)$/,
    );
    expect(settingsReads).toBe(1);
  });

  it("shows a short skeleton while the settings load", async () => {
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    serveSettings("ok", hold);
    const { container } = renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    await userEvent.click(await screen.findByRole("radio", { name: "Venda" }));
    await reachDestination();

    expect(container.querySelector('[data-slot="field"] [data-slot="skeleton"]')).not.toBeNull();
    release();
    expect(await screen.findByText(/O financeiro cobra/)).toHaveTextContent(PRICE_LINE);
  });

  it("draws no line when the settings can not be read, and the sale still registers", async () => {
    serveSettings("forbidden");
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    await userEvent.click(await screen.findByRole("radio", { name: "Venda" }));
    await waitFor(() => expect(settingsReads).toBe(1));
    await reachDestination();
    await userEvent.click(buyerBox());
    await userEvent.click(await screen.findByRole("option", { name: /João da Silva/ }));

    expect(screen.queryByText(/O financeiro cobra/)).toBeNull();
    expect(screen.queryByRole("link", { name: SETTINGS_LINK })).toBeNull();
    expect(buyerBox()).not.toHaveAttribute("aria-describedby");

    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));
    await waitFor(() => expect(harness.sent).toHaveLength(1));
  });
});

describe("MovementFormPage, the price of a Venda of grain", () => {
  beforeEach(() => {
    resetNavigation();
    harness = serveMovementForm();
    serveSettings();
  });

  const priceBox = () => screen.findByRole("textbox", { name: "Preço por saca" });

  async function reachGrainDestination(options: Parameters<typeof renderPage>[1] = {}) {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer&produto=p1&safra=h1", ...options });
    await userEvent.click(await screen.findByRole("radio", { name: "Venda" }));
    await continueStep("Produto e quantidade");
    await userEvent.type(quantityBox(), "3000");
    await continueStep("Para onde");
    await userEvent.click(buyerBox());
    await userEvent.click(await screen.findByRole("option", { name: /João da Silva/ }));
  }

  const submit = () => userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

  it("opens with the lousa plus the markup and sends it", async () => {
    serveBoardPrice(6_000, "p1");
    await reachGrainDestination();

    const price = await priceBox();
    await waitFor(() => expect(price).toHaveDisplayValue(/75,00/));
    expect(price).toHaveAccessibleDescription(/Última lousa mais R\$\s15,00: R\$\s75,00 por saca\./);
    expect(screen.queryByText(/O financeiro cobra/)).toBeNull();
    await submit();

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toMatchObject({ transfer_purpose: "sale", price_per_sack: 7_500 });
  });

  it("warns about another price and still registers it", async () => {
    serveBoardPrice(6_000, "p1");
    await reachGrainDestination();
    const price = await priceBox();
    await waitFor(() => expect(price).toHaveDisplayValue(/75,00/));

    await userEvent.clear(price);
    await userEvent.type(price, "6500");

    expect(
      screen.getByText("Preço abaixo da lousa mais o acréscimo. Fica registrado com os dois preços."),
    ).toBeInTheDocument();
    await submit();
    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toMatchObject({ price_per_sack: 6_500 });
  });

  it("opens empty without a lousa and asks for the price", async () => {
    await reachGrainDestination();

    expect(await priceBox()).toHaveDisplayValue("");
    expect(
      await screen.findByText("Não há lousa lançada para este produto. Informe o preço."),
    ).toBeInTheDocument();
    await submit();

    expect(await screen.findByText("Informe o preço por saca.")).toBeInTheDocument();
    expect(harness.sent).toHaveLength(0);
  });

  it("keeps the lousa for who may not price a sale", async () => {
    serveBoardPrice(6_000, "p1");
    await reachGrainDestination({
      membership: restrictedTo(
        "movement:create",
        "product:read",
        "harvest:read",
        "partner:read",
        "stock_balance:read",
        "board_price:read",
      ),
    });

    expect(await screen.findByText(/O financeiro cobra/)).toHaveTextContent(PRICE_LINE);
    expect(screen.queryByRole("textbox", { name: "Preço por saca" })).toBeNull();
    await submit();
    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).not.toHaveProperty("price_per_sack");
  });

  it("asks a farm for the price without naming or reading the lousa it doesn't have", async () => {
    serveBoardPrice(6_000, "p1");
    await reachGrainDestination({ company: aCompany({ kind: "farm" }) });

    const price = await priceBox();
    expect(price).toHaveDisplayValue("");
    await userEvent.type(price, "12000");
    expect(screen.queryByText(/lousa/i)).toBeNull();
    expect(settingsReads).toBe(0);
    await submit();

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toMatchObject({ transfer_purpose: "sale", price_per_sack: 12_000 });
  });

  it("tells who may not price a farm's sale where the price goes", async () => {
    await reachGrainDestination({
      company: aCompany({ kind: "farm" }),
      membership: restrictedTo("movement:create", "product:read", "harvest:read", "partner:read", "stock_balance:read"),
    });

    expect(buyerBox()).toHaveAccessibleDescription("A venda fica sem preço até alguém que pode editar vendas informar.");
    expect(screen.queryByText(/lousa/i)).toBeNull();
    expect(screen.queryByRole("link", { name: SETTINGS_LINK })).toBeNull();
  });

  describe("and when its conta falls due (FIN-02)", () => {
    const DUE: Record<string, string> = { "2026-10-15": "2026-10-22", "2026-10-05": "2026-10-13" };

    beforeEach(() => freezeClock());

    afterEach(() => vi.useRealTimers());

    function serveTerm() {
      const days: string[] = [];
      server.use(
        http.get("/finance/default-due", ({ request, response }) => {
          const on = new URL(request.url).searchParams.get("on") ?? "";
          days.push(on);
          const sale = { business_days: 5, due_on: DUE[on] ?? on };
          return response(200).json({ data: { sale, purchase: { business_days: 1, due_on: "2026-12-31" } } });
        }),
      );
      return days;
    }

    it("counts the buyers' term from the day of the sale, and warns when that day has passed", async () => {
      serveTerm();
      await reachGrainDestination();

      expect(
        await screen.findByText(
          "A conta a receber vence em 22/10/2026: 5 dias úteis depois da venda, o prazo padrão da companhia.",
        ),
      ).toBeInTheDocument();
      expect(await priceBox()).toHaveAccessibleDescription(/vence em 22\/10\/2026/);
      expect(screen.queryByText("Essa data já passou: a conta nasce vencida. Confira.")).toBeNull();

      await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));
      const date = screen.getByRole("textbox", { name: "Data" });
      await userEvent.clear(date);
      await userEvent.type(date, "05102026");

      expect(
        await screen.findByText(
          "A conta a receber vence em 13/10/2026: 5 dias úteis depois da venda, o prazo padrão da companhia.",
        ),
      ).toBeInTheDocument();
      expect(screen.getByText("Essa data já passou: a conta nasce vencida. Confira.")).toBeInTheDocument();
      expect(screen.queryByText(/22\/10\/2026/)).toBeNull();
    });

    it("is the day of the sale without a term, as on a farm", async () => {
      await reachGrainDestination({ company: aCompany({ kind: "farm" }) });

      expect(await screen.findByText("A conta a receber vence em 15/10/2026.")).toBeInTheDocument();
    });

    it("says nothing to who doesn't type the price, because the sale may stay without one", async () => {
      const days = serveTerm();
      await reachGrainDestination({
        membership: restrictedTo("movement:create", "product:read", "harvest:read", "partner:read", "stock_balance:read"),
      });

      expect(await screen.findByText(/O financeiro cobra/)).toBeInTheDocument();
      expect(screen.queryByText(/vence em|vencimento/)).toBeNull();
      expect(days).toEqual([]);
    });

    it.each([
      [
        "can't be read",
        http.get("/finance/default-due", ({ response }) => response(500).json(errorBody("internal", "Falha."))),
        0,
      ],
      ["is still on its way", http.get("/finance/default-due", () => new Promise<never>(() => undefined)), 1],
    ])("never holds the sale when the date %s", async (_why, handler, lines) => {
      server.use(handler);
      await reachGrainDestination();
      await userEvent.type(await priceBox(), "12000");

      await waitFor(() => expect(screen.queryAllByText(/vencimento/)).toHaveLength(lines));
      await submit();
      await waitFor(() => expect(harness.sent).toHaveLength(1));
    });
  });
});
