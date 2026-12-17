import { expect, test, type Page } from "@playwright/test";

import {
  PARTNER_ID,
  aCategory,
  aSettlement,
  aTitle,
  anAccount,
  anInstallment,
} from "@/features/finance/test/factories";
import { aPartner, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const ID = "01960000-0000-7000-8000-0000000001d1";
const noPayee = aTitle({ id: ID, description: "Energia 10/2026", partner_id: null, partner_name: null });
const withPayee = aTitle({ id: ID, description: "Energia 10/2026" });

function money(title: ReturnType<typeof aTitle>, extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory()]) }),
    "GET /categories/*": () => ({ status: 200, body: { data: aCategory() } }),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ id: PARTNER_ID, name: "CPFL" })]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ id: PARTNER_ID, name: "CPFL" }) } }),
    "GET /titles/*": () => ({ status: 200, body: { data: title } }),
    ...extra,
  };
}

async function openAs(page: Page, path: string, handlers: Handlers) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers);
  await page.goto(path);
}

async function expectAccessible(page: Page) {
  await page.mouse.move(0, 0);
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Favorecido da conta a pagar (edição)", () => {
  test("sets a payee on a payee-less conta", { tag: "@visual" }, async ({ page }) => {
    let body: Record<string, unknown> | null = null;
    await openAs(
      page,
      `/financeiro/contas-a-pagar/${ID}/editar`,
      money(noPayee, {
        "PATCH /titles/*": (request) => {
          body = request.postDataJSON();
          return { status: 200, body: { data: withPayee } };
        },
      }),
    );
    const combo = page.getByRole("combobox", { name: "Pagar a (opcional)" });
    await expect(combo).toContainText("Sem favorecido");
    await expect(page.getByRole("button", { name: "Limpar favorecido" })).toHaveCount(0);
    await combo.click();
    await page.getByRole("option", { name: "CPFL" }).click();
    await expectAccessible(page);
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Alterações salvas.")).toBeVisible();
    expect(body).toMatchObject({ partner_id: PARTNER_ID });
  });

  test("clears the payee by keyboard and sends partner_id null", async ({ page }) => {
    let body: Record<string, unknown> | null = null;
    await openAs(
      page,
      `/financeiro/contas-a-pagar/${ID}/editar`,
      money(withPayee, {
        "PATCH /titles/*": (request) => {
          body = request.postDataJSON();
          return { status: 200, body: { data: noPayee } };
        },
      }),
    );
    const clear = page.getByRole("button", { name: "Limpar favorecido" });
    await clear.focus();
    await expect(clear).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("combobox", { name: "Pagar a (opcional)" })).toContainText("Sem favorecido");
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Alterações salvas.")).toBeVisible();
    expect(body).toMatchObject({ partner_id: null });
  });

  test("shows a refused clear (422) on the field", async ({ page }) => {
    await openAs(
      page,
      `/financeiro/contas-a-pagar/${ID}/editar`,
      money(withPayee, {
        "PATCH /titles/*": () => ({
          status: 422,
          body: errorBody("invalid", "Esta conta já tem baixa; não é possível remover o favorecido.", "partner_id"),
        }),
      }),
    );
    await page.getByRole("button", { name: "Limpar favorecido" }).click();
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Esta conta já tem baixa; não é possível remover o favorecido.")).toBeVisible();
    await expect(page.getByRole("combobox", { name: "Pagar a (opcional)" })).toHaveAttribute("aria-invalid", "true");
  });

  test("does not announce the optional payee as required", async ({ page }) => {
    await openAs(page, `/financeiro/contas-a-pagar/${ID}/editar`, money(noPayee));
    const combo = page.getByRole("combobox", { name: "Pagar a (opcional)" });
    await expect(combo).toBeVisible();
    await expect(combo).not.toHaveAttribute("aria-required", "true");
  });

  test("keeps the payee read-only once the conta has a baixa", { tag: "@visual" }, async ({ page }) => {
    const settled = aTitle({
      id: ID,
      description: "Energia 10/2026",
      has_settlements: true,
      status: "partial",
      settlements: [aSettlement({ amount: 1_000 })],
    });
    await openAs(page, `/financeiro/contas-a-pagar/${ID}/editar`, money(settled));
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    await expect(page.getByRole("combobox", { name: /Pagar a/ })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Limpar favorecido" })).toHaveCount(0);
    await expect(page.getByText("CPFL")).toBeVisible();
    await expectAccessible(page);
  });

  test("keeps the payee of a generated conta read-only", { tag: "@visual" }, async ({ page }) => {
    const generated = aTitle({
      id: ID,
      description: "Compra de Soja",
      origin: "input_purchase",
      origin_id: "i1",
      installments: [anInstallment({ amount: 184_000 })],
    });
    await openAs(page, `/financeiro/contas-a-pagar/${ID}/editar`, money(generated));
    await expect(page.getByText("CPFL")).toBeVisible();
    await expect(page.getByRole("combobox", { name: /Pagar a/ })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Limpar favorecido" })).toHaveCount(0);
    await expectAccessible(page);
  });

  test("still requires the client on a conta a receber", async ({ page }) => {
    let posted = false;
    await openAs(
      page,
      "/financeiro/contas-a-receber/nova",
      money(noPayee, {
        "POST /titles": () => {
          posted = true;
          return { status: 201, body: { data: noPayee } };
        },
      }),
    );
    await expect(page.getByRole("combobox", { name: "Receber de" })).toBeVisible();
    await expect(page.getByText("(opcional)")).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Limpar favorecido" })).toHaveCount(0);
    await page.getByRole("textbox", { name: "Descrição" }).fill("Venda");
    await page.getByRole("button", { name: "Registrar conta a receber" }).click();
    await expect(page.getByRole("alert").or(page.getByText(/obrigat|escolha|selecione/i)).first()).toBeVisible();
    expect(posted).toBe(false);
  });
});
