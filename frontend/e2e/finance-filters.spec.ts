import { expect, test, type Page } from "@playwright/test";

import {
  PARTNER_ID,
  aCategory,
  aFreight,
  aTitle,
  anAccount,
  anInputPurchase,
} from "@/features/finance/test/factories";
import { aPartner, aProduct, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

function handlers(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory()]) }),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ id: PARTNER_ID, name: "CPFL" })]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ id: PARTNER_ID, name: "CPFL" }) } }),
    "GET /products": () => ({ status: 200, body: pageOf([aProduct({ name: "Diesel S10" })]) }),
    "GET /titles": (request) => {
      const query = new URL(request.url()).searchParams;
      const totals = { open_amount: 184_000, overdue_amount: 0 };
      if (query.get("per_page") === "1") {
        return { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0, totals } } };
      }
      const page = Number(query.get("page") ?? 1);
      const rows = Array.from({ length: 20 }, (_, index) =>
        aTitle({ id: `t-${page}-${index}`, description: `Conta ${page}-${index + 1}` }),
      );
      return { status: 200, body: { data: rows, meta: { page, per_page: 20, total: 45, totals } } };
    },
    "GET /freights": () => ({ status: 200, body: pageOf([aFreight()], 20) }),
    "GET /input-purchases": () => ({ status: 200, body: pageOf([anInputPurchase()], 20) }),
    ...extra,
  };
}

async function open(page: Page, path: string, extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers(extra));
  await page.goto(path);
  await waitForHydration(page);
}

function isPhone(page: Page): boolean {
  return (page.viewportSize()?.width ?? 1280) < 768;
}

test.describe("Filters of the finance lists", () => {
  test("keeps the main filters in the bar and the rest in Mais filtros, or all in the sheet on a phone (contas)", { tag: "@visual" }, async ({
    page,
  }) => {
    await open(page, "/financeiro/contas-a-pagar");

    await expect(page.getByRole("link", { name: "Conta 1-1", exact: true })).toBeVisible();
    if (isPhone(page)) {
      await expect(page.getByRole("combobox", { name: "Situação: Em aberto" })).toHaveCount(0);
      await page.getByRole("button", { name: /^Filtros/ }).click();
      const sheet = page.getByRole("dialog", { name: "Filtros" });
      await expect(sheet.getByRole("combobox", { name: "Situação: Em aberto" })).toBeVisible();
      await expect(sheet.getByRole("combobox", { name: "Parceiro: Todos" })).toBeVisible();
      await expect(sheet.getByRole("combobox", { name: "Categoria: Todas" })).toBeVisible();
      await expect(sheet.getByRole("combobox", { name: "Origem: Todas" })).toBeVisible();
      await waitForAnimations(page);
      expect(await wcagViolations(page)).toEqual([]);
      await sheet.getByRole("combobox", { name: "Origem: Todas" }).click();
      await page.getByRole("option", { name: "Frete" }).click();
      await sheet.getByRole("button", { name: "Aplicar" }).click();
      await expect(page).toHaveURL(/origem=freight/);
      await expect(page.getByRole("button", { name: "Filtros (1)" })).toBeFocused();
      await sheet.waitFor({ state: "detached" });
      await page.getByRole("button", { name: /Limpar filtros/ }).click();
      await expect(page).not.toHaveURL(/origem=/);
    } else {
      const bar = page.getByRole("group", { name: "Filtros da lista" });
      await expect(bar.getByRole("button", { name: /Período:|Todo o período|Vencimento/ })).toBeVisible();
      await expect(bar.getByRole("combobox", { name: "Situação: Em aberto" })).toBeVisible();
      await expect(bar.getByRole("combobox", { name: "Parceiro: Todos" })).toBeVisible();
      await expect(bar.getByRole("combobox", { name: "Categoria: Todas" })).toHaveCount(0);
      await expect(bar.getByRole("combobox", { name: "Origem: Todas" })).toHaveCount(0);
      const trigger = bar.getByRole("button", { name: /^Mais filtros/ });
      await trigger.click();
      const panel = page.getByRole("dialog", { name: "Mais filtros" });
      await expect(panel.getByRole("combobox", { name: "Categoria: Todas" })).toBeVisible();
      await panel.getByRole("combobox", { name: "Origem: Todas" }).click();
      await page.getByRole("option", { name: "Frete" }).click();
      await expect(page).toHaveURL(/origem=freight/);
      await panel.getByRole("button", { name: "Fechar" }).click();
      await expect(trigger).toHaveAccessibleName(/Mais filtros 1 filtro ativo/);
      const chip = page.getByRole("button", { name: /^Origem: .* \(remover filtro\)$/ });
      await expect(chip).toBeVisible();
      await chip.click();
      await expect(page).not.toHaveURL(/origem=/);
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("keeps every filter of the compras de insumos in the bar, or in the sheet on a phone", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/compras-de-insumos");

    if (isPhone(page)) {
      await expect(page.getByRole("combobox", { name: "Situação: Todas" })).toHaveCount(0);
      await expect(page.getByRole("combobox", { name: "Fornecedor: Todos" })).toHaveCount(0);
      await page.getByRole("button", { name: /^Filtros/ }).click();
      const sheet = page.getByRole("dialog", { name: "Filtros" });
      await expect(sheet.getByRole("combobox", { name: "Situação: Todas" })).toBeVisible();
      await expect(sheet.getByRole("combobox", { name: "Fornecedor: Todos" })).toBeVisible();
      await expect(sheet.getByRole("combobox", { name: "Produto: Todos" })).toBeVisible();
      await waitForAnimations(page);
      expect(await wcagViolations(page)).toEqual([]);
    } else {
      await expect(page.getByRole("combobox", { name: "Situação: Todas" })).toBeVisible();
      await expect(page.getByRole("combobox", { name: "Fornecedor: Todos" })).toBeVisible();
      await expect(page.getByRole("combobox", { name: "Produto: Todos" })).toBeVisible();
      await expect(page.getByRole("button", { name: /^Mais filtros/ })).toHaveCount(0);
    }
  });

  test("keeps the carrier and who pays in the sheet of the fretes on a phone", async ({ page }) => {
    await open(page, "/financeiro/fretes");

    if (isPhone(page)) {
      await expect(page.getByRole("combobox", { name: "Transportadora: Todas" })).toHaveCount(0);
      await page.getByRole("button", { name: /^Filtros/ }).click();
      const sheet = page.getByRole("dialog", { name: "Filtros" });
      await expect(sheet.getByRole("combobox", { name: "Transportadora: Todas" })).toBeVisible();
      await expect(sheet.getByRole("combobox", { name: "Quem paga: Todos" })).toBeVisible();
    } else {
      await expect(page.getByRole("combobox", { name: "Quem paga: Todos" })).toBeVisible();
      await expect(page.getByRole("combobox", { name: "Transportadora: Todas" })).toBeVisible();
    }
  });

  test("asks for a valid range in the custom period and keeps the popover accessible", { tag: "@visual" }, async ({ page }) => {
    page.setDefaultTimeout(8_000);
    await open(page, "/financeiro/fretes");
    if (isPhone(page)) await page.getByRole("button", { name: /^Filtros/ }).click();

    await page.getByRole("button", { name: /Últimos 30 dias/ }).click();
    await page.getByRole("radio", { name: "Personalizado" }).click();
    const from = page.getByRole("textbox", { name: "De" });
    const to = page.getByRole("textbox", { name: "Até" });
    await expect(from).toBeFocused();
    await from.fill("10/10/2026");
    await to.fill("01/10/2026");
    await page.getByRole("button", { name: "Aplicar", exact: true }).last().click();
    await expect(page.getByText("A data final não pode ser antes da inicial.")).toBeVisible();
    await waitForAnimations(page);
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);

    await to.fill("20/10/2026");
    await to.press("Enter");
    if (isPhone(page)) {
      await expect(page.getByRole("button", { name: "10/10/2026 a 20/10/2026" })).toBeVisible();
      await page.getByRole("dialog", { name: "Filtros" }).getByRole("button", { name: "Aplicar" }).click();
    }
    await expect(page).toHaveURL(/periodo=personalizado&de=2026-10-10&ate=2026-10-20/);
    if (!isPhone(page)) {
      await expect(page.getByRole("button", { name: "10/10/2026 a 20/10/2026" })).toBeVisible();
    }
  });

  test("pages through the list and keeps the page in the address", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/contas-a-pagar");

    await expect(page.getByRole("link", { name: "Conta 1-1", exact: true })).toBeVisible();
    await expect(page.getByText("45 contas", { exact: true })).toBeVisible();
    if (isPhone(page)) {
      await expect(page.getByText("Página 1 de 3")).toBeVisible();
    } else {
      await expect(page.getByText("1–20 de 45")).toBeVisible();
    }
    await page.getByRole("button", { name: "Ir para a próxima página" }).click();
    await expect(page).toHaveURL(/pagina=2/);
    await expect(page.getByRole("link", { name: "Conta 2-1", exact: true })).toBeVisible();
    if (!isPhone(page)) await expect(page.getByText("21–40 de 45")).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);

    await page.reload();
    await expect(page.getByRole("link", { name: "Conta 2-1", exact: true })).toBeVisible();
  });
});
