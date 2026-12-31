import { expect, test } from "@playwright/test";

import { CONTRACT_ID, SALE_ID, TICKET_ID, WITHDRAWAL_ID } from "@/features/finance/test/factories";
import { anInvoice, anInvoicePreview, anIssue, errorBody, pageOf } from "@/test/factories";

import {
  DATASETS,
  SHORT,
  expectAccessible,
  expectReachable,
  id,
  memberWith,
  onPhone,
  open,
} from "./finance-commerce-world";
import { wcagViolations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { answerNote } from "./support/producer-note";

for (const dataset of DATASETS) {
  test.describe(`Compras with ${dataset.name}`, () => {
    test("says the period is empty and opens the period filter from the empty state", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/compras", dataset, {
        "GET /purchases": () => ({ status: 200, body: pageOf([]) }),
      });
      await expect(page.getByRole("heading", { name: "Nenhuma compra neste período" })).toBeVisible();
      await expectAccessible(page);
      await page.getByRole("button", { name: "Mudar o período" }).click();
      const popover = page.getByRole("dialog");
      await expectReachable(page, popover);
      expect(await wcagViolations(page)).toEqual([]);
    });

    test("says nothing matches a filter and clears it", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/compras?situacao=canceled", dataset, {
        "GET /purchases": () => ({ status: 200, body: pageOf([]) }),
      });
      await expect(page.getByRole("heading", { name: "Nada encontrado" })).toBeVisible();
      await expectAccessible(page);
      await page.getByRole("button", { name: "Limpar filtros" }).last().click();
      await expect(page).not.toHaveURL(/situacao=/);
    });

    test("lists every kind of purchase and keeps every row menu inside the screen", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/compras", dataset);
      await expect(page.getByText("9 compras", { exact: true })).toBeVisible();
      await expectAccessible(page);
      const menus = page.getByRole("button", { name: `Ações da compra de ${dataset.partner}` });
      const count = await menus.count();
      for (let index = 0; index < count; index += 1) {
        await menus.nth(index).click();
        await expectReachable(page, page.getByRole("menu"));
        await page.keyboard.press("Escape");
      }
    });

    test("opens the filters of a phone and the chip of a contract", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/compras?contrato=${CONTRACT_ID}`, dataset);
      await expect(page.getByRole("button", { name: /^Só deste contrato: .* \(remover filtro\)$/ })).toBeVisible();
      await expectAccessible(page);
      if (onPhone(page)) {
        await page.getByRole("button", { name: /^Filtros/ }).click();
        await expectReachable(page, page.getByRole("dialog"));
        expect(await wcagViolations(page)).toEqual([]);
      }
    });

    for (const [label, purchase, expected] of [
      ["a priced purchase by the lousa with its origin", id(10), "Situação: Precificada"],
      ["a purchase without price whose grain already moved", id(11), "Situação: Sem preço"],
      ["a purchase that waits for the stock", id(12), "Situação: Sem preço"],
      ["a purchase the stock refused", id(13), "Situação: Cancelada"],
      ["a purchase refused for an unknown cause", id(14), "Situação: Cancelada"],
      ["a purchase undone by the stock", id(15), "Situação: Cancelada"],
      ["a purchase kept as Desfeita", id(16), "Situação: Desfeita"],
      ["a priced purchase whose conta has a baixa", id(17), "Situação: Precificada"],
    ] as const) {
      test(`shows ${label}`, { tag: "@visual" }, async ({ page }) => {
        await open(page, `/comercial/compras/${purchase}`, dataset);
        await expect(page.getByRole("heading", { level: 2, name: expected })).toBeVisible();
        await expect(page.getByRole("heading", { level: 2, name: "Notas fiscais" })).toBeVisible();
        await expectAccessible(page);
      });
    }

    test("says the cause of a refusal and its code when unknown", async ({ page }) => {
      await open(page, `/comercial/compras/${id(14)}`, dataset);
      await expect(
        page.getByText("O estoque recusou esta compra. O estoque recusou a compra."),
      ).toBeVisible();
      await expect(page.getByText("Código: strange_code_from_the_stock_module")).toBeVisible();
      await page.goto(`/comercial/compras/${id(13)}`);
      await expect(
        page.getByText("O estoque recusou esta compra. O produtor não tinha mais essa quantidade no estoque."),
      ).toBeVisible();
      await expect(page.getByRole("link", { name: "Registrar compra" }).first()).toBeVisible();
    });

    test("keeps the price dialog readable in contract mode and with the refusal of a purchase already priced", { tag: "@visual" }, async ({
      page,
    }) => {
      await open(page, `/comercial/compras/${id(11)}`, dataset, {
        "PATCH /purchases/*": () => ({
          status: 422,
          body: errorBody("purchase_not_pending", "Esta compra já tem preço ou foi cancelada."),
        }),
      });
      await page.getByRole("status").getByRole("button", { name: "Definir preço" }).click();
      const dialog = page.getByRole("dialog", { name: /^Definir o preço da compra de / });
      await dialog.getByRole("radio", { name: "Por um contrato" }).check();
      await dialog.getByRole("combobox", { name: "Contrato" }).click();
      await expect(page.getByRole("option").first()).toBeVisible();
      expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
      await page.getByRole("option").first().click();
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);
      await dialog.getByRole("radio", { name: "Pela lousa do dia" }).check();
      await dialog.getByRole("button", { name: "Definir preço" }).click();
      await expect(dialog.getByText("Esta compra já tem preço ou foi cancelada.")).toBeVisible();
      await expect(dialog.getByRole("button", { name: "Atualizar" })).toBeVisible();
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);
    });

    test("warns about the baixa inside the reverse dialog", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/compras/${id(17)}`, dataset);
      await expect(
        page.getByText(
          "A conta a pagar desta compra tem baixa. Estorne a baixa antes: com baixa, a compra não é desfeita.",
        ),
      ).toBeVisible();
      await page.getByRole("button", { name: "Estornar compra" }).click();
      const confirm = page.getByRole("alertdialog");
      await expectReachable(page, confirm);
      expect(await wcagViolations(page)).toEqual([]);
    });

    test("shows a member who can only read a purchase without the actions", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/compras/${id(11)}`, dataset, {}, { company: memberWith("purchase:read") });
      await expect(page.getByRole("heading", { level: 2, name: "Situação: Sem preço" })).toBeVisible();
      await expect(page.getByRole("button", { name: "Definir preço" })).toHaveCount(0);
      await expect(page.getByRole("button", { name: "Estornar compra" })).toHaveCount(0);
      await expectAccessible(page);
    });
  });

  test.describe(`Registrar compra with ${dataset.name}`, () => {
    test("keeps the form readable in each way of pricing", { tag: "@visual" }, async ({ page }) => {
      // Five full checks (overflow + axe) in one test: 15-30 s on a quiet host, past 30 s at load ~20.
      test.slow();
      await open(page, "/comercial/compras/nova", dataset);
      await expect(page.getByRole("heading", { level: 1, name: "Registrar compra" })).toBeVisible();
      await expectAccessible(page);
      await page.getByRole("combobox", { name: "Produtor" }).click();
      await page.getByRole("option").first().click();
      await page.getByRole("combobox", { name: "Produto", exact: true }).click();
      await page.getByRole("option").first().click();
      await expect(page.getByRole("combobox", { name: "Safra" })).toContainText(`${dataset.product} 2025/26`);
      await page.getByRole("textbox", { name: "Quantidade" }).fill("360");
      await expect(page.getByText(/^Lousa usada: R\$/)).toBeVisible();
      await expectAccessible(page);

      await page.getByRole("radio", { name: "Por um contrato" }).check();
      await page.getByRole("combobox", { name: "Contrato" }).click();
      await page.getByRole("option").first().click();
      await expect(page.getByText(/^Falta entregar|^Preço do contrato/).first()).toBeVisible();
      await expectAccessible(page);

      await page.getByRole("radio", { name: "Parcelar" }).check();
      await expect(page.getByRole("textbox", { name: "Valor da parcela 1" })).toBeVisible();
      await expectAccessible(page);

      await page.getByRole("radio", { name: "Definir depois" }).check();
      await expect(page.getByText("A conta a pagar nasce quando o preço for definido.").first()).toBeVisible();
      await expectAccessible(page);
    });

    test("keeps the form readable when no lousa is in effect and the lousa dialog opens over it", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/compras/nova", dataset, {
        "GET /board-prices": () => ({ status: 200, body: pageOf([]) }),
      });
      await page.getByRole("combobox", { name: "Produtor" }).click();
      await page.getByRole("option").first().click();
      await expect(page.getByRole("combobox", { name: "Produtor" })).toBeFocused();
      await page.getByRole("combobox", { name: "Produto", exact: true }).click();
      await page.getByRole("option").first().click();
      await expect(page.getByText(/^Não há lousa de .* em vigor nesse momento\.$/)).toBeVisible();
      await expectAccessible(page);
      await page.getByRole("button", { name: "Lançar lousa" }).click();
      const dialog = page.getByRole("dialog", { name: "Lançar lousa" });
      await expect(dialog.getByRole("textbox", { name: "Preço por saca" })).toBeFocused();
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);
      await page.keyboard.press("Escape");
      await expect(dialog).toBeHidden();
      await expect(page.getByRole("button", { name: "Lançar lousa" })).toBeFocused();
    });

    test("keeps the form readable when the contract came from the URL and when it is dropped", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/compras/nova?contrato=${id(2)}`, dataset);
      await expect(page.getByRole("button", { name: "Registrar fixação", exact: true })).toBeVisible();
      await expect(page.getByRole("button", { name: "Esta compra não é deste contrato? Registrar uma compra comum" })).toBeVisible();
      await expect(page.getByRole("textbox", { name: "Quantidade" })).toBeFocused();
      await expectAccessible(page);
      await page.getByRole("button", { name: "Esta compra não é deste contrato? Registrar uma compra comum" }).click();
      await expect(page.getByRole("combobox", { name: "Produtor" })).toBeVisible();
      await expectAccessible(page);
    });

    test("puts the refusals of the API inside the screen", { tag: "@visual" }, async ({ page }) => {
      const refusal = "O produtor tem 600,00 sc (36.000 kg) nesta safra. A compra não pode passar disso.";
      await open(page, "/comercial/compras/nova", dataset, {
        "POST /purchases": () => ({ status: 422, body: errorBody("purchase_above_balance", refusal, "quantity") }),
      });
      await page.getByRole("combobox", { name: "Produtor" }).click();
      await page.getByRole("option").first().click();
      await page.getByRole("combobox", { name: "Produto", exact: true }).click();
      await page.getByRole("option").first().click();
      const quantity = page.getByRole("textbox", { name: "Quantidade" });
      await quantity.fill("900");
      await expect(page.getByText(/^O produtor tem 600,00/)).toBeVisible();
      await expect(page.getByText(/^Lousa usada: R\$/)).toBeVisible();
      await answerNote(page);
      await page.getByRole("button", { name: "Registrar compra", exact: true }).click();
      await expect(page.getByText(refusal)).toBeVisible();
      await expect(quantity).toBeFocused();
      await expect(page.getByRole("link", { name: /^Ver tickets/ })).toBeVisible();
      await expect(page.getByRole("link", { name: /^Registre um contrato de compra/ })).toBeVisible();
      await expectAccessible(page);

      await page.getByRole("button", { name: /^Comprar 600,00\ssc$/ }).click();
      await expect(quantity).toHaveValue("600,00");
      await expect(quantity).toBeFocused();
      await expect(page.getByText(refusal)).toHaveCount(0);
    });
  });

  test.describe(`Vendas with ${dataset.name}`, () => {
    test("says there is no sale in the period and offers an exit", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/vendas", dataset, { "GET /sales": () => ({ status: 200, body: pageOf([]) }) });
      await expect(page.getByRole("heading", { name: "Nenhuma venda neste período" })).toBeVisible();
      await expect(page.getByRole("link", { name: "Registrar saída" })).toHaveAttribute(
        "href",
        "/estoque/movimentos/novo?tipo=exit",
      );
      await expectAccessible(page);
    });

    test("says no sale is pending as good news", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/vendas?situacao=pending&periodo=todos", dataset, {
        "GET /sales": () => ({ status: 200, body: pageOf([]) }),
      });
      await expect(page.getByText("Nenhuma venda está pendente no período e nos filtros escolhidos.")).toBeVisible();
      await expectAccessible(page);
    });

    test("lists every kind of sale, with the strip, and keeps every row menu inside the screen", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/vendas", dataset);
      await expect(page.getByText("9 vendas", { exact: true })).toBeVisible();
      await expect(page.getByText("4 vendas estão pendentes e ainda não geraram conta a receber.")).toBeVisible();
      await expect(page.getByText("Sem comprador").first()).toBeVisible();
      await expectAccessible(page);
      const menus = page.getByRole("button", { name: /^Ações da venda de / });
      const count = await menus.count();
      for (let index = 0; index < count; index += 1) {
        await menus.nth(index).click();
        await expectReachable(page, page.getByRole("menu"));
        await page.keyboard.press("Escape");
      }
    });

    test("shows the chips of a ticket and a movement", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/vendas?ticket=${TICKET_ID}&movimento=${id(40)}`, dataset);
      await expect(page.getByRole("button", { name: /^Só deste ticket: .* \(remover filtro\)$/ })).toBeVisible();
      await expect(page.getByRole("button", { name: "Só deste movimento (remover filtro)" })).toBeVisible();
      await expectAccessible(page);
    });

    for (const [label, sale, expected] of [
      ["a sale partly priced by a fixation", SALE_ID, "Situação: Pendente"],
      ["a sale without buyer and price", id(20), "Situação: Pendente"],
      ["a sale to a producer that found no lousa", id(21), "Situação: Pendente"],
      ["a sale priced from a ticket", id(22), "Situação: Precificada"],
      ["a sale priced by the lousa from a transfer", id(23), "Situação: Precificada"],
      ["a sale priced from a manual exit", id(24), "Situação: Precificada"],
      ["a sale whose conta has a baixa", id(25), "Situação: Precificada"],
      ["a sale kept as Desfeita", id(26), "Situação: Desfeita"],
      ["a canceled sale", id(27), "Situação: Cancelada"],
    ] as const) {
      test(`shows ${label}`, { tag: "@visual" }, async ({ page }) => {
        await open(page, `/comercial/vendas/${sale}`, dataset);
        await expect(page.getByRole("heading", { level: 2, name: expected })).toBeVisible();
        await expectAccessible(page);
      });
    }

    test("lists what is missing in a sale without buyer or price", async ({ page }) => {
      await open(page, `/comercial/vendas/${id(20)}`, dataset);
      await expect(page.getByText("O comprador.")).toBeVisible();
      await expect(page.getByText("O preço: digite o preço do comprador, ou escolha um contrato de venda.")).toBeVisible();
      await expect(page.getByText("Sem comprador").first()).toBeVisible();
    });

    test("offers the lousa to a sale to a producer that found none, and keeps the dialog over the page", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/vendas/${id(21)}`, dataset);
      await expect(page.getByText(/^O preço: não havia lousa de .* em vigor naquele momento\.$/)).toBeVisible();
      await page.getByRole("status").getByRole("button", { name: "Lançar lousa" }).click();
      const dialog = page.getByRole("dialog", { name: "Lançar lousa" });
      await expect(dialog.getByRole("textbox", { name: "Preço por saca" })).toBeFocused();
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);
    });

    test("keeps the dialog of buyer and price readable in both ways of charging", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/vendas/${id(20)}`, dataset);
      await page.getByRole("status").getByRole("button", { name: "Definir comprador e preço" }).click();
      const dialog = page.getByRole("dialog", { name: "Definir o comprador e o preço" });
      await expect(dialog.getByRole("combobox", { name: "Comprador" })).toBeFocused();
      await dialog.getByRole("combobox", { name: "Comprador" }).click();
      await page.getByRole("option").first().click();
      await dialog.getByRole("textbox", { name: "Preço por saca" }).pressSequentially("5800");
      await expect(dialog.getByText(/^Valor: R\$/).first()).toBeVisible();
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);
      await dialog.getByRole("radio", { name: "Contrato de venda" }).check();
      await expect(dialog.getByRole("combobox", { name: "Contrato" })).toBeVisible();
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);
    });

    test("explains a sale without harvest when choosing a contract", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/vendas/${id(20)}`, dataset, (world) => ({
        "GET /sales/*": () => ({
          status: 200,
          body: { data: { ...world.noBuyerSale, harvest_id: null, harvest_name: null } },
        }),
      }));
      await page.getByRole("status").getByRole("button", { name: "Definir comprador e preço" }).click();
      const dialog = page.getByRole("dialog", { name: "Definir o comprador e o preço" });
      await expect(dialog.getByRole("radio", { name: "Contrato de venda" })).toBeDisabled();
      await expect(dialog.getByText("Esta venda saiu sem safra, e contratos são de uma safra.")).toBeVisible();
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);
    });

    test("keeps the cancel confirmation and its refusal inside the screen", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/vendas/${id(20)}`, dataset, {
        "POST /sales/*/cancel": () => ({
          status: 422,
          body: errorBody("sale_not_pending", "Esta venda já tem preço ou foi cancelada."),
        }),
      });
      await page.getByRole("button", { name: "Cancelar venda" }).first().click();
      const confirm = page.getByRole("dialog", { name: "Cancelar esta venda?" });
      await expect(confirm.getByRole("button", { name: "Voltar" })).toBeVisible();
      await expectReachable(page, confirm);
      expect(await wcagViolations(page)).toEqual([]);
      await confirm.getByRole("radio", { name: "Doação" }).check();
      await confirm.getByRole("textbox", { name: "Motivo" }).fill("Festa da comunidade");
      await confirm.getByRole("button", { name: "Cancelar venda" }).click();
      await expect(confirm.getByText("Esta venda já tem preço ou foi cancelada.")).toBeVisible();
      await expect(confirm.getByRole("button", { name: "Atualizar" })).toBeVisible();
      await expectReachable(page, confirm);
      expect(await wcagViolations(page)).toEqual([]);
    });

    test("keeps the notes block of a priced sale readable, with its two ways to a note", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/vendas/${id(22)}`, dataset, {
        "GET /invoices": () => ({ status: 200, body: pageOf([]) }),
      });
      await expect(page.getByRole("heading", { level: 2, name: "Notas fiscais" })).toBeVisible();
      await expect(page.getByText("Esta venda ainda não tem nota fiscal.")).toBeVisible();
      await expect(page.getByRole("button", { name: "Emitir nota fiscal" })).toBeEnabled();
      await expect(page.getByRole("link", { name: "Anexar nota" })).toHaveAttribute(
        "href",
        `/fiscal/notas/anexar?operacao=sale&operacao_id=${id(22)}&retorno=${encodeURIComponent(`/comercial/vendas/${id(22)}`)}`,
      );
      await expectAccessible(page);
    });

    test("explains why a pending sale cannot be invoiced", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/vendas/${id(20)}`, dataset);
      const button = page.getByRole("button", { name: "Emitir nota fiscal" });
      await expect(button).toBeDisabled();
      await expect(page.getByText("A nota só é emitida para uma venda precificada.")).toBeVisible();
      await expect(button).toHaveAccessibleDescription("A nota só é emitida para uma venda precificada.");
      await expectAccessible(page);
    });

    test("opens the issue dialog on a priced sale and keeps it inside the screen", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/vendas/${id(22)}`, dataset, {
        "POST /invoices/issue/preview": () => ({
          status: 200,
          body: {
            data: anInvoicePreview({
              vehicles: [
                { role: "tractor", plate: "ABC1D23", uf: null, suggested_uf: "SP" },
                { role: "trailer", plate: "XYZ-9876", uf: null, suggested_uf: null },
              ],
            }),
          },
        }),
      });
      const opener = page.getByRole("button", { name: "Emitir nota fiscal" });
      await opener.click();
      const dialog = page.getByRole("dialog", { name: "Emitir nota fiscal" });
      await expect(dialog.getByRole("textbox", { name: "Informações adicionais" })).toBeFocused();
      await expect(dialog.getByText(/^Venda de 600,00\s+sc de /)).toBeVisible();
      await expect(dialog.getByRole("combobox", { name: "UF da placa ABC1D23" })).toContainText("SP");
      await expect(dialog.getByRole("combobox", { name: "UF da placa XYZ-9876" })).toBeVisible();
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);
      await page.keyboard.press("Escape");
      await expect(dialog).toBeHidden();
      await expect(opener).toBeFocused();
    });

    test("asks which of the buyer's CNPJs the note goes to", { tag: "@visual" }, async ({ page }) => {
      const sent: unknown[] = [];
      const documents = [
        { id: id(61), unit_name: "Filial Norte", document: "11222333000262", missing: [] },
        { id: id(62), unit_name: "Filial Sul", document: "11222333000343", missing: ["address"] },
        { id: id(63), unit_name: null, document: "11222333000181", missing: [] },
      ];
      await open(page, `/comercial/vendas/${id(22)}`, dataset, {
        "POST /invoices/issue/preview": (request) =>
          request.postDataJSON().recipient_document_id
            ? { status: 200, body: { data: anInvoicePreview() } }
            : {
                status: 422,
                body: errorBody(
                  "recipient_document_required",
                  "Escolha o CNPJ do comprador para esta nota.",
                  "recipient_document_id",
                ),
              },
        "GET /invoices/issue/recipients": () => ({ status: 200, body: { data: { documents } } }),
        "POST /invoices/issue": (request) => {
          sent.push(request.postDataJSON());
          return { status: 201, body: { data: anInvoice({ id: id(50), operation_id: id(22) }) } };
        },
      });
      await page.getByRole("button", { name: "Emitir nota fiscal" }).click();
      const dialog = page.getByRole("dialog", { name: "Emitir nota fiscal" });
      const north = dialog.getByRole("radio", { name: "Filial Norte" });
      await expect(north).not.toBeChecked();
      await expect(dialog.getByText("11.222.333/0003-43 · Falta endereço")).toBeVisible();
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);

      await dialog.getByRole("button", { name: "Emitir nota", exact: true }).click();
      await expect(north).toBeFocused();
      await expect(dialog.getByRole("alert")).toHaveText("Escolha o CNPJ do comprador para esta nota.");
      expect(await wcagViolations(page)).toEqual([]);

      await page.keyboard.press("Space");
      await expect(north).toBeChecked();
      await dialog.getByRole("button", { name: "Emitir nota", exact: true }).click();
      await expect(dialog).toBeHidden();
      expect(sent).toEqual([{ sale_id: id(22), recipient_document_id: id(61), additional_info: null }]);
    });

    test("issues to another CNPJ after a rejection", { tag: "@visual" }, async ({ page }) => {
      const documents = [
        { id: id(61), unit_name: "Filial Norte", document: "11222333000262", missing: [] },
        { id: id(62), unit_name: "Filial Sul", document: "11222333000343", missing: [] },
      ];
      const rejected = anInvoice({
        id: id(50),
        operation_id: id(22),
        recipient_document: "11222333000343",
        issue: anIssue({ status: "rejected" }),
      });
      await open(page, `/comercial/vendas/${id(22)}`, dataset, {
        "GET /invoices": () => ({ status: 200, body: pageOf([rejected]) }),
        "GET /invoices/issue/recipients": () => ({ status: 200, body: { data: { documents } } }),
      });
      const opener = page.getByRole("button", { name: "Emitir para outro CNPJ" });
      await expect(opener).toBeVisible();
      await expectAccessible(page);
      await opener.click();
      const dialog = page.getByRole("dialog", { name: "Emitir nota fiscal" });
      const north = dialog.getByRole("radio", { name: "Filial Norte" });
      await expect(north).toBeFocused();
      await expect(north).not.toBeChecked();
      await expect(dialog.getByText("11.222.333/0003-43 · CNPJ da nota rejeitada")).toBeVisible();
      expect(await wcagViolations(page)).toEqual([]);
      await page.keyboard.press("Escape");
      await expect(dialog).toBeHidden();
      await expect(opener).toBeFocused();
    });

    test("shows a note issued outside the system and asks before issuing another", { tag: "@visual" }, async ({ page }) => {
      const outside = anInvoice({
        id: id(51),
        number: "1203",
        direction: "received",
        issue: null,
        issuer_name: dataset.partner,
        operation_id: id(22),
      });
      await open(page, `/comercial/vendas/${id(22)}`, dataset, {
        "GET /invoices": () => ({ status: 200, body: pageOf([outside]) }),
      });
      await expect(page.getByText("Emitida fora do sistema")).toBeVisible();
      await expectAccessible(page);

      const opener = page.getByRole("button", { name: "Emitir nota fiscal" });
      await opener.click();
      const question = page.getByRole("alertdialog", { name: "Emitir outra nota para esta venda?" });
      await expect(question.getByText(/^Esta venda já tem a nota 1203, emitida fora do sistema por /)).toBeVisible();
      await expectReachable(page, question);
      expect(await wcagViolations(page)).toEqual([]);

      await question.getByRole("button", { name: "Emitir outra nota" }).click();
      const dialog = page.getByRole("dialog", { name: "Emitir nota fiscal" });
      await expect(dialog.getByRole("textbox", { name: "Informações adicionais" })).toBeFocused();
      await expect(question).toBeHidden();
      await page.keyboard.press("Escape");
      await expect(dialog).toBeHidden();
      await expect(opener).toBeFocused();
    });

    test("shows the issue refusal of a note in the dialog and the note in the block after issuing", { tag: "@visual" }, async ({ page }) => {
      let issued = false;
      await open(page, `/comercial/vendas/${id(22)}`, dataset, {
        "POST /invoices/issue": () => {
          issued = true;
          return {
            status: 201,
            body: { data: anInvoice({ id: id(50), operation_id: id(22), recipient_name: dataset.partner }) },
          };
        },
        "GET /invoices": () => ({
          status: 200,
          body: pageOf(issued ? [anInvoice({ id: id(50), operation_id: id(22), recipient_name: dataset.partner })] : []),
        }),
      });
      await page.getByRole("button", { name: "Emitir nota fiscal" }).click();
      const dialog = page.getByRole("dialog", { name: "Emitir nota fiscal" });
      await dialog.getByRole("textbox", { name: "Informações adicionais" }).fill(dataset.notes);
      await expectReachable(page, dialog);
      await dialog.getByRole("button", { name: "Emitir nota" }).click();
      await expect(dialog).toBeHidden();
      await expect(page.getByRole("table", { name: /Notas fiscais/ }).or(page.getByRole("list", { name: /Notas fiscais/ })).first()).toBeVisible();
      await expectAccessible(page);
    });

    test("hides the notes block from a member without fiscal permissions", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/vendas/${id(22)}`, dataset, {}, { company: memberWith("sale:read") });
      await expect(page.getByRole("heading", { level: 2, name: "Situação: Precificada" })).toBeVisible();
      await expect(page.getByRole("heading", { level: 2, name: "Notas fiscais" })).toHaveCount(0);
      await expectAccessible(page);
    });
  });

  test.describe(`Retiradas with ${dataset.name}`, () => {
    test("says there is no withdrawal in the period", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/retiradas", dataset, { "GET /withdrawals": () => ({ status: 200, body: pageOf([]) }) });
      await expect(page.getByRole("heading", { name: "Nenhuma retirada neste período" })).toBeVisible();
      await expectAccessible(page);
    });

    test("says no withdrawal is without a fee", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/retiradas?situacao=pending&periodo=todos", dataset, {
        "GET /withdrawals": () => ({ status: 200, body: pageOf([]) }),
      });
      await expect(page.getByText("Nenhuma retirada está sem taxa no período e nos filtros escolhidos.")).toBeVisible();
      await expectAccessible(page);
    });

    test("lists every kind of withdrawal and keeps every row menu inside the screen", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/retiradas", dataset);
      await expect(page.getByText("5 retiradas", { exact: true })).toBeVisible();
      await expect(page.getByText("3 retiradas estão sem taxa e ainda não geraram conta a receber.")).toBeVisible();
      await expectAccessible(page);
      const menus = page.getByRole("button", { name: /^Ações da retirada de / });
      const count = await menus.count();
      for (let index = 0; index < count; index += 1) {
        await menus.nth(index).click();
        await expectReachable(page, page.getByRole("menu"));
        await page.keyboard.press("Escape");
      }
    });

    test("tells a member who is not an owner to ask for the default fee", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/retiradas", dataset, {}, { company: memberWith("withdrawal:read") });
      await expect(
        page.getByText(
          "A taxa de secagem e limpeza ainda não foi definida. Peça a um dono da companhia para definir a taxa em Configurações.",
        ),
      ).toBeVisible();
      await expect(page.getByRole("link", { name: "Definir taxa" })).toHaveCount(0);
      await expectAccessible(page);
    });

    for (const [label, withdrawal, expected] of [
      ["a withdrawal with the fee defined", WITHDRAWAL_ID, "Situação: Taxa definida"],
      ["a withdrawal without fee", id(30), "Situação: Sem taxa"],
      ["a withdrawal whose conta has a baixa", id(31), "Situação: Taxa definida"],
      ["a withdrawal that is not charged", id(32), "Situação: Não cobrada"],
      ["a withdrawal kept as Desfeita", id(33), "Situação: Desfeita"],
    ] as const) {
      test(`shows ${label}`, { tag: "@visual" }, async ({ page }) => {
        await open(page, `/comercial/retiradas/${withdrawal}`, dataset);
        await expect(page.getByRole("heading", { level: 2, name: expected })).toBeVisible();
        await expectAccessible(page);
      });
    }

    test("says the fee of a withdrawal with a baixa cannot change", async ({ page }) => {
      await open(page, `/comercial/retiradas/${id(31)}`, dataset);
      await expect(
        page.getByText("A conta a receber já tem baixa. Para mudar a taxa, estorne a baixa antes."),
      ).toBeVisible();
      await page.getByRole("button", { name: "Mais ações" }).click();
      await expect(page.getByRole("menuitem", { name: /^Definir taxa/ })).toBeDisabled();
      await expect(page.getByText("A cobrança já tem baixa.").first()).toBeVisible();
      await expectReachable(page, page.getByRole("menu"));
    });

    test("keeps the fee dialog readable with the refusal of a baixa", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/retiradas/${id(30)}`, dataset, {
        "PATCH /withdrawals/*": () => ({
          status: 422,
          body: errorBody("title_has_settlements", "A conta já tem baixas. Estorne as baixas antes."),
        }),
      });
      await page.getByRole("status").getByRole("button", { name: "Definir taxa" }).click();
      const dialog = page.getByRole("dialog", { name: /^Definir a taxa da retirada de / });
      await expect(dialog.getByText("A companhia ainda não definiu a taxa padrão.", { exact: false })).toBeVisible();
      await dialog.getByRole("textbox", { name: "Taxa de secagem e limpeza" }).pressSequentially("300");
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);
      await dialog.getByRole("button", { name: "Definir taxa" }).click();
      await expect(dialog.getByText("A conta já tem baixas. Estorne as baixas antes.")).toBeVisible();
      await expect(dialog.getByText("Estorne a baixa da conta a receber antes de mudar a taxa.")).toBeVisible();
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);
    });

    test("keeps the não cobrar confirmation and its refusal inside the screen", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/retiradas/${id(30)}`, dataset, {
        "POST /withdrawals/*/cancel": () => ({
          status: 422,
          body: errorBody("withdrawal_undone", "Esta retirada foi cancelada ou desfeita."),
        }),
      });
      await page.getByRole("button", { name: "Não cobrar" }).first().click();
      const confirm = page.getByRole("alertdialog", { name: "Não cobrar esta retirada?" });
      await expectReachable(page, confirm);
      expect(await wcagViolations(page)).toEqual([]);
      await confirm.getByRole("button", { name: "Não cobrar" }).click();
      await expect(confirm.getByText("Esta retirada foi cancelada ou desfeita.")).toBeVisible();
      await expect(confirm.getByRole("button", { name: "Atualizar" })).toBeVisible();
      await expectReachable(page, confirm);
      expect(await wcagViolations(page)).toEqual([]);
    });
  });
}

test.describe("Comercial: the names of the actions in the lists", () => {
  test("names the menu of a sale with the date and the buyer", async ({ page }) => {
    await open(page, "/comercial/vendas", SHORT);
    await expect(page.getByRole("button", { name: "Ações da venda de 12/03/2026 para Ana", exact: true }).first()).toBeVisible();
  });
});
