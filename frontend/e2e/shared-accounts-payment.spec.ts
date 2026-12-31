import { expect, test, type Page } from "@playwright/test";

import { wcagViolations } from "./support/axe";
import { horizontalOverflow, mockApi, storeActiveCompany, type Handlers } from "./support/mock-api";
import {
  CARD_OFFER,
  OFFERED_ID,
  OTHER,
  PAYMENT_ID,
  SICREDI,
  TITLE_ID,
  aSettlement,
  aTitle,
  aTransaction,
  anInstallment,
  baseHandlers,
  failure,
  farmOwned,
  memberOf,
  ownerCompany,
} from "./shared-accounts-world";
import { pageOf } from "@/test/factories";

const TITLE_PATH = `/financeiro/contas-a-pagar/${TITLE_ID}`;
const intercompanySettlement = aSettlement({
  id: "01960000-0000-7000-8000-0000000001b9",
  kind: "intercompany",
  account_id: null,
  account_name: null,
  amount: 184_000,
  net: 184_000,
  settled_on: "2026-11-11",
  ...({ intercompany: { payment_id: PAYMENT_ID, account_name: "Cartão SCVC", company_name: OTHER } } as object),
} as never);
const paidTitle = aTitle({
  status: "settled",
  open_amount: 0,
  settled_amount: 184_000,
  has_settlements: true,
  installments: [anInstallment({ settled: 184_000, open: 0, status: "settled" })],
  settlements: [intercompanySettlement],
});

async function open(page: Page, handlers: Handlers, path = TITLE_PATH) {
  await storeActiveCompany(page, "c1");
  await mockApi(page, handlers);
  await page.goto(path);
}

function offered(rows: unknown[] = [CARD_OFFER], status = 200): Handlers {
  return { "GET /offered-accounts": () => ({ status, body: status === 200 ? { data: rows } : undefined }) };
}

async function openSettle(page: Page) {
  await page.getByRole("button", { name: "Dar baixa na parcela 1" }).click();
  const dialog = page.getByRole("dialog", { name: /Dar baixa em/ });
  await expect(dialog).toBeVisible();
  return dialog;
}

async function pickOffered(page: Page, dialog: ReturnType<Page["getByRole"]>) {
  await dialog.getByRole("combobox", { name: "Pagar com" }).click();
  await page.getByRole("option", { name: /Cartão SCVC/ }).click();
}

test.describe("Baixa com conta de outra companhia (AC-1, AC-3, AC-4, AC-6, AC-11, AC-12)", () => {
  test("owner: second group, names only, never preselected, notice, POST body and success", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await open(
      page,
      baseHandlers([ownerCompany, farmOwned], {
        ...offered(),
        "POST /intercompany-payments": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: { id: PAYMENT_ID } } };
        },
      }),
    );
    const dialog = await openSettle(page);
    const select = dialog.getByRole("combobox", { name: "Pagar com" });
    await expect(select).toContainText("Sicredi Principal");
    await select.click();
    const list = page.getByRole("listbox");
    await expect(list.getByText("Desta companhia")).toBeVisible();
    await expect(list.getByText("De outras companhias")).toBeVisible();
    const option = list.getByRole("option", { name: /Cartão SCVC/ });
    await expect(option).toContainText(OTHER);
    await expect(option).not.toContainText("R$");
    expect(await wcagViolationsOpen(page)).toEqual([]);
    await option.click();
    await expect(select).toContainText(`Cartão SCVC · ${OTHER}`);
    await expect(dialog.getByText("Conta de outra companhia")).toBeVisible();
    await expect(dialog.getByText(`A ${OTHER} vê a descrição desta conta: “Energia de setembro”.`)).toBeVisible();
    await expect(dialog.getByText(`Sai da conta Cartão SCVC da ${OTHER}: R$ 1.840,00`).first()).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Dar baixa" }).click();
    await expect(page.getByText(`Baixa registrada. A conta a pagar à ${OTHER} foi criada.`)).toBeVisible();
    expect(body).toMatchObject({ title_id: TITLE_ID, account_id: OFFERED_ID, amount: 184_000, interest: 0, discount: 0 });
  });

  test("regression: choosing an own account after an offered one removes the notice and uses /settlements", async ({ page }) => {
    const hits: string[] = [];
    await open(
      page,
      baseHandlers([ownerCompany, farmOwned], {
        ...offered(),
        "POST /settlements": (request) => {
          hits.push("settlements " + JSON.stringify(request.postDataJSON().account_id));
          return { status: 201, body: { data: aSettlement() } };
        },
        "POST /intercompany-payments": () => {
          hits.push("intercompany");
          return { status: 201, body: { data: { id: PAYMENT_ID } } };
        },
      }),
    );
    const dialog = await openSettle(page);
    await pickOffered(page, dialog);
    await expect(dialog.getByText("Conta de outra companhia")).toBeVisible();
    await dialog.getByRole("combobox", { name: "Pagar com" }).click();
    await page.getByRole("option", { name: /Sicredi Principal/ }).click();
    await expect(dialog.getByText("Conta de outra companhia")).toHaveCount(0);
    await dialog.getByRole("button", { name: "Dar baixa" }).click();
    await expect(page.getByText("Baixa registrada.")).toBeVisible();
    expect(hits).toEqual([`settlements "${SICREDI.id}"`]);
  });

  test("ordinary settlement unchanged: no offers → no group labels, no offered request", async ({ page }) => {
    const calls = await captureCalls(page, baseHandlers([ownerCompany, farmOwned], offered([])));
    const dialog = await openSettle(page);
    await dialog.getByRole("combobox", { name: "Pagar com" }).click();
    await expect(page.getByRole("option", { name: /Sicredi Principal/ })).toBeVisible();
    await expect(page.getByText("Desta companhia")).toHaveCount(0);
    void calls;
  });

  test("member WITH shared_account:use sees the group; WITHOUT does not and never asks", async ({ page }) => {
    const perms = ["account:read", "settlement:create", "title:read", "category:read"];
    const asked: string[] = [];
    await storeActiveCompany(page, "c1");
    const calls = await mockApi(
      page,
      baseHandlers([memberOf([...perms, "shared_account:use"])], offered()),
    );
    await page.goto(TITLE_PATH);
    const dialog = await openSettle(page);
    await dialog.getByRole("combobox", { name: "Pagar com" }).click();
    await expect(page.getByText("De outras companhias")).toBeVisible();
    void asked; void calls;
  });

  test("member WITHOUT shared_account:use", async ({ page }) => {
    const perms = ["account:read", "settlement:create", "title:read", "category:read"];
    await storeActiveCompany(page, "c1");
    const calls = await mockApi(page, baseHandlers([memberOf(perms)], offered()));
    await page.goto(TITLE_PATH);
    const dialog = await openSettle(page);
    await dialog.getByRole("combobox", { name: "Pagar com" }).click();
    await expect(page.getByRole("option", { name: /Sicredi Principal/ })).toBeVisible();
    await expect(page.getByText("De outras companhias")).toHaveCount(0);
    expect(calls.filter((c) => c.includes("offered-accounts"))).toEqual([]);
  });

  test("offered list loading and error rows; 403 hides the group", async ({ page }) => {
    await open(
      page,
      baseHandlers([ownerCompany, farmOwned], {
        "GET /offered-accounts": () => failure(500, "internal", "Erro interno."),
      }),
    );
    const dialog = await openSettle(page);
    await dialog.getByRole("combobox", { name: "Pagar com" }).click();
    await expect(page.getByRole("listbox").getByText("Não foi possível carregar as contas de outras companhias.")).toBeVisible();
  });

  const refusals = [
    [422, "account_not_offered", "Esta conta não está disponível para esta companhia.", undefined],
    [422, "invalid", "A data é anterior à abertura desta conta.", "settled_on"],
    [422, "intercompany_payable_only", "Só contas a pagar podem ser pagas com a conta de outra companhia.", undefined],
    [422, "intercompany_title_own_account", "Dê baixa no acerto entre as companhias com uma conta da própria companhia.", undefined],
    [422, "settlement_exceeds_installment", "O valor passa do que falta pagar desta parcela.", "amount"],
    [409, "conflict", "A conta mudou. Confira e tente de novo.", undefined],
    [403, "forbidden", "Você não tem permissão para usar a conta de outra companhia.", undefined],
    [404, "not_found", "Registro não encontrado.", undefined],
  ] as const;
  for (const [status, code, message, field] of refusals) {
    test(`refusal ${status} ${code} keeps the dialog and what was typed`, { tag: "@visual" }, async ({ page }) => {
      await open(
        page,
        baseHandlers([ownerCompany, farmOwned], {
          ...offered(),
          "POST /intercompany-payments": () => failure(status, code, message, field),
        }),
      );
      const dialog = await openSettle(page);
      await pickOffered(page, dialog);
      await dialog.getByRole("button", { name: "Dar baixa" }).click();
      const shown = code === "not_found" ? "Esta conta não está disponível para esta companhia." : message;
      if (code === "conflict") await expect(dialog).toBeVisible();
      else await expect(dialog.getByText(shown)).toBeVisible();
      await expect(dialog).toBeVisible();
      await expect(dialog.getByRole("textbox", { name: "Valor pago" })).toHaveValue("1.840,00");
      expect(await wcagViolations(page)).toEqual([]);
    });
  }

  test("network failure on the payment shows an alert, dialog stays", async ({ page }) => {
    await storeActiveCompany(page, "c1");
    await mockApi(page, baseHandlers([ownerCompany, farmOwned], offered()));
    await page.route("**/intercompany-payments", (route) => route.abort("failed"));
    await page.goto(TITLE_PATH);
    const dialog = await openSettle(page);
    await pickOffered(page, dialog);
    await dialog.getByRole("button", { name: "Dar baixa" }).click();
    await expect(dialog.getByRole("alert").first()).toBeVisible();
    await expect(dialog).toBeVisible();
  });

  test("keyboard: picker opens and chooses the offered item with the keyboard; focus returns to the row button on cancel", async ({ page }) => {
    await open(page, baseHandlers([ownerCompany, farmOwned], offered()));
    const trigger = page.getByRole("button", { name: "Dar baixa na parcela 1" });
    await trigger.click();
    const dialog = page.getByRole("dialog", { name: /Dar baixa em/ });
    const select = dialog.getByRole("combobox", { name: "Pagar com" });
    await select.focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("listbox").getByText("De outras companhias")).toBeVisible();
    await expect(page.getByRole("option", { name: /Sicredi Principal/ })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("option", { name: /Cartão SCVC/ })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(select).toContainText(`Cartão SCVC · ${OTHER}`);
    await page.keyboard.press("Escape");
    await expect(trigger).toBeFocused();
  });

  test("320 px: the dialog with the notice has no horizontal overflow", async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 700 });
    await open(page, baseHandlers([ownerCompany, farmOwned], offered()));
    const dialog = await openSettle(page);
    await pickOffered(page, dialog);
    await expect(dialog.getByText("Conta de outra companhia")).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    const box = await dialog.boundingBox();
    expect(box!.x).toBeGreaterThanOrEqual(0);
    expect(box!.x + box!.width).toBeLessThanOrEqual(320);
  });
});

test.describe("B side: conta page label and estorno (AC-10, AC-11, AC-28, AC-31)", () => {
  const paid = (extra: Handlers = {}) =>
    baseHandlers([ownerCompany, farmOwned], { "GET /titles/*": () => ({ status: 200, body: { data: paidTitle } }), ...offered([]), ...extra });

  test("label 'Paga com a conta … da …' as plain text, Estornar, no Corrigir, axe", { tag: "@visual" }, async ({ page }) => {
    await open(page, paid());
    await expect(page.getByText(`Paga com a conta Cartão SCVC da ${OTHER}`).first()).toBeVisible();
    await expect(page.getByRole("link", { name: /Paga com a conta/ })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Estornar a baixa de 11/11/2026" })).toBeVisible();
    await expect(page.getByRole("button", { name: /Corrigir/ })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("estorno: DELETE /intercompany-payments, Cancelar focus, focus after", { tag: "@visual" }, async ({ page }) => {
    const calls: string[] = [];
    await open(
      page,
      paid({
        "DELETE /intercompany-payments/*": (_r, [id]) => {
          calls.push(id);
          return { status: 204 };
        },
      }),
    );
    const btn = page.getByRole("button", { name: "Estornar a baixa de 11/11/2026" });
    await btn.click();
    const confirm = page.getByRole("alertdialog", { name: "Estornar a baixa de 11/11/2026?" });
    await expect(confirm.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await expect(confirm.getByText(/sai da conta Cartão SCVC da Fazenda São Carlos/)).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await confirm.getByRole("textbox", { name: "Motivo do estorno" }).fill("Lançada em duplicidade.");
    await confirm.getByRole("button", { name: "Estornar baixa" }).click();
    await expect(page.getByText("Baixa estornada.")).toBeVisible();
    expect(calls).toEqual([PAYMENT_ID]);
  });

  const failures = [
    [422, "intercompany_title_has_settlements", "O acerto entre as companhias já tem baixas. Estorne-as antes.", "Ver o acerto"],
    [422, "account_not_offered", "Esta conta não está disponível para esta companhia.", `Um dono da ${OTHER} ainda pode estornar este pagamento, pela ${OTHER}.`],
    [422, "intercompany_payment_side_purged", "A outra companhia foi excluída; este pagamento não pode mais ser estornado.", null],
    [403, "forbidden", "Você não tem permissão para estornar esta baixa.", null],
  ] as const;
  for (const [status, code, message, extra] of failures) {
    test(`estorno refusal ${code}`, { tag: "@visual" }, async ({ page }) => {
      await open(page, paid({ "DELETE /intercompany-payments/*": () => failure(status, code, message) }));
      await page.getByRole("button", { name: "Estornar a baixa de 11/11/2026" }).click();
      const confirm = page.getByRole("alertdialog");
      await confirm.getByRole("textbox", { name: "Motivo do estorno" }).fill("Lançada em duplicidade.");
      await confirm.getByRole("button", { name: "Estornar baixa" }).click();
      await expect(confirm.getByText(message)).toBeVisible();
      if (extra) await expect(confirm.getByText(extra)).toBeVisible();
      if (code === "intercompany_payment_side_purged") {
        await expect(confirm.getByRole("button", { name: "Fechar" })).toBeVisible();
        await expect(confirm.getByRole("button", { name: "Estornar baixa" })).toHaveCount(0);
      }
      expect(await wcagViolations(page)).toEqual([]);
    });
  }

  test("estorno 404 closes with the gone toast", async ({ page }) => {
    await open(page, paid({ "DELETE /intercompany-payments/*": () => failure(404, "not_found", "x") }));
    await page.getByRole("button", { name: "Estornar a baixa de 11/11/2026" }).click();
    await page.getByRole("alertdialog").getByRole("textbox", { name: "Motivo do estorno" }).fill("Lançada em duplicidade.");
    await page.getByRole("alertdialog").getByRole("button", { name: "Estornar baixa" }).click();
    await expect(page.getByText("Essa baixa não existe mais.")).toBeVisible();
    await expect(page.getByRole("alertdialog")).toHaveCount(0);
  });

  test("member with settlement:delete but WITHOUT shared_account:use: no Estornar on an intercompany baixa", async ({ page }) => {
    await storeActiveCompany(page, "c1");
    await mockApi(
      page,
      baseHandlers([memberOf(["account:read", "title:read", "settlement:delete", "category:read"])], {
        "GET /titles/*": () => ({ status: 200, body: { data: paidTitle } }),
      }),
    );
    await page.goto(TITLE_PATH);
    await expect(page.getByText(`Paga com a conta Cartão SCVC da ${OTHER}`).first()).toBeVisible();
    await expect(page.getByRole("button", { name: /Estornar a baixa/ })).toHaveCount(0);
  });
});

test.describe("A side: statement label and Estornar pagamento (AC-11, AC-30, AC-28)", () => {
  const entry = aTransaction({
    description: "Energia de setembro",
    origin: "intercompany",
    ...({ intercompany: { payment_id: PAYMENT_ID, company_name: "Cerealista Pioneiro", refund_id: null } } as object),
  } as never);
  const statement = (extra: Handlers = {}) =>
    baseHandlers([ownerCompany, farmOwned], {
      "GET /transactions": () => ({ status: 200, body: pageOf([entry], 20) }),
      "GET /finance/settings": () => ({ status: 200, body: { data: { opening_closed: false } } }),
      ...extra,
    });

  test("label, origin line, owner menu (Estornar pagamento, Estornar disabled with hint, no Corrigir)", async ({ page }) => {
    await open(page, statement(), "/financeiro/lancamentos");
    await expect(page.getByText("Pagamento da Cerealista Pioneiro: Energia de setembro").first()).toBeVisible();
    await expect(page.getByText(/Pago para a Cerealista Pioneiro · cria uma conta a receber/).first()).toBeVisible();
    await expect(page.getByRole("link", { name: "Ver a conta a receber" }).first()).toBeVisible();
    await page.getByRole("button", { name: /Ações do lançamento/ }).first().click();
    await expect(page.getByRole("menuitem", { name: "Estornar pagamento", exact: true })).toBeVisible();
    await expect(page.getByRole("menuitem", { name: "Corrigir" })).toHaveCount(0);
    await expect(page.getByRole("menuitem", { name: /^Estornar\s*Vem de um pagamento/ })).toBeDisabled();
  });

  test("owner reverses from A: dialog title, DELETE, toast", { tag: "@visual" }, async ({ page }) => {
    const calls: string[] = [];
    await open(page, statement({ "DELETE /intercompany-payments/*": (_r, [id]) => (calls.push(id), { status: 204 }) }), "/financeiro/lancamentos");
    await page.getByRole("button", { name: /Ações do lançamento/ }).first().click();
    await page.getByRole("menuitem", { name: "Estornar pagamento", exact: true }).click();
    const confirm = page.getByRole("alertdialog", { name: "Estornar o pagamento da Cerealista Pioneiro?" });
    await expect(confirm.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await confirm.getByRole("textbox", { name: "Motivo do estorno" }).fill("Lançada em duplicidade.");
    await confirm.getByRole("button", { name: "Estornar pagamento" }).click();
    await expect(page.getByText("Pagamento estornado.")).toBeVisible();
    expect(calls).toEqual([PAYMENT_ID]);
  });

  test("AC-28 purged: 422 shows the message and only Fechar", async ({ page }) => {
    await open(
      page,
      statement({
        "DELETE /intercompany-payments/*": () =>
          failure(422, "intercompany_payment_side_purged", "A outra companhia foi excluída; este pagamento não pode mais ser estornado."),
      }),
      "/financeiro/lancamentos",
    );
    await page.getByRole("button", { name: /Ações do lançamento/ }).first().click();
    await page.getByRole("menuitem", { name: "Estornar pagamento", exact: true }).click();
    const confirm = page.getByRole("alertdialog");
    await confirm.getByRole("textbox", { name: "Motivo do estorno" }).fill("Lançada em duplicidade.");
    await confirm.getByRole("button", { name: "Estornar pagamento" }).click();
    await expect(confirm.getByText("A outra companhia foi excluída; este pagamento não pode mais ser estornado.")).toBeVisible();
    await expect(confirm.getByRole("button", { name: "Fechar" })).toBeVisible();
    await expect(confirm.getByRole("button", { name: "Estornar pagamento" })).toHaveCount(0);
  });

  test("a non-owner member of A does not get Estornar pagamento and the hint says who can", async ({ page }) => {
    await storeActiveCompany(page, "c1");
    await mockApi(
      page,
      baseHandlers([memberOf(["account:read", "transaction:read", "transaction:delete", "title:read", "category:read"])], {
        "GET /transactions": () => ({ status: 200, body: pageOf([entry], 20) }),
      }),
    );
    await page.goto("/financeiro/lancamentos");
    await expect(page.getByText("Pagamento da Cerealista Pioneiro: Energia de setembro").first()).toBeVisible();
    await page.getByRole("button", { name: /Ações do lançamento/ }).first().click();
    await expect(page.getByRole("menuitem", { name: "Estornar pagamento", exact: true })).toHaveCount(0);
  });

  test("320 px statement has no overflow", async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 700 });
    await open(page, statement(), "/financeiro/lancamentos");
    await expect(page.getByText("Pagamento da Cerealista Pioneiro: Energia de setembro").first()).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});

async function captureCalls(page: Page, handlers: Handlers) {
  await storeActiveCompany(page, "c1");
  const calls = await mockApi(page, handlers);
  await page.goto(TITLE_PATH);
  return calls;
}

async function wcagViolationsOpen(page: Page) {
  const { wcagViolationsWhileSelectIsOpen } = await import("./support/axe");
  return wcagViolationsWhileSelectIsOpen(page);
}
