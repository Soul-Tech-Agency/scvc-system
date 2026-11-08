import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { seriousAxeViolations } from "@/test/axe";
import { aHarvest, aPartner, aProduct, aStockBalance, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import {
  CONTRACT_ID,
  HARVEST_ID,
  PRODUCER_ID,
  PURCHASE_ID,
  SOY_ID,
  aBoardPrice,
  aContract,
  aPurchase,
  sacks,
} from "../test/factories";
import {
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

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 6_000 });

const NETWORK = "Sem conexão com o servidor. Confira a internet e tente de novo.";
const pedro = aPartner({ id: PRODUCER_ID, name: "Pedro", types: ["producer"] });
const fixation = aContract({
  partner_id: PRODUCER_ID,
  partner_name: "Pedro",
  pricing: "to_be_fixed",
  price_per_sack: null,
  premium: 100,
  payment_modality: "on_fixation",
  payment_term_days: 10,
});

const funrural = aProducerTax();
const pis = aProducerTax({ tax_id: PIS_ID, name: "PIS", rate: "0.2", withheld_by_default: false, withheld: false });

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

function setup({
  taxes = [funrural],
  contracts = [] as ReturnType<typeof aContract>[],
  post,
  price = 6_000,
}: {
  taxes?: ReturnType<typeof aProducerTax>[];
  contracts?: ReturnType<typeof aContract>[];
  post?: () => Response | Promise<Response>;
  price?: number;
} = {}) {
  servePartners([pedro]);
  serveProducts([aProduct({ id: SOY_ID })]);
  serveHarvests([aHarvest({ id: HARVEST_ID })]);
  serveBoardPrices(() => [aBoardPrice({ effective_at: `${todayInBrasilia()}T11:00:00Z`, price_per_sack: price })]);
  serveContracts(() => contracts);
  serveContract((id) => contracts.find((contract) => contract.id === id) ?? null);
  const producer = serveProducerWithholdings((producerId) => producerWithholdings(taxes, { producer_id: producerId }));
  const bodies: unknown[] = [];
  server.use(
    http.get("/stock-balances", ({ response }) =>
      response(200).json({
        data: [aStockBalance({ owner_id: PRODUCER_ID, harvest_id: HARVEST_ID, quantity: sacks(600) })],
        meta: { page: 1, per_page: 100, total: 1 },
      }),
    ),
    http.post("/purchases", async ({ request }) => {
      bodies.push(await request.clone().json());
      if (post) return post();
      return HttpResponse.json({ negative_balances: [], data: aPurchase() }, { status: 201 });
    }),
  );
  return { bodies, producer };
}

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

async function fill(quantity = "500") {
  await choose("Produtor", "Pedro");
  await choose("Produto", "Soja");
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
  await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), quantity);
  expect(await screen.findByText(/^Lousa usada: R\$/)).toBeInTheDocument();
}

function summary() {
  const section = screen.getByRole("heading", { name: "Resumo" }).closest("section");
  if (!section) throw new Error("no summary");
  return section;
}

describe("PurchaseFormPage: the money of the taxes", () => {
  beforeEach(() => resetNavigation());

  it("withholds two taxes each on the gross: R$ 450,00 and R$ 60,00, paying R$ 29.490,00 (AC-5)", async () => {
    const { bodies } = setup({ taxes: [aProducerTax({ rate: "1.5" }), { ...pis, withheld: true }] });
    renderPage(<PurchaseFormPage />);
    await fill();
    await waitFor(() => expect(plain(summary())).toContain("A pagar ao produtorR$ 29.490,00"));
    expect(plain(summary())).toContain("Valor da compraR$ 30.000,00");
    expect(plain(summary())).toContain("Funrural (1,50%)− R$ 450,00");
    expect(plain(summary())).toContain("PIS (0,20%)− R$ 60,00");
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect([...((bodies[0] as { withholding_tax_ids: string[] }).withholding_tax_ids)].sort()).toEqual(
      [FUNRURAL_ID, PIS_ID].sort(),
    );
  });

  it("rounds half up per tax: R$ 357,95 on R$ 21.960,00, paying R$ 21.602,05 (AC-6)", async () => {
    setup();
    renderPage(<PurchaseFormPage />);
    await fill("366");
    await waitFor(() => expect(plain(summary())).toContain("Valor da compraR$ 21.960,00"));
    expect(plain(summary())).toContain("Funrural (1,63%)− R$ 357,95");
    expect(plain(summary())).toContain("A pagar ao produtorR$ 21.602,05");
  });

  it("closes the parcelas against the net value and refuses R$ 15.000,00 twice (AC-7)", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseFormPage />);
    await fill();
    await userEvent.click(await screen.findByRole("radio", { name: "Parcelar" }));
    const count = await screen.findByRole("textbox", { name: "Dividir em" });
    await userEvent.clear(count);
    await userEvent.type(count, "2");
    await userEvent.click(screen.getByRole("button", { name: "Dividir" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Valor da parcela 2" })).toHaveValue("14.755,50"));
    expect(screen.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("14.755,50");

    const first = screen.getByRole("textbox", { name: "Valor da parcela 1" });
    await userEvent.clear(first);
    await userEvent.type(first, "1500000");
    const second = screen.getByRole("textbox", { name: "Valor da parcela 2" });
    await userEvent.clear(second);
    await userEvent.type(second, "1500000");
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    expect(await screen.findByText("A soma das parcelas deve ser igual a R$ 29.511,00.")).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await userEvent.clear(first);
    await userEvent.type(first, "1475550");
    await userEvent.clear(second);
    await userEvent.type(second, "1475550");
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      withholding_tax_ids: [FUNRURAL_ID],
      installments: [
        { due_on: expect.any(String), amount: 1_475_550 },
        { due_on: expect.any(String), amount: 1_475_550 },
      ],
    });
  });

  it("follows the net value when a tax is unchecked or checked again while the parcela is automatic", async () => {
    setup();
    renderPage(<PurchaseFormPage />);
    await fill();
    const check = await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    await userEvent.click(await screen.findByRole("radio", { name: "Parcelar" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("29.511,00"));
    await userEvent.click(check);
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("30.000,00"));
    await userEvent.click(check);
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("29.511,00"));
  });

  it("shows the API's refusal of the parcelas under the sum line (AC-7)", async () => {
    const message =
      "O total das parcelas deve ser igual ao valor a pagar ao produtor (o valor da compra menos os impostos retidos).";
    setup({
      post: () => HttpResponse.json(errorBody("installments_total_mismatch", message), { status: 422 }),
    });
    renderPage(<PurchaseFormPage />);
    await fill();
    await userEvent.click(await screen.findByRole("radio", { name: "Parcelar" }));
    await screen.findByRole("textbox", { name: "Valor da parcela 1" });
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("registers without a price keeping the taxes chosen and sending no parcelas (AC-9)", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseFormPage />);
    await fill("100");
    await userEvent.click(await screen.findByRole("radio", { name: "Definir depois" }));
    expect(within(summary()).getByText("O valor retido é calculado quando o preço for definido.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ withholding_tax_ids: [FUNRURAL_ID] });
    expect(bodies[0]).not.toHaveProperty("installments");
    expect(bodies[0]).not.toHaveProperty("spot_price");
  });

  it("withholds in a fixation of a contract a fixar like on any purchase (AC-10)", async () => {
    const { bodies } = setup({ contracts: [fixation], price: 12_000 });
    renderPage(<PurchaseFormPage />, { searchParams: `?contrato=${CONTRACT_ID}` });
    await screen.findByText("Pedro");
    await userEvent.type(await screen.findByRole("textbox", { name: "Quantidade" }), "200");
    await screen.findByText(/^Lousa usada: R\$/);
    const check = await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    expect(check).toBeChecked();
    await waitFor(() => expect(plain(summary())).toContain("Valor da compraR$ 24.200,00"));
    expect(plain(summary())).toContain("Funrural (1,63%)− R$ 394,46");
    expect(plain(summary())).toContain("A pagar ao produtorR$ 23.805,54");
    await userEvent.click(screen.getByRole("button", { name: "Registrar fixação" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      contract: { contract_id: CONTRACT_ID },
      withholding_tax_ids: [FUNRURAL_ID],
    });
  });
});

describe("PurchaseFormPage: the taxes and the API", () => {
  beforeEach(() => resetNavigation());

  it("puts the API's refusal of a total that eats the purchase under the group", async () => {
    const message = "Os impostos retidos não podem somar o valor total da compra.";
    setup({
      post: () =>
        HttpResponse.json(errorBody("invalid", message, "withholding_tax_ids"), { status: 422 }),
    });
    renderPage(<PurchaseFormPage />);
    await fill("1");
    await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    const group = await screen.findByRole("group", { name: "Impostos retidos nesta compra" });
    expect(await within(group).findByText(message)).toBeInTheDocument();
  });

  it("keeps every field and the taxes checked, and shows a toast, when the server cannot be reached", async () => {
    const { bodies } = setup({ post: () => HttpResponse.error() });
    const error = vi.spyOn(notify, "error");
    renderPage(<PurchaseFormPage />);
    await fill();
    const check = await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK));
    expect(bodies).toHaveLength(1);
    expect(check).toBeChecked();
    expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveValue("500");
    expect(router.push).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Registrar compra" })).toBeEnabled();
  });

  it("keeps the taxes when a server error answers, and registers on the second try", async () => {
    let calls = 0;
    const { bodies } = setup({
      post: () => {
        calls += 1;
        return calls === 1
          ? HttpResponse.json(errorBody("internal", "Erro interno. Tente novamente."), { status: 500 })
          : HttpResponse.json({ data: aPurchase() }, { status: 201 });
      },
    });
    const error = vi.spyOn(notify, "error");
    renderPage(<PurchaseFormPage />);
    await fill();
    await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/comercial/compras/${PURCHASE_ID}`));
    expect(bodies).toHaveLength(2);
    expect(bodies[1]).toMatchObject({ withholding_tax_ids: [FUNRURAL_ID] });
  });

  it("offers to try again when the producer's taxes cannot be read, and sends no list meanwhile", async () => {
    const { bodies } = setup();
    server.use(
      http.get("/producer-withholdings/{producer_id}", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderPage(<PurchaseFormPage />);
    await fill();
    expect(await screen.findByRole("button", { name: "Não foi possível carregar. Tentar de novo." })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).not.toHaveProperty("withholding_tax_ids");
  });

  it("clears the producer and the taxes after 'Registrar e adicionar outra' and shows the next producer's again", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseFormPage />);
    await fill("100");
    await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outra" })[0]!);
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ withholding_tax_ids: [FUNRURAL_ID] });
    expect(await screen.findByText("Compra registrada. Formulário limpo.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("checkbox", { name: "Funrural · 1,63%" })).not.toBeInTheDocument());
    await choose("Produtor", "Pedro");
    expect(await screen.findByRole("checkbox", { name: "Funrural · 1,63%" })).toBeChecked();
  });

  it("lists only the active taxes and never an inactive one the producer has set", async () => {
    setup({
      taxes: [funrural, aProducerTax({ tax_id: PIS_ID, name: "PIS", rate: "0.2", active: false, withheld: false })],
    });
    renderPage(<PurchaseFormPage />);
    await fill();
    expect(await screen.findByRole("checkbox", { name: "Funrural · 1,63%" })).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: "PIS · 0,20%" })).not.toBeInTheDocument();
  });

  it("starts a tax set 'na nota' by the producer checked even when the tax's own default is not withheld", async () => {
    setup({ taxes: [aProducerTax({ withheld_by_default: false, setting: true, withheld: true })] });
    renderPage(<PurchaseFormPage />);
    await fill();
    const check = await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    expect(check).toBeChecked();
    expect(check).toHaveAccessibleDescription("Padrão do produtor: retido na nota.");
  });

  it("includes the taxes in the polite summary sentence", async () => {
    setup();
    renderPage(<PurchaseFormPage />);
    await fill();
    await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    await waitFor(() =>
      expect(
        screen
          .getAllByRole("status")
          .some((status) => plain(status).includes("Valor da compra R$ 30.000,00. Funrural R$ 489,00. A pagar ao produtor R$ 29.511,00.")),
      ).toBe(true),
    );
  });
});

describe("PurchaseFormPage: accessibility of the taxes", () => {
  beforeEach(() => resetNavigation());

  it("has no serious or critical axe violation with the block, the summary, and the parcelas", async () => {
    setup({ taxes: [funrural, pis] });
    renderPage(<PurchaseFormPage />);
    await fill();
    await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    await waitFor(() => expect(plain(summary())).toContain("A pagar ao produtorR$ 29.511,00"));
    expect(await seriousAxeViolations()).toEqual([]);
    await userEvent.click(screen.getByRole("radio", { name: "Parcelar" }));
    await screen.findByRole("textbox", { name: "Valor da parcela 1" });
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious or critical axe violation with the rates above 100% and the group's error", async () => {
    setup({ taxes: [aProducerTax({ rate: "60" }), aProducerTax({ tax_id: PIS_ID, name: "PIS", rate: "40" })] });
    renderPage(<PurchaseFormPage />);
    await fill();
    await screen.findByRole("checkbox", { name: "PIS · 40,00%" });
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    await screen.findByText("Os impostos retidos somam 100% ou mais do valor da compra.");
    expect(await seriousAxeViolations()).toEqual([]);
    await waitFor(() => expect(screen.getByRole("checkbox", { name: "Funrural · 60,00%" })).toHaveFocus());
  });

  it("reaches the taxes between the price and the payment with the keyboard and toggles with Space", async () => {
    setup({ taxes: [funrural, pis] });
    renderPage(<PurchaseFormPage />);
    await fill();
    const check = await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    check.focus();
    await userEvent.keyboard(" ");
    expect(check).not.toBeChecked();
    await userEvent.tab();
    expect(screen.getByRole("checkbox", { name: "PIS · 0,20%" })).toHaveFocus();
    await userEvent.keyboard(" ");
    expect(screen.getByRole("checkbox", { name: "PIS · 0,20%" })).toBeChecked();
    await waitFor(() => expect(plain(summary())).toContain("PIS (0,20%)− R$ 60,00"));
    expect(plain(summary())).not.toContain("Funrural (");
  });
});
