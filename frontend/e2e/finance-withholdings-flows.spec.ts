import { expect, test, type Page } from "@playwright/test";

import {
  FUNRURAL_ID,
  NETWORK_TEXT,
  PRODUCER_ID,
  PURCHASE_ID,
  RECEITA_ID,
  aProducerSetting,
  aTax,
  errorBody,
  openWithholdings,
  openWithholdingsWhereA401EndsTheSession,
  pricedWithTax,
} from "./finance-withholdings-world";
import { wcagViolations } from "./support/axe";
import { pressTo, skipToContent, tabTo } from "./support/keyboard";
import { applyFilters, isPhone, openFilters } from "./support/phone-filters";
import { API_URL } from "./support/mock-api";
import { answerNote } from "./support/producer-note";

const TAX_REASON = "Produtor isento por liminar";
const INTERNAL_TEXT = "Erro interno. Tente novamente.";
const LIST = "/financeiro/impostos-retidos/impostos";

async function fillNewTax(page: Page) {
  await page.getByRole("textbox", { name: "Nome" }).fill("Funrural");
  await page.getByRole("textbox", { name: "Percentual" }).fill("1,63");
  await page.getByRole("combobox", { name: "Pagar a" }).click();
  await page.getByRole("option", { name: /^Receita Federal/ }).click();
  await page.getByRole("textbox", { name: "Dia do vencimento" }).fill("20");
  await page.getByRole("radio", { name: "Retido", exact: true }).check();
}

test.describe("Registering and changing the taxes", () => {
  test("registers the Funrural at 1,63%, retido por padrão, paid to the Receita Federal on day 20 (AC-1)", async ({ page }) => {
    let body: unknown = null;
    await openWithholdings(page, `${LIST}/novo`, {
      "POST /withholding-taxes": (request) => {
        body = request.postDataJSON();
        return { status: 201, body: { data: aTax() } };
      },
    });

    await fillNewTax(page);
    await page.getByRole("button", { name: "Cadastrar imposto" }).click();

    await expect(page.getByText("Imposto cadastrado.")).toBeVisible();
    await page.waitForURL(`**${LIST}`);
    expect(body).toEqual({
      name: "Funrural",
      rate: "1.63",
      withheld_by_default: true,
      payee_id: RECEITA_ID,
      due_day: 20,
      due_day_adjustment: "previous_business_day",
      active: true,
    });
  });

  test("refuses to register until the person chooses how new purchases start", { tag: "@visual" }, async ({ page }) => {
    let calls = 0;
    await openWithholdings(page, `${LIST}/novo`, {
      "POST /withholding-taxes": () => {
        calls += 1;
        return { status: 201, body: { data: aTax() } };
      },
    });

    await page.getByRole("textbox", { name: "Nome" }).fill("Funrural");
    await page.getByRole("textbox", { name: "Percentual" }).fill("1,63");
    await page.getByRole("combobox", { name: "Pagar a" }).click();
    await page.getByRole("option", { name: /^Receita Federal/ }).click();
    await page.getByRole("textbox", { name: "Dia do vencimento" }).fill("20");
    await page.getByRole("button", { name: "Cadastrar imposto" }).click();

    await expect(page.getByText("Escolha como as compras novas começam.")).toBeVisible();
    expect(calls).toBe(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("changes a rate with the keyboard only and sends only the rate and its reason", async ({ page }) => {
    test.slow();
    let body: unknown = null;
    await openWithholdings(page, `${LIST}/${FUNRURAL_ID}`, {
      "PATCH /withholding-taxes/*": (request) => {
        body = request.postDataJSON();
        return { status: 200, body: { data: aTax({ rate: "1.5" }), meta: { months_recalculated: 0, months_kept: 0 } } };
      },
    });

    await tabTo(page, page.getByRole("textbox", { name: "Percentual", exact: true }));
    await page.keyboard.press("ControlOrMeta+A");
    await page.keyboard.type("1,50");
    await tabTo(page, page.locator('input[name="rateReason"]'));
    await page.keyboard.type("Nova lei do Funrural");
    await page.keyboard.press("Enter");

    await expect(page.getByText("Alterações salvas.")).toBeVisible();
    expect(body).toEqual({ rate: "1.50", rate_reason: "Nova lei do Funrural" });
    await page.waitForURL(`**${LIST}`);
  });

  test("changes the due day, confirms the redo, and says how many months were redone and kept", async ({ page }) => {
    let body: unknown = null;
    await openWithholdings(page, `${LIST}/${FUNRURAL_ID}`, {
      "PATCH /withholding-taxes/*": (request) => {
        body = request.postDataJSON();
        return { status: 200, body: { data: aTax({ due_day: 25 }), meta: { months_recalculated: 2, months_kept: 1 } } };
      },
    });

    await page.getByRole("textbox", { name: "Dia do vencimento" }).fill("25");
    await page.getByRole("button", { name: "Salvar", exact: true }).click();
    const dialog = page.getByRole("alertdialog", { name: "Refazer os vencimentos dos meses?" });
    await dialog.getByRole("button", { name: "Salvar e refazer" }).click();

    await expect(
      page.getByText("Alterações salvas. Vencimentos refeitos em 2 meses. 1 mês pago ou parcelado manteve a data."),
    ).toBeVisible();
    expect(body).toEqual({ due_day: 25 });
    await page.waitForURL(`**${LIST}`);
  });

  test("keeps what was typed when the connection fails while registering", async ({ page }) => {
    await openWithholdings(page, `${LIST}/novo`);
    await page.route(`${API_URL}/withholding-taxes`, (route) =>
      route.request().method() === "POST" ? route.abort("failed") : route.fallback(),
    );

    await fillNewTax(page);
    await page.getByRole("button", { name: "Cadastrar imposto" }).click();

    await expect(page.getByText(NETWORK_TEXT)).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Nome" })).toHaveValue("Funrural");
    await expect(page.getByRole("textbox", { name: "Percentual" })).toHaveValue("1,63");
    await expect(page.getByRole("textbox", { name: "Dia do vencimento" })).toHaveValue("20");
    await expect(page.getByRole("radio", { name: "Retido", exact: true })).toBeChecked();
    await expect(page.getByRole("combobox", { name: "Pagar a" })).toContainText("Receita Federal");
    await expect(page.getByRole("button", { name: "Cadastrar imposto" })).toBeEnabled();
  });

  test("keeps what was typed when the server answers with an error", async ({ page }) => {
    await openWithholdings(page, `${LIST}/novo`, {
      "POST /withholding-taxes": () => ({ status: 500, body: errorBody("internal", INTERNAL_TEXT) }),
    });

    await fillNewTax(page);
    await page.getByRole("button", { name: "Cadastrar imposto" }).click();

    await expect(page.getByText(INTERNAL_TEXT)).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Nome" })).toHaveValue("Funrural");
    await expect(page).toHaveURL(new RegExp(`${LIST}/novo$`));
  });

  test("puts a repeated name under Nome with the focus on it (409)", async ({ page }) => {
    await openWithholdings(page, `${LIST}/novo`, {
      "POST /withholding-taxes": () => ({
        status: 409,
        body: errorBody("withholding_tax_name_in_use", "Já existe um imposto com este nome nesta companhia."),
      }),
    });

    await fillNewTax(page);
    await page.getByRole("button", { name: "Cadastrar imposto" }).click();

    await expect(page.getByRole("textbox", { name: "Nome" })).toBeFocused();
    await expect(page.getByRole("textbox", { name: "Nome" })).toHaveAccessibleDescription(
      "Já existe um imposto com este nome nesta companhia.",
    );
  });

  test("sends a 401 on registering a tax to /entrar with the form's address", async ({ page }) => {
    await openWithholdingsWhereA401EndsTheSession(page, `${LIST}/novo`, {
      "POST /withholding-taxes": () => ({
        status: 401,
        body: errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."),
      }),
    });

    await fillNewTax(page);
    await page.getByRole("button", { name: "Cadastrar imposto" }).click();

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Ffinanceiro%2Fimpostos-retidos%2Fimpostos%2Fnovo&motivo=sessao$/);
  });

  test("sends a 401 on the list of the period to /entrar and keeps the path to come back", async ({ page }) => {
    await openWithholdingsWhereA401EndsTheSession(page, "/financeiro/impostos-retidos", {
      "GET /purchase-withholdings": () => ({
        status: 401,
        body: errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."),
      }),
    });

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Ffinanceiro%2Fimpostos-retidos&motivo=sessao$/);
  });

  test("shows the permission message when the API answers 403 on the registry", { tag: "@visual" }, async ({ page }) => {
    await openWithholdings(page, LIST, {
      "GET /withholding-taxes": () => ({
        status: 403,
        body: errorBody("forbidden", "Você não tem permissão para esta ação."),
      }),
    });

    await expect(page.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("deactivates a tax after confirming it, with the keyboard", async ({ page }) => {
    test.slow();
    let body: unknown = null;
    await openWithholdings(page, LIST, {
      "PATCH /withholding-taxes/*": (request) => {
        body = request.postDataJSON();
        return { status: 200, body: { data: aTax({ active: false }), meta: { months_recalculated: 0, months_kept: 0 } } };
      },
    });

    const menuButton = page.getByRole("button", { name: "Ações do imposto Funrural" }).first();
    await skipToContent(page);
    await tabTo(page, menuButton);
    await page.keyboard.press("Enter");
    await page.getByRole("menuitem", { name: "Desativar" }).focus();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("alertdialog", { name: "Desativar o imposto Funrural?" });
    await expect(dialog).toBeVisible();
    await dialog.getByRole("textbox", { name: "Por que o imposto deixa de ser retido?" }).fill("Lei nova dispensou");
    await dialog.getByRole("button", { name: "Desativar" }).focus();
    await page.keyboard.press("Enter");

    await expect(page.getByText("Imposto desativado.")).toBeVisible();
    expect(body).toEqual({ active: false, withholding_reason: "Lei nova dispensou" });
    await expect(dialog).toHaveCount(0);
  });

  test("returns the focus to the menu button when the removal is cancelled with Esc", async ({ page }) => {
    await openWithholdings(page, LIST);

    const menuButton = page.getByRole("button", { name: "Ações do imposto Funrural" }).first();
    await menuButton.click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Remover o imposto Funrural?" });
    await expect(dialog).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(menuButton).toBeFocused();
  });
});

test.describe("A producer who pays on payroll", () => {
  test("chooses 'Na folha' with the arrows and saves with the keyboard, keeping the focus on Salvar (AC-3)", async ({ page }) => {
    test.slow();
    let body: unknown = null;
    await openWithholdings(page, `/parceiros/${PRODUCER_ID}/impostos-retidos`, {
      "PATCH /producer-withholdings/*": (request) => {
        body = request.postDataJSON();
        return {
          status: 200,
          body: {
            data: {
              producer_id: PRODUCER_ID,
              producer_name: "Ana",
              taxes: [aProducerSetting({ setting: false, withheld: false })],
            },
          },
        };
      },
    });

    const followTheTax = page.getByRole("radio", { name: "Seguir o padrão do imposto: retido na nota" });
    await skipToContent(page);
    await tabTo(page, followTheTax);
    await pressTo(page, "ArrowDown", page.getByRole("radio", { name: "Retido na nota" }).first());
    await pressTo(page, "ArrowDown", page.getByRole("radio", { name: "Na folha" }).first());
    await page.keyboard.press("Space");
    await expect(page.getByRole("radio", { name: "Na folha" }).first()).toBeChecked();
    await page.getByRole("textbox", { name: "Por que este produtor fica sem o imposto?" }).fill("Paga na folha de pagamento");
    const save = page.getByRole("button", { name: "Salvar" });
    await tabTo(page, save);
    await page.keyboard.press("Enter");

    await expect(page.getByText("Alterações salvas.").first()).toBeVisible();
    expect(body).toEqual({
      taxes: [{ tax_id: FUNRURAL_ID, withheld: false }],
      withholding_reason: "Paga na folha de pagamento",
    });
    await expect(save).toBeFocused();
    await expect(page).toHaveURL(new RegExp(`/parceiros/${PRODUCER_ID}/impostos-retidos(#conteudo)?$`));
  });

  test("keeps the chosen option when the connection fails", async ({ page }) => {
    await openWithholdings(page, `/parceiros/${PRODUCER_ID}/impostos-retidos`);
    await page.route(`${API_URL}/producer-withholdings/*`, (route) =>
      route.request().method() === "PATCH" ? route.abort("failed") : route.fallback(),
    );

    await page.getByRole("radio", { name: "Na folha" }).first().click();
    await page.getByRole("textbox", { name: "Por que este produtor fica sem o imposto?" }).fill("Paga na folha de pagamento");
    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page.getByText(NETWORK_TEXT)).toBeVisible();
    await expect(page.getByRole("radio", { name: "Na folha" }).first()).toBeChecked();
    await expect(page.getByRole("button", { name: "Salvar" })).toBeEnabled();
  });
});

test.describe("The purchase and its taxes", () => {
  test("registers a purchase of 500 sacas with the Funrural rounded half up on the gross", async ({ page }) => {
    let body: unknown = null;
    await openWithholdings(page, "/comercial/compras/nova", {
      "POST /purchases": (request) => {
        body = request.postDataJSON();
        return { status: 201, body: { data: pricedWithTax({ id: PURCHASE_ID, status: "pending" }) } };
      },
    });

    await page.getByRole("combobox", { name: "Produtor" }).click();
    await page.getByRole("option", { name: /^Ana/ }).first().click();
    await page.getByRole("combobox", { name: "Produto", exact: true }).click();
    await page.getByRole("option", { name: /^Soja/ }).first().click();
    await expect(page.getByRole("combobox", { name: "Safra" })).toContainText("Soja 2025/26");
    await page.getByRole("textbox", { name: "Quantidade" }).fill("500");
    await expect(page.getByText(/^Lousa usada: R\$/)).toBeVisible();

    await expect(page.getByRole("checkbox", { name: "Funrural · 1,63%" })).toBeChecked();
    const summary = page.getByRole("heading", { name: "Resumo" }).locator("xpath=ancestor::section[1]");
    await expect(summary).toContainText("Valor da compra");
    await expect(summary).toContainText("R$ 60.750,00");
    await expect(summary).toContainText("Funrural (1,63%)");
    await expect(summary).toContainText("R$ 990,23");
    await expect(summary).toContainText("A pagar ao produtor");
    await expect(summary).toContainText("R$ 59.759,77");

    await page.getByRole("checkbox", { name: "Funrural · 1,63%" }).uncheck();
    await expect(summary).not.toContainText("A pagar ao produtor");
    await page.getByRole("checkbox", { name: "Funrural · 1,63%" }).check();

    await answerNote(page);
    await page.getByRole("button", { name: "Registrar compra" }).click();
    await expect(page.getByText("Compra registrada.")).toBeVisible();
    expect(body).toMatchObject({ producer_id: PRODUCER_ID, withholding_tax_ids: [FUNRURAL_ID] });
  });

  test("turns the Funrural off on a priced purchase and goes back to the purchase (AC-12)", async ({ page }) => {
    test.slow();
    let body: unknown = null;
    await openWithholdings(page, `/comercial/compras/${PURCHASE_ID}/impostos`, {
      "GET /purchases/*": () => ({ status: 200, body: { data: pricedWithTax() } }),
      "PATCH /purchases/*": (request) => {
        body = request.postDataJSON();
        return { status: 200, body: { data: pricedWithTax({ withholdings: [], withheld_value: 0, net_value: 3_000_000 }) } };
      },
    });

    const funrural = page.getByRole("checkbox", { name: "Funrural · 1,63%" });
    await skipToContent(page);
    await tabTo(page, funrural);
    await page.keyboard.press("Space");
    await expect(funrural).not.toBeChecked();
    await tabTo(page, page.getByRole("textbox", { name: "Por que esta compra fica sem o imposto?" }));
    await page.keyboard.type(TAX_REASON);
    await tabTo(page, page.getByRole("button", { name: "Salvar" }));
    await page.keyboard.press("Enter");

    await expect(page.getByText("Nota e impostos da compra atualizados.")).toBeVisible();
    expect(body).toEqual({ withholding_tax_ids: [], withholding_reason: TAX_REASON });
    await page.waitForURL(`**/comercial/compras/${PURCHASE_ID}`);
  });

  test("puts the focus on the heading of the purchase after saving the taxes", async ({ page }) => {
    await openWithholdings(page, `/comercial/compras/${PURCHASE_ID}/impostos`, {
      "GET /purchases/*": () => ({ status: 200, body: { data: pricedWithTax() } }),
      "PATCH /purchases/*": () => ({ status: 200, body: { data: pricedWithTax() } }),
    });

    await page.getByRole("checkbox", { name: "Funrural · 1,63%" }).uncheck();
    await page.getByRole("textbox", { name: "Por que esta compra fica sem o imposto?" }).fill(TAX_REASON);
    await page.getByRole("button", { name: "Salvar" }).click();

    await page.waitForURL(`**/comercial/compras/${PURCHASE_ID}`);
    await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
  });

  test("refuses to lower a month already paid and keeps the page as typed (AC-23)", { tag: "@visual" }, async ({ page }) => {
    const message =
      "O Funrural de 03/2026 já foi pago ao governo com esta retenção. Acerte com o contador antes de mudar os impostos desta compra.";
    await openWithholdings(page, `/comercial/compras/${PURCHASE_ID}/impostos`, {
      "GET /purchases/*": () => ({ status: 200, body: { data: pricedWithTax() } }),
      "PATCH /purchases/*": () => ({ status: 422, body: errorBody("withholding_month_settled", message) }),
    });

    await page.getByRole("checkbox", { name: "Funrural · 1,63%" }).uncheck();
    await page.getByRole("textbox", { name: "Por que esta compra fica sem o imposto?" }).fill(TAX_REASON);
    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page.getByRole("alert").filter({ hasText: message })).toBeVisible();
    await expect(page.getByRole("checkbox", { name: "Funrural · 1,63%" })).not.toBeChecked();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("keeps the taxes unchecked when the connection fails while saving", async ({ page }) => {
    await openWithholdings(page, `/comercial/compras/${PURCHASE_ID}/impostos`, {
      "GET /purchases/*": () => ({ status: 200, body: { data: pricedWithTax() } }),
    });
    await page.route(`${API_URL}/purchases/*`, (route) =>
      route.request().method() === "PATCH" ? route.abort("failed") : route.fallback(),
    );

    await page.getByRole("checkbox", { name: "Funrural · 1,63%" }).uncheck();
    await page.getByRole("textbox", { name: "Por que esta compra fica sem o imposto?" }).fill(TAX_REASON);
    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page.getByText(NETWORK_TEXT)).toBeVisible();
    await expect(page.getByRole("checkbox", { name: "Funrural · 1,63%" })).not.toBeChecked();
    await expect(page.getByRole("button", { name: "Salvar" })).toBeEnabled();
  });
});

test.describe("The list of the period", () => {
  test("filters by situation and shows only the reverted withholding", async ({ page }) => {
    await openWithholdings(page, "/financeiro/impostos-retidos");

    await expect(page.getByRole("link", { name: "Pedro" }).first()).toBeVisible();
    const filters = await openFilters(page);
    await filters.getByRole("combobox", { name: "Situação: Todas" }).click();
    await page.getByRole("option", { name: "Revertidas" }).click();
    await applyFilters(page);

    await expect(page).toHaveURL(/situacao=reverted/);
    if (isPhone(page)) {
      // On a phone the state is shown as the phone-only chip of the bar.
      await expect(page.getByRole("button", { name: /Situação: Revertidas/ })).toBeVisible();
    }
    await expect(page.getByRole("link", { name: "Luiz" }).first()).toBeVisible();
    await expect(page.getByRole("link", { name: "Pedro" })).toHaveCount(0);
    await expect(page.getByText("1 retenção encontrada")).toBeAttached();
  });

  test("goes from the withholdings to the registry with the keyboard", async ({ page }) => {
    test.slow();
    await openWithholdings(page, "/financeiro/impostos-retidos");

    await skipToContent(page);
    await tabTo(page, page.getByRole("link", { name: "Impostos cadastrados" }));
    await page.keyboard.press("Enter");

    await page.waitForURL(`**${LIST}`);
    await expect(page.getByRole("heading", { level: 1, name: "Impostos retidos" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Impostos cadastrados" })).toHaveAttribute("aria-current", "page");
  });

  test("shows the server failure with a retry that loads the rows", { tag: "@visual" }, async ({ page }) => {
    let failing = true;
    await openWithholdings(page, "/financeiro/impostos-retidos", {
      "GET /purchase-withholdings": () =>
        failing
          ? { status: 500, body: errorBody("internal", INTERNAL_TEXT) }
          : {
              status: 200,
              body: {
                data: [],
                meta: { page: 1, per_page: 20, total: 0, totals: [] },
              },
            },
    });

    await expect(page.getByText(INTERNAL_TEXT)).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    failing = false;
    await page.getByRole("button", { name: "Tentar de novo" }).click();
    await expect(page.getByRole("heading", { name: "Nenhum imposto retido neste período" })).toBeVisible();
  });
});
