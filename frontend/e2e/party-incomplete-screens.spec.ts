import { expect, test, type Page } from "@playwright/test";

import { aCompany, aTicketFreight, errorBody, pageOf } from "@/test/factories";

import {
  SHORT,
  id,
  memberWith,
  open as openCommerce,
} from "./finance-commerce-world";
import { waitForAnimations, wcagViolations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { tabTo } from "./support/keyboard";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";
import { applyFilters, isPhone, openFilters } from "./support/phone-filters";
import {
  completo,
  maria,
  partnersWorld,
  semDocumento,
  semFone,
} from "./party-incomplete-world";

const reader = aCompany({
  id: "c-reader",
  name: "Cerealista Leitura",
  membership: { member_id: "m-r", role: "restricted", permissions: ["partner:read"], effective_permissions: ["partner:read"] },
});

async function openWorld(page: Page, path: string, world = partnersWorld(), company = owner) {
  await storeActiveCompany(page, company.id);
  const base = company.id === owner.id ? world.handlers : { ...world.handlers, ...signedIn({ companies: [company] }) };
  const calls = await mockApi(page, base);
  await page.goto(path);
  await waitForHydration(page);
  return { world, calls };
}

test.describe("Partner list, incomplete (AC-15, AC-18)", () => {
  test("badges the incomplete rows, dash for the document, accessible and without overflow", { tag: "@visual" }, async ({ page }) => {
    await openWorld(page, "/parceiros");
    const row = (name: string) => page.getByRole("link", { name }).locator("xpath=ancestor::*[self::tr or self::li][1]");
    await expect(row("Maria Sem Documento").getByText("Cadastro incompleto")).toBeVisible();
    await expect(row("Pedro Sem Telefone").getByText("Cadastro incompleto")).toBeVisible();
    await expect(row("Completo Ltda").getByText("Cadastro incompleto")).toHaveCount(0);
    if (!isPhone(page)) await expect(row("Maria Sem Documento").getByText("Sem CPF/CNPJ")).toBeAttached();
    await expect(page.locator("body")).not.toContainText(/undefined|null/);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("'Só incompletos' writes incompletos=sim, sends incomplete=true, lists only incomplete and clears", { tag: "@visual" }, async ({ page }) => {
    const { world } = await openWorld(page, "/parceiros");
    const sheetButton = page.getByRole("button", { name: /^Filtros/ });
    const inSheet = (await sheetButton.count()) > 0;
    const scope = inSheet ? await openFilters(page) : page;
    await scope.getByRole("switch", { name: "Só incompletos" }).click();
    if (inSheet) await applyFilters(page);
    await expect(page).toHaveURL(/incompletos=sim/);
    await expect(page.getByRole("link", { name: "Completo Ltda" })).toHaveCount(0);
    await expect(page.getByRole("link", { name: "Maria Sem Documento" })).toBeVisible();
    await expect(page.getByText("Mostrando só os parceiros sem CPF/CNPJ ou sem telefone.")).toBeVisible();
    expect(world.searches.some((query) => query.get("incomplete") === "true")).toBe(true);
    expect(world.searches[0]?.has("incomplete")).toBe(false);
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("button", { name: "Limpar filtros" }).first().click();
    await expect(page).not.toHaveURL(/incompletos/);
    await expect(page.getByRole("link", { name: "Completo Ltda" })).toBeVisible();
  });

  test("a URL with another incompletos value is read as off", async ({ page }) => {
    const { world } = await openWorld(page, "/parceiros?incompletos=nao");
    await expect(page.getByRole("link", { name: "Completo Ltda" })).toBeVisible();
    expect(world.searches.every((query) => !query.has("incomplete"))).toBe(true);
  });

  test("own empty state when everything is complete, with a way back", { tag: "@visual" }, async ({ page }) => {
    await openWorld(page, "/parceiros?incompletos=sim", partnersWorld([completo]));
    await expect(page.getByText("Nenhum cadastro incompleto")).toBeVisible();
    await expect(page.getByText("Todos os parceiros têm CPF/CNPJ e telefone.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Limpar filtros" }).first()).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the usual empty state when a search is combined", async ({ page }) => {
    await openWorld(page, "/parceiros?incompletos=sim&busca=zzz");
    await expect(page.getByText("Nada encontrado")).toBeVisible();
  });

  test("keyboard only: the switch is reached by Tab and toggled with Space, focus visible", async ({ page }) => {
    test.slow();
    test.skip(isPhone(page), "On a phone the switch lives in the Filtros sheet; covered by the click test.");
    await openWorld(page, "/parceiros");
    const toggle = page.getByRole("switch", { name: "Só incompletos" });
    await tabTo(page, toggle);
    await page.keyboard.press("Space");
    await expect(toggle).toBeChecked();
    await expect(page).toHaveURL(/incompletos=sim/);
    expect(await toggle.evaluate((element) => getComputedStyle(element).boxShadow !== "none" || getComputedStyle(element).outlineStyle !== "none")).toBe(true);
  });

  test("explicit 320 px: list with the badge and the filter chip without overflow", { tag: "@visual" }, async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 700 });
    await openWorld(page, "/parceiros?incompletos=sim");
    await expect(page.getByRole("link", { name: "Maria Sem Documento" })).toBeVisible();
    await expect(page.getByRole("switch", { name: "Só incompletos" })).toBeChecked();
    await expect(page.getByText("Só incompletos", { exact: true })).toHaveCount(1);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("Partner page banner (AC-16, AC-19)", () => {
  test("names what is missing and 'Completar cadastro' focuses the document", { tag: "@visual" }, async ({ page }) => {
    await openWorld(page, `/parceiros/${maria.id}`);
    await expect(page.getByText("Faltam: CPF/CNPJ, telefone")).toBeVisible();
    await expect(page.getByRole("heading", { level: 1, name: "Maria Sem Documento" })).toBeVisible();
    await expect(page.getByText("Cadastro incompleto").first()).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("button", { name: "Completar cadastro" }).click();
    await expect(page.getByRole("textbox", { name: /CPF ou CNPJ/ })).toBeFocused();
  });

  test("only the phone missing: banner names it and the button focuses 'Adicionar telefone'", async ({ page }) => {
    await openWorld(page, `/parceiros/${semFone.id}`);
    await expect(page.getByText("Faltam: telefone")).toBeVisible();
    await page.getByRole("button", { name: "Completar cadastro" }).click();
    await expect(page.getByRole("button", { name: "Adicionar telefone" }).first()).toBeFocused();
  });

  test("only the document missing", async ({ page }) => {
    await openWorld(page, `/parceiros/${semDocumento.id}`);
    await expect(page.getByText("Faltam: CPF/CNPJ", { exact: true })).toBeVisible();
    await expect(page.getByRole("radio", { name: "Pessoa jurídica" })).toBeChecked();
  });

  test("a complete partner has no banner", async ({ page }) => {
    await openWorld(page, `/parceiros/${completo.id}`);
    await expect(page.getByRole("heading", { level: 1, name: "Completo Ltda" })).toBeVisible();
    await expect(page.getByText(/^Faltam:/)).toHaveCount(0);
    await expect(page.getByText("Cadastro incompleto")).toHaveCount(0);
  });

  test("without partner:update the banner shows the missing fields but no button; read-only view", { tag: "@visual" }, async ({ page }) => {
    await openWorld(page, `/parceiros/${maria.id}`, partnersWorld(), reader);
    await expect(page.getByText("Faltam: CPF/CNPJ, telefone")).toBeVisible();
    await expect(page.getByRole("button", { name: "Completar cadastro" })).toHaveCount(0);
    await expect(page.getByText("Tipo de pessoa")).toBeVisible();
    await expect(page.locator("body")).not.toContainText(/undefined|null/);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("keyboard only: Tab reaches 'Completar cadastro', Enter moves focus to the first missing field", async ({ page }) => {
    test.slow();
    await openWorld(page, `/parceiros/${maria.id}`);
    const button = page.getByRole("button", { name: "Completar cadastro" });
    await tabTo(page, button);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("textbox", { name: /CPF ou CNPJ/ })).toBeFocused();
  });

  test("explicit 320 px: banner button reachable and nothing overflows", { tag: "@visual" }, async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 700 });
    await openWorld(page, `/parceiros/${maria.id}`);
    const button = page.getByRole("button", { name: "Completar cadastro" });
    await expect(button).toBeInViewport();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("Partner picker (AC-17)", () => {
  test("an incomplete partner shows the icon with the accessible text and can still be chosen", { tag: "@visual" }, async ({ page }) => {
    await openWorld(page, "/financeiro/contas-a-pagar/nova", partnersWorld([maria, completo]));
    await page.getByRole("combobox", { name: "Pagar a (opcional)" }).click();
    const option = page.getByRole("option", { name: /Maria Sem Documento/ });
    await expect(option).toContainText("sem CPF/CNPJ");
    await expect(option).toContainText("Cadastro incompleto");
    expect(await option.getByText("Cadastro incompleto").evaluate((element) => element.classList.contains("sr-only"))).toBe(true);
    await expect(page.getByRole("option", { name: /Completo Ltda/ })).not.toContainText("Cadastro incompleto");
    await waitForAnimations(page);
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
    await option.click();
    const trigger = page.getByRole("combobox", { name: "Pagar a (opcional)" });
    await expect(trigger).toContainText("Maria Sem Documento");
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});

function homeHandlers(incomplete: number | "error", extra: Record<string, never> = {}) {
  return {
    ...signedIn(),
    "GET /contracts": () => ({ status: 200, body: pageOf([], 1) }),
    "GET /finance/reports/contracts-totals": () => ({ status: 200, body: { company_kind: "grain_merchant", groups: [] } }),
    "GET /partners": () =>
      incomplete === "error"
        ? { status: 500, body: errorBody("internal", "Erro interno.") }
        : { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: incomplete } } },
    ...extra,
  };
}

test.describe("Home card (AC-26)", () => {
  async function home(page: Page, count: number | "error", company = owner) {
    await storeActiveCompany(page, company.id);
    const handlers = company.id === owner.id ? homeHandlers(count) : { ...homeHandlers(count), ...signedIn({ companies: [company] }) };
    const calls = await mockApi(page, handlers);
    await page.goto("/");
    await expect(page.getByRole("heading", { level: 1, name: "Resumo" })).toBeVisible();
    await waitForHydration(page);
    return calls;
  }

  test("n > 0: sentence, heading level 3 and link to the filtered list", { tag: "@visual" }, async ({ page }) => {
    const calls = await home(page, 3);
    const card = page.getByRole("region", { name: "Cadastros incompletos" });
    await expect(card.getByRole("heading", { level: 3, name: "Cadastros incompletos" })).toBeVisible();
    await expect(card.getByText("3 parceiros com cadastro incompleto")).toBeVisible();
    await expect(card.getByRole("link", { name: "Ver parceiros" })).toHaveAttribute("href", "/parceiros?incompletos=sim");
    expect(calls.some((call) => call === "GET /partners")).toBe(true);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
    await card.getByRole("link", { name: "Ver parceiros" }).click();
    await expect(page).toHaveURL(/\/parceiros\?incompletos=sim$/);
  });

  test("singular for one", async ({ page }) => {
    await home(page, 1);
    await expect(page.getByText("1 parceiro com cadastro incompleto")).toBeVisible();
  });

  test("zero: no card and no gap", { tag: "@visual" }, async ({ page }) => {
    await home(page, 0);
    await expect(page.getByRole("heading", { level: 2, name: "Precisa de atenção" })).toBeVisible();
    await expect(page.getByText(/cadastro incompleto/)).toHaveCount(0);
    await expect(page.getByRole("region", { name: "Cadastros incompletos" })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("error: no card and no error line, the other cards stay", async ({ page }) => {
    await home(page, "error");
    await expect(page.getByRole("region", { name: "Cadastros incompletos" })).toHaveCount(0);
    await expect(page.getByRole("alert").filter({ hasText: /\S/ })).toHaveCount(0);
    await expect(page.getByRole("heading", { level: 2, name: "Precisa de atenção" })).toBeVisible();
  });

  test("hidden without partner:read, and no request for the count", async ({ page }) => {
    const member = aCompany({ id: "c-contracts", name: "Cerealista Contratos", membership: { member_id: "m-c", role: "restricted", permissions: ["contract:read"], effective_permissions: ["contract:read"] } });
    const calls = await home(page, 5, member);
    await expect(page.getByRole("region", { name: "Cadastros incompletos" })).toHaveCount(0);
    expect(calls.filter((call) => call === "GET /partners")).toHaveLength(0);
  });

  test("keyboard only: Tab reaches 'Ver parceiros' with a visible focus and Enter follows it", async ({ page }) => {
    test.slow();
    await home(page, 2);
    const link = page.getByRole("link", { name: "Ver parceiros" });
    await tabTo(page, link, 120);
    expect(await link.evaluate((element) => getComputedStyle(element).boxShadow !== "none" || getComputedStyle(element).outlineStyle !== "none")).toBe(true);
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/\/parceiros\?incompletos=sim$/);
  });

  test("explicit 320 px", async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 700 });
    await home(page, 2);
    await expect(page.getByRole("link", { name: "Ver parceiros" })).toBeInViewport();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});

test.describe("NF-e refusals (AC-19b, AC-20)", () => {
  const SALE = id(22);
  const RECIPIENT = "Não é possível emitir NF-e: o destinatário Ana está sem CPF/CNPJ.";
  const CARRIER = "Não é possível emitir NF-e: o transportador Transp. Alfa está sem CPF/CNPJ.";
  const FULL = ["sale:read", "invoice:read", "invoice:create", "partner:update", "freight:read"];

  async function refuse(page: Page, code: string, message: string, permissions: string[] | null, freights: unknown = pageOf([aTicketFreight({ carrier_id: "carrier-9", carrier_name: "Transp. Alfa" })])) {
    const calls: string[] = [];
    await openCommerce(
      page,
      `/comercial/vendas/${SALE}`,
      SHORT,
      {
        "POST /invoices/issue": () => ({ status: 422, body: errorBody(code, message) }),
        "GET /freights": () => {
          calls.push("GET /freights");
          return { status: 200, body: freights };
        },
      },
      permissions ? { company: memberWith(...permissions) } : {},
    );
    await page.getByRole("button", { name: "Emitir nota fiscal" }).click();
    const dialog = page.getByRole("dialog", { name: "Emitir nota fiscal" });
    await dialog.getByRole("button", { name: "Emitir nota" }).click();
    await expect(dialog.getByText(message)).toBeVisible();
    return { dialog, calls };
  }

  test("recipient_incomplete links the buyer's page with partner:update", { tag: "@visual" }, async ({ page }) => {
    const { dialog } = await refuse(page, "recipient_incomplete", RECIPIENT, null);
    const link = dialog.getByRole("link", { name: /^Completar o cadastro de / });
    await expect(link).toHaveAttribute("href", /^\/parceiros\/.+/);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("recipient_incomplete without partner:update shows the default line, no link", async ({ page }) => {
    const { dialog } = await refuse(page, "recipient_incomplete", RECIPIENT, ["sale:read", "invoice:read", "invoice:create"]);
    await expect(dialog.getByText("Peça a quem cadastra parceiros para completar o nome, o documento e o endereço do comprador.")).toBeVisible();
    await expect(dialog.getByRole("link")).toHaveCount(0);
  });

  test("carrier_incomplete links the CARRIER's page, never the buyer's", { tag: "@visual" }, async ({ page }) => {
    const { dialog } = await refuse(page, "carrier_incomplete", CARRIER, FULL);
    const link = dialog.getByRole("link", { name: "Completar o cadastro de Transp. Alfa" });
    await expect(link).toHaveAttribute("href", "/parceiros/carrier-9");
    await expect(dialog.getByRole("link", { name: /Completar o cadastro de/ })).toHaveCount(1);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("carrier_incomplete without freight:read shows the default line and never asks for the freight", async ({ page }) => {
    const { dialog, calls } = await refuse(page, "carrier_incomplete", CARRIER, ["sale:read", "invoice:read", "invoice:create", "partner:update"]);
    await expect(dialog.getByText("Peça a quem cadastra parceiros para completar o CPF/CNPJ do transportador.")).toBeVisible();
    await expect(dialog.getByRole("link")).toHaveCount(0);
    expect(calls).toHaveLength(0);
  });

  test("carrier_incomplete without partner:update shows the default line", async ({ page }) => {
    const { dialog } = await refuse(page, "carrier_incomplete", CARRIER, ["sale:read", "invoice:read", "invoice:create", "freight:read"]);
    await expect(dialog.getByText("Peça a quem cadastra parceiros para completar o CPF/CNPJ do transportador.")).toBeVisible();
    await expect(dialog.getByRole("link")).toHaveCount(0);
  });

  test("carrier_incomplete with no freight found shows the default line, not the buyer's link", async ({ page }) => {
    const { dialog } = await refuse(page, "carrier_incomplete", CARRIER, FULL, pageOf([]));
    await expect(dialog.getByText("Peça a quem cadastra parceiros para completar o CPF/CNPJ do transportador.")).toBeVisible();
    await expect(dialog.getByRole("link")).toHaveCount(0);
  });

  test("explicit 320 px: the refusal and the link stay inside the dialog", async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 640 });
    const { dialog } = await refuse(page, "carrier_incomplete", CARRIER, FULL);
    const link = dialog.getByRole("link", { name: "Completar o cadastro de Transp. Alfa" });
    await expect(link).toBeVisible();
    const box = await dialog.boundingBox();
    expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(320.5);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});
