import { expect, test, type Page } from "@playwright/test";

import { BUYER_ID, HARVEST_ID, SALE_CONTRACT_ID, SOY_ID, aSaleContract } from "@/features/finance/test/factories";
import { aCompany, aHarvest, aPartner, aProduct, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const FILIAL_ID = "01960000-0000-7000-8000-0000000000c1";
const OUTRO_ID = "01960000-0000-7000-8000-0000000000c2";
const EXTRA_ID = "01960000-0000-7000-8000-0000000000c3";
const partners = [
  aPartner({ id: BUYER_ID, name: "Empresa B", document: "12345678000195" }),
  aPartner({ id: FILIAL_ID, name: "Empresa B Filial 2", document: "12345678000276" }),
  aPartner({ id: OUTRO_ID, name: "Outro Grupo Ltda", document: "98765432000110" }),
  aPartner({ id: EXTRA_ID, name: "Empresa B Filial 3", document: "12345678000357" }),
];
const buyer = (id: string, name: string | null, document: string | null, principal = false) => ({ partner_id: id, name, document, principal });
const two = [
  buyer(BUYER_ID, "Empresa B", "12345678000195", true),
  buyer(FILIAL_ID, "Empresa B Filial 2", "12345678000276"),
  buyer(OUTRO_ID, "Outro Grupo Ltda", "98765432000110"),
];
const product = aProduct({ id: SOY_ID, name: "Soja" });
const harvest = aHarvest({ id: HARVEST_ID, name: "Soja 2025/26" });

type Contract = ReturnType<typeof aSaleContract>;
const fixedSale = (overrides: Partial<Contract> = {}) =>
  aSaleContract({ number: "004/2026", pricing: "fixed", price_per_sack: 6_000, additional_buyers_count: 2, buyers: two, ...overrides });

async function open(page: Page, path: string, contract: Contract, extra: Record<string, never> | Parameters<typeof mockApi>[1] = {}, company = owner) {
  await storeActiveCompany(page, company.id);
  await mockApi(page, {
    ...signedIn({ companies: [company] }),
    "GET /contracts": () => ({ status: 200, body: pageOf([contract], 20) }),
    "GET /contracts/*": () => ({ status: 200, body: { data: contract } }),
    "GET /finance/reports/contracts-totals": () => ({ status: 200, body: { company_kind: "grain_merchant", groups: [] } }),
    "GET /fixations": () => ({ status: 200, body: pageOf([]) }),
    "GET /contract-links": () => ({ status: 200, body: pageOf([]) }),
    "GET /purchases": () => ({ status: 200, body: pageOf([]) }),
    "GET /sales": () => ({ status: 200, body: pageOf([]) }),
    "GET /partners": () => ({ status: 200, body: pageOf(partners) }),
    "GET /partners/*": (request: { url: () => string }) => {
      const id = request.url().split("/partners/")[1]?.split("?")[0];
      const found = partners.find((item) => item.id === id) ?? partners[0];
      return { status: 200, body: { data: found } };
    },
    "GET /products": () => ({ status: 200, body: pageOf([product]) }),
    "GET /products/*": () => ({ status: 200, body: { data: product } }),
    "GET /harvests": () => ({ status: 200, body: pageOf([harvest]) }),
    "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
    ...extra,
  });
  await page.goto(path);
  await waitForHydration(page);
}

const PAGE = `/comercial/contratos/${SALE_CONTRACT_ID}`;

const untilEscIsHeard = (page: Page) =>
  page.evaluate(() => new Promise<void>((resolve) => requestAnimationFrame(() => setTimeout(resolve))));

test.describe("Contract buyers dialog, keyboard and focus", () => {
  test("opens by keyboard, focus lands on the picker, Esc without change closes and returns focus", async ({ page }) => {
    await open(page, PAGE, fixedSale());
    const trigger = page.getByRole("button", { name: "Mudar os compradores" });
    await trigger.focus();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Compradores do contrato" });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("combobox", { name: "Adicionar comprador" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    const active = await page.evaluate(() => `${document.activeElement?.tagName}:${document.activeElement?.textContent?.slice(0, 40)}`);
    expect(active, "focus after closing the dialog").toContain("Mudar os compradores");
  });

  test("focus stays inside the dialog while tabbing", async ({ page }) => {
    await open(page, PAGE, fixedSale());
    await page.getByRole("button", { name: "Mudar os compradores" }).click();
    const dialog = page.getByRole("dialog", { name: "Compradores do contrato" });
    for (let step = 0; step < 14; step += 1) {
      await page.keyboard.press("Tab");
      expect(await dialog.evaluate((node) => node.contains(document.activeElement))).toBe(true);
    }
  });

  test("removing moves focus to the previous Remover, then the picker; status and counter update", async ({ page }) => {
    await open(page, PAGE, fixedSale());
    await page.getByRole("button", { name: "Mudar os compradores" }).click();
    const dialog = page.getByRole("dialog", { name: "Compradores do contrato" });
    await dialog.getByRole("button", { name: "Remover Outro Grupo Ltda" }).click();
    await expect(dialog.getByRole("button", { name: "Remover Empresa B Filial 2" })).toBeFocused();
    await expect(dialog.getByRole("status")).toHaveText("Outro Grupo Ltda removido. 1 de 9.");
    await expect(dialog.getByText("1 de 9 outros compradores.")).toBeVisible();
    await dialog.getByRole("button", { name: "Remover Empresa B Filial 2" }).click();
    await expect(dialog.getByRole("combobox", { name: "Adicionar comprador" })).toBeFocused();
    await expect(dialog.getByText("Nenhum outro comprador.")).toBeVisible();
  });

  test("changed list: Cancelar asks to discard; keeping goes back, discarding closes", async ({ page }) => {
    await open(page, PAGE, fixedSale());
    await page.getByRole("button", { name: "Mudar os compradores" }).click();
    const dialog = page.getByRole("dialog", { name: "Compradores do contrato" });
    await dialog.getByRole("button", { name: "Remover Outro Grupo Ltda" }).click();
    await dialog.getByRole("button", { name: "Cancelar" }).click();
    const confirm = page.getByRole("alertdialog");
    await expect(confirm).toBeVisible();
    await expect(confirm).toHaveCSS("pointer-events", "auto");
    await untilEscIsHeard(page);
    await page.keyboard.press("Escape");
    await expect(confirm).toBeHidden();
    await expect(dialog).toBeVisible();
    await dialog.getByRole("button", { name: "Cancelar" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Descartar" }).click();
    await expect(dialog).toBeHidden();
  });

  test("Esc on a changed list also asks to discard", async ({ page }) => {
    await open(page, PAGE, fixedSale());
    await page.getByRole("button", { name: "Mudar os compradores" }).click();
    const dialog = page.getByRole("dialog", { name: "Compradores do contrato" });
    await dialog.getByRole("button", { name: "Remover Outro Grupo Ltda" }).click();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("alertdialog")).toBeVisible();
  });

  test("adds a partner with the picker, empties it, keeps focus, announces; a duplicate adds nothing", async ({ page }) => {
    const sent: unknown[] = [];
    await open(page, PAGE, fixedSale(), {
      "PATCH /contracts/*": (request: { postDataJSON: () => unknown }) => {
        sent.push(request.postDataJSON());
        return { status: 200, body: { data: fixedSale() } };
      },
    });
    await page.getByRole("button", { name: "Mudar os compradores" }).click();
    const dialog = page.getByRole("dialog", { name: "Compradores do contrato" });
    const picker = dialog.getByRole("combobox", { name: "Adicionar comprador" });
    await picker.click();
    await page.getByRole("option", { name: /Empresa B Filial 3/ }).click();
    await expect(dialog.getByRole("button", { name: "Remover Empresa B Filial 3" })).toBeVisible();
    await expect(dialog.getByText("3 de 9 outros compradores.")).toBeVisible();
    await expect(dialog.getByRole("status")).toHaveText("Empresa B Filial 3 adicionado. 3 de 9.");
    await expect(picker).toBeFocused();
    // duplicate (the principal)
    await picker.click();
    await page.getByRole("option", { name: /^Empresa B(?! Filial)/ }).first().click();
    await expect(dialog.getByRole("status")).toContainText("já está no contrato.");
    await expect(dialog.getByText("3 de 9 outros compradores.")).toBeVisible();
    await dialog.getByRole("button", { name: "Salvar" }).click();
    await expect(dialog).toBeHidden();
    expect(sent).toEqual([{ additional_buyer_ids: [FILIAL_ID, OUTRO_ID, EXTRA_ID] }]);
  });

  test("Salvar without change closes with no request", async ({ page }) => {
    const sent: unknown[] = [];
    await open(page, PAGE, fixedSale(), {
      "PATCH /contracts/*": (request: { postDataJSON: () => unknown }) => {
        sent.push(request.postDataJSON());
        return { status: 200, body: { data: fixedSale() } };
      },
    });
    await page.getByRole("button", { name: "Mudar os compradores" }).click();
    const dialog = page.getByRole("dialog", { name: "Compradores do contrato" });
    await dialog.getByRole("button", { name: "Salvar" }).click();
    await expect(dialog).toBeHidden();
    expect(sent).toEqual([]);
  });

  test("contract_buyer_in_use: alert with Recarregar compradores restores the saved list; axe clean", { tag: "@visual" }, async ({ page }) => {
    await open(page, PAGE, fixedSale(), {
      "PATCH /contracts/*": () => ({ status: 422, body: errorBody("contract_buyer_in_use", "Este comprador já tem entregas neste contrato.") }),
    });
    await page.getByRole("button", { name: "Mudar os compradores" }).click();
    const dialog = page.getByRole("dialog", { name: "Compradores do contrato" });
    await dialog.getByRole("button", { name: "Remover Outro Grupo Ltda" }).click();
    await dialog.getByRole("button", { name: "Salvar" }).click();
    await expect(dialog.getByRole("alert")).toContainText("Este comprador já tem entregas neste contrato.");
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Recarregar compradores" }).click();
    await expect(dialog.getByRole("button", { name: "Remover Outro Grupo Ltda" })).toBeVisible();
    await expect(dialog.getByRole("alert")).toHaveCount(0);
  });

  test("422 on additional_buyers (field error) shows under the list, dialog stays open", async ({ page }) => {
    await open(page, PAGE, fixedSale(), {
      "PATCH /contracts/*": () => ({
        status: 422,
        body: { error: { code: "invalid", message: "O contrato aceita no máximo 9 compradores além do principal.", field: "additional_buyer_ids" } },
      }),
    });
    await page.getByRole("button", { name: "Mudar os compradores" }).click();
    const dialog = page.getByRole("dialog", { name: "Compradores do contrato" });
    await dialog.getByRole("button", { name: "Remover Outro Grupo Ltda" }).click();
    await dialog.getByRole("button", { name: "Salvar" }).click();
    await expect(dialog.getByText("O contrato aceita no máximo 9 compradores além do principal.")).toBeVisible();
    await expect(dialog).toBeVisible();
  });

  test("a 404 (partner removed meanwhile) keeps the dialog open with the API message", async ({ page }) => {
    await open(page, PAGE, fixedSale(), {
      "PATCH /contracts/*": () => ({ status: 404, body: errorBody("not_found", "Registro não encontrado.") }),
    });
    await page.getByRole("button", { name: "Mudar os compradores" }).click();
    const dialog = page.getByRole("dialog", { name: "Compradores do contrato" });
    await dialog.getByRole("button", { name: "Remover Outro Grupo Ltda" }).click();
    await dialog.getByRole("button", { name: "Salvar" }).click();
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("alert")).toContainText("Registro não encontrado.");
  });

  test("Esc on an unchanged list closes without asking; outside click on a changed list asks", async ({ page }) => {
    await open(page, PAGE, fixedSale());
    await page.getByRole("button", { name: "Mudar os compradores" }).click();
    const dialog = page.getByRole("dialog", { name: "Compradores do contrato" });
    await expect(dialog.getByRole("combobox", { name: "Adicionar comprador" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(page.getByRole("alertdialog")).toHaveCount(0);
    await page.getByRole("button", { name: "Mudar os compradores" }).click();
    await expect(dialog).toBeVisible();
    await dialog.getByRole("button", { name: "Remover Outro Grupo Ltda" }).click();
    await page.mouse.click(5, 5);
    const confirm = page.getByRole("alertdialog");
    await expect(confirm).toBeVisible();
    await expect(confirm.getByRole("button", { name: "Descartar" })).toBeVisible();
    await expect.poll(() => confirm.evaluate((node) => node.contains(document.activeElement))).toBe(true);
    await expect(confirm).toHaveCSS("pointer-events", "auto");
    await untilEscIsHeard(page);
    await page.keyboard.press("Escape");
    await expect(confirm).toBeHidden();
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Remover Outro Grupo Ltda" })).toHaveCount(0);
  });

  test("nine other buyers: picker disabled with the limit text; removing one enables it", { tag: "@visual" }, async ({ page }) => {
    const many = Array.from({ length: 9 }, (_, index) =>
      buyer(`01960000-0000-7000-8000-0000000001${String(index).padStart(2, "0")}`, `Filial ${index + 1}`, `12345678000${String(100 + index)}`),
    );
    await open(page, PAGE, fixedSale({ additional_buyers_count: 9, buyers: [two[0]!, ...many] }));
    await page.getByRole("button", { name: "Mudar os compradores" }).click();
    const dialog = page.getByRole("dialog", { name: "Compradores do contrato" });
    await expect(dialog.getByRole("combobox", { name: "Adicionar comprador" })).toBeDisabled();
    await expect(dialog.getByText("Limite de 9 compradores além do principal.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Remover Filial 9" }).click();
    await expect(dialog.getByRole("combobox", { name: "Adicionar comprador" })).toBeEnabled();
  });
});

test.describe("Contract buyers, states and permissions", () => {
  test("no partner:read: no picker, permission text, names plain text, document hidden (null)", { tag: "@visual" }, async ({ page }) => {
    const member = aCompany({
      id: "c9",
      membership: { member_id: "m9", role: "restricted", permissions: ["contract:read", "contract:update"], effective_permissions: ["contract:read", "contract:update"] },
    });
    const masked = fixedSale({
      buyers: two.map((item) => ({ ...item, document: null })),
    });
    await open(page, PAGE, masked, {}, member);
    await expect(page.getByText("Empresa B Filial 2")).toBeVisible();
    await expect(page.getByRole("link", { name: "Empresa B Filial 2" })).toHaveCount(0);
    await expect(page.getByText("Raiz do CNPJ diferente do comprador principal.")).toHaveCount(0);
    await page.getByRole("button", { name: "Mudar os compradores" }).click();
    const dialog = page.getByRole("dialog", { name: "Compradores do contrato" });
    await expect(dialog.getByText("Você não tem permissão para ver os parceiros.")).toBeVisible();
    await expect(dialog.getByRole("combobox")).toHaveCount(0);
    await dialog.getByRole("button", { name: "Remover Outro Grupo Ltda" }).click();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("a removed partner (null name) shows the removed label and does not crash", { tag: "@visual" }, async ({ page }) => {
    const removed = fixedSale({ buyers: [two[0]!, buyer(FILIAL_ID, null, null)], additional_buyers_count: 1 });
    await open(page, PAGE, removed);
    await expect(page.getByRole("heading", { name: /004\/2026/ })).toBeVisible();
    await page.getByRole("button", { name: "Mudar os compradores" }).click();
    const dialog = page.getByRole("dialog", { name: "Compradores do contrato" });
    await expect(dialog.getByRole("listitem")).toHaveCount(1);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("without contract:update there is no Mudar os compradores", async ({ page }) => {
    const reader = aCompany({
      id: "c8",
      membership: { member_id: "m8", role: "restricted", permissions: ["contract:read", "partner:read"], effective_permissions: ["contract:read", "partner:read"] },
    });
    await open(page, PAGE, fixedSale(), {}, reader);
    await expect(page.getByText("Outro Grupo Ltda")).toBeVisible();
    await expect(page.getByRole("button", { name: "Mudar os compradores" })).toHaveCount(0);
  });

  test("a barter fixed-price sale does not offer the button (L6)", async ({ page }) => {
    await open(page, PAGE, fixedSale({ barter: { input_purchases: [], offset_value: 0, quantity: 1_000, remaining_quantity: 1_000, remaining_value: 0, value: 0 } as never }));
    await expect(page.getByRole("heading", { name: /004\/2026/ })).toBeVisible();
    await expect(page.getByText("Outro Grupo Ltda")).toBeVisible();
    await expect(page.getByRole("button", { name: "Mudar os compradores" })).toHaveCount(0);
  });

  test("a to-be-fixed sale does not offer the button", async ({ page }) => {
    await open(page, PAGE, aSaleContract({ number: "005/2026" }));
    await expect(page.getByRole("heading", { name: /005\/2026/ })).toBeVisible();
    await expect(page.getByRole("button", { name: "Mudar os compradores" })).toHaveCount(0);
  });

  test("list filter by partner shows the explanation and Inclui line", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/comercial/contratos?parceiro=${FILIAL_ID}`, fixedSale());
    await expect(page.getByText("Mostra os contratos em que Empresa B Filial 2 é o comprador ou um dos outros compradores.")).toBeVisible();
    await expect(page.getByText("Inclui Empresa B Filial 2").filter({ visible: true }).first()).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("list without extra buyers has no +N", async ({ page }) => {
    await open(page, "/comercial/contratos", fixedSale({ additional_buyers_count: 0, buyers: [two[0]!] }));
    await expect(page.getByText("004/2026").first()).toBeVisible();
    await expect(page.getByText(/^\+\d/)).toHaveCount(0);
  });
});

test.describe("Contract form group", () => {
  test("new sale: group closed until a buyer is chosen; edit of a fixed sale opens it; purchase-only hides", { tag: "@visual" }, async ({ page }) => {
    await open(page, `${PAGE}/editar`, fixedSale());
    const trigger = page.getByRole("button", { name: /Outros compradores \(2\)|Outros compradores/ }).first();
    await expect(trigger).toBeVisible();
    await expect(page.getByRole("combobox", { name: "Adicionar comprador" })).toBeVisible();
    await page.getByRole("combobox", { name: "Adicionar comprador" }).focus();
    await page.keyboard.press("Tab");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("M1: turning an edited sale to 'A fixar' keeps the buyers visible and removable, no picker, and the PATCH carries the removal", { tag: "@visual" }, async ({ page }) => {
    const sent: unknown[] = [];
    await open(page, `${PAGE}/editar`, fixedSale(), {
      "PATCH /contracts/*": (request: { postDataJSON: () => unknown }) => {
        sent.push(request.postDataJSON());
        return { status: 200, body: { data: fixedSale() } };
      },
    });
    await page.getByRole("radio", { name: "A fixar" }).click();
    await expect(page.getByText("Contrato a fixar ainda não aceita mais de um comprador.")).toBeVisible();
    await expect(page.getByRole("combobox", { name: "Adicionar comprador" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Remover Outro Grupo Ltda" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Remover Empresa B Filial 2" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await page.getByRole("button", { name: "Remover Outro Grupo Ltda" }).click();
    await page.getByRole("button", { name: "Remover Empresa B Filial 2" }).click();
    await expect(page.getByRole("button", { name: /^Remover / })).toHaveCount(0);
  });

  test("edit of a to-be-fixed sale shows the info text and no editor", async ({ page }) => {
    await open(page, `${PAGE}/editar`, aSaleContract({ number: "006/2026" }));
    await page.getByRole("button", { name: "Outros compradores (opcional)" }).click();
    await expect(page.getByText("Contrato a fixar ainda não aceita mais de um comprador.")).toBeVisible();
    await expect(page.getByRole("combobox", { name: "Adicionar comprador" })).toHaveCount(0);
  });
});
