import { expect, test, type Locator, type Page } from "@playwright/test";

import { PARTNER_CONTRACT_ID, SACK, aPartnerContract } from "@/features/finance/partner-contracts/test/factories";
import { aServiceContract, aShortfallCharge } from "@/features/finance/service-contracts/test/factories";
import {
  ACCOUNT_ID,
  EXPENSE_ID,
  aCategory,
  aContract,
  aSaleContract,
  aSettlement,
  aTitle,
  aTransaction,
  anAccount,
  anInstallment,
  someSettings,
} from "@/features/finance/test/factories";
import { POSITION_HARVEST_ID } from "@/features/finance/test/employee-payments";
import { aClosing, aPreview } from "@/features/finance/test/harvest-closings";
import { aTicket, aTicketDiscount } from "@/features/weighing/test/factories";
import { aHarvest, errorBody } from "@/test/factories";

import { SHORT, TITLE_ID, daysFromToday, id, open, pageOf, worldOf } from "./finance-commerce-world";
import { BASE, CONTRACT_ID, serviceHandlers, serviceState } from "./finance-service-contracts-world";
import { openAs, weighing } from "./weighing-mock";

const POINTERS = [
  { name: "click", hasTouch: false, press: (field: Locator) => field.click() },
  { name: "click before the text", hasTouch: false, press: (field: Locator) => field.click({ position: { x: 4, y: 12 } }) },
  { name: "tap", hasTouch: true, press: (field: Locator) => field.tap() },
];

type Sent = { body: Record<string, unknown> | null };

const owed = aTitle({
  id: TITLE_ID,
  amount: 1_098_000,
  open_amount: 1_098_000,
  installments: [anInstallment({ amount: 1_098_000, open: 1_098_000 })],
});

async function openSettlement(page: Page): Promise<Sent> {
  const sent: Sent = { body: null };
  await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, SHORT, {
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
    "GET /titles/*": () => ({ status: 200, body: { data: owed } }),
    "POST /settlements": (request) => {
      sent.body = request.postDataJSON();
      return { status: 201, body: { data: aSettlement() } };
    },
  });
  await page.getByRole("button", { name: "Dar baixa", exact: true }).click();
  return sent;
}

const settled = aSettlement({
  amount: 100_000,
  interest: 5_000,
  discount: 700,
  net: 104_300,
  settled_on: "2026-09-25",
});
const partial = aTitle({
  id: TITLE_ID,
  amount: 5_000_000,
  settled_amount: 100_000,
  open_amount: 4_900_000,
  status: "partial",
  has_settlements: true,
  installments: [anInstallment({ amount: 5_000_000, settled: 100_000, open: 4_900_000, status: "partial" })],
  settlements: [settled],
});

async function openSettlementEdit(page: Page): Promise<Sent> {
  const sent: Sent = { body: null };
  await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, SHORT, {
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
    "GET /titles/*": () => ({ status: 200, body: { data: partial } }),
    "PATCH /settlements/*": (request) => {
      sent.body = request.postDataJSON();
      return { status: 200, body: { data: settled } };
    },
  });
  await page.getByRole("button", { name: "Editar a baixa de 25/09/2026" }).click();
  return sent;
}

const TRANSACTION_ID = "01960000-0000-7000-8000-0000000000d1";
const transaction = {
  ...aTransaction({
    id: TRANSACTION_ID,
    account_id: ACCOUNT_ID,
    amount: 85_000,
    occurred_on: "2026-10-10",
    description: "Conta de energia",
    category_id: EXPENSE_ID,
    category_name: "Energia",
  }),
  version: 0,
};

async function openTransactionEdit(page: Page): Promise<Sent> {
  const sent: Sent = { body: null };
  await open(page, `/financeiro/lancamentos/${TRANSACTION_ID}/editar`, SHORT, {
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: anAccount() } }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory({ name: "Energia" })]) }),
    "GET /categories/*": () => ({ status: 200, body: { data: aCategory({ name: "Energia" }) } }),
    "GET /transactions": () => ({ status: 200, body: pageOf([transaction], 20) }),
    "GET /transactions/*": () => ({ status: 200, body: { data: transaction } }),
    "PATCH /transactions/*": (request) => {
      sent.body = request.postDataJSON();
      return { status: 200, body: { data: { ...transaction, version: 1 } } };
    },
  });
  return sent;
}

async function openCharge(page: Page): Promise<Sent> {
  const sent: Sent = { body: null };
  const charge = aShortfallCharge({ fee_per_sack: 300, proposed_due_on: daysFromToday(5) });
  const state = serviceState({ contract: { ...aServiceContract(), pending_shortfall_charges: 1 } });
  await open(page, `${BASE}/${CONTRACT_ID}`, SHORT, {
    ...serviceHandlers(state),
    "GET /waiver-shortfall-charges": () => ({ status: 200, body: pageOf([charge]) }),
    "POST /waiver-shortfall-charges/*/approve": (request) => {
      sent.body = request.postDataJSON();
      return { status: 200, body: { data: { ...charge, status: "approved" } } };
    },
  });
  await page.getByRole("button", { name: "Aprovar", exact: true }).filter({ visible: true }).first().click();
  return sent;
}

async function openContractEdit(page: Page, kind: "purchase" | "sale" | "to_be_fixed", { refuseFirst = false } = {}): Promise<Sent> {
  const sent: Sent = { body: null };
  let refuse = refuseFirst;
  const contract =
    kind === "purchase"
      ? aContract({ number: "001/2026" })
      : kind === "to_be_fixed"
      ? aContract({ number: "001/2026", pricing: "to_be_fixed", price_per_sack: null, effective_price: null, premium: 250, payment_modality: "on_fixation", payment_term_days: 10 })
      : aSaleContract({ number: "001/2026", pricing: "fixed", price_per_sack: 6_000, payment_modality: "term", payment_term_days: 30 });
  await open(page, `/comercial/contratos/${contract.id}/editar`, SHORT, {
    "GET /contracts/*": () => ({ status: 200, body: { data: contract } }),
    "PATCH /contracts/*": (request) => {
      if (refuse) {
        refuse = false;
        return { status: 409, body: errorBody("conflict", "O contrato mudou ao mesmo tempo. Atualize e tente de novo.") };
      }
      sent.body = request.postDataJSON();
      return { status: 200, body: { data: contract } };
    },
  });
  return sent;
}

type PriceCase = { title: string; label: string; filled: string; typed?: string; shown?: string; sentValue?: number; sentPrice: (body: unknown) => unknown; start: (page: Page) => Promise<Sent>; save: (page: Page) => Promise<void> };

const DEFAULT_FEE = someSettings({ drying_cleaning_fee_per_sack: 80 });
const world = worldOf(SHORT);
const pricedSale = {
  ...world.pendingSale,
  id: id(19),
  contract_id: null,
  contract_partner_name: null,
  contract_pricing: null,
  price_per_sack: 12_000,
};
const debt = {
  owner_id: "0a000000-0000-4000-8000-000000000001",
  owner_name: "Produtor A",
  owner_is_shareholder: false,
  product_id: "0b000000-0000-4000-8000-000000000001",
  product_name: "Milho",
  category: "grain",
  unit: "kilogram",
  is_residue: false,
  harvest_id: "0c000000-0000-4000-8000-000000000001",
  harvest_name: "Milho 2025/26",
  open_quantity: 18_000_000,
  status: "open",
  actions: { charge: true, offset: true, waive: true },
};

const PRICES: PriceCase[] = [
  {
    title: "the default fee of a retirada",
    label: "Taxa de secagem e limpeza",
    filled: "0,80",
    sentPrice: (body) => (body as { fee_per_sack: number }).fee_per_sack,
    start: async (page) => {
      const sent: Sent = { body: null };
      await open(page, `/comercial/retiradas/${id(30)}`, SHORT, {
        "GET /finance/settings": () => ({ status: 200, body: { data: DEFAULT_FEE } }),
        "PATCH /withdrawals/*": (request) => {
          sent.body = request.postDataJSON();
          return { status: 500, body: {} };
        },
      });
      await page.getByRole("status").getByRole("button", { name: "Definir taxa" }).click();
      return sent;
    },
    save: (page) => page.getByRole("dialog").getByRole("button", { name: "Definir taxa" }).click(),
  },
  {
    title: "the price of a pending sale",
    label: "Preço por saca",
    filled: "120,00",
    sentPrice: (body) => (body as { price_per_sack: number }).price_per_sack,
    start: async (page) => {
      const sent: Sent = { body: null };
      await open(page, `/comercial/vendas/${pricedSale.id}`, SHORT, {
        "GET /sales/*": () => ({ status: 200, body: { data: pricedSale } }),
        "PATCH /sales/*": (request) => {
          sent.body = request.postDataJSON();
          return { status: 500, body: {} };
        },
      });
      await page.getByRole("button", { name: "Definir comprador e preço" }).first().click();
      return sent;
    },
    save: (page) => page.getByRole("dialog").getByRole("button", { name: "Definir comprador e preço" }).click(),
  },
  {
    title: "the lousa used to charge a grain debt",
    label: "Preço por saca",
    filled: "60,00",
    sentPrice: (body) => (body as { price_per_sack: number }).price_per_sack,
    start: async (page) => {
      const sent: Sent = { body: null };
      await open(page, "/estoque/dividas-de-grao", SHORT, {
        "GET /grain-debts": () => ({ status: 200, body: pageOf([debt]) }),
        "GET /grain-debts/summary": () => ({
          status: 200,
          body: {
            data: [
              {
                product_id: debt.product_id,
                product_name: "Milho",
                category: "grain",
                unit: "kilogram",
                open_quantity: 18_000_000,
                system_total_quantity: 120_000_000,
              },
            ],
          },
        }),
        "GET /grain-debts/history": () => ({ status: 200, body: pageOf([]) }),
        "GET /board-prices": () => ({
          status: 200,
          body: pageOf([{ ...world.boardPrices[0], product_id: debt.product_id, price_per_sack: 6_000 }]),
        }),
        "POST /grain-debts/charge": (request) => {
          sent.body = request.postDataJSON();
          return { status: 500, body: {} };
        },
      });
      await page.getByRole("button", { name: /^Cobrar: Produtor A/ }).first().click();
      await page.getByRole("dialog").getByRole("button", { name: "Usar a lousa" }).click();
      return sent;
    },
    save: async (page) => {
      await page.getByRole("dialog").getByRole("button", { name: "Conferir" }).click();
      await page.getByRole("dialog").getByRole("button", { name: "Cobrar", exact: true }).click();
    },
  },
  {
    title: "the price of the sobra of a safra",
    label: "Preço da sobra",
    filled: "120,00",
    sentPrice: (body) =>
      (body as { products: { surplus_price_per_sack: number }[] }).products[0]?.surplus_price_per_sack,
    start: async (page) => {
      const sent: Sent = { body: null };
      const harvest = aHarvest({ id: POSITION_HARVEST_ID, name: "Soja 2025/26" });
      await open(page, `/comercial/fechamentos-de-safra/novo?safra=${POSITION_HARVEST_ID}`, SHORT, {
        "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
        "GET /harvest-closings/preview": () => ({ status: 200, body: { data: aPreview() } }),
        "GET /harvest-closings": () => ({ status: 200, body: pageOf([]) }),
        "GET /harvest-closings/*": () => ({ status: 200, body: { data: aClosing() } }),
        "POST /harvest-closings": (request) => {
          sent.body = request.postDataJSON();
          return { status: 500, body: {} };
        },
      });
      return sent;
    },
    save: async (page) => {
      await page.getByRole("button", { name: "Fechar safra" }).click();
      await page.getByRole("alertdialog").getByRole("button", { name: "Fechar safra" }).click();
    },
  },
  ...(["Quantidade", "Adicional sobre a lousa"] as const).map(
    (label): PriceCase => ({
      title: `"${label}" of a contract`,
      label,
      filled: label === "Quantidade" ? "500,00" : "2,50",
      typed: "75,5",
      shown: label === "Quantidade" ? "75,5" : "7,55",
      sentValue: label === "Quantidade" ? 4_530_000 : 755,
      sentPrice: (body) =>
        label === "Quantidade" ? (body as { quantity: number }).quantity : (body as { premium: number }).premium,
      start: (page) => openContractEdit(page, label === "Quantidade" ? "purchase" : "to_be_fixed"),
      save: (page) => page.getByRole("button", { name: "Salvar" }).click(),
    }),
  ),
  ...(["Taxa de secagem e limpeza", "Acréscimo na compra para retirada"] as const).map(
    (label): PriceCase => ({
      title: `"${label}" of the settings`,
      label,
      filled: label === "Taxa de secagem e limpeza" ? "0,80" : "10,00",
      sentPrice: (body) => Object.values(body as Record<string, number>)[0],
      start: async (page) => {
        const sent: Sent = { body: null };
        await open(page, "/financeiro/configuracoes", SHORT, {
          "GET /finance/settings": () => ({ status: 200, body: { data: DEFAULT_FEE } }),
          "PATCH /finance/settings": (request) => {
            sent.body = request.postDataJSON();
            return { status: 500, body: {} };
          },
        });
        return sent;
      },
      save: (page) =>
        page
          .locator("form")
          .filter({ has: page.getByRole("textbox", { name: /^Acréscimo na compra para retirada/ }) })
          .getByRole("button", { name: "Salvar" })
          .click(),
    }),
  ),
  ...(["Quantidade", "Preço por saca"] as const).map(
    (label): PriceCase => ({
      title: `"${label}" of a contract between sócios`,
      label,
      filled: label === "Quantidade" ? "500,00" : "60,00",
      typed: "75,50",
      shown: "75,50",
      sentValue: label === "Quantidade" ? 75.5 * SACK : 7_550,
      sentPrice: (body) => (body as Record<string, unknown>)[label === "Quantidade" ? "quantity" : "price_per_sack"],
      start: async (page) => {
        const sent: Sent = { body: null };
        const contract = aPartnerContract({ quantity: 500 * SACK, price_per_sack: 6_000 });
        await open(page, `/comercial/contratos-de-socios/${PARTNER_CONTRACT_ID}/editar`, SHORT, {
          "GET /partner-contracts/*": () => ({ status: 200, body: { data: contract } }),
          "GET /partner-contracts/seller-balance": () => ({ status: 200, body: { data: null } }),
          "PATCH /partner-contracts/*": (request) => {
            sent.body = request.postDataJSON();
            return { status: 500, body: {} };
          },
        });
        return sent;
      },
      save: (page) => page.getByRole("button", { name: "Salvar" }).click(),
    }),
  ),
];

async function openTicketCorrection(page: Page, discount: Parameters<typeof aTicketDiscount>[0]): Promise<Sent> {
  const sent: Sent = { body: null };
  const ticket = aTicket({
    id: "f4",
    scale_code: "247",
    stock_status: "reverted",
    stock_movement_id: null,
    discounts: [aTicketDiscount(discount)],
  });
  await openAs(page, "/balanca/tickets/f4/corrigir", weighing({
    "GET /tickets/*": () => ({ status: 200, body: { data: ticket } }),
    "PATCH /tickets/*": (request) => {
      sent.body = request.postDataJSON();
      return { status: 200, body: { data: ticket } };
    },
    "POST /tickets/*/repost": () => ({ status: 200, body: { data: ticket } }),
  }));
  return sent;
}

for (const { name, hasTouch, press } of POINTERS) {
  test.describe(`A filled amount, after a ${name}`, () => {
    test.use({ hasTouch });

    test("the zeros of juros and desconto are replaced by what is typed", async ({ page }) => {
      const sent = await openSettlement(page);
      const dialog = page.getByRole("dialog");
      await dialog.getByRole("button", { name: /Juros, multa ou desconto/ }).click();
      const interest = dialog.getByRole("textbox", { name: "Juros e multa" });
      const discount = dialog.getByRole("textbox", { name: "Desconto" });

      await press(interest);
      await page.keyboard.type("20,00");
      await expect(interest).toHaveValue("20,00");
      await press(discount);
      await press(discount);
      await page.keyboard.type("5,00");
      await expect(discount).toHaveValue("5,00");
      await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();

      await expect(page.getByText("Baixa registrada.")).toBeVisible();
      expect(sent.body).toMatchObject({ amount: 1_098_000, interest: 2_000, discount: 500 });
    });

    test("the value of a lançamento is replaced by what is typed", async ({ page }) => {
      const sent = await openTransactionEdit(page);
      const value = page.getByRole("textbox", { name: "Valor", exact: true });
      await expect(value).toHaveValue("850,00");
      await press(value);
      await page.keyboard.type("580,00");
      await expect(value).toHaveValue("580,00");
      await value.press("Enter");
      await expect(page.getByText("Lançamento corrigido.")).toBeVisible();
      expect(sent.body).toEqual({ version: 0, amount: 58_000 });
    });

    test("the value, juros and desconto of a saved baixa are replaced by what is typed", async ({ page }) => {
      const sent = await openSettlementEdit(page);
      const dialog = page.getByRole("dialog");
      for (const [label, filled, typed] of [
        ["Valor pago", "1.000,00", "1.200,00"],
        ["Juros e multa", "50,00", "20,00"],
        ["Desconto", "7,00", "0"],
      ] as const) {
        const field = dialog.getByRole("textbox", { name: label });
        await expect(field).toHaveValue(filled);
        await press(field);
        await page.keyboard.type(typed);
        await expect(field).toHaveValue(typed === "0" ? "0,00" : typed);
      }
      await page.keyboard.press("Enter");
      await expect(page.getByText("Baixa corrigida.")).toBeVisible();
      expect(sent.body).toMatchObject({ amount: 120_000, interest: 2_000, discount: 0 });
    });

    test("the value of a baixa is replaced by a partial one", async ({ page }) => {
      const sent = await openSettlement(page);
      const dialog = page.getByRole("dialog");
      const value = dialog.getByRole("textbox", { name: "Valor pago" });
      await expect(value).toHaveValue("10.980,00");
      await press(value);
      await page.keyboard.type("500,00");
      await expect(value).toHaveValue("500,00");
      await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();
      await expect(page.getByText("Baixa registrada.")).toBeVisible();
      expect(sent.body).toMatchObject({ amount: 50_000, interest: 0, discount: 0 });
    });

    test("the fee of a charge to approve is replaced by what is typed", async ({ page }) => {
      const sent = await openCharge(page);
      const dialog = page.getByRole("dialog");
      const fee = dialog.getByRole("textbox", { name: "Taxa por saca" });
      await expect(fee).toHaveValue("3,00");
      await press(fee);
      await page.keyboard.type("2,50");
      await expect(fee).toHaveValue("2,50");
      await dialog.getByRole("button", { name: "Aprovar cobrança" }).click();
      await expect(dialog).toBeHidden();
      expect(sent.body).toMatchObject({ fee_per_sack: 250 });
    });

    for (const kind of ["purchase", "sale"] as const) {
      test(`the price of a ${kind} contract is replaced by what is typed`, async ({ page }) => {
        const sent = await openContractEdit(page, kind);
        const price = page.getByRole("textbox", { name: "Preço por saca" });
        await expect(price).toHaveValue("60,00");
        await press(price);
        await page.keyboard.type("75,50");
        await expect(price).toHaveValue("75,50");
        await page.getByRole("button", { name: "Salvar" }).click();
        await expect.poll(() => sent.body).toEqual({ price_per_sack: 7_550 });
      });
    }

    for (const { title, label, filled, typed = "7,55", shown = "7,55", sentValue = 755, ...price } of PRICES) {
      test(`${title} is replaced by what is typed`, async ({ page }) => {
        const sent = await price.start(page);
        const field = page.getByRole("textbox", { name: new RegExp(`^${label.replace(/[()]/g, "\\$&")}`) }).first();
        await expect(field).toHaveValue(filled);
        await press(field);
        await page.keyboard.type(typed);
        await expect(field).toHaveValue(shown);
        await price.save(page);
        await expect.poll(() => price.sentPrice(sent.body ?? { products: [] })).toBe(sentValue);
      });
    }

    for (const [label, key] of [
      ["Medido", "measured_value"],
      ["Percentual", "discount_percentage"],
    ] as const) {
      for (const stored of ["0", "14.5"]) {
        test(`"${label}" ${stored} of a ticket's discount is replaced by what is typed`, async ({ page }) => {
          const sent = await openTicketCorrection(page, { measured_value: "18", discount_percentage: "3", [key]: stored });
          const field = page.getByRole("textbox", { name: label });
          await expect(field).toHaveValue(stored.replace(".", ","));
          await press(field);
          await page.keyboard.type("2,5");
          await expect(field).toHaveValue("2,5");
          await page.getByRole("textbox", { name: "Motivo da correção" }).fill("Conferência do desconto");
          await page.getByRole("button", { name: /^Salvar (correção|e relançar)$/ }).first().click();
          await expect
            .poll(() => (sent.body as { discounts?: Record<string, unknown>[] } | null)?.discounts?.[0]?.[key])
            .toBe("2.5");
        });
      }
    }

    test("a second press places the caret, so part of the value can be changed", async ({ page }) => {
      await openTransactionEdit(page);
      const value = page.getByRole("textbox", { name: "Valor", exact: true });
      await press(value);
      await press(value);
      await page.keyboard.press("End");
      await page.keyboard.press("Backspace");
      await expect(value).toHaveValue("85,00");
    });
  });
}

test.describe("A filled amount in focus when the screen opens", () => {
  test("is replaced in a lançamento", async ({ page }) => {
    const sent = await openTransactionEdit(page);
    const value = page.getByRole("textbox", { name: "Valor", exact: true });
    await expect(value).toBeFocused();
    await page.keyboard.type("580,00");
    await value.press("Enter");
    await expect(page.getByText("Lançamento corrigido.")).toBeVisible();
    expect(sent.body).toEqual({ version: 0, amount: 58_000 });
  });

  test("is replaced in a saved baixa", async ({ page }) => {
    const sent = await openSettlementEdit(page);
    const value = page.getByRole("dialog").getByRole("textbox", { name: "Valor pago" });
    await expect(value).toBeFocused();
    await page.keyboard.type("900,00");
    await value.press("Enter");
    await expect(page.getByText("Baixa corrigida.")).toBeVisible();
    expect(sent.body).toMatchObject({ amount: 90_000 });
    expect(sent.body).not.toHaveProperty("interest");
  });

  test("is replaced in a baixa", async ({ page }) => {
    const sent = await openSettlement(page);
    const value = page.getByRole("dialog").getByRole("textbox", { name: "Valor pago" });
    await expect(value).toBeFocused();
    await page.keyboard.type("500,00");
    await value.press("Enter");
    await expect(page.getByText("Baixa registrada.")).toBeVisible();
    expect(sent.body).toMatchObject({ amount: 50_000 });
  });
});

test.describe("A saved amount of a contract, after Atualizar", () => {
  for (const [kind, label, filled, typed, sentValue] of [
    ["purchase", "Preço por saca", "60,00", "75,50", { price_per_sack: 7_550 }],
    ["purchase", "Quantidade", "500,00", "750,5", { quantity: 45_030_000 }],
    ["to_be_fixed", "Adicional sobre a lousa", "2,50", "7,55", { premium: 755 }],
  ] as const) {
    test(`"${label}" is replaced by what is typed`, async ({ page }) => {
      const sent = await openContractEdit(page, kind, { refuseFirst: true });
      const field = page.getByRole("textbox", { name: new RegExp(`^${label}`) });
      await field.click();
      await page.keyboard.type("600");
      await page.getByRole("button", { name: "Salvar" }).click();
      await page.getByRole("button", { name: "Atualizar" }).click();
      await expect(field).toHaveValue(filled);
      await field.click();
      await page.keyboard.type(typed);
      await expect(field).toHaveValue(typed);
      await page.getByRole("button", { name: "Salvar" }).click();
      await expect.poll(() => sent.body).toEqual(sentValue);
    });
  }
});

const SAVES = [
  { how: "the button", save: (field: Locator, button: Locator) => button.click() },
  { how: "Enter", save: (field: Locator) => field.press("Enter") },
];

test.describe("An amount filled again after a save", () => {
  for (const { how, save } of SAVES) {
    test(`is replaced in a saved baixa, refused with ${how}`, async ({ page }) => {
      const sent: Sent = { body: null };
      let refused = false;
      const reread = { ...settled, amount: 4_700_000, version: 1 };
      const after = { ...partial, settled_amount: 4_700_000, open_amount: 300_000, settlements: [reread] };
      await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, SHORT, {
        "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
        "GET /titles/*": () => ({ status: 200, body: { data: refused ? after : partial } }),
        "PATCH /settlements/*": (request) => {
          if (!refused) {
            refused = true;
            return { status: 409, body: errorBody("conflict", "A baixa mudou ao mesmo tempo. Atualize e tente de novo.") };
          }
          sent.body = request.postDataJSON();
          return { status: 200, body: { data: reread } };
        },
      });
      await page.getByRole("button", { name: "Editar a baixa de 25/09/2026" }).click();
      const dialog = page.getByRole("dialog");
      const value = dialog.getByRole("textbox", { name: "Valor pago" });
      await value.click();
      await page.keyboard.type("900,00");
      await save(value, dialog.getByRole("button", { name: /^Salvar/ }));
      await dialog.getByRole("button", { name: "Atualizar" }).click();
      await expect(value).toHaveValue("47.000,00");
      await value.click();
      await page.keyboard.type("20,00");
      await expect(value).toHaveValue("20,00");
      await dialog.getByRole("button", { name: /^Salvar/ }).click();
      await expect.poll(() => sent.body).toMatchObject({ amount: 2_000 });
    });

    test(`is replaced in a lançamento, refused with ${how}`, async ({ page }) => {
      const sent: Sent = { body: null };
      let refused = false;
      const reread = { ...transaction, amount: 4_700_000, version: 1 };
      await open(page, `/financeiro/lancamentos/${TRANSACTION_ID}/editar`, SHORT, {
        "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
        "GET /accounts/*": () => ({ status: 200, body: { data: anAccount() } }),
        "GET /categories": () => ({ status: 200, body: pageOf([aCategory({ name: "Energia" })]) }),
        "GET /categories/*": () => ({ status: 200, body: { data: aCategory({ name: "Energia" }) } }),
        "GET /transactions": () => ({ status: 200, body: pageOf([refused ? reread : transaction], 20) }),
        "GET /transactions/*": () => ({ status: 200, body: { data: refused ? reread : transaction } }),
        "PATCH /transactions/*": (request) => {
          if (!refused) {
            refused = true;
            return { status: 409, body: errorBody("conflict", "O lançamento mudou ao mesmo tempo. Atualize e tente de novo.") };
          }
          sent.body = request.postDataJSON();
          return { status: 200, body: { data: { ...reread, version: 2 } } };
        },
      });
      const value = page.getByRole("textbox", { name: "Valor", exact: true });
      await value.click();
      await page.keyboard.type("900,00");
      await save(value, page.getByRole("button", { name: "Salvar" }));
      await page.getByRole("button", { name: "Atualizar" }).click();
      await expect(value).toHaveValue("47.000,00");
      await value.click();
      await page.keyboard.type("20,00");
      await expect(value).toHaveValue("20,00");
      await page.getByRole("button", { name: "Salvar" }).click();
      await expect.poll(() => sent.body).toMatchObject({ amount: 2_000 });
    });

    test(`is replaced in a contract, refused with ${how}`, async ({ page }) => {
      const sent = await openContractEdit(page, "purchase", { refuseFirst: true });
      const price = page.getByRole("textbox", { name: "Preço por saca" });
      await price.click();
      await page.keyboard.type("90,00");
      await save(price, page.getByRole("button", { name: "Salvar" }));
      await page.getByRole("button", { name: "Atualizar" }).click();
      await expect(price).toHaveValue("60,00");
      await price.click();
      await page.keyboard.type("75,50");
      await expect(price).toHaveValue("75,50");
      await page.getByRole("button", { name: "Salvar" }).click();
      await expect.poll(() => sent.body).toEqual({ price_per_sack: 7_550 });
    });

    test(`is replaced in the settings' fee saved twice with ${how}`, async ({ page }) => {
      const bodies: Record<string, unknown>[] = [];
      let fee = 80;
      await open(page, "/financeiro/configuracoes", SHORT, {
        "GET /finance/settings": () => ({ status: 200, body: { data: someSettings({ drying_cleaning_fee_per_sack: fee }) } }),
        "PATCH /finance/settings": (request) => {
          const body = request.postDataJSON() as { drying_cleaning_fee_per_sack: number };
          bodies.push(body);
          fee = body.drying_cleaning_fee_per_sack;
          return { status: 200, body: { data: someSettings({ drying_cleaning_fee_per_sack: fee }) } };
        },
      });
      const field = page.getByRole("textbox", { name: /^Taxa de secagem e limpeza/ });
      const button = page.locator("form").filter({ has: field }).getByRole("button", { name: "Salvar" });
      await expect(field).toHaveValue("0,80");
      await field.click();
      await page.keyboard.type("200");
      await save(field, button);
      await expect.poll(() => bodies.length).toBe(1);
      await expect(button).toBeEnabled();
      await expect(field).toHaveValue("2,00");
      await field.click();
      await page.keyboard.type("300");
      await expect(field).toHaveValue("3,00");
      await save(field, button);
      await expect.poll(() => bodies.length).toBe(2);
      expect(Object.values(bodies[1])).toContain(300);
    });
  }
});

test.describe("A filled amount left as it is", () => {
  test("keeps the value of a lançamento and sends only what changed", async ({ page }) => {
    const sent = await openTransactionEdit(page);
    await page.getByRole("textbox", { name: "Valor", exact: true }).click();
    await page.getByRole("textbox", { name: "Descrição" }).fill("Energia de outubro");
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Lançamento corrigido.")).toBeVisible();
    expect(sent.body).toEqual({ version: 0, description: "Energia de outubro" });
  });

  test("pays the whole parcela", async ({ page }) => {
    const sent = await openSettlement(page);
    const dialog = page.getByRole("dialog");
    await dialog.getByRole("textbox", { name: "Valor pago" }).click();
    await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();
    await expect(page.getByText("Baixa registrada.")).toBeVisible();
    expect(sent.body).toMatchObject({ amount: 1_098_000, interest: 0, discount: 0 });
  });

  test("keeps the price of a contract", async ({ page }) => {
    const sent = await openContractEdit(page, "purchase");
    await page.getByRole("textbox", { name: "Preço por saca" }).click();
    await page.getByRole("textbox", { name: /Observações/ }).fill("Entrega em duas partes");
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect.poll(() => sent.body).toEqual({ notes: "Entrega em duas partes" });
  });

  test("keeps the fee of a charge to approve", async ({ page }) => {
    const sent = await openCharge(page);
    const dialog = page.getByRole("dialog");
    await dialog.getByRole("textbox", { name: "Taxa por saca" }).click();
    await dialog.getByRole("button", { name: "Aprovar cobrança" }).click();
    await expect(dialog).toBeHidden();
    expect(sent.body).not.toBeNull();
    expect(sent.body).not.toHaveProperty("fee_per_sack");
  });
});
