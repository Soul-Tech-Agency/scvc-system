// QA Frontend, firewood slice 2 FE (AC-5, AC-6). Copy into frontend/e2e/ to run.
import { expect, test } from "@playwright/test";

import { aProductAlias } from "@/features/weighing/test/factories";
import { errorBody, pageOf } from "@/test/factories";

import { wcagViolations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { horizontalOverflow } from "./support/mock-api";
import { openAs, weighing } from "./weighing-mock";

const lenha = aProductAlias({ id: "a50", external_id: "50", name: "LENHA", product_id: null, product_name: null, no_stock: false });
const marked = aProductAlias({ id: "a51", external_id: "51", name: "LENHA MARCADA", product_id: null, product_name: null, no_stock: true });
const linked = aProductAlias({ id: "a52", external_id: "52", name: "SOJA", product_id: "p9", product_name: "Soja", no_stock: false });

test.describe("Códigos de produtos: não vai ao estoque", () => {
  test("filter offers four views, marked code has badge and no link button, axe + no overflow", { tag: "@visual" }, async ({ page }) => {
    const queries: string[] = [];
    await openAs(page, "/balanca/codigos/produtos?vinculado=sem-estoque", weighing({
      "GET /product-aliases": (request) => {
        queries.push(new URL(request.url()).search);
        return { status: 200, body: pageOf([marked], 20) };
      },
    }));
    await expect(page.getByText("Não vai ao estoque").first()).toBeVisible();
    await expect(page.getByRole("button", { name: /Vincular o código 51/ })).toHaveCount(0);
    expect(queries.some((q) => q.includes("no_stock=true") && !q.includes("linked"))).toBe(true);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    if ((page.viewportSize()?.width ?? 1280) < 768) await page.getByRole("button", { name: /^Filtros/ }).click();
    await page.getByRole("combobox", { name: /^Vínculo:/ }).click();
    for (const name of ["Sem vínculo", "Vinculados a produto", "Não vão ao estoque", "Todos"]) {
      await expect(page.getByRole("option", { name })).toBeVisible();
    }
    await expect(page.getByRole("combobox", { name: /Estoque/ })).toHaveCount(0);
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
  });

  test("marks an unlinked code via keyboard-reachable menu, sends only no_stock", { tag: "@visual" }, async ({ page }) => {
    let patch: unknown = null;
    await openAs(page, "/balanca/codigos/produtos?vinculado=todos", weighing({
      "GET /product-aliases": () => ({ status: 200, body: pageOf([lenha, linked], 20) }),
      "PATCH /product-aliases/*": (request) => {
        patch = request.postDataJSON();
        return { status: 200, body: { data: { ...lenha, no_stock: true } } };
      },
    }));
    await page.getByRole("button", { name: "Ações de LENHA (código 50)" }).click();
    await page.getByRole("menuitem", { name: "Marcar «não vai ao estoque»" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Marcar «LENHA» como «não vai ao estoque»?" });
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Marcar" }).click();
    await expect(page.getByText("Código marcado como não vai ao estoque.")).toBeVisible();
    expect(patch).toEqual({ no_stock: true });
  });

  test("a linked code cannot be marked: item disabled with the reason", async ({ page }) => {
    await openAs(page, "/balanca/codigos/produtos?vinculado=todos", weighing({
      "GET /product-aliases": () => ({ status: 200, body: pageOf([linked], 20) }),
    }));
    await page.getByRole("button", { name: "Ações de SOJA (código 52)" }).click();
    await expect(page.getByRole("menuitem", { name: /Marcar «não vai ao estoque»/ })).toHaveAttribute("aria-disabled", "true");
    await expect(page.getByText("Desfaça o vínculo antes.")).toBeVisible();
  });

  test("unmark sends no_stock false; 422 no_stock_with_product shows the API message", { tag: "@visual" }, async ({ page }) => {
    let patch: unknown = null;
    let fail = true;
    await openAs(page, "/balanca/codigos/produtos?vinculado=todos", weighing({
      "GET /product-aliases": () => ({ status: 200, body: pageOf([marked], 20) }),
      "PATCH /product-aliases/*": (request) => {
        patch = request.postDataJSON();
        return fail
          ? { status: 422, body: errorBody("no_stock_with_product", "Um código ligado a produto não pode ser marcado.") }
          : { status: 200, body: { data: { ...marked, no_stock: false } } };
      },
    }));
    await page.getByRole("button", { name: "Ações de LENHA MARCADA (código 51)" }).click();
    await expect(page.getByRole("menuitem", { name: "Vincular" })).toHaveCount(0);
    await page.getByRole("menuitem", { name: "Desmarcar «não vai ao estoque»" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Desmarcar «LENHA MARCADA» de «não vai ao estoque»?" });
    await dialog.getByRole("button", { name: "Desmarcar" }).click();
    await expect(dialog.getByText("Um código ligado a produto não pode ser marcado.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    fail = false;
    await dialog.getByRole("button", { name: "Desmarcar" }).click();
    await expect(page.getByText("Marca «não vai ao estoque» removida.")).toBeVisible();
    expect(patch).toEqual({ no_stock: false });
  });
});
