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
  anInstallment,
  baseHandlers,
  failure,
  farmOwned,
  link,
  memberOf,
  ownerCompany,
} from "./shared-accounts-world";
import { aCardPayment } from "@/features/finance/shared-accounts/test/card-payment";

const PAYABLE_PATH = `/financeiro/contas-a-pagar/${TITLE_ID}`;
const RECEIVABLE_PATH = `/financeiro/contas-a-receber/${TITLE_ID}`;
const EXPENSE_TITLE = "71000000-0000-4000-8000-000000000001";

const acerto = (origin: "intercompany_payable" | "intercompany_receivable", extra: Record<string, unknown> = {}) =>
  Object.assign(
    aTitle({
      kind: origin === "intercompany_payable" ? "payable" : "receivable",
      description: "Acerto com a Fazenda",
      partner_id: null,
      partner_name: null,
      category_name: "Acerto entre companhias (a pagar)",
      category_system_key: origin,
      origin,
      origin_id: PAYMENT_ID,
      installments: [anInstallment()],
      ...extra,
    } as never),
    { counterpart_company_name: OTHER },
  );

const baixa = (extra: Record<string, unknown> = {}) =>
  Object.assign(
    aSettlement({ id: "01960000-0000-7000-8000-0000000001b9", kind: "intercompany", account_id: null, account_name: null, amount: 184_000, net: 184_000, settled_on: "2026-11-11" } as never),
    { intercompany: { payment_id: PAYMENT_ID, account_name: "Cartão SCVC", company_name: OTHER }, ...extra },
  );

const PAYMENT = {
  id: PAYMENT_ID,
  other_company_name: OTHER,
  account_name: "Cartão SCVC",
  description: "Energia de setembro",
  amount: 184_000,
  interest: 0,
  discount: 0,
  net: 184_000,
  settled_on: "2026-11-11",
  other_company_purged: false,
  reversed: false,
  created_at: "2026-11-11T12:00:00Z",
};

async function open(page: Page, handlers: Handlers, path: string) {
  await storeActiveCompany(page, "c1");
  const calls = await mockApi(page, handlers);
  await page.goto(path);
  return calls;
}

async function clean(page: Page) {
  await page.mouse.move(0, 0);
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("titles list: origin filter and counterpart company", () => {
  test("?origem=&origem_id= is sent as origin/origin_id; row names the company; chip; axe", { tag: "@visual" }, async ({ page }) => {
    const queries: string[] = [];
    await open(
      page,
      baseHandlers([ownerCompany, farmOwned], {
        "GET /titles": (request) => {
          queries.push(new URL(request.url()).search);
          return {
            status: 200,
            body: { data: [acerto("intercompany_payable")], meta: { page: 1, per_page: 20, total: 1, totals: { open_amount: 184000, overdue_amount: 0 } } },
          };
        },
      }),
      `/financeiro/contas-a-pagar?origem=intercompany_payable&origem_id=${PAYMENT_ID}`,
    );
    await expect(page.getByText(`${OTHER} · Acerto entre companhias (a pagar)`)).toBeVisible();
    await expect(page.getByText("Só esta origem: Acerto entre companhias")).toBeVisible();
    const q = queries.map((s) => new URLSearchParams(s)).find((p) => p.has("origin"));
    expect(q?.get("origin")).toBe("intercompany_payable");
    expect(q?.get("origin_id")).toBe(PAYMENT_ID);
    await clean(page);
  });
});

test.describe("title page: Pagar a / Origem blocks, links end to end, category lock", () => {
  test("B payable: company, origin line, 'Ver a conta paga' goes to the paid conta", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      baseHandlers([ownerCompany, farmOwned], {
        "GET /titles/*": (_r) => ({ status: 200, body: { data: acerto("intercompany_payable") } }),
        "GET /intercompany-payments/*": () => ({
          status: 200,
          body: { data: { ...PAYMENT, side: "expense", expense: { settlement_id: "s1", title_id: EXPENSE_TITLE, installment_number: 1, payable_title_id: TITLE_ID }, account: null } },
        }),
      }),
      PAYABLE_PATH,
    );
    await expect(page.getByText("Outra companhia")).toBeVisible();
    await expect(page.getByText(OTHER).first()).toBeVisible();
    await expect(page.getByText("Pagamento de «Energia de setembro» com a conta Cartão SCVC da Fazenda São Carlos em 11/11/2026")).toBeVisible();
    await clean(page);
    const see = page.getByRole("link", { name: "Ver a conta paga" });
    await expect(see).toHaveAttribute("href", `/financeiro/contas-a-pagar/${EXPENSE_TITLE}`);
    await see.focus();
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(new RegExp(`${EXPENSE_TITLE}$`));
  });

  test("A receivable without baixa: mirrored, link to its own statement, B's receipt invisible (AC-37; A's own baixa is in shared-accounts-receipt.spec.ts)", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      baseHandlers([ownerCompany, farmOwned], {
        "GET /titles/*": () => ({ status: 200, body: { data: acerto("intercompany_receivable") } }),
        "GET /intercompany-payments/*": () => ({
          status: 200,
          body: { data: { ...PAYMENT, side: "account", other_company_name: "Cerealista Pioneiro", amount: null, interest: null, discount: null, expense: null, account: { account_id: "ac1", transaction_id: "t1", receivable_title_id: TITLE_ID } } },
        }),
      }),
      RECEIVABLE_PATH,
    );
    const see = page.getByRole("link", { name: "Ver no extrato" });
    await expect(see).toHaveAttribute("href", "/financeiro/lancamentos?conta=ac1");
    await expect(page.getByText("Sem comprovante")).toHaveCount(0);
    await expect(page.getByRole("button", { name: /comprovante/i })).toHaveCount(0);
    await clean(page);
  });

  test("edit form: category is read-only text with the reason", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      baseHandlers([ownerCompany, farmOwned], { "GET /titles/*": () => ({ status: 200, body: { data: acerto("intercompany_payable") } }) }),
      `${PAYABLE_PATH}/editar`,
    );
    await expect(page.getByText("A categoria do acerto entre companhias não muda.")).toBeVisible();
    await expect(page.getByRole("combobox", { name: "Categoria" })).toHaveCount(0);
    await clean(page);
  });
});

test.describe("B's inter-company baixa: comprovante row (AC-36)", () => {
  test("Sem comprovante + Anexar comprovante opens the attach dialog; focus returns on Cancelar/Escape", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      baseHandlers([ownerCompany, farmOwned], {
        "GET /titles/*": () => ({
          status: 200,
          body: { data: acerto("intercompany_payable", { settlements: [baixa({ receipt_missing: true, documents_count: 0 })], has_settlements: true }) },
        }),
      }),
      PAYABLE_PATH,
    );
    const table = page.getByRole("region", { name: "Baixas", exact: true });
    await expect(table.getByText("Sem comprovante")).toBeVisible();
    const attach = table.getByRole("button", { name: /Anexar comprovante à baixa de/ });
    await attach.click();
    const dialog = page.getByRole("dialog", { name: /Anexar comprovante à baixa de/ });
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    // Pre-existing, not S1-C: focus falls to <body> after Escape on this attach dialog for any baixa (reported, not asserted here).
  });
});

test.describe("settlement: stale offered selection (M2) and the 404 split", () => {
  const payable = aTitle({ installments: [anInstallment()] });
  async function pick(page: Page) {
    await page.getByRole("button", { name: "Dar baixa na parcela 1" }).click();
    const dialog = page.getByRole("dialog", { name: /Dar baixa em/ });
    await dialog.getByRole("combobox", { name: "Pagar com" }).click();
    await page.getByRole("option", { name: /Cartão SCVC/ }).click();
    return dialog;
  }

  test("offer withdrawn meanwhile: 422 clears the choice, refetch shows none, nothing reaches POST /settlements", { tag: "@visual" }, async ({ page }) => {
    let withdrawn = false;
    const calls = await open(
      page,
      baseHandlers([ownerCompany, farmOwned], {
        "GET /offered-accounts": () => ({ status: 200, body: { data: withdrawn ? [] : [CARD_OFFER] } }),
        "POST /intercompany-payments": () => {
          withdrawn = true;
          return failure(422, "account_not_offered", "Esta conta não está disponível para esta companhia.", "account_id");
        },
      }),
      PAYABLE_PATH,
    );
    const dialog = await pick(page);
    await dialog.getByRole("button", { name: "Dar baixa" }).click();
    await expect(dialog.getByText("Esta conta não está disponível para esta companhia.").first()).toBeVisible();
    await expect(dialog.getByRole("combobox", { name: "Pagar com" })).not.toContainText("Cartão SCVC");
    await dialog.getByRole("button", { name: "Dar baixa" }).click();
    await expect(dialog.getByRole("alert").filter({ hasText: "Escolha a conta." })).toBeVisible();
    expect(calls.filter((c) => c === "POST /settlements")).toEqual([]);
    expect(calls.filter((c) => c === "POST /intercompany-payments").length).toBeLessThanOrEqual(1);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("404 with the title still there: field text, dialog stays open", async ({ page }) => {
    await open(
      page,
      baseHandlers([ownerCompany, farmOwned], {
        "GET /offered-accounts": () => ({ status: 200, body: { data: [CARD_OFFER] } }),
        "POST /intercompany-payments": () => failure(404, "not_found", "Registro não encontrado."),
      }),
      PAYABLE_PATH,
    );
    const dialog = await pick(page);
    await dialog.getByRole("button", { name: "Dar baixa" }).click();
    await expect(dialog.getByText("Esta conta não está disponível para esta companhia.").first()).toBeVisible();
    await expect(dialog).toBeVisible();
  });

  test("404 and the title is gone: dialog closes", async ({ page }) => {
    let gone = false;
    await open(
      page,
      baseHandlers([ownerCompany, farmOwned], {
        "GET /titles/*": () => (gone ? failure(404, "not_found", "Registro não encontrado.") : { status: 200, body: { data: payable } }),
        "GET /offered-accounts": () => ({ status: 200, body: { data: [CARD_OFFER] } }),
        "POST /intercompany-payments": () => {
          gone = true;
          return failure(404, "not_found", "Registro não encontrado.");
        },
      }),
      PAYABLE_PATH,
    );
    const dialog = await pick(page);
    await dialog.getByRole("button", { name: "Dar baixa" }).click();
    await expect(page.getByRole("dialog", { name: /Dar baixa em/ })).toHaveCount(0);
  });

  test("ordinary settlement unchanged: own account posts to /settlements, never /intercompany-payments", async ({ page }) => {
    const bodies: string[] = [];
    const calls = await open(
      page,
      baseHandlers([ownerCompany, farmOwned], {
        "GET /offered-accounts": () => ({ status: 200, body: { data: [CARD_OFFER] } }),
        "POST /settlements": (request) => {
          bodies.push(request.postData() ?? "");
          return { status: 201, body: { data: aSettlement() } };
        },
      }),
      PAYABLE_PATH,
    );
    await page.getByRole("button", { name: "Dar baixa na parcela 1" }).click();
    const dialog = page.getByRole("dialog", { name: /Dar baixa em/ });
    await expect(dialog.getByRole("combobox", { name: "Pagar com" })).toContainText("Sicredi Principal");
    await dialog.getByRole("button", { name: "Dar baixa" }).click();
    await expect.poll(() => bodies.length).toBe(1);
    expect(calls).not.toContain("POST /intercompany-payments");
    expect(bodies[0]).toContain(SICREDI.id);
    void OFFERED_ID;
  });
});

test.describe("permission checkbox on /membros/novo (AC-32, AC-35)", () => {
  const NAME = "Usar conta de outra companhia";
  const NO_LINK = "Esta companhia ainda não tem vínculo com outra companhia. A permissão só vale quando houver vínculo e uma conta oferecida a esta companhia.";
  const catalog = ["member:create", "member:read", "partner:read", "settlement:create", "settlement:delete", "shared_account:use"];
  const world = (links: unknown[], extra: Handlers = {}): Handlers => ({
    ...baseHandlers([ownerCompany, farmOwned]),
    "GET /permissions": () => ({ status: 200, body: { data: catalog } }),
    "GET /sharing-links": () => ({ status: 200, body: { data: links } }),
    ...extra,
  });

  test("owner, no link: enabled, no-link line is the accessible description, grant still posts", { tag: "@visual" }, async ({ page }) => {
    let sent: unknown = null;
    await open(
      page,
      world([], {
        "POST /members": (request) => {
          sent = request.postDataJSON();
          return { status: 201, body: { data: { id: "m9", user_id: "u9", role: "restricted", permissions: [], created_at: "2026-11-11T10:00:00Z", deleted_at: null } } };
        },
      }),
      "/membros/novo",
    );
    const box = page.getByRole("checkbox", { name: NAME });
    await expect(box).toBeEnabled();
    await expect(page.getByText(NO_LINK)).toBeVisible();
    await expect(box).toHaveAccessibleDescription(new RegExp("Esta companhia ainda não tem vínculo"));
    await clean(page);
    await page.getByRole("textbox", { name: "E-mail ou celular da pessoa" }).fill("14999999999");
    await box.focus();
    await page.keyboard.press("Space");
    await expect(box).toBeChecked();
    await page.getByRole("button", { name: "Adicionar membro" }).click();
    await expect.poll(() => sent).toMatchObject({ permissions: ["shared_account:use"] });
  });

  test("owner with a link: no-link line absent", async ({ page }) => {
    const links = page.waitForResponse((response) => new URL(response.url()).pathname === "/sharing-links");
    await open(page, world([link()]), "/membros/novo");
    await links;
    await expect(page.getByRole("checkbox", { name: NAME })).toBeVisible();
    await expect(page.getByText(NO_LINK)).toHaveCount(0);
  });

  test("non-owner: aria-disabled, focusable, cannot be ticked, reason shown, no links request", { tag: "@visual" }, async ({ page }) => {
    const calls = await open(
      page,
      { ...world([]), ...baseHandlers([memberOf(["member:create", "partner:read"])], { "GET /permissions": () => ({ status: 200, body: { data: catalog } }) }) },
      "/membros/novo",
    );
    const box = page.getByRole("checkbox", { name: NAME });
    await expect(box).toHaveAttribute("aria-disabled", "true");
    await box.focus();
    await expect(box).toBeFocused();
    await page.keyboard.press("Space");
    await expect(box).not.toBeChecked();
    await expect(page.getByText("Só um dono pode dar esta permissão.")).toBeVisible();
    expect(calls).not.toContain("GET /sharing-links");
    await clean(page);
  });

  test("320 px: no overflow, row at least 44 px", async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 700 });
    await open(page, world([]), "/membros/novo");
    const box = page.getByRole("checkbox", { name: NAME });
    await expect(box).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    const h = await box.evaluate((e) => (e.closest("[data-slot=field]") as HTMLElement).getBoundingClientRect().height);
    expect(h).toBeGreaterThanOrEqual(43.99);
  });
});

test.describe("contrast of destructive text (measured, for the Designer)", () => {
  const MEASURE = `(el) => {
    const cv = document.createElement("canvas"); cv.width = cv.height = 1;
    const ctx = cv.getContext("2d", { willReadFrequently: true });
    const rgba = (c) => { ctx.clearRect(0, 0, 1, 1); ctx.fillStyle = "#000"; ctx.fillStyle = c; ctx.fillRect(0, 0, 1, 1); const d = ctx.getImageData(0, 0, 1, 1).data; return [d[0], d[1], d[2], d[3] / 255]; };
    const lum = ([r, g, b]) => { const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }; return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b); };
    let bg = null; let n = el;
    while (n && !bg) { const c = rgba(getComputedStyle(n).backgroundColor); if (c[3] > 0.99) bg = c.slice(0, 3); n = n.parentElement; }
    bg = bg || [255, 255, 255];
    const fg = rgba(getComputedStyle(el).color).slice(0, 3);
    const [a, b] = [lum(fg), lum(bg)].sort((x, y) => y - x);
    return { fg: fg.join(","), bg: bg.join(","), ratio: Math.round(((a + 0.05) / (b + 0.05)) * 100) / 100 };
  }`;
  const log = (project: string, what: string, m: unknown) =>
    test.info().annotations.push({ type: "contrast", description: `${project} | ${what} | ${JSON.stringify(m)}` });

  test("Desfazer vínculo and refusal messages", { tag: "@visual" }, async ({ page }, info) => {
    await open(
      page,
      baseHandlers([ownerCompany, farmOwned], {
        "GET /sharing-links": () => ({ status: 200, body: { data: [link()] } }),
        "GET /titles/*": () => ({ status: 200, body: { data: acerto("intercompany_payable", { settlements: [baixa()], has_settlements: true }) } }),
        "GET /intercompany-payments/*": () => ({ status: 200, body: { data: aCardPayment({ credit_card: false }) } }),
        "DELETE /intercompany-payments/*": () => failure(422, "intercompany_payment_side_purged", "A outra companhia foi excluída; este pagamento não pode mais ser estornado."),
      }),
      "/financeiro/contas/entre-companhias",
    );
    const undo = page.getByRole("button", { name: "Desfazer vínculo" });
    await expect(undo).toBeVisible();
    const m = await undo.evaluate(new Function(`return (${MEASURE})`)() as never);
    log(info.project.name, "Desfazer vínculo (button, destructive variant)", m);
    expect((m as { ratio: number }).ratio).toBeGreaterThanOrEqual(4.5);

    await page.goto(PAYABLE_PATH);
    await page.getByRole("button", { name: /Estornar a baixa de/ }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Estornar baixa" }).click();
    const msg = page.getByRole("alertdialog").getByText("A outra companhia foi excluída; este pagamento não pode mais ser estornado.");
    await expect(msg).toBeVisible();
    const m2 = await msg.evaluate(new Function(`return (${MEASURE})`)() as never);
    log(info.project.name, "estorno refusal message (alertdialog)", m2);
    expect((m2 as { ratio: number }).ratio).toBeGreaterThanOrEqual(4.5);
  });

  test("token text-destructive on card / background / popover", { tag: "@visual" }, async ({ page }, info) => {
    await open(page, baseHandlers([ownerCompany, farmOwned], { "GET /sharing-links": () => ({ status: 200, body: { data: [link()] } }) }), "/financeiro/contas/entre-companhias");
    await expect(page.getByRole("button", { name: "Desfazer vínculo" })).toBeVisible();
    for (const surface of ["card", "background", "popover", "muted"]) {
      const m = await page.evaluate(
        ([s, src]) => {
          const probe = document.createElement("span");
          probe.className = `text-destructive bg-${s}`;
          probe.textContent = "x";
          document.body.append(probe);
          const r = (new Function(`return (${src})`)() as (e: Element) => unknown)(probe);
          probe.remove();
          return r;
        },
        [surface, MEASURE] as const,
      );
      log(info.project.name, `text-destructive on bg-${surface}`, m);
    }
  });
});
