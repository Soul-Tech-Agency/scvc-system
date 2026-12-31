import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { aHarvest, aPartner, aProduct, aStockBalance, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  BOARD_PRICE_ID,
  BUYER_ID,
  CORN_ID,
  HARVEST_ID,
  PRODUCER_ID,
  SOY_ID,
  aBoardPrice,
  aContract,
  aPurchase,
  sacks,
} from "../test/factories";
import { aClosing } from "../test/harvest-closings";
import {
  answerNote,
  renderPage,
  serveBoardPrices,
  serveContract,
  serveContracts,
  serveHarvests,
  servePartners,
  serveProducts,
} from "../test/helpers";
import { PurchaseFormPage } from "./purchase-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const producer = aPartner({ id: PRODUCER_ID, name: "João da Silva", types: ["producer"] });
const soy = aProduct({ id: SOY_ID });
const harvest = aHarvest({ id: HARVEST_ID });
const OTHER_HARVEST = "01960000-0000-7000-8000-0000000000f9";
const other = aHarvest({ id: OTHER_HARVEST, name: "Soja 2024/25" });

const fixedContract = aContract({
  partner_name: "João da Silva",
  pricing: "fixed",
  price_per_sack: 6_000,
  payment_modality: "term",
  payment_term_days: 30,
});
const dateContract = aContract({
  partner_name: "João da Silva",
  pricing: "fixed",
  price_per_sack: 6_000,
  payment_modality: "term",
  payment_term_days: null,
  payment_due_on: "2020-01-01",
});

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/\u00a0/g, " ");
}

type Options = {
  balances?: ReturnType<typeof aStockBalance>[];
  boardPrices?: (query: URLSearchParams) => ReturnType<typeof aBoardPrice>[];
  contracts?: ReturnType<typeof aContract>[];
  post?: Parameters<typeof http.post<"/purchases">>[1];
};

function setup({ balances, boardPrices, contracts = [], post }: Options = {}) {
  servePartners([producer]);
  serveProducts([soy]);
  serveHarvests([harvest, other]);
  const prices = serveBoardPrices(
    boardPrices ?? (() => [aBoardPrice({ effective_at: `${todayInBrasilia()}T11:00:00Z`, price_per_sack: 12_000 })]),
  );
  serveContracts(() => contracts);
  serveContract((id) => contracts.find((contract) => contract.id === id) ?? null);
  const bodies: unknown[] = [];
  server.use(
    http.get("/stock-balances", ({ response }) => {
      const data = balances ?? [
        aStockBalance({ owner_id: PRODUCER_ID, harvest_id: HARVEST_ID, quantity: sacks(600) }),
        aStockBalance({ owner_id: PRODUCER_ID, harvest_id: OTHER_HARVEST, harvest_name: other.name, quantity: sacks(10) }),
      ];
      return response(200).json({ data, meta: { page: 1, per_page: 100, total: data.length } });
    }),
    http.post("/purchases", async (info) => {
      bodies.push(await info.request.clone().json());
      if (post) return post(info as never);
      return info.response(201).json({ negative_balances: [], data: aPurchase({ stock_movement_id: null }) });
    }),
  );
  return { bodies, prices };
}

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

async function fillProducerAndProduct() {
  await choose("Produtor", "João da Silva");
  await choose("Produto", "Soja");
}

async function fillPurchase() {
  await fillProducerAndProduct();
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
  await answerNote();
}

async function typeQuantity(text: string) {
  const field = screen.getByRole("textbox", { name: "Quantidade" });
  await userEvent.clear(field);
  await userEvent.type(field, text);
}

async function typeMoment(date: string, time: string) {
  await typeIn("Data da compra", date);
  await typeIn("Hora da compra", time);
}

async function typeIn(field: string, text: string) {
  const input = screen.getByRole("textbox", { name: field });
  await userEvent.clear(input);
  await userEvent.type(input, text);
}

function register(): HTMLElement {
  return screen.getByRole("button", { name: /^Registrar (compra|fixação)$/ });
}

describe("Registrar compra: the harvest", () => {
  beforeEach(() => resetNavigation());

  it("shows the producer's balance in each harvest option", async () => {
    setup();
    renderPage(<PurchaseFormPage />);
    await fillProducerAndProduct();
    await userEvent.click(screen.getByRole("combobox", { name: "Safra" }));
    const options = await screen.findAllByRole("option");
    const texts = options.map((option) => plain(option));
    expect(texts.some((text) => /Soja 2025\/26.*Disponível: 600,00 sc/.test(text))).toBe(true);
    expect(texts.some((text) => /Soja 2024\/25.*Disponível: 10,00 sc/.test(text))).toBe(true);
    expect(texts.at(-1)).toMatch(/^Sem safra/);
  });
});

describe("Registrar compra: a closed harvest", () => {
  beforeEach(() => resetNavigation());

  const CLOSED = "A safra Soja 2025/26 está fechada. Esta compra só será aceita depois que a safra for reaberta.";
  const REFUSED = "A safra Soja 2025/26 está fechada. Reabra o fechamento da safra antes de registrar esta compra.";

  function serveClosed(closed: () => string[]) {
    const asked: (string | null)[] = [];
    server.use(
      http.get("/harvest-closings", ({ request, response }) => {
        const harvestId = new URL(request.url).searchParams.get("harvest_id");
        asked.push(harvestId);
        const data = closed()
          .filter((id) => id === harvestId)
          .map((id) => aClosing({ harvest_id: id }));
        return response(200).json({ data, meta: { page: 1, per_page: 1, total: data.length } });
      }),
    );
    return asked;
  }

  function refuse() {
    server.use(
      http.post("/purchases", ({ response }) => response(422).json(errorBody("harvest_closing_in_force", REFUSED))),
    );
  }

  it("warns as soon as the harvest is chosen, and takes the warning back with another harvest", async () => {
    setup();
    serveClosed(() => [HARVEST_ID]);
    renderPage(<PurchaseFormPage />);
    await fillProducerAndProduct();
    expect(await screen.findByText(CLOSED)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a safra" })).toHaveAttribute("href", `/estoque/safras/${HARVEST_ID}`);

    await choose("Safra", "Soja 2024/25");
    await waitFor(() => expect(screen.queryByText(CLOSED)).not.toBeInTheDocument());
    await choose("Safra", "Soja 2025/26");
    expect(await screen.findByText(CLOSED)).toBeInTheDocument();
    await choose("Safra", "Sem safra");
    await waitFor(() => expect(screen.queryByText(CLOSED)).not.toBeInTheDocument());
  });

  it("says a refusal once, under Safra with the way out, and reads the closings again", async () => {
    setup();
    let closed: string[] = [];
    serveClosed(() => closed);
    refuse();
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await typeQuantity("200");
    await screen.findByText(/^Lousa usada: R\$/);
    expect(screen.queryByText(CLOSED)).not.toBeInTheDocument();

    closed = [HARVEST_ID];
    await userEvent.click(register());
    expect(await screen.findByText(REFUSED)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveFocus());
    expect(screen.getByRole("combobox", { name: "Safra" })).toHaveAccessibleDescription(
      expect.stringContaining(REFUSED),
    );
    expect(screen.getByRole("link", { name: "Ver a safra" })).toHaveAttribute("href", `/estoque/safras/${HARVEST_ID}`);
    expect(screen.queryByText(CLOSED)).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveValue("200");

    await choose("Safra", "Soja 2024/25");
    await waitFor(() => expect(screen.queryByText(REFUSED)).not.toBeInTheDocument());
    expect(screen.queryByText(CLOSED)).not.toBeInTheDocument();
    await choose("Safra", "Soja 2025/26");
    expect(await screen.findByText(CLOSED)).toBeInTheDocument();
  });

  it("keeps the refused harvest when the producer changes, and takes the refusal away when the product empties it", async () => {
    setup();
    servePartners([producer, aPartner({ id: BUYER_ID, name: "Ana Souza", types: ["producer"] })]);
    serveProducts([soy, aProduct({ id: CORN_ID, name: "Milho", subcategory: "corn" })]);
    server.use(
      http.get("/stock-balances", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        const owner_id = query.get("owner_id");
        const harvest_id = owner_id === PRODUCER_ID ? HARVEST_ID : OTHER_HARVEST;
        const data =
          query.get("product_id") === SOY_ID ? [aStockBalance({ owner_id, harvest_id, quantity: sacks(600) })] : [];
        return response(200).json({ data, meta: { page: 1, per_page: 100, total: data.length } });
      }),
    );
    serveClosed(() => [HARVEST_ID]);
    refuse();
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await typeQuantity("200");
    await screen.findByText(/^Lousa usada: R\$/);
    await userEvent.click(register());
    expect(await screen.findByText(REFUSED)).toBeInTheDocument();

    await choose("Produtor", "Ana Souza");
    expect(await screen.findByText(/^O produtor tem 0,00\ssc nesta safra\.$/)).toBeInTheDocument();
    await typeQuantity("300");
    expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26");
    expect(screen.getByText(REFUSED)).toBeInTheDocument();

    await choose("Produto", "Milho");
    await waitFor(() => expect(screen.queryByText(REFUSED)).not.toBeInTheDocument());
    expect(screen.getByRole("combobox", { name: "Safra" })).not.toHaveTextContent("Soja 2025/26");
    expect(screen.queryByRole("link", { name: "Ver a safra" })).not.toBeInTheDocument();
  });

  it("says the refusal once at the top, with the way out, when the harvest is the contract's", async () => {
    setup({ contracts: [fixedContract] });
    serveClosed(() => [HARVEST_ID]);
    refuse();
    renderPage(<PurchaseFormPage />, { searchParams: `?contrato=${fixedContract.id}` });
    expect(await screen.findByText(CLOSED)).toBeInTheDocument();
    await typeQuantity("200");
    await answerNote();
    await userEvent.click(register());

    expect(within(await screen.findByRole("alert")).getByText(REFUSED)).toBeInTheDocument();
    expect(screen.queryByText(CLOSED)).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a safra" })).toHaveAttribute("href", `/estoque/safras/${HARVEST_ID}`);
  });

  it("says who can reopen in the refusal of who can't read the closings", async () => {
    setup();
    const asked = serveClosed(() => [HARVEST_ID]);
    refuse();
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
    await fillPurchase();
    await typeQuantity("200");
    await screen.findByText(/^Lousa usada: R\$/);
    await userEvent.click(register());
    expect(await screen.findByText(REFUSED)).toBeInTheDocument();
    expect(screen.getByText("Só o dono da companhia pode reabrir o fechamento.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver a safra" })).not.toBeInTheDocument();
    expect(asked).toEqual([]);
  });
});

describe("Registrar compra: the quantity", () => {
  beforeEach(() => resetNavigation());

  it("refuses a number the browser cannot keep exact", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await typeQuantity("99999999999999999999");
    await userEvent.tab();
    expect(await screen.findByText("Quantidade grande demais. Confira o número.")).toBeInTheDocument();
    await userEvent.click(register());
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveFocus());
    expect(bodies).toHaveLength(0);
  });

  it("refuses three decimals in sacas and zero", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await typeQuantity("1,234");
    await userEvent.tab();
    expect(await screen.findByText("Use até 2 casas decimais.")).toBeInTheDocument();
    await typeQuantity("0");
    await userEvent.tab();
    expect(await screen.findByText("A quantidade deve ser maior que zero.")).toBeInTheDocument();
    expect(bodies).toHaveLength(0);
  });

  it("sends the grams of a quantity typed in kilos", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await userEvent.click(screen.getByRole("combobox", { name: /unidade/i }));
    await userEvent.click(await screen.findByRole("option", { name: "kg" }));
    await typeQuantity("6000");
    await screen.findByText(/^Lousa usada: R\$/);
    expect(plain(await screen.findByText(/^\(100,00 sc\)/))).toBe("(100,00 sc)");
    await userEvent.click(register());
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ quantity: sacks(100) });
  });

  it("totals the summary with half-up rounding as the backend does", async () => {
    setup();
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await typeQuantity("0,01");
    await screen.findByText(/^Lousa usada: R\$/);
    const summary = screen.getByRole("heading", { name: "Resumo" }).closest("section") as HTMLElement;
    await waitFor(() => expect(plain(summary)).toContain("R$ 120,00 / sc"));
    expect(plain(summary)).toContain("ValorR$ 1,20");
  });
});

describe("Registrar compra: the date", () => {
  beforeEach(() => resetNavigation());

  it("refuses a future, an invalid, and an empty date", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await typeQuantity("10");
    const date = screen.getByRole("textbox", { name: "Data da compra" });
    await userEvent.clear(date);
    await userEvent.type(date, "31/12/2099");
    await userEvent.tab();
    expect(await screen.findByText("A data não pode ser no futuro.")).toBeInTheDocument();
    await userEvent.clear(date);
    await userEvent.type(date, "31/02/2026");
    await userEvent.tab();
    expect(await screen.findByText("Data inválida. Use dd/mm/aaaa.")).toBeInTheDocument();
    await userEvent.clear(date);
    await userEvent.tab();
    expect(await screen.findByText("Informe a data da compra.")).toBeInTheDocument();
    await userEvent.click(register());
    expect(bodies).toHaveLength(0);
  });
});

describe("Registrar compra: the price", () => {
  beforeEach(() => resetNavigation());

  it("asks for the price when it is cleared", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await typeQuantity("10");
    await screen.findByText(/^Lousa usada: R\$/);
    await userEvent.clear(screen.getByRole("textbox", { name: "Preço por saca" }));
    await userEvent.click(register());
    expect(await screen.findByText("Informe o preço por saca.")).toBeInTheDocument();
    expect(bodies).toHaveLength(0);
  });

  it("fills the price with the last lousa, warns when it differs and sends the typed one below it (CVR-05, CVR-06)", async () => {
    const { bodies } = setup({
      boardPrices: () => [
        aBoardPrice({ id: "bp2", effective_at: "2026-03-10T17:00:00Z", price_per_sack: 12_150 }),
        aBoardPrice({ id: "bp1", effective_at: "2026-03-10T11:00:00Z", price_per_sack: 12_000 }),
      ],
    });
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await typeQuantity("200");
    await typeMoment("10/03/2026", "11:00");
    expect(plain(await screen.findByText(/^Lousa usada: R\$/))).toBe("Lousa usada: R$ 121,50 · desde 14:00 de 10/03/2026");
    const box = screen.getByRole("textbox", { name: "Preço por saca" });
    expect(box).toHaveValue("121,50");
    await userEvent.clear(box);
    await userEvent.type(box, "12000");
    expect(plain(screen.getByText(/por saca abaixo da lousa\.$/))).toBe("R$ 1,50 por saca abaixo da lousa.");
    await userEvent.click(register());
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ spot_price: { board_price_id: "bp2" }, price_per_sack: 12_000 });
  });

  it("blocks the purchase when there is no lousa and lets a member who may post one do it without submitting the purchase", async () => {
    let posted = false;
    const { bodies } = setup({
      boardPrices: () => (posted ? [aBoardPrice({ price_per_sack: 12_000, effective_at: `${todayInBrasilia()}T11:00:00Z` })] : []),
    });
    server.use(
      http.post("/board-prices", ({ response }) => {
        posted = true;
        return response(201).json({ data: aBoardPrice({ effective_at: `${todayInBrasilia()}T11:00:00Z` }) });
      }),
    );
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await typeQuantity("10");
    expect(await screen.findByText("Não há lousa de Soja em vigor nesse momento.")).toBeInTheDocument();
    await userEvent.click(register());
    expect(await screen.findByText("Lance a lousa ou digite o preço.")).toBeInTheDocument();
    expect(bodies).toHaveLength(0);

    await userEvent.click(screen.getByRole("button", { name: "Lançar lousa" }));
    const dialog = await screen.findByRole("dialog", { name: "Lançar lousa" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "12000");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(posted).toBe(true));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Lançar lousa" })).not.toBeInTheDocument());
    expect(bodies).toHaveLength(0);
    expect(router.push).not.toHaveBeenCalled();
    expect(await screen.findByText(/^Lousa usada: R\$ 120,00/)).toBeInTheDocument();
    await userEvent.click(register());
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ spot_price: { board_price_id: BOARD_PRICE_ID } });
  });

  it("tells a member who cannot post a lousa to ask whoever does", async () => {
    setup({ boardPrices: () => [] });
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
    await fillPurchase();
    expect(await screen.findByText("Não há lousa de Soja em vigor nesse momento.")).toBeInTheDocument();
    expect(screen.getByText("Peça a quem lança a lousa.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Lançar lousa" })).not.toBeInTheDocument();
  });

  it("registers without a price and sends neither a lousa nor a contract", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await typeQuantity("10");
    await screen.findByText(/^Lousa usada: R\$/);
    await userEvent.clear(screen.getByRole("textbox", { name: "Preço por saca" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Preço por saca" }), "12100");
    await userEvent.click(screen.getByRole("radio", { name: "Definir depois" }));
    expect(screen.queryByRole("textbox", { name: "Preço por saca" })).not.toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "O pagamento" })).not.toBeInTheDocument();
    await userEvent.click(register());
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).not.toHaveProperty("spot_price");
    expect(bodies[0]).not.toHaveProperty("contract");
    expect(bodies[0]).not.toHaveProperty("installments");
  });
});

describe("Registrar compra: the contract and its due date", () => {
  beforeEach(() => resetNavigation());

  it("preselects the only open contract of the producer, as the field table says", async () => {
    setup({ contracts: [fixedContract] });
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await userEvent.click(screen.getByRole("radio", { name: "Por um contrato" }));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Contrato" })).toHaveTextContent(/Contrato de compra/));
  });

  async function openWith(contract: ReturnType<typeof aContract>) {
    const result = setup({ contracts: [contract] });
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await typeQuantity("100");
    await userEvent.click(screen.getByRole("radio", { name: "Por um contrato" }));
    await choose("Contrato", "Contrato de compra");
    await screen.findByText(/^Preço do contrato/);
    return result;
  }

  it("shows the price of a fixed contract and the due date after the days", async () => {
    await openWith(fixedContract);
    expect(plain(screen.getByText(/^Preço do contrato/))).toBe("Preço do contrato: R$ 60,00 / sc.");
    const date = todayInBrasilia();
    const [year, month, day] = date.split("-").map(Number);
    const due = new Date(Date.UTC(year!, month! - 1, day! + 30));
    const text = `${String(due.getUTCDate()).padStart(2, "0")}/${String(due.getUTCMonth() + 1).padStart(2, "0")}/${due.getUTCFullYear()}`;
    expect(await screen.findByText(`A conta a pagar vence em ${text}, 30 dias depois da compra.`)).toBeInTheDocument();
    const summary = screen.getByRole("heading", { name: "Resumo" }).closest("section") as HTMLElement;
    expect(plain(summary)).toContain("(preço do contrato)");
    expect(plain(summary)).toContain("ValorR$ 6.000,00");
  });

  it("says the contract's fixed date has passed and falls back to the purchase date", async () => {
    await openWith(dateContract);
    const today = todayInBrasilia().split("-").reverse().join("/");
    expect(
      await screen.findByText(`A conta a pagar vence em ${today}: a data do contrato já passou.`),
    ).toBeInTheDocument();
  });

  it("tells the parcelas replace the term of the contract", async () => {
    await openWith(fixedContract);
    await userEvent.click(screen.getByRole("radio", { name: "Parcelar" }));
    expect(
      await screen.findByText("As parcelas que você definir valem no lugar do prazo do contrato."),
    ).toBeInTheDocument();
  });

  it("places the refusals of a contract under the contract and refreshes the list", async () => {
    await openWith(fixedContract);
    server.use(
      http.post("/purchases", ({ response }) =>
        response(422).json(
          errorBody("contract_harvest_mismatch", "A safra da compra ou da venda não é a safra do contrato."),
        ),
      ),
    );
    await userEvent.click(register());
    expect(
      await screen.findByText("A safra da compra ou da venda não é a safra do contrato."),
    ).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Contrato" })).toBeInTheDocument();
  });
});

describe("Registrar compra: what the API refuses", () => {
  beforeEach(() => resetNavigation());

  async function submitWith(status: number, code: string, message: string, field: string | null = null) {
    const result = setup();
    server.use(
      http.post("/purchases", ({ response }) =>
        response(status as 422).json({ error: { code, message, field } } as never),
      ),
    );
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await typeQuantity("200");
    await screen.findByText(/^Lousa usada: R\$/);
    await userEvent.click(register());
    return result;
  }

  it("puts a product that is not grain under the product", async () => {
    await submitWith(422, "product_not_grain", "A lousa e os contratos são só para produtos da categoria Grão.");
    expect(
      await screen.findByText("A lousa e os contratos são só para produtos da categoria Grão."),
    ).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveValue("200");
  });

  it("puts a harvest of another crop under the harvest", async () => {
    await submitWith(422, "harvest_crop_mismatch", "A safra não é da cultura deste produto.");
    expect(await screen.findByText("A safra não é da cultura deste produto.")).toBeInTheDocument();
  });

  it("shows the closed harvest's refusal as the API says it and keeps what was typed", async () => {
    const message = "A safra Soja 2025/26 está fechada. Reabra o fechamento da safra antes de registrar esta compra.";
    await submitWith(422, "harvest_closing_in_force", message);
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveValue("200");
  });

  it("shows the message of a board price that is not in effect and asks to check the price", async () => {
    await submitWith(422, "board_price_not_in_effect", "A lousa não estava em vigor nesse dia.");
    expect(await screen.findByText("A lousa não estava em vigor nesse dia.")).toBeInTheDocument();
    expect(screen.getByText("Confira o preço e envie de novo.")).toBeInTheDocument();
  });

  it("puts the invalid field where the API says", async () => {
    await submitWith(422, "invalid", "A quantidade passa do limite.", "quantity");
    expect(await screen.findByText("A quantidade passa do limite.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveFocus());
  });

  it("sends a field that is not in the form to an alert at the top", async () => {
    await submitWith(422, "invalid", "Campo estranho inválido.", "mystery");
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByText("Campo estranho inválido.")).toBeInTheDocument();
  });

  it("shows the message of a forbidden purchase in an alert", async () => {
    await submitWith(403, "forbidden", "Você não tem permissão para registrar compras.");
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByText("Você não tem permissão para registrar compras.")).toBeInTheDocument();
  });

  it("toasts a conflict and keeps what was typed", async () => {
    const error = vi.spyOn(notify, "error");
    await submitWith(409, "conflict", "O contrato mudou ao mesmo tempo. Tente de novo.");
    await waitFor(() => expect(error).toHaveBeenCalledWith("O contrato mudou ao mesmo tempo. Tente de novo."));
    expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveValue("200");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows a server error as a lost answer and keeps what was typed", async () => {
    await submitWith(500, "internal", "Erro interno. Tente novamente.");
    expect(await screen.findByText(LOST)).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveValue("200");
    expect(screen.getByRole("combobox", { name: "Produtor" })).toHaveTextContent("João da Silva");
  });

  it("shows a lost connection as a lost answer and keeps what was typed", async () => {
    setup();
    server.use(http.post("/purchases", () => Response.error()));
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await typeQuantity("200");
    await screen.findByText(/^Lousa usada: R\$/);
    await userEvent.click(register());
    expect(await screen.findByText(LOST)).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveValue("200");
  });

  it("puts the total of the parcelas under the sum line", async () => {
    setup();
    server.use(
      http.post("/purchases", ({ response }) =>
        response(422).json(
          errorBody("installments_total_mismatch", "O total das parcelas deve ser igual ao valor da compra."),
        ),
      ),
    );
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await typeQuantity("200");
    await screen.findByText(/^Lousa usada: R\$/);
    await userEvent.click(screen.getByRole("radio", { name: "Parcelar" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("24.000,00"));
    await userEvent.click(register());
    expect(
      await screen.findByText("O total das parcelas deve ser igual ao valor da compra."),
    ).toBeInTheDocument();
  });
});

describe("Registrar compra: one more", () => {
  beforeEach(() => resetNavigation());

  it("sends one purchase when the button is pressed twice in a row", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await typeQuantity("100");
    await screen.findByText(/^Lousa usada: R\$/);
    const button = screen.getAllByRole("button", { name: "Registrar e adicionar outra" })[0] as HTMLElement;
    await userEvent.dblClick(button);
    await waitFor(() => expect(bodies.length).toBeGreaterThan(0));
    await screen.findByText("Compra registrada. Formulário limpo.");
    expect(bodies).toHaveLength(1);
  });

  it("keeps the product, the harvest, the date, and the way of pricing, and clears the producer and the adicional", async () => {
    setup({ boardPrices: () => [aBoardPrice({ effective_at: "2026-03-09T17:00:00Z" })] });
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await typeQuantity("100");
    await screen.findByText(/^Lousa usada: R\$/);
    await userEvent.clear(screen.getByRole("textbox", { name: "Preço por saca" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Preço por saca" }), "12200");
    await typeMoment("10/03/2026", "11:00");
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outra" })[0] as HTMLElement);
    await screen.findByText("Compra registrada. Formulário limpo.");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Produtor" })).toHaveFocus());
    expect(screen.getByRole("combobox", { name: "Produtor" })).not.toHaveTextContent("João da Silva");
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Soja");
    expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26");
    expect(screen.getByRole("textbox", { name: "Data da compra" })).toHaveValue("10/03/2026");
    expect(screen.getByRole("textbox", { name: "Hora da compra" })).toHaveValue("");
    expect(screen.getByRole("radio", { name: "Pela lousa do dia" })).toBeChecked();
    expect(screen.getByRole("textbox", { name: "Preço por saca" })).toHaveValue("120,00");
    expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveValue("");
  });

  it("shows a refusal after one more and does not clear what was typed", async () => {
    setup();
    server.use(
      http.post("/purchases", ({ response }) =>
        response(422).json(errorBody("purchase_above_balance", "A compra não pode passar disso.")),
      ),
    );
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await typeQuantity("100");
    await screen.findByText(/^Lousa usada: R\$/);
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outra" })[0] as HTMLElement);
    expect(await screen.findByText("A compra não pode passar disso.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveValue("100");
    expect(screen.queryByText("Compra registrada. Formulário limpo.")).not.toBeInTheDocument();
  });
});
