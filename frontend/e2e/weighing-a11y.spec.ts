import { expect, test, type Page } from "@playwright/test";

import { aMovement, aMovementLine, errorBody, pageOf } from "@/test/factories";

import { wcagViolations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { farm } from "./support/mock-api";
import {
  awaiting,
  clerk,
  expectAccessible,
  isPhone,
  noTickets,
  openAs,
  posted,
  rejected,
  requested,
  reverted,
  skipped,
  umidade,
  weighing,
} from "./weighing-mock";

const dialogOk = async (page: Page) => expect(await wcagViolations(page)).toEqual([]);
const menuOk = async (page: Page) => expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);

test.describe("Balanças: accessibility in every state", () => {
  test("the list, its action menu and the removal confirmation", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/balancas");

    await expect(page.getByRole("table", { name: "Lista de balanças" }).or(page.getByRole("list", { name: "Lista de balanças" }))).toBeVisible();
    await expect(page.getByText("Escolha outro responsável.").first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Ações de Balança da matriz" }).first().click();
    await expect(page.getByRole("menuitem", { name: "Copiar identificador" })).toBeVisible();
    await menuOk(page);
    await page.getByRole("menuitem", { name: "Remover" }).click();
    await expect(page.getByRole("alertdialog", { name: "Remover a balança Balança da matriz?" })).toBeVisible();
    await dialogOk(page);
  });

  test("the empty list and the error list", { tag: "@visual" }, async ({ page }) => {
    // Several page loads with an axe pass each: over the 30 s default under load.
    test.slow();
    await openAs(page, "/balanca/balancas", weighing({ "GET /scales": () => ({ status: 200, body: pageOf([]) }) }));
    await expect(page.getByText("Nenhuma balança cadastrada")).toBeVisible();
    await expect(page.getByRole("link", { name: "Cadastrar balança" })).toBeVisible();
    await expectAccessible(page);

    await openAs(
      page,
      "/balanca/balancas",
      weighing({ "GET /scales": () => ({ status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }) }),
    );
    // A 500 is retried twice (lib/query-client.ts shouldRetry, 1 s + 2 s backoff) before the error shows.
    await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible({ timeout: 15_000 });
    await expect(page.getByRole("button", { name: "Tentar de novo" })).toBeVisible();
    await expectAccessible(page);
  });

  test("the register form with its errors", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/balancas/nova");

    await expect(page.getByRole("textbox", { name: "Nome" })).toBeFocused();
    await page.getByRole("button", { name: "Cadastrar balança" }).click();
    await expect(page.getByText("Informe o nome da balança.")).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("combobox", { name: "Responsável" }).click();
    await expect(page.getByRole("option", { name: /Restringido|Dono/ }).first()).toBeVisible();
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
  });

  test("the register form when the API refuses the name", { tag: "@visual" }, async ({ page }) => {
    await openAs(
      page,
      "/balanca/balancas/nova",
      weighing({
        "POST /scales": () => ({
          status: 409,
          body: errorBody("scale_name_in_use", "Já existe uma balança com este nome nesta companhia."),
        }),
      }),
    );

    await page.getByRole("textbox", { name: "Nome" }).fill("Balança da matriz");
    await page.getByRole("button", { name: "Cadastrar balança" }).click();
    await expect(page.getByText("Já existe uma balança com este nome nesta companhia.")).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Nome" })).toBeFocused();
    await expectAccessible(page);
  });

  test("the edit page, with the identifier copied", { tag: "@visual" }, async ({ page }) => {
    await page.context().grantPermissions(["clipboard-read", "clipboard-write"]).catch(() => undefined);
    await openAs(page, "/balanca/balancas/s1");

    await expect(page.getByRole("heading", { level: 1, name: "Balança da matriz" })).toBeVisible();
    await expect(page.getByText("s1", { exact: true })).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Copiar o identificador da balança" }).click();
    await expect(page.getByRole("button", { name: /Copiado/ })).toBeVisible();
    await expectAccessible(page);
  });

  test("the edit page when the responsible left, and the removal confirmation", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/balancas/s3");

    await expect(page.getByRole("combobox", { name: "Responsável" })).toContainText("Ex-membro");
    await expect(page.getByText("Escolha outro responsável: esta pessoa não vê mais os avisos.")).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Remover balança" }).click();
    await expect(page.getByRole("alertdialog", { name: "Remover a balança Balança do porto?" })).toBeVisible();
    await dialogOk(page);
  });

  test("the read-only view for who may only read", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/balancas/s1", weighing(), clerk.id);

    await expect(page.getByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Voltar" })).toBeVisible();
    await expectAccessible(page);
  });

  test("the not-found state of a scale", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/balancas/gone");

    await expect(page.getByRole("heading", { name: "Registro não encontrado" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Voltar para balanças" })).toBeVisible();
    await expectAccessible(page);
  });

  test("the forbidden state, and the state of a farm", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/balancas", weighing(), noTickets.id);
    await expect(page.getByText("Sem permissão para ver esta página")).toBeVisible();
    await expectAccessible(page);

    await openAs(page, "/balanca/balancas", weighing(), farm.id);
    await expect(page.getByRole("heading", { name: "Esta área não existe para a sua companhia" })).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Tickets: accessibility in every state", () => {
  test("the list with every situation, its row menu and its dialogs", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/tickets");

    await expect(page.getByRole("link", { name: "48213" }).first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Ações do ticket 48213" }).first().click();
    await expect(page.getByRole("menuitem", { name: "Desfazer lançamento" })).toBeVisible();
    await menuOk(page);
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu")).toHaveCount(0);

    await page.getByRole("button", { name: "Ações do ticket 48210" }).first().click();
    await page.getByRole("menuitem", { name: "Relançar no estoque" }).click();
    await expect(page.getByRole("dialog", { name: "Relançar o ticket 48210 no estoque?" })).toBeVisible();
    await dialogOk(page);
  });

  test("the list when filtered to nothing, with a chip, and when it fails", { tag: "@visual" }, async ({ page }) => {
    // Several page loads with an axe pass each: over the 30 s default under load.
    test.slow();
    await openAs(
      page,
      "/balanca/tickets?participante=a15&periodo=todos&sentido=inbound",
      weighing({
        "GET /tickets": (request) => {
          const query = new URL(request.url()).searchParams;
          return query.get("per_page") === "1"
            ? { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0 } } }
            : { status: 200, body: pageOf([], 20) };
        },
      }),
    );
    await expect(page.getByText("Nada encontrado")).toBeVisible();
    await expect(page.getByText("Só este participante: Magno")).toBeVisible();
    await expectAccessible(page);

    await openAs(
      page,
      "/balanca/tickets",
      weighing({
        "GET /tickets": (request) => {
          const query = new URL(request.url()).searchParams;
          return query.get("per_page") === "1"
            ? { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0 } } }
            : { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") };
        },
      }),
    );
    // A 500 is retried twice (lib/query-client.ts shouldRetry, 1 s + 2 s backoff) before the error shows.
    await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible({ timeout: 15_000 });
    await expectAccessible(page);
  });

  test("the empty list of the default period and the company with no scale", { tag: "@visual" }, async ({ page }) => {
    const empty = (request: { url(): string }) => {
      const query = new URL(request.url()).searchParams;
      return query.get("per_page") === "1"
        ? { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0 } } }
        : { status: 200, body: pageOf([], 20) };
    };
    await openAs(page, "/balanca/tickets", weighing({ "GET /tickets": empty }));
    await expect(page.getByText("Nenhum ticket neste período")).toBeVisible();
    await expectAccessible(page);

    await openAs(
      page,
      "/balanca/tickets",
      weighing({ "GET /tickets": empty, "GET /scales": () => ({ status: 200, body: pageOf([]) }) }),
    );
    await expect(page.getByText("Nenhum ticket ainda")).toBeVisible();
    await expectAccessible(page);
  });

  test("the period popover, a select, and the filters sheet on a phone", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/tickets");

    await expect(page.getByRole("link", { name: "48213" }).first()).toBeVisible();
    if (!isPhone(page)) {
      await page.getByRole("button", { name: /Período: Últimos 7 dias/ }).click();
      await expect(page.getByRole("radio", { name: "Todo o período" })).toBeVisible();
      await dialogOk(page);
      await page.keyboard.press("Escape");
    }

    if (isPhone(page)) {
      await page.getByRole("button", { name: "Filtros" }).click();
      const sheet = page.getByRole("dialog", { name: "Filtros" });
      await expect(sheet).toBeVisible();
      await expect(sheet.getByRole("combobox", { name: "Situação: Todas" })).toBeVisible();
      await dialogOk(page);
    } else {
      await page.getByRole("combobox", { name: "Situação: Todas" }).click();
      await expect(page.getByRole("option", { name: "Recusado pelo estoque" })).toBeVisible();
      expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
    }
  });

  test("the product and partner pickers of the filters", { tag: "@visual" }, async ({ page }) => {
    test.skip(isPhone(page), "the pickers live in the sheet on a phone");
    await openAs(page, "/balanca/tickets");

    await page.getByRole("button", { name: /^Mais filtros/ }).click();
    await page.getByRole("combobox", { name: "Produto: Todos" }).click();
    await expect(page.getByRole("option", { name: /Milho/ })).toBeVisible();
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
  });

  test("the list of a member who cannot read products, partners or scales", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/tickets", weighing(), clerk.id);

    await expect(page.getByRole("link", { name: "48213" }).first()).toBeVisible();
    await expectAccessible(page);
  });
});

const situations: [string, string, string][] = [
  ["posted and corrected", posted.id, "No estoque"],
  ["awaiting links", awaiting.id, "Aguardando vínculo"],
  ["rejected", rejected.id, "Recusado pelo estoque"],
  ["undone", reverted.id, "Lançamento desfeito"],
  ["waiting for the stock", requested.id, "Aguardando o estoque"],
  ["out of the stock", skipped.id, "Fora do estoque"],
];

test.describe("Um ticket: accessibility in every situation", () => {
  for (const [name, id, word] of situations) {
    test(`a ticket ${name}`, { tag: "@visual" }, async ({ page }) => {
      await openAs(page, `/balanca/tickets/${id}`);

      await expect(page.getByRole("heading", { level: 2, name: `Situação no estoque: ${word}` })).toBeVisible();
      await expectAccessible(page);
    });
  }

  test("a ticket whose exit left two harvests", { tag: "@visual" }, async ({ page }) => {
    const exit = { ...posted, direction: "outbound" as const, harvest_id: null, harvest_name: null };
    const left = (id: string, harvest_name: string, quantity: number) =>
      aMovement({
        id,
        kind: "exit",
        origin: "ticket",
        origin_id: exit.id,
        transfer_purpose: null,
        lines: [aMovementLine({ harvest_id: id, harvest_name, quantity })],
      });
    await openAs(page, `/balanca/tickets/${exit.id}`, weighing({
      "GET /tickets/*": () => ({ status: 200, body: { data: exit } }),
      "GET /movements": () => ({
        status: 200,
        body: pageOf([left("m2", "Milho 2026", -11_460_000), left("m1", "Milho 2025", -6_000_000)]),
      }),
    }));

    const first = page.getByRole("listitem").filter({ hasText: "Safra Milho 2025: 6.000 kg (100,00 sc)" });
    await expect(first.getByRole("link")).toHaveAttribute("href", "/estoque/movimentos/m1");
    await expectAccessible(page);
  });

  test("a ticket whose product is not grain, with a discount without name", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/tickets/t7");

    await expect(page.getByRole("heading", { level: 1, name: "Ticket 48206" })).toBeVisible();
    await expect(page.getByRole("columnheader", { name: "Sacas" })).toHaveCount(0);
    await expectAccessible(page);
  });

  test("a ticket for a member who may only read it", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/balanca/tickets/${awaiting.id}`, weighing(), clerk.id);

    await expect(page.getByText("Peça a quem cuida dos códigos da balança para vincular.")).toBeVisible();
    await expectAccessible(page);
  });

  test("the undo confirmation of a posted ticket", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/balanca/tickets/${posted.id}`);

    await page.getByRole("button", { name: "Desfazer lançamento" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Desfazer o lançamento do ticket 48213?" });
    await expect(dialog.getByRole("textbox", { name: "Motivo" })).toBeVisible();
    await dialogOk(page);
  });

  test("the undo confirmation of an exit shows the finance paragraph and stays accessible", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/balanca/tickets/${posted.id}`, weighing({
      "GET /tickets/*": () => ({ status: 200, body: { data: { ...posted, direction: "outbound" } } }),
    }));

    await page.getByRole("button", { name: "Desfazer lançamento" }).click();
    const dialog = page.getByRole("alertdialog");
    await expect(dialog).toContainText("O financeiro cancela a venda ou a retirada");
    await dialogOk(page);
  });

  test("the relaunch dialog with the harvest list open", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/balanca/tickets/${reverted.id}`);

    await page.getByRole("button", { name: "Relançar no estoque" }).click();
    const dialog = page.getByRole("dialog", { name: "Relançar o ticket 48209 no estoque?" });
    await expect(dialog).toBeVisible();
    await dialogOk(page);
    await dialog.getByRole("combobox", { name: "Safra (opcional)" }).click();
    await expect(page.getByRole("option", { name: /Milho 2026/ })).toBeVisible();
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
  });

  test("the relaunch dialog of an exit that asks why the harvest changed", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/balanca/tickets/${reverted.id}`, weighing({
      "GET /tickets/*": () => ({ status: 200, body: { data: { ...reverted, direction: "outbound" } } }),
      "POST /tickets/*/repost": () => ({ status: 422, body: errorBody("invalid", "Informe o motivo.", "reason") }),
    }));

    await page.getByRole("button", { name: "Relançar no estoque" }).click();
    const dialog = page.getByRole("dialog", { name: "Relançar o ticket 48209 no estoque?" });
    await dialog.getByRole("combobox", { name: "Safra (opcional)" }).click();
    await page.getByRole("option", { name: /Milho 2026/ }).click();
    await dialog.getByRole("button", { name: "Relançar no estoque" }).click();
    await expect(dialog.getByRole("textbox", { name: "Motivo da troca de safra" })).toBeFocused();
    await dialogOk(page);
  });

  test("the avulsa dialogs, marking and unmarking, with an error under the reason", { tag: "@visual" }, async ({ page }) => {
    // Several page loads with an axe pass each: over the 30 s default under load.
    test.slow();
    await openAs(page, `/balanca/tickets/${rejected.id}`, weighing({
      "PATCH /tickets/*": () => ({ status: 422, body: errorBody("invalid", "O motivo é inválido.", "reason") }),
    }));

    await page.getByRole("button", { name: "Mais ações" }).click();
    await page.getByRole("menuitem", { name: "Marcar como avulsa" }).click();
    const dialog = page.getByRole("dialog", { name: "Marcar o ticket 48210 como pesagem avulsa?" });
    await expect(dialog.getByRole("textbox", { name: "Motivo da correção" })).toBeFocused();
    await dialogOk(page);
    await dialog.getByRole("textbox", { name: "Motivo da correção" }).fill("Caminhão do vizinho");
    await dialog.getByRole("button", { name: "Marcar como avulsa" }).click();
    await expect(dialog.getByText("O motivo é inválido.")).toBeVisible();
    await dialogOk(page);
    await page.keyboard.press("Escape");

    await openAs(page, `/balanca/tickets/${skipped.id}`);
    await page.getByRole("button", { name: "Mais ações" }).click();
    await page.getByRole("menuitem", { name: "Desmarcar pesagem avulsa" }).click();
    await expect(page.getByRole("dialog", { name: "Desmarcar a pesagem avulsa do ticket 48207?" })).toBeVisible();
    await dialogOk(page);
  });

  test("the remove confirmation of a ticket out of the stock", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/balanca/tickets/${skipped.id}`);

    await page.getByRole("button", { name: "Mais ações" }).click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    await expect(page.getByRole("alertdialog", { name: "Remover o ticket 48207?" })).toBeVisible();
    await dialogOk(page);
  });

  test("the link dialogs for a product and for a participant, with their errors", { tag: "@visual" }, async ({ page }) => {
    // Several page loads with an axe pass each: over the 30 s default under load.
    test.slow();
    await openAs(page, `/balanca/tickets/${awaiting.id}`, weighing({
      "PATCH /product-aliases/*": () => ({
        status: 422,
        body: errorBody("product_not_in_kilograms", "Só um produto medido em quilos pode ser vinculado, porque a balança pesa em quilos."),
      }),
    }));

    await page.getByRole("button", { name: "Vincular produto MILHO EM GRAO" }).click();
    const dialog = page.getByRole("dialog", { name: "Vincular o produto «MILHO EM GRAO»" });
    await expect(dialog).toBeVisible();
    await dialogOk(page);
    await dialog.getByRole("button", { name: "Vincular" }).click();
    await expect(dialog.getByText("Escolha o produto.")).toBeVisible();
    await dialogOk(page);
    await dialog.getByRole("combobox", { name: "Produto" }).click();
    await expect(page.getByRole("option", { name: /Diesel S10/ })).toHaveAttribute("aria-disabled", "true");
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
    await page.getByRole("option", { name: /Milho/ }).click();
    await dialog.getByRole("button", { name: "Vincular" }).click();
    await expect(dialog.getByText("Só um produto medido em quilos pode ser vinculado, porque a balança pesa em quilos.")).toBeVisible();
    await dialogOk(page);
    await page.keyboard.press("Escape");

    await page.getByRole("button", { name: "Vincular produtor Magno" }).click();
    await expect(page.getByRole("dialog", { name: "Vincular «Magno»" })).toBeVisible();
    await dialogOk(page);
  });

  test("the not-found state of a ticket", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/tickets/gone");

    await expect(page.getByRole("heading", { name: "Registro não encontrado" })).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Corrigir ticket: accessibility in every situation", () => {
  test("a ticket in the stock, with the locked fields", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/balanca/tickets/${posted.id}/corrigir`);

    await expect(page.getByText("Este ticket está no estoque")).toBeVisible();
    await expect(page.getByText("Bloqueado enquanto o ticket está no estoque: Sentido.")).toBeVisible();
    await expectAccessible(page);
  });

  test("a refused ticket with every field free", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/balanca/tickets/${rejected.id}/corrigir`);

    await expect(page.getByRole("radio", { name: "Saída" })).toBeChecked();
    await expectAccessible(page);
  });

  test("a ticket waiting for the stock", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/balanca/tickets/${requested.id}/corrigir`);

    await expect(page.getByText("O estoque está respondendo")).toBeVisible();
    await expectAccessible(page);
  });

  test("the form with every error shown", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/balanca/tickets/${skipped.id}/corrigir`);

    await page.getByRole("textbox", { name: "Código do ticket" }).fill("");
    await page.getByRole("textbox", { name: "Peso bruto" }).fill("");
    await page.getByRole("textbox", { name: "Tara" }).fill("");
    await page.getByRole("textbox", { name: "Hora da 1ª pesagem" }).fill("2599");
    await page.getByRole("button", { name: "Salvar correção" }).click();

    await expect(page.getByText("Informe o código do ticket.")).toBeVisible();
    await expect(page.getByText("Corrija os campos marcados para continuar.")).toBeVisible();
    await expectAccessible(page);
  });

  test("the form with a discount row added, a trailer plate added and a summary", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/balanca/tickets/${rejected.id}/corrigir`);

    await page.getByRole("button", { name: "Adicionar placa da carreta" }).click();
    await page.getByRole("textbox", { name: "Placa 3 da carreta" }).fill("zzz9z99");
    await page.getByRole("button", { name: "Adicionar desconto" }).click();
    await page.getByRole("textbox", { name: "Placa do cavalo (opcional)" }).fill("ABC1D24");
    await expect(page.getByText("Placa do cavalo: de ABC1D23 para ABC1D24.")).toBeVisible();
    await expectAccessible(page);
  });

  test("the product picker open", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/balanca/tickets/${rejected.id}/corrigir`);

    await page.getByRole("combobox", { name: "Produto", exact: true }).click();
    await expect(page.getByRole("option", { name: /SOJA/ })).toBeVisible();
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
  });

  test("the undo confirmation opened from the notice", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/balanca/tickets/${posted.id}/corrigir`);

    await page.getByRole("button", { name: "Desfazer lançamento" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Desfazer o lançamento do ticket 48213?" });
    await expect(dialog.getByRole("textbox", { name: "Motivo" })).toBeVisible();
    await dialogOk(page);
  });

  test("the discard confirmation", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/balanca/tickets/${rejected.id}/corrigir`);

    await page.getByRole("textbox", { name: "Código do ticket" }).fill("99999");
    await page.getByRole("button", { name: "Cancelar" }).click();
    await expect(page.getByRole("alertdialog", { name: "Descartar as alterações?" })).toBeVisible();
    await dialogOk(page);
  });

  test("the read-only notice for who cannot update", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/balanca/tickets/${posted.id}/corrigir`, weighing(), clerk.id);

    await expect(page.getByText("Você pode ver este ticket, mas não pode corrigi-lo.")).toBeVisible();
    await expectAccessible(page);
  });

  test("a code that no longer exists, the conflict and the in-stock warnings", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/balanca/tickets/${skipped.id}/corrigir`, weighing({
      "PATCH /tickets/*": () => ({ status: 404, body: errorBody("not_found", "Registro não encontrado.") }),
    }));

    await page.getByRole("textbox", { name: "Código do ticket" }).fill("99999");
    await page.getByRole("textbox", { name: "Motivo da correção" }).fill("Código errado");
    await page.getByRole("button", { name: "Salvar correção" }).click();
    await expect(page.getByText("Confira o produto, os participantes e os descontos: algum código pode ter deixado de existir.")).toBeVisible();
    await expectAccessible(page);
  });

  test("the in-stock warning after the ticket entered the stock meanwhile", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/balanca/tickets/${skipped.id}/corrigir`, weighing({
      "PATCH /tickets/*": () => ({
        status: 422,
        body: errorBody("ticket_in_stock", "Desfaça o lançamento do ticket no estoque antes de corrigir este campo."),
      }),
    }));

    await page.getByRole("textbox", { name: "Código do ticket" }).fill("99999");
    await page.getByRole("textbox", { name: "Motivo da correção" }).fill("Código errado");
    await page.getByRole("button", { name: "Salvar correção" }).click();
    await expect(page.getByRole("button", { name: "Atualizar o ticket" })).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Códigos da balança: accessibility in every state", () => {
  test("the participants list, its menu, the link dialog and the unlink confirmation", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/codigos/participantes?vinculado=todos");

    await expect(page.getByRole("heading", { level: 1, name: "Participantes da balança" })).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Códigos da balança" })).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Ações de João da Silva (código 8)" }).click();
    await expect(page.getByRole("menuitem", { name: "Desfazer vínculo" })).toBeVisible();
    await menuOk(page);
    await page.getByRole("menuitem", { name: "Desfazer vínculo" }).click();
    await expect(page.getByRole("alertdialog", { name: "Desfazer o vínculo de «João da Silva»?" })).toBeVisible();
    await dialogOk(page);
    await page.keyboard.press("Escape");

    await page.getByRole("button", { name: "Trocar vínculo do código 8, João da Silva" }).click();
    const dialog = page.getByRole("dialog", { name: "Trocar o vínculo de «João da Silva»" });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByText("Este código está vinculado a João da Silva.")).toBeVisible();
    await dialogOk(page);
  });

  test("the participants list filtered to nothing, and with the sheet on a phone", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/codigos/participantes?busca=zzz", weighing({
      "GET /participant-aliases": () => ({ status: 200, body: pageOf([], 20) }),
    }));
    await expect(page.getByText("Nada encontrado")).toBeVisible();
    await expectAccessible(page);

    if (isPhone(page)) {
      await page.getByRole("button", { name: /^Filtros/ }).click();
      await expect(page.getByRole("dialog", { name: "Filtros" })).toBeVisible();
      await dialogOk(page);
    }
  });

  test("the products list and its link dialog for a linked code", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/codigos/produtos?vinculado=todos");

    await expect(page.getByRole("heading", { level: 1, name: "Produtos da balança" })).toBeVisible();
    await expectAccessible(page);
    await page.getByRole("button", { name: "Trocar vínculo do código 1, SOJA" }).click();
    await expect(page.getByRole("dialog", { name: "Trocar o vínculo de «SOJA»" })).toBeVisible();
    await dialogOk(page);
  });

  test("the discounts list, empty and with an error", { tag: "@visual" }, async ({ page }) => {
    // Three page loads with an axe pass each, plus the retries before the 500 shows: over the 30 s default under load.
    test.slow();
    await openAs(page, "/balanca/codigos/descontos");
    await expect(page.getByRole("heading", { level: 1, name: "Descontos da balança" })).toBeVisible();
    await expectAccessible(page);

    await openAs(page, "/balanca/codigos/descontos", weighing({ "GET /discount-aliases": () => ({ status: 200, body: pageOf([], 20) }) }));
    await expect(page.getByText("Nenhum desconto ainda")).toBeVisible();
    await expectAccessible(page);

    await openAs(
      page,
      "/balanca/codigos/descontos",
      weighing({ "GET /discount-aliases": () => ({ status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }) }),
    );
    // A 500 is retried twice (lib/query-client.ts shouldRetry, 1 s + 2 s backoff) before the error shows.
    await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible({ timeout: 15_000 });
    await expectAccessible(page);
  });

  test("the question about the tickets already received, by keyboard and on a 320 px phone", { tag: "@visual" }, async ({ page }) => {
    if (isPhone(page)) await page.setViewportSize({ width: 320, height: 640 });
    const bodies: unknown[] = [];
    let received = { tickets: 200, with_two_moistures: 3 };
    await openAs(
      page,
      "/balanca/codigos/descontos",
      weighing({
        "GET /discount-aliases/*/received-tickets": () => ({ status: 200, body: { data: received } }),
        "PATCH /discount-aliases/*": (request) => {
          bodies.push(request.postDataJSON());
          received = { tickets: 0, with_two_moistures: 0 };
          return { status: 200, body: { data: umidade } };
        },
      }),
    );

    const button = page.getByRole("button", { name: "Valer para os já recebidos: Umidade (código 1)" });
    await expect(button).toBeVisible();
    if (isPhone(page)) expect((await button.boundingBox())?.height).toBeGreaterThanOrEqual(43);
    await expectAccessible(page);

    await button.press("Enter");
    const dialog = page.getByRole("alertdialog", { name: "Marcar «Umidade» como umidade também nos tickets já recebidos?" });
    await expect(dialog.getByRole("button", { name: "Só os próximos" })).toBeFocused();
    await expect(dialog.getByText("Medição já emitida não muda.")).toBeVisible();
    await dialogOk(page);

    await dialog.getByRole("button", { name: "Valer para os já recebidos" }).press("Enter");
    await expect(dialog).toBeHidden();
    await expect(button).toBeHidden();
    expect(bodies).toEqual([{ moisture: true, received_tickets: 200, received_with_two_moistures: 3 }]);
  });

  test("a list for a member who may read only one of the lists", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/codigos", weighing(), noTickets.id);

    await expect(page.getByText("Sem permissão para ver esta página")).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Balança: page titles and landmarks", () => {
  const titles: [string, string][] = [
    ["/balanca/balancas", "Balanças · SCVC Sistemas"],
    ["/balanca/balancas/nova", "Nova balança · SCVC Sistemas"],
    ["/balanca/balancas/s1", "Balança da matriz · SCVC Sistemas"],
    ["/balanca/tickets", "Tickets · SCVC Sistemas"],
    ["/balanca/tickets/t1", "Ticket 48213 · SCVC Sistemas"],
    ["/balanca/tickets/t1/corrigir", "Corrigir ticket 48213 · SCVC Sistemas"],
    ["/balanca/codigos/participantes", "Participantes da balança · SCVC Sistemas"],
    ["/balanca/codigos/produtos", "Produtos da balança · SCVC Sistemas"],
    ["/balanca/codigos/descontos", "Descontos da balança · SCVC Sistemas"],
  ];

  for (const [path, title] of titles) {
    test(`titles ${path} and gives it one main landmark and one level-one heading`, async ({ page }) => {
      await openAs(page, path);

      await expect(page).toHaveTitle(title);
      await expect(page.getByRole("main")).toHaveCount(1);
      await expect(page.getByRole("heading", { level: 1 })).toHaveCount(1);
    });
  }

  test("redirects the codes entry to the first list the member may read", async ({ page }) => {
    await openAs(page, "/balanca/codigos");

    await expect(page).toHaveURL(/\/balanca\/codigos\/participantes$/);
  });
});
