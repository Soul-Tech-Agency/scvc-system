import { expect, test } from "@playwright/test";

import { SOY_ID, aBrokerage } from "@/features/finance/test/factories";

import {
  BROKER_ID,
  INTERNAL_TEXT,
  UNBROKEN_BROKER,
  SALE_CONTRACT_ID,
  brokerNameOf,
  brokeredSale,
  commissionRows,
  numberedPurchase,
  openBrokerage,
  openSessionEnding,
  unnumbered,
  walkToExtras,
} from "./finance-brokerage-world";
import { DATASETS, SHORT, errorBody, expectAccessible, expectReachable, memberWith, pageOf } from "./finance-commerce-world";
import { wcagViolations } from "./support/axe";
import { chooseFirstOption } from "./support/combobox";
import { skipToContent, tabTo } from "./support/keyboard";

for (const dataset of DATASETS) {
  const broker = brokerNameOf(dataset);

  test.describe(`Contratos, with the number and the broker, with ${dataset.name}`, () => {
    test("lists the contracts by number with their broker, and searches the whole number on Enter", { tag: "@visual" }, async ({ page }) => {
      test.slow();
      const asked: (string | null)[] = [];
      await openBrokerage(page, "/comercial/contratos", dataset, {
        extra: (world) => ({
          "GET /contracts": (request) => {
            const query = new URL(request.url()).searchParams;
            const wanted = query.get("number");
            asked.push(wanted);
            const rows = [brokeredSale(world), numberedPurchase(world), unnumbered(world)];
            return { status: 200, body: pageOf(wanted ? rows.filter((row) => row.number === wanted) : rows, 20) };
          },
        }),
      });
      await expect(page.getByRole("link", { name: /^004\/2026 · / }).first()).toBeVisible();
      await expect(page.getByRole("link", { name: /^012\/2026 · / }).first()).toBeVisible();
      await expect(page.getByText("sem número").first()).toBeVisible();
      await expect(page.getByText(`Corretor ${broker}`).first()).toBeVisible();
      await expectAccessible(page);

      const search = page.getByRole("textbox", { name: "Buscar contratos pelo número" });
      await expect(search).toHaveAccessibleDescription("Digite o número inteiro, como 004/2026, e tecle Enter.");
      await search.fill("004/2026");
      expect(asked).not.toContain("004/2026");
      await search.press("Enter");
      await expect.poll(() => asked).toContain("004/2026");
      await expect(page).toHaveURL(/numero=004(%2F|\/)2026/);
      await expect(page.getByText("sem número")).toHaveCount(0);
      await expectAccessible(page);
    });

    test("says no contract has the number searched", { tag: "@visual" }, async ({ page }) => {
      await openBrokerage(page, "/comercial/contratos?numero=999%2F2026&situacao=todos", dataset);
      await expect(page.getByRole("heading", { name: "Nada encontrado" })).toBeVisible();
      await expect(page.getByText("Nenhum contrato com o número 999/2026. Digite o número inteiro, como 004/2026.")).toBeVisible();
      await expectAccessible(page);
      await page.getByRole("button", { name: "Limpar filtros" }).first().click();
      await expect(page).not.toHaveURL(/numero=/);
    });

    test("shows the number, the standard, the broker, and the margin after the commission on the contract", { tag: "@visual" }, async ({ page }) => {
      await openBrokerage(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, dataset);
      await expect(
        page.getByRole("heading", { level: 1, name: `Contrato de venda 004/2026 · ${dataset.partner}` }),
      ).toBeVisible();
      await expect(page).toHaveTitle(`Contrato de venda 004/2026 · ${dataset.partner} · SCVC Sistemas`);
      await expect(page.getByRole("heading", { level: 2, name: "Padrão de classificação" })).toBeVisible();
      await expect(page.getByText("Umidade: até 14,00 %")).toBeVisible();
      await expect(page.getByText("Insetos vivos: não permitido")).toBeVisible();
      await expect(page.getByText("Tipo de produto: Declarado Intacta")).toBeVisible();
      await expect(page.getByRole("heading", { level: 2, name: "Corretor e comissão" })).toBeVisible();
      await expect(page.getByText("R$ 0,10 por saca de cada venda")).toBeVisible();
      await expect(page.getByText("R$ 95,75").first()).toBeVisible();
      await expect(page.getByRole("link", { name: "Ver as comissões deste contrato" }).first()).toBeVisible();
      await expect(page.getByText("Margem por saca após a comissão")).toBeVisible();
      await expectAccessible(page);
    });

    test("tells a member without commission:read that the commissions are not for him, and shows no figure of them", { tag: "@visual" }, async ({ page }) => {
      await openBrokerage(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, dataset, {
        company: memberWith("contract:read", "contract_link:read"),
      });
      await expect(page.getByRole("heading", { level: 2, name: "Corretor e comissão" })).toBeVisible();
      await expect(page.getByText("Você não tem permissão para ver as comissões do corretor.")).toBeVisible();
      await expect(page.getByText("Comissões ganhas")).toHaveCount(0);
      await expect(page.getByRole("link", { name: "Ver as comissões deste contrato" })).toHaveCount(0);
      await expect(page.getByRole("button", { name: "Mudar o número" })).toHaveCount(0);
      await expectAccessible(page);
    });

    test("changes the number with the keyboard alone and gives the focus back to the button", { tag: "@visual" }, async ({ page }) => {
      test.slow();
      let body: unknown = null;
      await openBrokerage(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, dataset, {
        extra: (world) => ({
          "PATCH /contracts/*": (request) => {
            body = request.postDataJSON();
            return { status: 200, body: { data: brokeredSale(world) } };
          },
        }),
      });
      const trigger = page.getByRole("button", { name: "Mudar o número" });
      await tabTo(page, trigger);
      await page.keyboard.press("Enter");
      const dialog = page.getByRole("dialog", { name: "Mudar o número do contrato" });
      const field = dialog.getByRole("textbox", { name: "Número do contrato" });
      await expect(field).toBeFocused();
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);
      await page.keyboard.press("ControlOrMeta+A");
      await page.keyboard.type("CT-7781");
      await page.keyboard.press("Enter");
      await expect(page.getByText("Número do contrato alterado.")).toBeVisible();
      await expect(dialog).toHaveCount(0);
      expect(body).toEqual({ number: "CT-7781" });
      await expect(trigger).toBeFocused();
    });

    test("puts a number already used under the field, with the focus on it, and closes with Esc", { tag: "@visual" }, async ({ page }) => {
      await openBrokerage(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, dataset, {
        extra: {
          "PATCH /contracts/*": () => ({
            status: 409,
            body: errorBody("contract_number_in_use", "Já existe um contrato de venda com o número 005/2026."),
          }),
        },
      });
      await page.getByRole("button", { name: "Mudar o número" }).click();
      const dialog = page.getByRole("dialog", { name: "Mudar o número do contrato" });
      const field = dialog.getByRole("textbox", { name: "Número do contrato" });
      await field.fill("005/2026");
      await dialog.getByRole("button", { name: "Salvar número" }).click();
      await expect(dialog.getByText("Já existe um contrato de venda com o número 005/2026.")).toBeVisible();
      await expect(field).toBeFocused();
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);
      await page.keyboard.press("Escape");
      await expect(dialog).toHaveCount(0);
      await expect(page.getByRole("button", { name: "Mudar o número" })).toBeFocused();
    });

    test("sets the date of the broker's payment and says what it does", { tag: "@visual" }, async ({ page }) => {
      let body: unknown = null;
      await openBrokerage(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, dataset, {
        sale: (world) =>
          brokeredSale(world, {
            brokerage: aBrokerage({
              broker_name: broker,
              due_on: null,
              title_id: null,
              title_amount: null,
              title_status: null,
            }),
          }),
        extra: (world) => ({
          "PATCH /contracts/*": (request) => {
            body = request.postDataJSON();
            return { status: 200, body: { data: brokeredSale(world) } };
          },
        }),
      });
      await expect(page.getByText("Sem data", { exact: true })).toBeVisible();
      await page.getByRole("button", { name: `Definir a data de pagamento ao corretor ${broker}` }).click();
      const dialog = page.getByRole("dialog", { name: "Data de pagamento ao corretor" });
      await expect(dialog.getByRole("textbox", { name: "Data de pagamento" })).toBeFocused();
      await dialog.getByRole("textbox", { name: "Data de pagamento" }).fill("30/06/2026");
      await expect(dialog.getByText(/As comissões ganhas somam R\$\s95,75\./).first()).toBeVisible();
      await expectReachable(page, dialog);
      expect(await wcagViolations(page, { exclude: ["[role=tooltip]"] })).toEqual([]);
      await dialog.getByRole("button", { name: "Salvar data" }).click();
      await expect(page.getByText("Data de pagamento definida.")).toBeVisible();
      await expect(dialog).toHaveCount(0);
      expect(body).toEqual({ brokerage: { due_on: "2026-06-30" } });
    });

    test("refuses to remove a contract whose broker's conta has a payment, leading to the conta", { tag: "@visual" }, async ({ page }) => {
      await openBrokerage(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, dataset, {
        sale: (world) => brokeredSale(world, { delivered: 0, covered: 0 }),
        extra: {
          "DELETE /contracts/*": () => ({
            status: 422,
            body: errorBody("title_has_settlements", "A conta já tem baixas. Estorne as baixas antes."),
          }),
        },
      });
      await page.getByRole("button", { name: "Mais ações" }).click();
      await page.getByRole("menuitem", { name: "Remover" }).click();
      const dialog = page.getByRole("alertdialog");
      await expect(dialog).toContainText("O corretor, as comissões e a conta a pagar dele também saem.");
      await dialog.getByRole("button", { name: "Remover" }).click();
      await expect(
        dialog.getByText("A conta a pagar do corretor já tem pagamento. Estorne a baixa dela antes de remover o contrato."),
      ).toBeVisible();
      await expect(dialog.getByRole("link", { name: "Ver a conta a pagar" })).toBeVisible();
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);
    });
  });

  test.describe(`Novo contrato in five steps, with ${dataset.name}`, () => {
    test("suggests the next number on a sale, says it can be changed, and keeps the first step inside the screen", { tag: "@visual" }, async ({ page }) => {
      await openBrokerage(page, "/comercial/contratos/novo", dataset);
      await expect(page.getByRole("heading", { level: 1, name: "Novo contrato" })).toBeVisible();
      await expect(page.getByText("Etapa 1 de 5", { exact: true })).toBeVisible();
      await page.getByRole("radio", { name: "Venda" }).check();
      const number = page.getByRole("textbox", { name: /Número do contrato/ });
      await expect(number).toHaveValue("004/2026");
      await expect(number).toHaveAccessibleDescription(
        "Sugerido pelo sistema. Você pode trocar, por exemplo pelo número do comprador.",
      );
      await expectAccessible(page);
    });

    test("registers a sale contract with a typed number, a broker, and the company's standard, and keeps the broker step inside the screen", { tag: "@visual" }, async ({ page }) => {
      test.slow();
      let body: Record<string, unknown> | null = null;
      const { world } = await openBrokerage(page, "/comercial/contratos/novo", dataset, {
        extra: (current) => ({
          "POST /contracts": (request) => {
            body = request.postDataJSON() as Record<string, unknown>;
            return { status: 201, body: { data: brokeredSale(current) } };
          },
        }),
      });
      await expect(page.getByRole("heading", { level: 1, name: "Novo contrato" })).toBeVisible();
      await page.getByRole("radio", { name: "Venda" }).check();
      await page.getByRole("textbox", { name: /Número do contrato/ }).fill("CT-7781");

      await walkToExtras(page, "Venda", world.harvest.name);
      await page.getByRole("button", { name: "Corretor (opcional)" }).click();
      await page.getByRole("combobox", { name: /^Corretor/ }).click();
      await page.getByRole("option", { name: new RegExp(`^${broker}`) }).click();
      await page.getByRole("textbox", { name: /Comissão por saca/ }).fill("0,10");
      await page.getByRole("textbox", { name: /Data de pagamento ao corretor/ }).fill("30/06/2026");
      await expect(
        page.getByText(`O corretor ${broker} ganha R$ 0,10 por saca de cada venda. A companhia paga em 30/06/2026.`).first(),
      ).toBeVisible();
      await expect(page.getByText("Padrão da companhia aplicado. Você pode mudar só neste contrato.")).toBeVisible();
      await expect(page.getByRole("textbox", { name: "Nome do item 1" })).toHaveValue("Umidade");
      await expectAccessible(page);

      await page.getByRole("button", { name: "Cadastrar contrato" }).click();
      await expect(page.getByText("Contrato 004/2026 cadastrado.")).toBeVisible();
      await expect(page).toHaveURL(new RegExp(`/comercial/contratos/${SALE_CONTRACT_ID}$`));
      expect(body).toMatchObject({
        kind: "sale",
        number: "CT-7781",
        pricing: "fixed",
        price_per_sack: 6_500,
        payment_modality: "on_delivery",
        brokerage: { broker_id: BROKER_ID, rate: { kind: "per_sack", value: 10 }, due_on: "2026-06-30" },
      });
      expect(body).not.toHaveProperty("quality_items");
    });

    test("leaves the number to the API when the suggestion is untouched, and offers no standard on a purchase contract", { tag: "@visual" }, async ({ page }) => {
      let body: Record<string, unknown> | null = null;
      const { world } = await openBrokerage(page, "/comercial/contratos/novo?tipo=purchase", dataset, {
        extra: (current) => ({
          "POST /contracts": (request) => {
            body = request.postDataJSON() as Record<string, unknown>;
            return { status: 201, body: { data: numberedPurchase(current) } };
          },
        }),
      });
      await expect(page.getByRole("textbox", { name: /Número do contrato/ })).toHaveValue("004/2026");
      await walkToExtras(page, "Compra", world.harvest.name);
      await expect(page.getByRole("group", { name: "Padrão de classificação" })).toHaveCount(0);
      await expectAccessible(page);
      await page.getByRole("button", { name: "Cadastrar contrato" }).click();
      await expect(page.getByText("Contrato 012/2026 cadastrado.")).toBeVisible();
      expect(body).not.toHaveProperty("number");
      expect(body).not.toHaveProperty("brokerage");
      expect(body).not.toHaveProperty("quality_items");
    });

    test("goes back to the first step with a number already used, with the focus on the field", { tag: "@visual" }, async ({ page }) => {
      test.slow();
      const { world } = await openBrokerage(page, "/comercial/contratos/novo", dataset, {
        extra: {
          "POST /contracts": () => ({
            status: 409,
            body: errorBody("contract_number_in_use", "Já existe um contrato de venda com o número CT-7781."),
          }),
        },
      });
      await page.getByRole("radio", { name: "Venda" }).check();
      await page.getByRole("textbox", { name: /Número do contrato/ }).fill("CT-7781");
      await walkToExtras(page, "Venda", world.harvest.name);
      await page.getByRole("button", { name: "Cadastrar contrato" }).click();
      await expect(page.getByRole("heading", { level: 2, name: "O contrato" })).toBeVisible();
      await expect(page.getByText("Já existe um contrato de venda com o número CT-7781.")).toBeVisible();
      await expect(page.getByRole("textbox", { name: /Número do contrato/ })).toBeFocused();
      await expectAccessible(page);
    });

    test("keeps the typed commission and says so when the server fails", async ({ page }) => {
      test.slow();
      const { world } = await openBrokerage(page, "/comercial/contratos/novo", dataset, {
        extra: {
          "POST /contracts": () => ({ status: 500, body: errorBody("internal", INTERNAL_TEXT) }),
        },
      });
      await walkToExtras(page, "Venda", world.harvest.name);
      await page.getByRole("button", { name: "Corretor (opcional)" }).click();
      await page.getByRole("combobox", { name: /^Corretor/ }).click();
      await page.getByRole("option", { name: new RegExp(`^${broker}`) }).click();
      await page.getByRole("textbox", { name: /Comissão por saca/ }).fill("0,10");
      await page.getByRole("button", { name: "Cadastrar contrato" }).click();
      await expect(page.getByText(INTERNAL_TEXT)).toBeVisible();
      await expect(page.getByRole("textbox", { name: /Comissão por saca/ })).toHaveValue("0,10");
      await expect(page.getByRole("button", { name: "Cadastrar contrato" })).toBeEnabled();
    });

    test("does not go on with an incomplete first step, with the keyboard alone", async ({ page }) => {
      await openBrokerage(page, "/comercial/contratos/novo?tipo=sale", dataset);
      await expect(page.getByRole("heading", { level: 2, name: "O contrato" })).toBeVisible();
      await tabTo(page, page.getByRole("button", { name: "Continuar" }));
      await page.keyboard.press("Enter");
      await expect(page.getByText("Escolha o comprador.")).toBeVisible();
      await expect(page.getByRole("heading", { level: 2, name: "O contrato" })).toBeVisible();
    });
  });

  test.describe(`Comissões, with ${dataset.name}`, () => {
    test("lists the commissions of every period with the totals, and says what waits for a date", { tag: "@visual" }, async ({ page }) => {
      await openBrokerage(page, "/financeiro/comissoes", dataset);
      await expect(page.getByRole("heading", { level: 1, name: "Comissões" })).toBeVisible();
      await expect(page).toHaveTitle("Comissões · SCVC Sistemas");
      await expect(page.getByText("4 comissões", { exact: true })).toBeVisible();
      await expect(page.getByText("Ganho", { exact: true })).toBeVisible();
      await expect(page.getByText("A pagar, sem data", { exact: true }).first()).toBeVisible();
      await expect(page.getByText("A pagar em 30/06/2026").first()).toBeVisible();
      await expect(page.getByText("Aguardando preço").first()).toBeVisible();
      await expect(page.getByText("Revertida", { exact: true }).first()).toBeVisible();
      await expect(
        page.getByText("Revertida: a entrega foi desfeita depois de a comissão ser paga. O valor continua na conta do corretor, para você acertar à mão."),
      ).toBeVisible();
      await expectAccessible(page);
    });

    test("sets the date of a brokerage from the row's menu", { tag: "@visual" }, async ({ page }) => {
      let body: unknown = null;
      await openBrokerage(page, "/financeiro/comissoes", dataset, {
        sale: (world) =>
          brokeredSale(world, {
            brokerage: aBrokerage({ broker_name: broker, due_on: null, title_id: null, title_amount: null, title_status: null }),
          }),
        extra: (world) => ({
          "GET /commissions": () => ({
            status: 200,
            body: {
              data: commissionRows(world)
                .slice(0, 1)
                .map((row) => ({ ...row, due_on: null, title_id: null, title_status: null })),
              meta: { page: 1, per_page: 20, total: 1, totals: { earned: 5_000, without_due_date: 5_000, open: 0, settled: 0 } },
            },
          }),
          "PATCH /contracts/*": (request) => {
            body = request.postDataJSON();
            return { status: 200, body: { data: brokeredSale(world) } };
          },
        }),
      });
      await page.getByRole("button", { name: `Ações da comissão de ${broker} em 12/03/2026` }).click();
      await page.getByRole("menuitem", { name: "Definir a data de pagamento" }).click();
      const dialog = page.getByRole("dialog", { name: "Data de pagamento ao corretor" });
      await expect(dialog.getByRole("textbox", { name: "Data de pagamento" })).toBeFocused();
      await dialog.getByRole("textbox", { name: "Data de pagamento" }).fill("30/06/2026");
      await expectReachable(page, dialog);
      expect(await wcagViolations(page, { exclude: ["[role=tooltip]"] })).toEqual([]);
      await dialog.getByRole("button", { name: "Salvar data" }).click();
      await expect(page.getByText("Data de pagamento definida.")).toBeVisible();
      expect(body).toEqual({ brokerage: { due_on: "2026-06-30" } });
      await expect(page.getByRole("heading", { level: 1, name: "Comissões" })).toBeFocused();
    });

    test("asks the API for the filters of the URL and names the contract in a chip", { tag: "@visual" }, async ({ page }) => {
      const queries: URLSearchParams[] = [];
      await openBrokerage(page, `/financeiro/comissoes?contrato=${SALE_CONTRACT_ID}&situacao=reverted`, dataset, {
        extra: (world) => ({
          "GET /commissions": (request) => {
            queries.push(new URL(request.url()).searchParams);
            return {
              status: 200,
              body: { data: commissionRows(world).slice(3), meta: { page: 1, per_page: 20, total: 1, totals: { earned: 0, without_due_date: 0, open: 0, settled: 0 } } },
            };
          },
        }),
      });
      await expect(page.getByRole("button", { name: "Só deste contrato: 004/2026 (remover filtro)" })).toBeVisible();
      await expect.poll(() => queries.at(-1)?.get("status")).toBe("reverted");
      expect(queries.at(-1)?.get("contract_id")).toBe(SALE_CONTRACT_ID);
      expect(queries.at(-1)?.has("from")).toBe(false);
      await expectAccessible(page);
    });

    test("shows the forbidden state to a member without commission:read, without asking for the list", { tag: "@visual" }, async ({ page }) => {
      const calls = await openBrokerage(page, "/financeiro/comissoes", dataset, { company: memberWith("contract:read") });
      await expect(page.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeVisible();
      expect(calls.calls.filter((call) => call.startsWith("GET /commissions"))).toEqual([]);
      await expectAccessible(page);
    });

    test("shows a server failure with a retry that loads the list", { tag: "@visual" }, async ({ page }) => {
      let failing = true;
      await openBrokerage(page, "/financeiro/comissoes", dataset, {
        extra: (world) => ({
          "GET /commissions": () =>
            failing
              ? { status: 500, body: errorBody("internal", INTERNAL_TEXT) }
              : {
                  status: 200,
                  body: { data: commissionRows(world), meta: { page: 1, per_page: 20, total: 4, totals: { earned: 9_575, without_due_date: 0, open: 9_575, settled: 0 } } },
                },
        }),
      });
      // A 500 is retried twice (lib/query-client.ts shouldRetry, 1 s + 2 s backoff) before the error shows.
      await expect(page.getByText(INTERNAL_TEXT)).toBeVisible({ timeout: 15_000 });
      await expectAccessible(page);
      failing = false;
      await page.getByRole("button", { name: "Tentar de novo" }).click();
      await expect(page.getByText("4 comissões", { exact: true })).toBeVisible();
    });
  });

  test.describe(`Padrões de classificação, with ${dataset.name}`, () => {
    test("lists the standard of each product with a summary", { tag: "@visual" }, async ({ page }) => {
      await openBrokerage(page, "/comercial/padroes-de-classificacao", dataset);
      await expect(page.getByRole("heading", { level: 1, name: "Padrões de classificação" })).toBeVisible();
      await expect(page.getByRole("link", { name: dataset.product }).first()).toBeVisible();
      await expect(page.getByText("2 itens").first()).toBeVisible();
      await expect(page.getByText(/^Umidade: até 14,00 %; Insetos vivos: não permitido/).first()).toBeVisible();
      await expectAccessible(page);
    });

    test("says there is no standard yet and offers to define one", { tag: "@visual" }, async ({ page }) => {
      await openBrokerage(page, "/comercial/padroes-de-classificacao", dataset, {
        extra: { "GET /quality-standards": () => ({ status: 200, body: pageOf([]) }) },
      });
      await expect(page.getByRole("heading", { name: "Nenhum padrão de classificação" })).toBeVisible();
      await expect(page.getByRole("link", { name: "Definir padrão" })).toBeVisible();
      await expectAccessible(page);
    });

    test("defines the standard of a product from the laudo's items and saves it in order", { tag: "@visual" }, async ({ page }) => {
      test.slow();
      let body: unknown = null;
      await openBrokerage(page, "/comercial/padroes-de-classificacao/novo", dataset, {
        extra: {
          "GET /quality-standards": () => ({ status: 200, body: pageOf([]) }),
          "PATCH /quality-standards/*": (request) => {
            body = request.postDataJSON();
            return { status: 200, body: { data: { product_id: SOY_ID, product_name: dataset.product, items: [] } } };
          },
        },
      });
      await expect(page.getByRole("heading", { level: 1, name: "Novo padrão" })).toBeVisible();
      await chooseFirstOption(page, page.getByRole("combobox", { name: "Produto" }));
      await page.getByRole("button", { name: "Adicionar do laudo" }).click();
      await page.getByRole("option", { name: "Umidade" }).click();
      await page.getByRole("option", { name: "Insetos (sim/não)" }).click();
      await page.getByRole("button", { name: "Adicionar 2 itens" }).click();
      await expect(page.getByRole("dialog", { name: "Adicionar do laudo" })).toBeHidden();
      const limit = page.getByRole("textbox", { name: "Limite do item 1" });
      await expect(limit).toBeFocused();
      await page.keyboard.type("14");
      await expect(limit).toHaveValue("14");
      await page.getByRole("combobox", { name: "Permitido no item 2" }).click();
      await page.getByRole("option", { name: "Não" }).click();
      await expectAccessible(page);
      await page.getByRole("button", { name: "Salvar padrão" }).click();
      await expect(page.getByText("Padrão salvo.")).toBeVisible();
      await expect(page).toHaveURL(/\/comercial\/padroes-de-classificacao$/);
      expect(body).toEqual({
        items: [
          { name: "Umidade", limit: { kind: "maximum", value: "14.00", unit: "percent" } },
          { name: "Insetos (sim/não)", limit: { kind: "yes_no", allowed: false } },
        ],
      });
    });

    test("reorders the items of a standard with the keyboard alone, and the focus follows the item", { tag: "@visual" }, async ({ page }) => {
      test.slow();
      await openBrokerage(page, `/comercial/padroes-de-classificacao/${SOY_ID}`, dataset);
      await expect(page.getByRole("textbox", { name: "Nome do item 2" })).toBeVisible();
      const down = page.getByRole("button", { name: "Descer o item 1" });
      await skipToContent(page);
      await tabTo(page, down);
      await page.keyboard.press("Enter");
      await expect(page.getByText("Item 1 movido para a posição 2 de 2.")).toBeAttached();
      await expect(page.getByRole("textbox", { name: "Nome do item 1" })).toHaveValue("Insetos vivos");
      await expect(page.getByRole("button", { name: "Subir o item 2" })).toBeFocused();
      await expectAccessible(page);
    });

    test("shows the standard as text to a member who may only read it", { tag: "@visual" }, async ({ page }) => {
      await openBrokerage(page, `/comercial/padroes-de-classificacao/${SOY_ID}`, dataset, {
        company: memberWith("quality_standard:read"),
      });
      await expect(page.getByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeVisible();
      await expect(page.getByText("Umidade: até 14,00 %")).toBeVisible();
      await expect(page.getByRole("button", { name: "Salvar padrão" })).toHaveCount(0);
      await expectAccessible(page);
    });
  });
}

test.describe("A long broker's name stays inside the screen", () => {
  test("keeps an unbroken broker's name inside the screen in the commission sentence of the form", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    const { world } = await openBrokerage(page, "/comercial/contratos/novo", UNBROKEN_BROKER);
    await walkToExtras(page, "Venda", world.harvest.name);
    await page.getByRole("button", { name: "Corretor (opcional)" }).click();
    await page.getByRole("combobox", { name: /^Corretor/ }).click();
    await page.getByRole("option", { name: new RegExp(`^${brokerNameOf(UNBROKEN_BROKER)}`) }).click();
    await page.getByRole("textbox", { name: /Comissão por saca/ }).fill("0,10");
    await expect(page.getByText(/^O corretor Corretora.* ganha R\$\s0,10 por saca de cada venda\./).first()).toBeVisible();
    await expectAccessible(page);
  });

  test("keeps an unbroken broker's name inside the date dialog", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    await openBrokerage(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, UNBROKEN_BROKER, {
      sale: (world) =>
        brokeredSale(world, {
          brokerage: aBrokerage({
            broker_name: brokerNameOf(UNBROKEN_BROKER),
            due_on: null,
            title_id: null,
            title_amount: null,
            title_status: null,
          }),
        }),
    });
    await page.getByRole("button", { name: `Definir a data de pagamento ao corretor ${brokerNameOf(UNBROKEN_BROKER)}` }).click();
    const dialog = page.getByRole("dialog", { name: "Data de pagamento ao corretor" });
    await page.mouse.move(0, 0);
    await dialog.getByRole("textbox", { name: "Data de pagamento" }).fill("30/06/2026");
    await expect(dialog.getByText(/As comissões ganhas somam R\$\s95,75\./).first()).toBeVisible();
    await expectReachable(page, dialog);
    const box = await dialog.getByText(/As comissões ganhas somam R\$\s95,75\./).first().boundingBox();
    const dialogBox = await dialog.boundingBox();
    expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual((dialogBox?.x ?? 0) + (dialogBox?.width ?? 0) + 0.5);
    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("The editor of the standard's items is readable at every width", () => {
  test("keeps the limit of an item wide enough to read what is typed, on the contract and on the standard", async ({ page }) => {
    const { world } = await openBrokerage(page, "/comercial/contratos/novo", SHORT);
    await walkToExtras(page, "Venda", world.harvest.name);
    const onContract = page.getByRole("textbox", { name: "Limite do item 1" });
    await expect(onContract).toBeVisible();
    expect((await onContract.boundingBox())?.width ?? 0, "the limit on the contract form").toBeGreaterThanOrEqual(64);

    await openBrokerage(page, `/comercial/padroes-de-classificacao/${SOY_ID}`, SHORT);
    const onStandard = page.getByRole("textbox", { name: "Limite do item 1" });
    await expect(onStandard).toBeVisible();
    expect((await onStandard.boundingBox())?.width ?? 0, "the limit on the standard form").toBeGreaterThanOrEqual(64);
  });
});

test.describe("Comissões and the session", () => {
  const lost = () => ({
    status: 401,
    body: errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."),
  });

  test("sends a 401 on the list to /entrar and keeps the path to come back", async ({ page }) => {
    await openSessionEnding(page, "/financeiro/comissoes", SHORT, { "GET /commissions": lost });
    await expect(page).toHaveURL(/\/entrar\?retorno=%2Ffinanceiro%2Fcomissoes&motivo=sessao$/);
  });

  test("sends a 401 on changing a number to /entrar", async ({ page }) => {
    await openSessionEnding(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, SHORT, { "PATCH /contracts/*": lost });
    await page.getByRole("button", { name: "Mudar o número" }).click();
    const dialog = page.getByRole("dialog", { name: "Mudar o número do contrato" });
    await dialog.getByRole("textbox", { name: "Número do contrato" }).fill("CT-1");
    await dialog.getByRole("button", { name: "Salvar número" }).click();
    await expect(page).toHaveURL(new RegExp(`/entrar\\?retorno=%2Fcomercial%2Fcontratos%2F${SALE_CONTRACT_ID}&motivo=sessao$`));
  });

  test("sends a 401 on registering a contract to /entrar with the form's address", async ({ page }) => {
    test.slow();
    const world = await openSessionEnding(page, "/comercial/contratos/novo?tipo=sale", SHORT, { "POST /contracts": lost });
    await walkToExtras(page, "Venda", world.harvest.name);
    await page.getByRole("button", { name: "Cadastrar contrato" }).click();
    await expect(page).toHaveURL(/\/entrar\?retorno=%2Fcomercial%2Fcontratos%2Fnovo%3Ftipo%3Dsale(%26etapa%3D\d+)?&motivo=sessao$/);
  });
});

test.describe("The new screens reflow at 320 px (WCAG 1.4.10)", () => {
  test.use({ viewport: { width: 320, height: 640 } });

  const ROUTES: ReadonlyArray<readonly [string, string]> = [
    ["/financeiro/comissoes", "Comissões"],
    ["/comercial/padroes-de-classificacao", "Padrões de classificação"],
    ["/comercial/padroes-de-classificacao/novo", "Novo padrão"],
    [`/comercial/padroes-de-classificacao/${SOY_ID}`, ""],
    [`/comercial/contratos/${SALE_CONTRACT_ID}`, ""],
    [`/comercial/contratos/${SALE_CONTRACT_ID}/editar`, ""],
    ["/comercial/contratos/novo?tipo=sale", "Novo contrato"],
  ];

  for (const [path, heading] of ROUTES) {
    test(`keeps ${path} inside the screen`, { tag: "@visual" }, async ({ page }) => {
      await openBrokerage(page, path, DATASETS[1] ?? SHORT);
      await expect(page.getByRole("heading", { level: 1, name: heading || undefined })).toBeVisible();
      await expectAccessible(page);
    });
  }
});

