import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { todayInBrasilia } from "@/lib/period";
import { aHarvest, aPartner, aProduct, aStockBalance, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { HARVEST_ID, PRODUCER_ID, PURCHASE_ID, SOY_ID, aBoardPrice, aPurchase, sacks } from "../test/factories";
import {
  TAX_REASON,
  answerNote,
  giveTaxReason,
  renderPage,
  serveBoardPrices,
  serveContract,
  serveContracts,
  serveHarvests,
  servePartners,
  serveProducts,
} from "../test/helpers";
import {
  FUNRURAL_ID,
  PIS_ID,
  aProducerTax,
  producerWithholdings,
  serveProducerWithholdings,
} from "../test/withholdings";
import { PurchaseFormPage } from "./purchase-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const LUIZ_ID = "01960000-0000-7000-8000-0000000000b8";
const pedro = aPartner({ id: PRODUCER_ID, name: "Pedro", types: ["producer"] });
const luiz = aPartner({ id: LUIZ_ID, name: "Luiz", types: ["producer"] });

type Reply = { status: 422; code: string; message: string; field?: string };

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

function setup({
  taxes = (producerId: string) =>
    producerWithholdings(
      producerId === LUIZ_ID
        ? [aProducerTax({ setting: false, withheld: false })]
        : [aProducerTax()],
      { producer_id: producerId },
    ),
  reply,
}: { taxes?: (producerId: string) => ReturnType<typeof producerWithholdings>; reply?: Reply } = {}) {
  servePartners([pedro, luiz]);
  serveProducts([aProduct({ id: SOY_ID })]);
  serveHarvests([aHarvest({ id: HARVEST_ID })]);
  serveBoardPrices(() => [aBoardPrice({ effective_at: `${todayInBrasilia()}T11:00:00Z`, price_per_sack: 6_000 })]);
  serveContracts(() => []);
  serveContract(() => null);
  const producer = serveProducerWithholdings(taxes);
  const bodies: unknown[] = [];
  server.use(
    http.get("/stock-balances", ({ response }) =>
      response(200).json({
        data: [aStockBalance({ owner_id: PRODUCER_ID, harvest_id: HARVEST_ID, quantity: sacks(600) })],
        meta: { page: 1, per_page: 100, total: 1 },
      }),
    ),
    http.post("/purchases", async ({ request, response }) => {
      bodies.push(await request.json());
      if (reply) return response(reply.status).json(errorBody(reply.code, reply.message, reply.field));
      return response(201).json({ negative_balances: [], data: aPurchase() });
    }),
  );
  return { bodies, producer };
}

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

async function fill(producer = "Pedro") {
  await choose("Produtor", producer);
  await choose("Produto", "Soja");
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
  await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "500");
  expect(await screen.findByText(/^Lousa usada: R\$/)).toBeInTheDocument();
  await answerNote();
}

function summary() {
  const heading = screen.getByRole("heading", { name: "Resumo" });
  const section = heading.closest("section");
  if (!section) throw new Error("no summary");
  return section;
}

describe("PurchaseFormPage: taxes withheld", () => {
  beforeEach(() => resetNavigation());

  it("starts with the tax's default and pays the producer the net value (AC-2)", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseFormPage />);
    expect(screen.queryByRole("heading", { name: "Impostos retidos" })).not.toBeInTheDocument();
    await fill();
    const funrural = await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    expect(funrural).toBeChecked();
    expect(funrural).toHaveAccessibleDescription("Padrão do imposto: retido.");
    expect(screen.getByRole("group", { name: "Impostos retidos nesta compra" })).toBeInTheDocument();
    expect(await screen.findByText("Impostos retidos mostrados")).toBeInTheDocument();
    await waitFor(() => expect(plain(summary())).toContain("Valor da compraR$ 30.000,00"));
    expect(plain(summary())).toContain("Funrural (1,63%)− R$ 489,00");
    expect(plain(summary())).toContain("A pagar ao produtorR$ 29.511,00");

    await userEvent.click(screen.getByRole("radio", { name: "Parcelar" }));
    expect(plain(await screen.findByText(/^Soma das parcelas/, { ignore: "[role=status]" }))).toBe(
      "Soma das parcelas: R$ 29.511,00 de R$ 29.511,00",
    );

    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/comercial/compras/${PURCHASE_ID}`));
    expect(bodies).toEqual([
      expect.objectContaining({
        withholding_tax_ids: [FUNRURAL_ID],
        installments: [{ due_on: todayInBrasilia(), amount: 2_951_100 }],
      }),
    ]);
  });

  it("asks why the usual tax was taken off, and sends the reason", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseFormPage />);
    await fill();
    await userEvent.click(await screen.findByRole("checkbox", { name: "Funrural · 1,63%" }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    expect(await screen.findByText("Diga por que esta compra fica sem o imposto.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
    await giveTaxReason();
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ withholding_tax_ids: [], withholding_reason: TAX_REASON });
  });

  it("starts without the tax for a producer who pays it on payroll, and sends the empty list (AC-3)", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseFormPage />);
    await choose("Produtor", "Luiz");
    await choose("Produto", "Soja");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).not.toHaveTextContent("Escolha"));
    await choose("Safra", "Soja 2025/26");
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "500");
    const funrural = await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    expect(funrural).not.toBeChecked();
    expect(funrural).toHaveAccessibleDescription("Padrão do produtor: na folha, não retido.");
    expect(plain(summary())).not.toContain("A pagar ao produtor");
    await answerNote();
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ producer_id: LUIZ_ID, withholding_tax_ids: [] });
  });

  it("re-reads the defaults for a new producer while the clerk has not touched them", async () => {
    setup();
    renderPage(<PurchaseFormPage />);
    await choose("Produtor", "Pedro");
    expect(await screen.findByRole("checkbox", { name: "Funrural · 1,63%" })).toBeChecked();
    await choose("Produtor", "Luiz");
    await waitFor(() => expect(screen.getByRole("checkbox", { name: "Funrural · 1,63%" })).not.toBeChecked());
    expect(await screen.findByText("Impostos retidos atualizados para o novo produtor.")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("checkbox", { name: "Funrural · 1,63%" }));
    await choose("Produtor", "Pedro");
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(screen.getByRole("checkbox", { name: "Funrural · 1,63%" })).toBeChecked();
  });

  it("refuses rates that reach 100% together (AC-8)", async () => {
    const { bodies } = setup({
      taxes: (producerId) =>
        producerWithholdings(
          [aProducerTax({ rate: "60" }), aProducerTax({ tax_id: PIS_ID, name: "PIS", rate: "40" })],
          { producer_id: producerId },
        ),
    });
    renderPage(<PurchaseFormPage />);
    await fill();
    await waitFor(() => expect(screen.getByRole("checkbox", { name: "PIS · 40,00%" })).toBeChecked());
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    expect(await screen.findByText("Os impostos retidos somam 100% ou mais do valor da compra.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("puts an inactive tax's refusal under the group and reads the taxes again", async () => {
    const message = "O imposto Funrural está inativo e não é retido em novas compras.";
    const { producer } = setup({ reply: { status: 422, code: "withholding_tax_inactive", message } });
    renderPage(<PurchaseFormPage />);
    await fill();
    await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    const before = producer.queries.length;
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    const group = await screen.findByRole("group", { name: "Impostos retidos nesta compra" });
    expect(await within(group).findByText(message)).toBeInTheDocument();
    await waitFor(() => expect(producer.queries.length).toBeGreaterThan(before));
  });

  it("keeps the taxes for a purchase priced later", async () => {
    setup();
    renderPage(<PurchaseFormPage />);
    await fill();
    await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    await userEvent.click(screen.getByRole("radio", { name: "Definir depois" }));
    expect(within(summary()).getByText("O valor retido é calculado quando o preço for definido.")).toBeInTheDocument();
  });

  it("hides the block from a company without an active tax", async () => {
    setup({
      taxes: (producerId) =>
        producerWithholdings([aProducerTax({ active: false, withheld: false })], { producer_id: producerId }),
    });
    renderPage(<PurchaseFormPage />);
    await fill();
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(screen.queryByRole("heading", { name: "Impostos retidos" })).not.toBeInTheDocument();
  });

  it("tells a member who cannot read the taxes that the producer's setting applies, and sends no list", async () => {
    const { bodies, producer } = setup();
    renderPage(<PurchaseFormPage />, {
      membership: restrictedTo(
        "purchase:create",
        "partner:read",
        "product:read",
        "harvest:read",
        "board_price:read",
        "stock_balance:read",
      ),
    });
    await fill();
    expect(
      screen.getByText(
        "Os impostos do produtor serão retidos como o cadastro dele manda. Você não tem permissão para ver quais são.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).not.toHaveProperty("withholding_tax_ids");
    expect(producer.queries).toHaveLength(0);
  });
});
