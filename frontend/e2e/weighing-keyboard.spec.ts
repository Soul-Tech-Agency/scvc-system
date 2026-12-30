import { expect, test } from "@playwright/test";

import { aScale, aTicket } from "@/features/weighing/test/factories";
import { aMember, errorBody, pageOf } from "@/test/factories";

import { focusIndicatorProblems } from "./support/axe";
import { skipToContent, tabTo } from "./support/keyboard";
import {
  awaiting,
  isPhone,
  magno,
  matriz,
  openAs,
  posted,
  rejected,
  reverted,
  skipped,
  user,
  weighing,
} from "./weighing-mock";

test.describe("Balança with the keyboard only", () => {
  test("registers a scale from the first Tab to the Enter that sends it", async ({ page }) => {
    let body: unknown = null;
    await openAs(
      page,
      "/balanca/balancas/nova",
      weighing({
        "POST /scales": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: aScale({ id: "s9", name: "Balança do porto" }) } };
        },
        "GET /scales/*": () => ({ status: 200, body: { data: aScale({ id: "s9", name: "Balança do porto", responsible_user_id: user.id, responsible_name: user.name }) } }),
      }),
    );

    await expect(page.getByRole("textbox", { name: "Nome" })).toBeFocused();
    await page.keyboard.type("Balança do porto");
    await tabTo(page, page.getByRole("combobox", { name: "Responsável" }));
    await expect(page.getByRole("combobox", { name: "Responsável" })).toContainText(`${user.name} (Você)`);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("option", { name: /Dono/ })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("combobox", { name: "Responsável" })).toBeFocused();

    await page.getByRole("textbox", { name: "Nome" }).focus();
    await page.keyboard.press("Enter");

    await expect(page.getByText("Balança cadastrada.", { exact: true })).toBeVisible();
    await expect(page.getByRole("heading", { level: 1, name: "Balança do porto" })).toBeFocused();
    expect(body).toEqual({ name: "Balança do porto", responsible_user_id: user.id });
  });

  test("reads the first error with the cursor on the field", async ({ page }) => {
    await openAs(page, "/balanca/balancas/nova");

    const name = page.getByRole("textbox", { name: "Nome" });
    await expect(name).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(name).toHaveAccessibleDescription(/Informe o nome da balança\./);
  });

  test("goes back to the save button when a confirmed weight is refused while the focus is in the dialog", async ({ page }) => {
    let answer = () => {};
    const waiting = new Promise<void>((resolve) => {
      answer = resolve;
    });
    const ticket = aTicket({
      id: "f5",
      scale_code: "M-12",
      stock_status: "reverted",
      stock_movement_id: null,
      discounts: [],
      origin: "manual",
      manual: {
        number: 12,
        reason: "other_scale",
        reason_text: null,
        source_document: "8841",
        created_by_user_id: user.id,
        created_by_name: user.name,
        via_assistant: false,
      },
    });
    await openAs(
      page,
      "/balanca/tickets/f5/corrigir",
      weighing({
        "GET /tickets/*": () => ({ status: 200, body: { data: ticket } }),
        "PATCH /tickets/*": async () => {
          await waiting;
          return { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") };
        },
      }),
    );
    await page.getByRole("textbox", { name: "Peso bruto" }).fill("62300");
    await page.getByRole("textbox", { name: "Motivo da correção" }).fill("Peso digitado errado");
    const save = page.getByRole("button", { name: "Salvar correção" });
    await save.focus();
    await page.keyboard.press("Enter");
    const confirm = page.getByRole("button", { name: "Confirmar e salvar" });
    await confirm.focus();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("alertdialog");
    await expect(dialog.getByRole("button", { name: "Salvando…" })).toBeDisabled();
    await dialog.getByRole("heading").click();
    await expect(dialog).toBeFocused();
    answer();

    await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible();
    await expect(dialog).toHaveCount(0);
    await expect(save).toBeFocused();
  });

  test("changes the responsible by keyboard from the list of eligible members", async ({ page }) => {
    let body: unknown = null;
    await openAs(
      page,
      "/balanca/balancas/s1",
      weighing({
        "PATCH /scales/*": (request) => {
          body = request.postDataJSON();
          return { status: 200, body: { data: matriz } };
        },
        "GET /members": () => ({
          status: 200,
          body: pageOf([
            aMember({ id: "m1", user_id: user.id, name: user.name, role: "owner", permissions: [] }),
            aMember({ id: "m2", user_id: "u2", name: "Ana Souza", permissions: ["ticket:read"] }),
          ]),
        }),
      }),
    );

    await skipToContent(page);
    await tabTo(page, page.getByRole("combobox", { name: "Responsável" }));
    await page.keyboard.press("Enter");
    const ana = page.getByRole("option", { name: /Ana Souza/ });
    await expect(ana).toBeVisible();
    await page.keyboard.press("ArrowDown");
    await expect(ana).toHaveAttribute("data-highlighted", "");
    await page.keyboard.press("Enter");
    await expect(page.getByRole("listbox")).toHaveCount(0);
    await expect(page.getByRole("combobox", { name: "Responsável" })).toContainText("Ana Souza");
    await expect(page.getByRole("combobox", { name: "Responsável" })).toBeFocused();
    await page.keyboard.press("Tab");
    await page.keyboard.press("Tab");
    await expect(page.getByRole("button", { name: "Salvar" })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect(page.getByText("Alterações salvas.")).toBeVisible();
    expect(body).toEqual({ responsible_user_id: "u2" });
  });

  test("opens a row menu, marks a ticket as avulsa, and gets the focus back on the row's button", async ({ page }) => {
    // Long keyboard walk: Tab by Tab under CI load needs more than the default 30s.
    test.slow();
    let body: unknown = null;
    await openAs(
      page,
      "/balanca/tickets",
      weighing({
        "PATCH /tickets/*": (request) => {
          body = request.postDataJSON();
          return { status: 200, body: { data: { ...rejected, third_party: true, stock_status: "skipped", corrected: true } } };
        },
      }),
    );

    const menuButton = page.getByRole("button", { name: "Ações do ticket 48210" }).first();
    await skipToContent(page);
    await tabTo(page, menuButton);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menu")).toBeVisible();
    await expect(page.getByRole("menuitem", { name: "Ver ticket" })).toBeFocused();
    await page.getByRole("menuitem", { name: "Marcar como avulsa" }).focus();
    await page.keyboard.press("Enter");

    const dialog = page.getByRole("dialog", { name: "Marcar o ticket 48210 como pesagem avulsa?" });
    await expect(page.getByRole("menu")).toHaveCount(0);
    await expect(dialog.getByRole("textbox", { name: "Motivo da correção" })).toBeFocused();
    await tabTo(page, dialog.getByRole("button", { name: "Cancelar" }), 3);
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Marcar como avulsa" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: /Close|Fechar/ })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("textbox", { name: "Motivo da correção" })).toBeFocused();

    await page.keyboard.type("Caminhão do vizinho");
    await page.keyboard.press("Enter");
    await expect(dialog.getByRole("textbox", { name: "Motivo da correção" })).toHaveValue("Caminhão do vizinho\n");
    await dialog.getByRole("button", { name: "Marcar como avulsa" }).focus();
    await page.keyboard.press("Enter");

    await expect(page.getByText("Ticket corrigido.")).toBeVisible();
    expect(body).toEqual({ third_party: true, reason: "Caminhão do vizinho" });
  });

  test("closes the avulsa dialog with Escape and returns the focus to the menu button", async ({ page }) => {
    await openAs(page, "/balanca/tickets");

    const menuButton = page.getByRole("button", { name: "Ações do ticket 48210" }).first();
    await menuButton.focus();
    await page.keyboard.press("Enter");
    await page.getByRole("menuitem", { name: "Marcar como avulsa" }).focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("dialog", { name: "Marcar o ticket 48210 como pesagem avulsa?" })).toBeVisible();

    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(menuButton).toBeFocused();
  });

  test("undoes a launch from the status block and lands the focus on the status heading", async ({ page }) => {
    // Long keyboard walk: Tab by Tab under CI load needs more than the default 30s.
    test.slow();
    // The page reads the ticket again after the answer, so the mock keeps the new state as the server does.
    let ticket = posted;
    await openAs(
      page,
      `/balanca/tickets/${posted.id}`,
      weighing({
        "GET /tickets/*": () => ({ status: 200, body: { data: ticket } }),
        "POST /tickets/*/revert": () => {
          ticket = { ...posted, stock_status: "reversal_requested", stock_movement_id: null };
          return { status: 200, body: { data: ticket } };
        },
      }),
    );

    const undo = page.getByRole("button", { name: "Desfazer lançamento" });
    await skipToContent(page);
    await tabTo(page, undo);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("alertdialog", { name: "Desfazer o lançamento do ticket 48213?" });
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await expect(dialog.getByRole("button", { name: "Desfazer lançamento" })).toBeEnabled();
    await page.keyboard.press("Shift+Tab");
    await expect(dialog.getByRole("textbox", { name: "Motivo" })).toBeFocused();
    await page.keyboard.type("Peso errado");
    await page.keyboard.press("Tab");
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Desfazer lançamento" })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect(page.getByText("Desfazendo o lançamento no estoque.")).toBeVisible();
    await expect(
      page.getByRole("heading", { level: 2, name: "Situação no estoque: Desfazendo no estoque" }),
    ).toBeFocused();
  });

  test("cancels the undo with Escape and comes back to the button", async ({ page }) => {
    await openAs(page, `/balanca/tickets/${posted.id}`);

    const undo = page.getByRole("button", { name: "Desfazer lançamento" });
    await undo.focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("alertdialog")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("alertdialog")).toHaveCount(0);
    await expect(undo).toBeFocused();
  });

  test("links the producer with the keyboard and announces the new situation", async ({ page }) => {
    let body: unknown = null;
    await openAs(
      page,
      `/balanca/tickets/${awaiting.id}`,
      weighing({
        "PATCH /participant-aliases/*": (request) => {
          body = request.postDataJSON();
          return { status: 200, body: { data: { ...magno, own_stock: true } } };
        },
      }),
    );

    const link = page.getByRole("button", { name: "Vincular produtor Magno" });
    await skipToContent(page);
    await tabTo(page, link);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Vincular «Magno»" });
    const picker = dialog.getByRole("combobox", { name: "Parceiro" });
    await expect(picker).toBeFocused();
    await page.keyboard.press("Enter");
    const own = page.getByRole("option", { name: "Estoque da companhia" });
    await expect(own).toBeVisible();
    await expect(own).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("Enter");
    await expect(picker).toContainText("Estoque da companhia");
    await expect(picker).toBeFocused();
    await dialog.getByRole("button", { name: "Vincular" }).focus();
    await page.keyboard.press("Enter");

    await expect(page.getByText("Código vinculado.")).toBeVisible();
    expect(body).toEqual({ own_stock: true });
  });

  test("corrects a refused ticket with the keyboard, sending only what changed", async ({ page }) => {
    // Long keyboard walk: Tab by Tab under CI load needs more than the default 30s.
    test.slow();
    let body: unknown = null;
    await openAs(
      page,
      `/balanca/tickets/${rejected.id}/corrigir`,
      weighing({
        "PATCH /tickets/*": (request) => {
          body = request.postDataJSON();
          return { status: 200, body: { data: { ...rejected, corrected: true } } };
        },
      }),
    );

    const plate = page.getByRole("textbox", { name: "Placa do cavalo (opcional)" });
    await skipToContent(page);
    await tabTo(page, plate);
    await page.keyboard.press("ControlOrMeta+A");
    await page.keyboard.type("abc-1d24");
    await expect(plate).toHaveValue("ABC1D24");
    await expect(page.getByText("Placa do cavalo: de ABC1D23 para ABC1D24.")).toBeVisible();

    await tabTo(page, page.getByRole("textbox", { name: "Motivo da correção" }));
    await page.keyboard.type("Placa digitada errada");
    await tabTo(page, page.getByRole("button", { name: "Salvar correção" }));
    await page.keyboard.press("Enter");

    await expect(page.getByText("Ticket corrigido.")).toBeVisible();
    expect(body).toEqual({ tractor_plate: "ABC1D24", reason: "Placa digitada errada" });
  });

  test("submits the correction with Enter from a text field, but takes Enter in the reason as a line break", async ({ page }) => {
    let calls = 0;
    await openAs(
      page,
      `/balanca/tickets/${rejected.id}/corrigir`,
      weighing({
        "PATCH /tickets/*": () => {
          calls += 1;
          return { status: 200, body: { data: rejected } };
        },
      }),
    );

    await page.getByRole("textbox", { name: "Código do ticket" }).fill("99999");
    const reason = page.getByRole("textbox", { name: "Motivo da correção" });
    await reason.fill("Linha um");
    await page.keyboard.press("Enter");
    await page.keyboard.type("Linha dois");
    await expect(reason).toHaveValue("Linha um\nLinha dois");
    expect(calls).toBe(0);

    await page.getByRole("textbox", { name: "Código do ticket" }).focus();
    await page.keyboard.press("Enter");
    await expect.poll(() => calls).toBe(1);
  });

  test("adds a trailer plate and a discount, moving the focus to the new field", async ({ page }) => {
    await openAs(page, `/balanca/tickets/${rejected.id}/corrigir`);

    const add = page.getByRole("button", { name: "Adicionar placa da carreta" });
    await skipToContent(page);
    await tabTo(page, add);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("textbox", { name: "Placa 3 da carreta" })).toBeFocused();

    await tabTo(page, page.getByRole("button", { name: "Remover a placa 3 da carreta" }), 3);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("textbox", { name: "Placa 3 da carreta" })).toHaveCount(0);
    await expect(page.getByRole("textbox", { name: "Placa 2 da carreta" })).toBeFocused();

    await page.getByRole("button", { name: "Adicionar desconto" }).focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("combobox", { name: "Desconto" }).nth(1)).toBeFocused();
  });

  test("reaches the relaunch dialog's harvest list and picks a harvest by keyboard", async ({ page }) => {
    let body: unknown = null;
    await openAs(
      page,
      `/balanca/tickets/${reverted.id}`,
      weighing({
        "POST /tickets/*/repost": (request) => {
          body = request.postDataJSON();
          return { status: 200, body: { data: { ...reverted, stock_status: "requested" } } };
        },
      }),
    );

    await page.getByRole("button", { name: "Relançar no estoque" }).focus();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Relançar o ticket 48209 no estoque?" });
    const harvest = dialog.getByRole("combobox", { name: "Safra (opcional)" });
    await tabTo(page, harvest);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("option", { name: /Milho 2026/ })).toBeVisible();
    await page.keyboard.press("ArrowDown", { delay: 80 });
    await expect(page.getByRole("option", { name: /Milho 2026/ })).toHaveAttribute("data-highlighted", "");
    await page.keyboard.press("Enter", { delay: 80 });
    await expect(harvest).toContainText("Milho 2026");
    await dialog.getByRole("button", { name: "Relançar no estoque" }).focus();
    await page.keyboard.press("Enter");

    await expect(page.getByText("Ticket enviado ao estoque.")).toBeVisible();
    expect(body).toEqual({ harvest_id: "h2" });
  });

  test("removes a ticket by keyboard through the confirmation", async ({ page }) => {
    // Long keyboard walk: Tab by Tab under CI load needs more than the default 30s.
    test.slow();
    await openAs(
      page,
      `/balanca/tickets/${skipped.id}`,
      weighing({ "DELETE /tickets/*": () => ({ status: 200, body: { data: skipped } }) }),
    );

    await skipToContent(page);
    await tabTo(page, page.getByRole("button", { name: "Mais ações" }));
    await page.keyboard.press("Enter");
    await page.getByRole("menuitem", { name: "Remover" }).focus();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("alertdialog", { name: "Remover o ticket 48207?" });
    await tabTo(page, dialog.getByRole("textbox", { name: "Motivo" }));
    await page.keyboard.type("Pesagem repetida");
    await tabTo(page, dialog.getByRole("button", { name: "Remover" }));
    await page.keyboard.press("Enter");

    await expect(page.getByText("Ticket removido.")).toBeVisible();
    await expect(page).toHaveURL(/\/balanca\/tickets$/);
  });

  test("shows a visible focus indicator on every stop of the tickets list", { tag: "@visual" }, async ({ page }) => {
    // Long keyboard walk: Tab by Tab under CI load needs more than the default 30s.
    test.slow();
    await openAs(page, "/balanca/tickets");

    await expect(page.getByRole("link", { name: "48213" }).first()).toBeVisible();
    expect(await focusIndicatorProblems(page, isPhone(page) ? 25 : 40)).toEqual([]);
  });

  test("shows a visible focus indicator on every stop of the ticket page", { tag: "@visual" }, async ({ page }) => {
    // Long keyboard walk: Tab by Tab under CI load needs more than the default 30s.
    test.slow();
    await openAs(page, `/balanca/tickets/${awaiting.id}`);

    await expect(page.getByRole("heading", { level: 1, name: "Ticket 48212" })).toBeVisible();
    expect(await focusIndicatorProblems(page, 25)).toEqual([]);
  });

  test("shows a visible focus indicator on every stop of the correction form", { tag: "@visual" }, async ({ page }) => {
    // Long keyboard walk: Tab by Tab under CI load needs more than the default 30s.
    test.slow();
    await openAs(page, `/balanca/tickets/${rejected.id}/corrigir`);

    await expect(page.getByRole("heading", { level: 1, name: "Corrigir ticket 48210" })).toBeVisible();
    expect(await focusIndicatorProblems(page, 40)).toEqual([]);
  });

  test("moves the focus to Mais filtros after the last chip is removed", async ({ page }) => {
    await openAs(page, "/balanca/tickets?participante=a15&periodo=todos");

    const chip = page.getByRole("button", { name: /^Só este participante.* \(remover filtro\)$/ });
    await skipToContent(page);
    await tabTo(page, chip);
    await page.keyboard.press("Enter");
    await expect(chip).toHaveCount(0);
    if (isPhone(page)) {
      const period = page.getByRole("button", { name: "Período: Todo o período (remover filtro)" });
      await expect(period).toBeFocused();
      await page.keyboard.press("Enter");
      await expect(period).toHaveCount(0);
    }
    await expect(page.getByRole("list", { name: "Filtros aplicados" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: isPhone(page) ? /^Filtros\b/ : /^Mais filtros\b/ })).toBeFocused();
  });

  test("links a code from the participants list and sends the focus to the heading when the row leaves", async ({ page }) => {
    test.slow();
    let linked = false;
    await openAs(
      page,
      "/balanca/codigos/participantes",
      weighing({
        "GET /participant-aliases": () => ({
          status: 200,
          body: pageOf(linked ? [] : [magno], 20),
        }),
        "PATCH /participant-aliases/*": () => {
          linked = true;
          return { status: 200, body: { data: { ...magno, own_stock: true } } };
        },
      }),
    );

    const button = page.getByRole("button", { name: "Vincular o código 15, Magno" }).first();
    await skipToContent(page);
    await tabTo(page, button);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Vincular «Magno»" });
    const picker = dialog.getByRole("combobox", { name: "Parceiro" });
    await expect(picker).toBeFocused();
    await page.keyboard.press("Enter");
    const own = page.getByRole("option", { name: "Estoque da companhia" });
    await expect(own).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("Enter");
    await expect(picker).toContainText("Estoque da companhia");
    await expect(page.getByRole("listbox")).toHaveCount(0);
    await expect(picker).toBeFocused();
    await dialog.getByRole("button", { name: "Vincular" }).focus();
    const refreshed = page.waitForResponse(
      (response) =>
        linked && response.request().method() === "GET" && new URL(response.url()).pathname === "/participant-aliases",
    );
    await page.keyboard.press("Enter");
    await refreshed;

    await expect(page.getByText("Código vinculado.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 1, name: "Participantes da balança" })).toBeFocused();
    await expect(page.getByText("Nenhum código sem vínculo")).toBeVisible();
  });

  test("keeps the error page of the list reachable by keyboard", async ({ page }) => {
    await openAs(
      page,
      "/balanca/codigos/produtos",
      weighing({ "GET /product-aliases": () => ({ status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }) }),
    );

    // The query client retries a 500 twice (1s + 2s) before the error page shows up.
    const retry = page.getByRole("button", { name: "Tentar de novo" });
    await expect(retry).toBeVisible({ timeout: 15_000 });
    await skipToContent(page);
    await tabTo(page, retry);
    await expect(retry).toBeFocused();
  });
});
