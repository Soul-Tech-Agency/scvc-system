import { configure, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { PURCHASE_ID, TITLE_ID, aSettlement, aTitle, anInstallment } from "../test/factories";
import { renderPage, serveTitle } from "../test/helpers";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const REASON = "Retenção saiu do mês: compra desfeita";
const LEAD = "Esta é a guia do mês: ela soma o imposto retido nas compras do mês.";
const DUE = "O vencimento pode ser mudado à mão enquanto nada foi pago.";
const EMPTIED = "Todas as compras desta guia saíram dela. Uma compra nova do mês abre outra guia.";
const DIFFERENCE =
  "R$ 163,00 desta guia são de compras desfeitas ou que deixaram de reter o imposto depois do pagamento. O sistema não cria crédito nem desconta de outra guia: confira com o contador.";

const soyLeft = {
  on: "2026-12-10",
  amount: 16_300,
  reason: REASON,
  by_name: "Maria",
  purchase_id: PURCHASE_ID,
  product_name: "Soja",
  purchased_on: "2026-11-05",
};

const reversalLine = {
  ...aSettlement({
    amount: 16_300,
    net: 16_300,
    settled_on: "2026-12-10",
    kind: "offset",
    account_id: null,
    account_name: null,
    offset_purpose: "reversal",
  }),
  reversal: { reason: REASON, by_name: "Maria" },
};

const guide = aTitle({
  description: "Funrural retido em 11/2026",
  partner_name: "Receita Federal",
  category_name: "Impostos retidos",
  category_system_key: "withheld_tax",
  origin: "monthly_withholding",
  origin_id: "01960000-0000-7000-8000-0000000004c1",
  amount: 48_900,
  open_amount: 48_900,
  next_due_on: "2026-12-18",
  installments: [anInstallment({ due_on: "2026-12-18", amount: 48_900, open: 48_900 })],
  difference_amount: 0,
  guide_reversal_active: false,
  second_guide_active: false,
});

const reduced = {
  ...guide,
  open_amount: 32_600,
  reversed_amount: 16_300,
  has_settlements: true,
  installments: [
    anInstallment({ due_on: "2026-12-18", amount: 48_900, settled: 16_300, reversed: 16_300, open: 32_600 }),
  ],
  settlements: [reversalLine],
  reversals: [soyLeft],
};

const emptied = {
  ...guide,
  status: "reversed",
  open_amount: 0,
  reversed_amount: 48_900,
  has_settlements: true,
  next_due_on: null,
  installments: [
    anInstallment({
      due_on: "2026-12-18",
      amount: 48_900,
      settled: 48_900,
      reversed: 48_900,
      open: 0,
      status: "reversed",
    }),
  ],
  settlements: [
    reversalLine,
    {
      ...reversalLine,
      id: "01960000-0000-7000-8000-0000000001b2",
      amount: 32_600,
      net: 32_600,
      reversal: { reason: REASON, by_name: null },
    },
  ],
  reversals: [soyLeft, { ...soyLeft, amount: 32_600, by_name: null, product_name: null }],
};

const paid = {
  ...guide,
  status: "settled",
  settled_amount: 48_900,
  open_amount: 0,
  difference_amount: 16_300,
  has_settlements: true,
  next_due_on: null,
  installments: [
    anInstallment({
      due_on: "2026-12-18",
      amount: 48_900,
      settled: 48_900,
      settled_money: 48_900,
      open: 0,
      status: "settled",
    }),
  ],
  settlements: [aSettlement({ amount: 48_900, net: 48_900, settled_on: "2026-12-17" })],
};

const canceledSale = aTitle({
  kind: "receivable",
  description: "Venda de Soja em 14/10/2026",
  status: "reversed",
  amount: 100_000,
  open_amount: 0,
  reversed_amount: 100_000,
  has_settlements: true,
  next_due_on: null,
  installments: [anInstallment({ amount: 100_000, settled: 100_000, reversed: 100_000, open: 0, status: "reversed" })],
  settlements: [{ ...reversalLine, amount: 100_000, net: 100_000, reversal: { reason: "Venda cancelada", by_name: null } }],
  reversals: [
    {
      on: "2026-12-10",
      amount: 100_000,
      reason: "Venda cancelada",
      by_name: null,
      purchase_id: null,
      product_name: null,
      purchased_on: null,
    },
  ],
});

function plain(element: Element | null): string {
  return (element?.textContent ?? "").replace(/\u00a0/g, " ");
}

async function figures(): Promise<string[]> {
  const about = await screen.findByRole("region", { name: "A conta" });
  return [...about.querySelectorAll("dt")].map((term) => `${plain(term)}: ${plain(term.nextElementSibling)}`);
}

function rowsOf(table: HTMLElement): string[][] {
  return within(table)
    .getAllByRole("row")
    .map((row) => [...row.querySelectorAll("th, td")].map(plain));
}

describe("TitlePage: what left a conta by estorno (#155, AC-35 and AC-36)", () => {
  beforeEach(() => resetNavigation());

  it("shows what a guide was, what left it, what was paid and what is to pay", async () => {
    serveTitle(() => reduced);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    const pairs = await figures();
    expect(pairs.slice(-4)).toEqual([
      "Valor original: R$ 489,00",
      "Estornado: R$ 163,00",
      "Pago: R$ 0,00",
      "A pagar: R$ 326,00",
    ]);
    expect(pairs.join()).not.toMatch(/Total|Em aberto|A mais/);
    const [header, parcela] = rowsOf(screen.getByRole("table", { name: "Parcelas da conta" }));
    expect(header.slice(2, 7)).toEqual(["Valor", "Estornado", "Pago", "Em aberto", "Situação"]);
    expect(parcela.slice(2, 7)).toEqual(["R$ 489,00", "R$ 163,00", "R$ 0,00", "R$ 326,00", "Em aberto"]);
    expect(screen.getByRole("link", { name: "Editar" })).toBeInTheDocument();
  });

  it("lists the estornos apart from the baixas, with the purchase each one came from and no action", async () => {
    serveTitle(() => reduced);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    const table = await screen.findByRole("table", { name: "Estornos da conta" });
    expect(rowsOf(table)).toEqual([
      ["Data", "Valor", "Motivo", "Quem", "Compra"],
      ["10/12/2026", "R$ 163,00", REASON, "Maria", "Soja, 05/11/2026"],
    ]);
    expect(within(table).getByRole("link", { name: "Soja, 05/11/2026" })).toHaveAttribute(
      "href",
      `/comercial/compras/${PURCHASE_ID}`,
    );
    expect(within(table).queryByRole("button")).not.toBeInTheDocument();
    const baixas = screen.getByRole("region", { name: "Baixas" });
    expect(within(baixas).getByText("Nenhuma baixa nesta conta.")).toBeInTheDocument();
    expect(screen.queryByText("Estorno de parte da conta")).not.toBeInTheDocument();
    const headings = screen.getAllByRole("heading", { level: 2 }).map(plain);
    expect(headings.indexOf("Estornos")).toBe(headings.indexOf("Baixas") + 1);
  });

  it("names the purchase without a link to who can't read purchases", async () => {
    serveTitle(() => reduced);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read") });

    const table = await screen.findByRole("table", { name: "Estornos da conta" });
    expect(within(table).getByText("Soja, 05/11/2026")).toBeInTheDocument();
    expect(within(table).queryByRole("link")).not.toBeInTheDocument();
  });

  it("closes a guide that every purchase left: its own notice, and nothing to pay or to edit", async () => {
    serveTitle(() => ({ ...emptied, guide_reversal_active: true, second_guide_active: true }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    expect(await screen.findByText(EMPTIED)).toBeInTheDocument();
    expect(screen.queryByText(new RegExp(`^${LEAD}`))).not.toBeInTheDocument();
    expect(screen.queryByText(DUE)).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver os impostos retidos" })).toBeInTheDocument();
    expect(screen.getAllByText("Estornada")).toHaveLength(2);
    expect((await figures()).slice(-4)).toEqual([
      "Valor original: R$ 489,00",
      "Estornado: R$ 489,00",
      "Pago: R$ 0,00",
      "A pagar: R$ 0,00",
    ]);
    expect(screen.queryByRole("button", { name: /Dar baixa/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Editar" })).not.toBeInTheDocument();
    expect(rowsOf(screen.getByRole("table", { name: "Estornos da conta" })).slice(1)).toEqual([
      ["10/12/2026", "R$ 163,00", REASON, "Maria", "Soja, 05/11/2026"],
      ["10/12/2026", "R$ 326,00", REASON, "Sistema", "Produto removido, 05/11/2026"],
    ]);
  });

  it("keeps the rows of any other conta, plus Estornado, and its estornos without a purchase", async () => {
    serveTitle(() => canceledSale);
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);

    expect((await figures()).slice(-4)).toEqual([
      "Total: R$ 1.000,00",
      "Estornado: R$ 1.000,00",
      "Recebido: R$ 0,00",
      "Em aberto: R$ 0,00",
    ]);
    expect(rowsOf(screen.getByRole("table", { name: "Estornos da conta" }))).toEqual([
      ["Data", "Valor", "Motivo", "Quem"],
      ["10/12/2026", "R$ 1.000,00", "Venda cancelada", "Sistema"],
    ]);
    expect(screen.queryByText("Estorno da conta")).not.toBeInTheDocument();
  });

  it("changes nothing on a guide that nothing left", async () => {
    serveTitle(() => guide);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    expect((await figures()).slice(-3)).toEqual(["Total: R$ 489,00", "Pago: R$ 0,00", "Em aberto: R$ 489,00"]);
    expect(screen.queryByRole("heading", { name: "Estornos" })).not.toBeInTheDocument();
    expect(screen.queryByRole("columnheader", { name: "Estornado" })).not.toBeInTheDocument();
    expect(screen.queryByText(/a mais/)).not.toBeInTheDocument();
  });

  it("draws each estorno as a block on a phone", async () => {
    setViewportWidth(360);
    serveTitle(() => reduced);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    const list = await screen.findByRole("list", { name: "Estornos da conta" });
    expect(within(list).getByRole("heading", { level: 3, name: "Estorno de 10/12/2026" })).toBeInTheDocument();
    expect([...list.querySelectorAll("dt")].map((term) => [plain(term), plain(term.nextElementSibling)])).toEqual([
      ["Valor", "R$ 163,00"],
      ["Motivo", REASON],
      ["Quem", "Maria"],
      ["Compra", "Soja, 05/11/2026"],
    ]);
    const parcelas = screen.getByRole("list", { name: "Parcelas da conta" });
    expect(within(parcelas).getByText("Estornado")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });
});

describe("TitlePage: the notices of a guide follow what is switched on (#155)", () => {
  beforeEach(() => resetNavigation());

  it.each([
    [
      "the estorno alone",
      { guide_reversal_active: true },
      `${LEAD} Cresce a cada compra. Se uma compra sai do mês antes de qualquer pagamento, o valor sai por estorno. Se ela já foi paga e cresceu, o que falta é o que ainda se deve.`,
    ],
    [
      "the estorno and the second guide",
      { guide_reversal_active: true, second_guide_active: true },
      `${LEAD} Enquanto nada foi pago, cresce a cada compra e, se uma compra sai do mês, o valor sai por estorno. Depois de qualquer pagamento ela não muda mais: uma compra nova do mês abre outra guia.`,
    ],
  ])("explains the guide with %s", async (_switches, active, text) => {
    serveTitle(() => ({ ...guide, ...active }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.getByText(DUE)).toBeInTheDocument();
  });

  it.each([
    ["never changes again, once paid with the second guide on", { second_guide_active: true }, true],
    ["may still grow, with the second guide off", {}, false],
    [
      "had its payment undone",
      { second_guide_active: true, status: "open", settled_amount: 0, open_amount: 48_900, settlements: [] },
      false,
    ],
  ])("shows what is a mais on a guide that %s", async (_case, state, keepsItsAmount) => {
    serveTitle(() => ({ ...paid, guide_reversal_active: true, ...state }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    const kept = "Esta guia já tem pagamento e não muda mais. ";
    expect(await screen.findByText(`${keepsItsAmount ? kept : ""}${DIFFERENCE}`)).toBeInTheDocument();
    expect(screen.getByText("R$ 163,00 a mais")).toBeInTheDocument();
    const pairs = await figures();
    expect(pairs).toContain("Valor original: R$ 489,00");
    expect(pairs).toContain("Estornado: R$ 0,00");
    expect(pairs.at(-1)).toBe("A mais: R$ 163,00");
    expect(screen.queryByRole("heading", { name: "Estornos" })).not.toBeInTheDocument();
  });

  it("has no serious or critical axe violation with estornos, emptied or a mais", async () => {
    for (const title of [reduced, emptied, paid]) {
      serveTitle(() => title);
      const view = renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
      await screen.findByRole("region", { name: "A conta" });
      expect(await seriousAxeViolations()).toEqual([]);
      view.unmount();
    }
  });
});
