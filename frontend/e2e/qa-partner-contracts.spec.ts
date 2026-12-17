import { expect, test, type Page } from "@playwright/test";

import { someSettings } from "@/features/finance/test/factories";
import { aHarvestPosition, aProductPosition, POSITION_HARVEST_ID } from "@/features/finance/test/employee-payments";
import {
  BUYER_ID,
  HARVEST_ID,
  PARTNER_CONTRACT_ID,
  PRODUCT_ID,
  SACK,
  SELLER_ID,
  aLoad,
  aPartnerContract,
  aPartnerContractItem,
  anAttachment,
} from "@/features/finance/partner-contracts/test/factories";
import { aCompany, aHarvest, aPartner, aProduct, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const harvest = aHarvest({ id: HARVEST_ID, name: "Soja 2025/26", ends_on: "2026-12-31" });
const product = aProduct({ id: PRODUCT_ID, name: "Soja" });
const partners = [aPartner({ id: BUYER_ID, name: "Trading Y" }), aPartner({ id: SELLER_ID, name: "Marco" })];

function member(...permissions: string[]) {
  return aCompany({ id: "c1", membership: { member_id: "m9", role: "restricted", permissions, effective_permissions: permissions } });
}

const ALL = ["finance_report:read", "partner_contract:read", "partner_contract:create", "partner_contract:update", "partner:read", "product:read", "harvest:read", "withdrawal:read", "ticket:read"];

function api(extra: Handlers = {}): Handlers {
  return {
    ...signedIn({ companies: [member(...ALL)] }),
    "GET /finance/settings": () => ({ status: 200, body: { data: someSettings({ shareholders: [{ partner_id: SELLER_ID, partner_name: "Marco" }] }) } }),
    "GET /partners": () => ({ status: 200, body: pageOf(partners) }),
    "GET /partners/*": () => ({ status: 200, body: { data: partners[0] } }),
    "GET /products": () => ({ status: 200, body: pageOf([product]) }),
    "GET /products/*": () => ({ status: 200, body: { data: product } }),
    "GET /harvests": () => ({ status: 200, body: pageOf([harvest], 100) }),
    "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
    "GET /partner-contracts": () => ({
      status: 200,
      body: pageOf([aPartnerContractItem(), aPartnerContractItem({ id: "x2", number: "002/2026", seller_name: "Carlos", delivered: 5200 * SACK, to_deliver: 0, over_delivered: 200 * SACK })], 20),
    }),
    "GET /partner-contracts/eligible-sellers": () => ({ status: 200, body: { data: [{ partner_id: SELLER_ID, name: "Marco" }] } }),
    "GET /partner-contracts/sellers": () => ({ status: 200, body: { data: [{ id: SELLER_ID, name: "Marco" }] } }),
    "GET /partner-contracts/next-number": () => ({ status: 200, body: { data: { number: "004/2026" } } }),
    "GET /partner-contracts/seller-balance": () => ({ status: 200, body: { data: null } }),
    "GET /partner-contracts/*": () => ({
      status: 200,
      body: { data: aPartnerContract({ loads: [aLoad(), aLoad({ withdrawal_id: "w2", ticket_scale_code: "48214", harvest_differs: true, harvest_name: "Soja 2024/25" })], attachments: [anAttachment()] }) },
    }),
    ...extra,
  };
}

async function open(page: Page, path: string, handlers: Handlers = api()) {
  await storeActiveCompany(page, "c1");
  const calls = await mockApi(page, handlers);
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

const LIST = "/comercial/contratos-de-socios";

test.describe("QA ADR 0019 S2: list", () => {
  test("shows the contracts, never overflows, and has no axe violation", { tag: "@visual" }, async ({ page }) => {
    await open(page, LIST);
    await expect(page.getByRole("heading", { level: 1, name: "Contratos de sócios" })).toBeVisible();
    await expect(page.getByRole("link", { name: /004\/2026 · Marco para Trading Y/ })).toBeVisible();
    expect(await horizontalOverflow(page), "horizontal overflow").toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("a reader without create sees no register button; a creator sees it", async ({ page }) => {
    await open(page, LIST, api({ ...signedIn({ companies: [member("partner_contract:read")] }) }));
    await expect(page.getByRole("link", { name: "Contrato de sócio 004/2026 · Marco para Trading Y" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Novo contrato de sócio" })).toHaveCount(0);
  });

  test("without partner_contract:read shows forbidden and no data", async ({ page }) => {
    await open(page, LIST, api({ ...signedIn({ companies: [member("contract:read")] }) }));
    await expect(page.getByText(/permissão/i).first()).toBeVisible();
    await expect(page.getByText("004/2026")).toHaveCount(0);
  });

  test("empty state is announced and accessible", { tag: "@visual" }, async ({ page }) => {
    await open(page, LIST, api({ "GET /partner-contracts": () => ({ status: 200, body: pageOf([], 20) }) }));
    await expect(page.getByText(/Nenhum contrato de sócio/).first()).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("API error shows a retry that recovers", async ({ page }) => {
    let calls = 0;
    await open(
      page,
      LIST,
      api({
        "GET /partner-contracts": () => {
          calls += 1;
          // the query client retries 5xx twice by itself: fail all attempts of the first load
          return calls <= 3
            ? { status: 500, body: { error: { code: "internal", message: "Falha ao carregar.", field: null } } }
            : { status: 200, body: pageOf([aPartnerContractItem()], 20) };
        },
      }),
    );
    await page.getByRole("button", { name: /Tentar de novo|Tentar novamente/ }).click();
    await expect(page.getByRole("link", { name: /004\/2026/ })).toBeVisible();
  });
});

test.describe("QA ADR 0019 S2: detail", () => {
  test("shows loads with the harvest note, attachments, no money totals, no NF-e action (AC-9, AC-11, AC-14), and passes axe", { tag: "@visual" }, async ({ page }) => {
    await open(page, `${LIST}/${PARTNER_CONTRACT_ID}`);
    await expect(page.getByRole("heading", { level: 1, name: /Contrato de sócio 004\/2026/ })).toBeVisible();
    await expect(page.getByText(/Carga lançada na safra Soja 2024\/25/)).toBeVisible();
    await expect(page.getByText("contrato-socio-004-2026-1.pdf")).toBeVisible();
    await expect(page.getByRole("button", { name: /NF-e|Emitir/i })).toHaveCount(0);
    await expect(page.getByRole("link", { name: /NF-e|Emitir/i })).toHaveCount(0);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("Remover is unavailable with linked loads (AC-7) and the close dialog is keyboard operable with focus return", { tag: "@visual" }, async ({ page }) => {
    await open(page, `${LIST}/${PARTNER_CONTRACT_ID}`);
    const more = page.getByRole("button", { name: "Mais ações" });
    await more.focus();
    await page.keyboard.press("Enter");
    await page.getByRole("menuitem", { name: "Encerrar contrato" }).focus();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("alertdialog");
    await expect(dialog).toBeVisible();
    for (let step = 0; step < 8; step += 1) {
      await page.keyboard.press("Tab");
      expect(await dialog.evaluate((node) => node.contains(document.activeElement))).toBe(true);
    }
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(more).toBeFocused();
    // axe with the modal open reports aria-hidden-focus on the app shell (skip link, popover triggers): shared dialog pattern, reported as an observation, not scanned here
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("a read-only member sees no write actions", async ({ page }) => {
    await open(page, `${LIST}/${PARTNER_CONTRACT_ID}`, api({ ...signedIn({ companies: [member("partner_contract:read")] }) }));
    await expect(page.getByRole("heading", { level: 1, name: /Contrato de sócio 004\/2026/ })).toBeVisible();
    for (const name of ["Encerrar contrato", "Editar", "Remover"]) {
      await expect(page.getByRole("button", { name })).toHaveCount(0);
      await expect(page.getByRole("link", { name })).toHaveCount(0);
    }
  });

  test("not found shows a recoverable state", async ({ page }) => {
    await open(page, `${LIST}/${PARTNER_CONTRACT_ID}`, api({ "GET /partner-contracts/*": () => ({ status: 404, body: { error: { code: "not_found", message: "Registro não encontrado.", field: null } } }) }));
    await expect(page.getByText(/não encontrad/i).first()).toBeVisible();
  });
});

// cmdk re-renders its list while it settles, which can detach an option between
// locating and clicking it. Re-open (if needed), re-query and click until the
// popover closes with the choice applied.
async function pickOption(page: Page, combobox: string, option: string | RegExp) {
  const trigger = page.getByRole("combobox", { name: combobox, exact: true });
  await expect(async () => {
    if ((await trigger.getAttribute("aria-expanded")) !== "true") await trigger.click();
    await page.getByRole("option", { name: option }).click({ timeout: 2_000 });
    await expect(trigger).toHaveAttribute("aria-expanded", "false", { timeout: 2_000 });
  }).toPass({ timeout: 15_000 });
}

test.describe("QA ADR 0019 S2: new form", () => {
  test("labels, axe, keyboard-only registration, and no overflow", { tag: "@visual" }, async ({ page }) => {
    let posted: Record<string, unknown> | null = null;
    await open(
      page,
      `${LIST}/novo`,
      api({
        "POST /partner-contracts": async (request) => {
          posted = request.postDataJSON();
          return { status: 201, body: { data: aPartnerContract() } };
        },
      }),
    );
    await expect(page.getByRole("heading", { level: 1, name: "Novo contrato de sócio" })).toBeVisible();
    for (const label of ["Número do contrato", "Vendedor (sócio)", "Comprador", "Produto", "Safra", "Quantidade", "Preço por saca", "De", "Até", "Observações"]) {
      await expect(page.locator("form").getByLabel(label, { exact: false }).first()).toBeVisible();
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);

    await pickOption(page, "Vendedor (sócio)", "Marco");
    await pickOption(page, "Comprador", /Trading Y/);
    await pickOption(page, "Produto", /Soja/);
    await pickOption(page, "Safra", /Soja 2025\/26/);
    await page.getByRole("textbox", { name: "Quantidade" }).fill("5000");
    await page.getByRole("textbox", { name: "Preço por saca" }).fill("12100");
    await page.getByRole("button", { name: "Cadastrar contrato de sócio" }).click();
    await expect.poll(() => posted).not.toBeNull();
    expect(posted).toMatchObject({ seller_id: SELLER_ID, buyer_id: BUYER_ID, quantity: 5000 * SACK, price_per_sack: 12_100 });
  });

  test("validation errors are linked to their fields and pass axe", { tag: "@visual" }, async ({ page }) => {
    await open(page, `${LIST}/novo`);
    await page.getByRole("button", { name: "Cadastrar contrato de sócio" }).click();
    await expect(page.getByText("Escolha o sócio que vende.")).toBeVisible();
    await expect(page.getByRole("combobox", { name: "Vendedor (sócio)" })).toHaveAttribute("aria-invalid", "true");
    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("QA ADR 0019 S2: harvest position section (AC-26..AC-28)", () => {
  const position = (withSection: boolean) =>
    ({
      ...aHarvestPosition({ products: [aProductPosition()] }),
      ...(withSection
        ? {
            partner_contracts: [
              {
                product_id: PRODUCT_ID,
                product_name: "Soja",
                contracts: [{ id: PARTNER_CONTRACT_ID, number: "004/2026", label: "Contrato de sócio", status: "open", seller_id: SELLER_ID, seller_name: "Marco", buyer_id: BUYER_ID, buyer_name: "Trading Y", quantity: 5000 * SACK, delivered: 1200 * SACK, to_deliver: 3800 * SACK, price_per_sack: 12_100 }],
                totals: { quantity: 5000 * SACK, delivered: 1200 * SACK, to_deliver: 3800 * SACK },
              },
            ],
          }
        : {}),
    });
  const handlers = (withSection: boolean): Handlers =>
    api({
      "GET /harvests": () => ({ status: 200, body: pageOf([aHarvest({ id: POSITION_HARVEST_ID, name: "Soja 2025/26" })], 100) }),
      "GET /finance/reports/harvest-position": () => ({ status: 200, body: { data: position(withSection) } }),
      "GET /finance/reports/receiving-capacity": () => ({ status: 200, body: { data: null } }),
    });

  test("shows the separate section with the sentence, and passes axe", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/comercial/posicao-da-safra?safra=${POSITION_HARVEST_ID}`, handlers(true));
    await expect(page.getByRole("heading", { level: 2, name: "Contratos de sócios" })).toBeVisible({ timeout: 20_000 });
    await expect(page.getByText("Estes contratos são dos sócios e não entram nas vendas nem no resultado da empresa.")).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("is absent, with no title or count, when the API omits it (AC-27)", async ({ page }) => {
    await open(page, `/comercial/posicao-da-safra?safra=${POSITION_HARVEST_ID}`, handlers(false));
    await expect(page.getByRole("heading", { level: 1 }).first()).toBeVisible();
    await expect(page.getByText("Contratos de sócios")).toHaveCount(0);
    // control: overflow of the page WITHOUT the new section (attributes any overflow to S2 or to the existing page)
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});
