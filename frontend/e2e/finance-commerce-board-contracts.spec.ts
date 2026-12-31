import { expect, test } from "@playwright/test";

import { CONTRACT_ID, SALE_CONTRACT_ID, SOY_ID } from "@/features/finance/test/factories";

import {
  DATASETS,
  LONG,
  errorBody,
  expectAccessible,
  expectReachable,
  id,
  memberWith,
  onPhone,
  open,
  pageOf,
} from "./finance-commerce-world";
import { continueTo, nextNumberReads } from "./finance-brokerage-world";
import { wcagViolations } from "./support/axe";

for (const dataset of DATASETS) {
  test.describe(`Lousa with ${dataset.name}`, () => {
    test("explains a company that never posted a lousa", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/lousa", dataset, { "GET /board-prices": () => ({ status: 200, body: pageOf([]) }) });
      await expect(page.getByRole("heading", { name: "Nenhuma lousa lançada" })).toBeVisible();
      await expect(
        page.getByText(
          "A lousa é o preço por saca que a companhia paga pelo grão. Lance a lousa de cada grão para que as compras tomem o preço do dia.",
        ),
      ).toBeVisible();
      await expectAccessible(page);
    });

    test("tells the filtered history from the lousa in effect", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/lousa?produto=${SOY_ID}&periodo=hoje`, dataset, (world) => ({
        "GET /board-prices": (request) => {
          const query = new URL(request.url()).searchParams;
          if (query.has("in_effect_at")) return { status: 200, body: pageOf(world.boardPrices.slice(0, 1)) };
          return { status: 200, body: pageOf([]) };
        },
      }));
      await expect(page.getByRole("heading", { name: "Nada encontrado" })).toBeVisible();
      await expect(page.getByRole("heading", { level: 2, name: "Em vigor agora" })).toBeVisible();
      await expectAccessible(page);
    });

    test("shows the error of the history with a way to try again", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/lousa", dataset, (world) => ({
        "GET /board-prices": (request) => {
          const query = new URL(request.url()).searchParams;
          if (query.has("in_effect_at")) return { status: 200, body: pageOf(world.boardPrices.slice(0, 1)) };
          return { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") };
        },
      }));
      // A 500 is retried twice (lib/query-client.ts shouldRetry, 1 s + 2 s backoff) before the error shows.
      await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible({ timeout: 15_000 });
      await expect(page.getByRole("button", { name: "Tentar de novo" })).toBeVisible();
      await expectAccessible(page);
    });

    test("shows the lousa read only to a member who can only read it", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/lousa", dataset, {}, { company: memberWith("board_price:read") });
      await expect(page.getByRole("heading", { level: 2, name: "Histórico" })).toBeVisible();
      await expect(page.getByRole("button", { name: "Lançar lousa" })).toHaveCount(0);
      await expect(page.getByRole("button", { name: /^Atualizar a lousa/ })).toHaveCount(0);
      await expectAccessible(page);
    });

    test("keeps the post dialog readable with the past alert, the difference and the conflict", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/lousa", dataset, {
        "POST /board-prices": () => ({
          status: 409,
          body: errorBody("board_price_exists", "Já existe uma lousa deste produto valendo a partir desse momento."),
        }),
      });
      await page.getByRole("button", { name: "Lançar lousa" }).first().click();
      const dialog = page.getByRole("dialog", { name: "Lançar lousa" });
      await expect(dialog.getByRole("combobox", { name: "Produto" })).toBeFocused();
      await dialog.getByRole("combobox", { name: "Produto" }).click();
      await page.getByRole("option").first().click();
      await dialog.getByRole("textbox", { name: "Preço por saca" }).pressSequentially("12000");
      await expect(dialog.getByText(/^Agora vale R\$.*A mudança é de/).first()).toBeVisible();
      await dialog.getByRole("textbox", { name: "Hora" }).fill("00:00");
      await expect(
        dialog.getByText(
          "Este preço vale a partir de um horário que já passou. As compras e vendas já feitas continuam com o preço que usaram.",
        ),
      ).toBeVisible();
      await expect(
        dialog.getByText(
          "As vendas sem preço feitas a partir do momento desta lousa passam a ter preço: as feitas a produtores e as de contrato pela lousa do dia. As outras não mudam.",
        ),
      ).toBeVisible();
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);

      await dialog.getByRole("button", { name: "Lançar lousa", exact: true }).click();
      await expect(
        dialog.getByText("Já existe uma lousa deste produto valendo a partir desse momento."),
      ).toBeVisible();
      await expect(dialog.getByText("Mude a hora.")).toBeVisible();
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);
      await expect(dialog.getByRole("textbox", { name: "Preço por saca" })).toHaveValue(/12\.000,00|120,00/);
    });

    test("keeps the remove confirmation and the refusal of a lousa in use inside the screen", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/lousa", dataset, {
        "DELETE /board-prices/*": () => ({
          status: 422,
          body: errorBody("board_price_in_use", "A lousa já foi usada por uma compra ou venda e não pode ser removida."),
        }),
      });
      await page.getByRole("button", { name: /^Ações da lousa de / }).first().click();
      await page.getByRole("menuitem", { name: "Remover" }).click();
      const confirm = page.getByRole("alertdialog", { name: /^Remover a lousa de / });
      await expectReachable(page, confirm);
      expect(await wcagViolations(page)).toEqual([]);
      await confirm.getByRole("button", { name: "Remover" }).click();
      await expect(
        confirm.getByText(
          "Uma compra ou venda já usou este preço. Para corrigir o preço de agora, lance uma lousa nova.",
        ),
      ).toBeVisible();
      await expectReachable(page, confirm);
      expect(await wcagViolations(page)).toEqual([]);
    });
  });

  test.describe(`Contratos with ${dataset.name}`, () => {
    test("says there is no contract at all, and then that none is open", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/contratos", dataset, { "GET /contracts": () => ({ status: 200, body: pageOf([]) }) });
      await expect(page.getByRole("heading", { name: "Nenhum contrato cadastrado" })).toBeVisible();
      await expectAccessible(page);

      await open(page, "/comercial/contratos", dataset, (world) => ({
        "GET /contracts": (request) => {
          const query = new URL(request.url()).searchParams;
          if (query.get("per_page") === "1") return { status: 200, body: { data: world.contracts.slice(0, 1), meta: { page: 1, per_page: 1, total: 5 } } };
          return { status: 200, body: pageOf([]) };
        },
      }));
      await expect(page.getByRole("heading", { name: "Nenhum contrato aberto" })).toBeVisible();
      await expect(page.getByText("Os contratos encerrados aparecem em “Situação: Todos”.")).toBeVisible();
      await expectAccessible(page);
    });

    test("says nothing matches a filter and opens the filters on a phone", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/contratos?tipo=sale", dataset, { "GET /contracts": () => ({ status: 200, body: pageOf([]) }) });
      await expect(page.getByRole("heading", { name: "Nada encontrado" })).toBeVisible();
      await expectAccessible(page);
      if (onPhone(page)) {
        await page.getByRole("button", { name: /^Mais filtros/ }).click();
        const sheet = page.getByRole("dialog");
        await expect(sheet).toBeVisible();
        await expectReachable(page, sheet);
        expect(await wcagViolations(page)).toEqual([]);
      }
    });

    test("lists the contracts and opens every row menu inside the screen", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/contratos", dataset);
      await expect(page.getByText("6 contratos", { exact: true })).toBeVisible();
      await expectAccessible(page);
      const menus = page.getByRole("button", { name: `Ações do contrato com ${dataset.partner}` });
      const count = await menus.count();
      expect(count).toBeGreaterThan(2);
      for (const index of [0, 1, 3]) {
        await menus.nth(index).click();
        await expectReachable(page, page.getByRole("menu"));
        await page.keyboard.press("Escape");
        await expect(page.getByRole("menu")).toBeHidden();
      }
    });

    test("opens the close and the remove confirmations of a contract from its row", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/contratos", dataset, {
        "DELETE /contracts/*": () => ({
          status: 422,
          body: errorBody("contract_in_use", "O contrato já tem compras, vendas ou fixações e não pode ser removido."),
        }),
      });
      await page.getByRole("button", { name: `Ações do contrato com ${dataset.partner}` }).nth(1).click();
      await page.getByRole("menuitem", { name: "Encerrar contrato" }).click();
      const close = page.getByRole("alertdialog");
      await expect(close).toContainText(/^Encerrar o contrato de compra com /);
      await expectReachable(page, close);
      expect(await wcagViolations(page)).toEqual([]);
      await close.getByRole("button", { name: "Cancelar" }).click();

      await page.getByRole("button", { name: `Ações do contrato com ${dataset.partner} Sem Uso` }).click();
      await page.getByRole("menuitem", { name: /^Remover/ }).click();
      const remove = page.getByRole("alertdialog");
      await expect(remove).toContainText(/^Remover o contrato de compra com /);
      await remove.getByRole("textbox", { name: "Motivo" }).fill("Digitado duas vezes.");
      await expectReachable(page, remove);
      expect(await wcagViolations(page)).toEqual([]);
      await remove.getByRole("button", { name: "Remover" }).click();
      const steps = page.getByRole("alertdialog", { name: "Ainda não dá para remover" });
      await expect(
        steps.getByText("O contrato já tem compras, vendas ou fixações e não pode ser removido."),
      ).toBeVisible();
      await expectReachable(page, steps);
      expect(await wcagViolations(page)).toEqual([]);
    });

    test("shows a closed contract as history, without actions", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/contratos/${id(3)}`, dataset);
      await expect(page.getByRole("heading", { level: 1, name: `Contrato de compra · ${dataset.partner}` })).toBeVisible();
      await expect(
        page.getByText(
          "Este contrato foi encerrado em 20/03/2026. Ele não recebe mais entregas, fixações nem ligações. O que foi feito continua aqui.",
        ),
      ).toBeVisible();
      await expect(page.getByRole("button", { name: "Registrar compra" })).toHaveCount(0);
      await expect(page.getByRole("link", { name: "Registrar compra" })).toHaveCount(0);
      await expect(page.getByRole("link", { name: "Editar" })).toHaveCount(0);
      await expectAccessible(page);
    });

    test("warns about a fixed date that passed and deliveries above the contract", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/contratos/${id(4)}`, dataset);
      await expect(page.getByText(/^A data de vencimento do contrato \(01\/01\/2020\) já passou\./)).toBeVisible();
      await expect(page.getByText("As entregas passam do que o contrato prevê em 150,00 sc.")).toBeVisible();
      await expect(page.getByText("O prazo de entrega passou.")).toBeVisible();
      await expectAccessible(page);
    });

    test("shows a purchase contract a fixar with its purchases as fixations", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/contratos/${id(2)}`, dataset);
      await expect(page.getByRole("heading", { level: 2, name: "Fixações" })).toBeVisible();
      await expect(page.getByText("Fixado e entregue")).toBeVisible();
      await expectAccessible(page);
    });

    test("keeps the dialogs of a sale contract inside the screen", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, dataset, {
        "DELETE /fixations/*": () => ({
          status: 422,
          body: errorBody("title_has_settlements", "A conta já tem baixas. Estorne as baixas antes."),
        }),
      });
      await expect(page.getByRole("heading", { level: 2, name: "Fixações" })).toBeVisible();
      await page.getByRole("button", { name: /^Remover a fixação de / }).last().click();
      const confirm = page.getByRole("alertdialog");
      await expectReachable(page, confirm);
      expect(await wcagViolations(page)).toEqual([]);
      await confirm.getByRole("textbox", { name: /Motivo da remoção/ }).fill("Preço digitado errado.");
      await confirm.getByRole("button", { name: "Remover" }).click();
      await expect(confirm.getByText("A conta já tem baixas. Estorne as baixas antes.")).toBeVisible();
      await expectReachable(page, confirm);
      expect(await wcagViolations(page)).toEqual([]);
    });

    test("changes the quantity of a link and asks before removing it", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, dataset);
      await page.getByRole("button", { name: `Ações da ligação com ${dataset.partner}` }).click();
      await page.getByRole("menuitem", { name: "Alterar a quantidade" }).click();
      const dialog = page.getByRole("dialog", { name: "Alterar a quantidade da ligação" });
      await expect(dialog.getByRole("textbox", { name: "Quantidade ligada" })).toBeFocused();
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);
      await page.keyboard.press("Escape");
      await expect(dialog).toBeHidden();

      await page.getByRole("button", { name: `Ações da ligação com ${dataset.partner}` }).click();
      await page.getByRole("menuitem", { name: "Remover a ligação" }).click();
      const confirm = page.getByRole("alertdialog");
      await expect(confirm).toContainText("Estoque, compras, vendas e contas não mudam.");
      await expectReachable(page, confirm);
      expect(await wcagViolations(page)).toEqual([]);
    });

    test("tells a member who may not read the lists inside the contract", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, dataset, {}, { company: memberWith("contract:read") });
      await expect(page.getByText("Você não tem permissão para ver as fixações.")).toBeVisible();
      await expect(page.getByText("Você não tem permissão para ver as ligações.")).toBeVisible();
      await expect(page.getByText("Você não tem permissão para ver as entregas.")).toBeVisible();
      await expectAccessible(page);
    });

    test("keeps the new contract form inside the screen with the sentence of the payment", { tag: "@visual" }, async ({ page }) => {
      test.slow(); // six axe scans of the form (~6 s each under load) outlast the 30 s default
      await open(page, "/comercial/contratos/novo?tipo=sale", dataset, nextNumberReads);
      await expect(page.getByRole("heading", { level: 1, name: "Novo contrato" })).toBeVisible();
      await expectAccessible(page);
      await page.getByRole("combobox", { name: "Comprador" }).click();
      await page.getByRole("option").first().click();
      await page.getByRole("combobox", { name: "Produto", exact: true }).click();
      await page.getByRole("option").first().click();
      await expect(page.getByRole("combobox", { name: "Safra" })).toContainText(`${dataset.product} 2025/26`);
      await continueTo(page, "Quantidade e preço");
      await page.getByRole("textbox", { name: "Quantidade" }).fill("500");
      await page.getByRole("radio", { name: "A fixar" }).check();
      await expectAccessible(page);
      await continueTo(page, "Pagamento");
      await page.getByRole("radio", { name: "Por fixação" }).check();
      await page.getByRole("textbox", { name: "Dias" }).fill("10");
      await expect(page.getByText("Cada fixação gera uma cobrança, 10 dias depois dela.").first()).toBeVisible();
      await expectAccessible(page);
      await page.getByRole("radio", { name: "A prazo" }).check();
      await page.getByRole("radio", { name: "Numa data fixa" }).check();
      await page.getByRole("textbox", { name: "Data de vencimento" }).fill("10/05/2027");
      await expect(
        page.getByText("Se a data já tiver passado quando a entrega acontecer, a conta vence no dia da entrega."),
      ).toBeVisible();
      await expectAccessible(page);
      await continueTo(page, "Troca por insumos (opcional)");
      await continueTo(page, "Entrega");
      await page.getByRole("textbox", { name: /Observações/ }).fill(dataset.notes);
      await expectAccessible(page);
    });

    test("keeps a new contract by value inside the screen, up to the sentence of the payment", { tag: "@visual" }, async ({ page }) => {
      test.slow();
      await open(page, "/comercial/contratos/novo?tipo=sale", dataset, nextNumberReads);
      await page.getByRole("combobox", { name: "Comprador" }).click();
      await page.getByRole("option").first().click();
      await page.getByRole("combobox", { name: "Produto", exact: true }).click();
      await page.getByRole("option").first().click();
      await expect(page.getByRole("combobox", { name: "Safra" })).toContainText(`${dataset.product} 2025/26`);
      await continueTo(page, "Quantidade e preço");
      await page.getByRole("radio", { name: "Valor em reais" }).check();
      await expect(page.getByRole("textbox", { name: "Quantidade" })).toHaveCount(0);
      await page.getByRole("textbox", { name: "Valor do contrato" }).fill("100000,00");
      await page.getByRole("radio", { name: "Lousa do dia" }).check();
      await page.getByRole("textbox", { name: "Adicional por saca" }).fill("2,00");
      await expectAccessible(page);
      await continueTo(page, "Pagamento");
      await expect(page.getByRole("radio", { name: "Por fixação" })).toHaveCount(0);
      await page.getByRole("radio", { name: "Sobre rodas" }).check();
      await expect(
        page.getByText("Cada venda usa a lousa do dia mais R$ 2,00 por saca e é cobrada no dia dela.").first(),
      ).toBeVisible();
      await expectAccessible(page);
    });

    test("keeps the edit form of a contract in use inside the screen", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/contratos/${SALE_CONTRACT_ID}/editar`, dataset);
      await expect(page.getByText("Não podem mudar depois do cadastro.")).toBeVisible();
      await expect(page.getByText("Já há entregas ou fixações neste contrato.").first()).toBeVisible();
      await expectAccessible(page);
    });

    test("opens a closed contract read only in the edit form", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/contratos/${id(3)}/editar`, dataset);
      await expect(
        page.getByText("Este contrato foi encerrado em 20/03/2026. Ele não pode mais ser alterado."),
      ).toBeVisible();
      await expect(page.getByRole("button", { name: "Salvar" })).toHaveCount(0);
      await expectAccessible(page);
    });
  });
}

test.describe("Comercial: the document titles of the lousa and the contracts", () => {
  test("names the tab after the lousa and the contract", async ({ page }) => {
    // Several page loads with an axe pass each: over the 30 s default under load.
    test.slow();
    await open(page, "/comercial/lousa", LONG);
    await expect(page).toHaveTitle("Lousa · SCVC Sistemas");
    await page.goto(`/comercial/contratos/${CONTRACT_ID}`);
    await expect(page).toHaveTitle(`Contrato de compra · ${LONG.partner} · SCVC Sistemas`);
    await page.goto("/comercial/contratos/novo");
    await expect(page).toHaveTitle("Novo contrato · SCVC Sistemas");
    await page.goto(`/comercial/compras/${id(10)}`);
    await expect(page).toHaveTitle(`Compra de ${LONG.product} · SCVC Sistemas`);
    await page.goto(`/comercial/vendas/${id(22)}`);
    await expect(page).toHaveTitle(`Venda de ${LONG.product} · SCVC Sistemas`);
    await page.goto(`/comercial/retiradas/${id(30)}`);
    await expect(page).toHaveTitle(`Retirada de ${LONG.product} · SCVC Sistemas`);
    await page.goto("/comercial/compras/nova");
    await expect(page).toHaveTitle("Registrar compra · SCVC Sistemas");
  });
});
