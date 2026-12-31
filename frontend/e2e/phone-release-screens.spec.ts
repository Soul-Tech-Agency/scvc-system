import { expect, test, type Locator, type Page } from "@playwright/test";

import { aClosing as aHarvestClosing, CLOSING_ID } from "@/features/finance/test/harvest-closings";
import {
  SALE_ID,
  SETTLEMENT_ID,
  SPLIT_CONTRACT_A,
  SPLIT_CONTRACT_B,
  TITLE_ID,
  aCategory,
  aSettlement,
  aSplitCandidate,
  aTicketToSplit,
  aTitle,
  anAccount,
  anInstallment,
} from "@/features/finance/test/factories";
import { aFiscalProfile, aTaxRule, cooperative, nonTaxpayer, ruralProducer, taxpayer } from "@/features/fiscal/test/factories";
import { aRow } from "@/features/fiscal/import/test-fixtures";
import { EMPLOYEE_ID, PARTNER_ID, aClosing, aDay, aDayEmployee, aPair, aSheet, anEmployee } from "@/features/staff/test/factories";
import { JOAO, ME_ID, aStep, aTask, anEntry } from "@/features/tasks/test/factories";
import { aTicketProduct, anOwnExitTicket } from "@/features/weighing/test/factories";
import { aCompany, aPartnerDetail, aProduct, aUser, errorBody, pageOf } from "@/test/factories";

import { farming } from "./farming-mock";
import { SHORT, open as openCommerce, worldOf } from "./finance-commerce-world";
import { BATCH_ID, mockImports } from "./invoice-import-world";
import { json, openPayroll } from "./payroll-world";
import { waitForAnimations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";
import { answerNote } from "./support/producer-note";
import { openAs, weighing } from "./weighing-mock";

test.use({ viewport: { width: 375, height: 812 }, hasTouch: true });

test.beforeEach(() => {
  test.skip(test.info().project.name !== "desktop", "the spec sets its own phone width");
});

async function photo(page: Page, name: string): Promise<void> {
  const path = test.info().outputPath(`${name}.png`);
  await page.screenshot({ path, animations: "disabled" });
  await test.info().attach(name, { path, contentType: "image/png" });
}

// The area a finger can hit, pseudo-elements and labels included, not only the drawn box.
async function smallTargets(scope: Locator): Promise<string[]> {
  return scope.evaluate((root) => {
    const found: string[] = [];
    const selector =
      "button, [role=switch], [role=combobox], [role=radio], [role=checkbox], input:not([type=hidden]):not([type=file]), textarea";
    for (const element of Array.from(root.querySelectorAll<HTMLElement>(selector))) {
      if (element.closest("[aria-hidden=true], [inert]") || element.matches(":disabled")) continue;
      element.scrollIntoView({ block: "center" });
      const rect = element.getBoundingClientRect();
      if (rect.width <= 2 || rect.height <= 2 || getComputedStyle(element).visibility === "hidden") continue;
      const group = element.closest("[data-slot=input-group]");
      const labels = Array.from((element as HTMLInputElement).labels ?? []);
      const boxes = [rect, ...(group ? [group.getBoundingClientRect()] : []), ...labels.map((label) => label.getBoundingClientRect())];
      const x = rect.left + rect.width / 2;
      const y = rect.top + rect.height / 2;
      const hits = (dx: number, dy: number) => {
        const hit = document.elementFromPoint(x + dx, y + dy);
        return hit !== null && (element.contains(hit) || labels.some((label) => label.contains(hit)));
      };
      const tall = boxes.some((box) => box.height >= 43.5) || (hits(0, -21.5) && hits(0, 21.5));
      const iconOnly = element.tagName === "BUTTON" && (element.textContent ?? "").trim() === "" && !element.getAttribute("role");
      const wide = !iconOnly || rect.width >= 43.5 || (hits(-21.5, 0) && hits(21.5, 0));
      if (tall && wide) continue;
      const name = element.getAttribute("aria-label") || labels[0]?.textContent || element.textContent || element.id;
      found.push(`${element.tagName.toLowerCase()} "${name?.trim().slice(0, 40)}" ${Math.round(rect.width)}x${Math.round(rect.height)}`);
    }
    window.scrollTo(0, 0);
    return found;
  });
}

async function wideTables(scope: Locator): Promise<number[]> {
  return scope.evaluate((root) =>
    Array.from(root.querySelectorAll("table"))
      .filter((table) => table.getBoundingClientRect().width > 0)
      .map((table) => Math.round(table.scrollWidth - (table.parentElement?.clientWidth ?? 0)))
      .filter((extra) => extra > 1),
  );
}

async function reachable(page: Page, target: Locator): Promise<void> {
  await target.scrollIntoViewIfNeeded();
  await waitForAnimations(page);
  await expect(target).toBeInViewport({ ratio: 1 });
  const covered = await target.evaluate((element) => {
    if (element.matches(":disabled")) return "";
    const rect = element.getBoundingClientRect();
    const hit = document.elementFromPoint(rect.left + rect.width / 2, rect.top + rect.height / 2);
    return hit && element.contains(hit) ? "" : (hit?.outerHTML.slice(0, 120) ?? "nothing");
  });
  expect(covered, "what covers the main button").toBe("");
}

async function fitsThePhone(page: Page, name: string, main: Locator, dialog?: Locator): Promise<void> {
  const scope = dialog ?? page.getByRole("main");
  await expect(scope).toBeVisible();
  await expect(main).toBeVisible();
  await waitForAnimations(page);
  await photo(page, name);
  expect.soft(await horizontalOverflow(page), `${name}: the page scrolls sideways`).toBeLessThanOrEqual(0);
  if (dialog) {
    const box = await dialog.boundingBox();
    expect.soft(box && box.y >= -0.5 && box.y + box.height <= 812.5, `${name}: the window fits the screen`).toBe(true);
    expect
      .soft(await dialog.evaluate((element) => element.scrollWidth - element.clientWidth), `${name}: window sideways`)
      .toBeLessThanOrEqual(0);
  }
  expect.soft(await wideTables(scope), `${name}: tables that scroll sideways`).toEqual([]);
  expect.soft(await smallTargets(scope), `${name}: touch targets under 44 px`).toEqual([]);
  await reachable(page, main);
}

async function openWith(page: Page, path: string, handlers: Handlers, companyId: string = owner.id): Promise<void> {
  await storeActiveCompany(page, companyId);
  await mockApi(page, handlers);
  await page.goto(path);
  await waitForHydration(page);
}

function paidTitle(): Handlers {
  const account = anAccount({ name: "Sicredi PJ", opening_on: "2026-01-01" });
  const settlement = aSettlement({ id: SETTLEMENT_ID, amount: 4_800_000, net: 4_800_000, settled_on: "2026-09-25" });
  const title = aTitle({
    kind: "receivable",
    description: "Venda soja TX",
    partner_name: "TX",
    amount: 5_000_000,
    settled_amount: 4_800_000,
    open_amount: 200_000,
    status: "partial",
    has_settlements: true,
    installments: [
      anInstallment({ due_on: "2026-09-30", amount: 5_000_000, settled: 4_800_000, open: 200_000, status: "partial" }),
    ],
    settlements: [settlement],
  });
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf([account]) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: account } }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory()]) }),
    "GET /titles/*": () => ({ status: 200, body: { data: title } }),
  };
}

test("new manual ticket, both steps", async ({ page }) => {
  await openAs(page, "/balanca/tickets/novo", weighing());
  const next = page.getByRole("button", { name: "Continuar", exact: true });
  await fitsThePhone(page, "01-ticket-manual-etapa-1", next);

  await page.getByRole("radio", { name: "Entrada" }).check();
  await page.getByRole("combobox", { name: "Produto", exact: true }).click();
  await page.getByRole("option", { name: /^Milho/ }).first().click();
  await page.getByRole("combobox", { name: "Produtor" }).click();
  await page.getByRole("option").first().click();
  await page.getByRole("textbox", { name: "Placa do cavalo" }).fill("ABC1D23");
  await next.click();
  await page.getByRole("button", { name: /^Mais dados/ }).click();
  await fitsThePhone(page, "02-ticket-manual-etapa-2", next);
});

test("refused loads and the window that sends one again", async ({ page }) => {
  const load = {
    ticket: anOwnExitTicket({
      id: "r2",
      scale_code: "48229",
      stock_status: "rejected",
      stock_rejection: "insufficient_stock",
      product: aTicketProduct({ product_name: "Milho em grão para ração de confinamento" }),
    }),
    can_repost: true,
    repost_blocker: null,
    balance_kg: "9000",
    balance_after_kg: "-8460",
    balance_harvests: [{ harvest_id: null, harvest_name: null }],
  };
  await openAs(page, "/balanca/tickets/recusados", {
    "GET /tickets/refused": () => ({ status: 200, body: pageOf([load]) }),
    ...weighing(),
  });
  const send = page.getByRole("button", { name: "Relançar o ticket 48229" });
  await fitsThePhone(page, "03-cargas-recusadas", send);
  await send.click();
  const dialog = page.getByRole("alertdialog");
  await fitsThePhone(page, "04-relancar", dialog.getByRole("button", { name: "Relançar", exact: true }), dialog);
});

test("moisture mark of the scale's discounts", async ({ page }) => {
  await openAs(page, "/balanca/codigos/descontos", weighing());
  await fitsThePhone(page, "05-marca-de-umidade", page.getByRole("switch", { name: /^É umidade/ }).first());
});

test("bell and its sound", async ({ page }) => {
  await openAs(page, "/balanca/tickets", weighing());
  await page.getByRole("button", { name: /^Avisos/ }).click();
  const sheet = page.getByRole("dialog", { name: "Avisos" });
  await fitsThePhone(page, "06-sino-e-som", sheet.getByRole("switch", { name: "Som dos avisos" }), sheet);
});

test("invitation to the time clock", async ({ page }) => {
  const permissions = ["employee:read", "employee:update", "partner:read", "time_punch:update", "member:create"];
  const manager = aCompany({
    id: "c9",
    membership: { member_id: "m9", role: "restricted", permissions, effective_permissions: permissions },
  });
  await openWith(
    page,
    `/funcionarios/${anEmployee().id}`,
    {
      ...signedIn({ companies: [manager] }),
      "GET /employees/*": () => ({ status: 200, body: { data: anEmployee() } }),
      "GET /employees/*/time-clock": () => ({
        status: 200,
        body: { data: { state: "not_invited", phone: null, invited_at: null, ready_from: null } },
      }),
      "GET /partners/*": () => ({
        status: 200,
        body: { data: aPartnerDetail({ id: PARTNER_ID, name: "José da Silva", phone: "+5514999999999", types: ["employee"] }) },
      }),
    },
    manager.id,
  );
  const invite = page.getByRole("button", { name: "Convidar para bater o ponto" });
  await fitsThePhone(page, "07-funcionario", invite);
  await invite.click();
  const dialog = page.getByRole("dialog", { name: "Convidar José da Silva para bater o ponto" });
  await fitsThePhone(page, "08-convite-do-ponto", dialog.getByRole("button", { name: "Abrir o WhatsApp" }), dialog);
});

test("the day of everyone's time clock", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  const now = "2026-10-16T17:30:00Z";
  await page.clock.setFixedTime(new Date(now));
  await openWith(page, "/ponto", {
    ...signedIn(),
    "GET /employees": () => ({ status: 200, body: pageOf([], 100) }),
    "GET /time-sheets/day": () => ({
      status: 200,
      body: { data: { date: "2026-10-16", employees: [aDayEmployee()], days_to_check: [] }, meta: { server_time: now } },
    }),
  });
  const date = page.getByRole("textbox", { name: "Dia", exact: true });
  await expect(date).toHaveValue("16/10/2026");
  const weekday = await page.getByText("sexta-feira", { exact: true }).boundingBox();
  expect(await date.evaluate((input) => input.scrollWidth - input.clientWidth), "the date is cut").toBeLessThanOrEqual(0);
  expect(weekday?.height, "the weekday breaks in two lines").toBeLessThanOrEqual(24.5);
  await fitsThePhone(page, "22-ponto-do-dia", page.getByRole("button", { name: "Dia anterior" }));
});

test("time sheet of the month and the window that closes it", async ({ page }) => {
  const now = "2026-11-04T13:00:00Z";
  const day = aDay("2026-10-16", [
    aPair("2026-10-16T10:58:00Z", "2026-10-16T14:30:00Z"),
    aPair("2026-10-16T16:00:00Z", "2026-10-16T20:32:00Z"),
  ]);
  await page.clock.setFixedTime(new Date(now));
  await openWith(page, `/funcionarios/${EMPLOYEE_ID}/ponto?mes=2026-10`, {
    ...signedIn(),
    "GET /employees/*": () => ({ status: 200, body: { data: anEmployee() } }),
    "GET /employees/*/time-sheets/*": () => ({
      status: 200,
      body: { data: aSheet({ days: [day], closing: null as ReturnType<typeof aClosing> | null }), meta: { server_time: now } },
    }),
  });
  const close = page.getByRole("button", { name: "Fechar o mês de outubro de 2026" });
  await fitsThePhone(page, "09-folha-de-ponto", close);
  await close.click();
  const dialog = page.getByRole("dialog");
  await fitsThePhone(page, "10-fechar-o-mes", dialog.getByRole("button", { name: "Fechar mês" }), dialog);
});

test("purchase with a price above the contract, and its question", async ({ page }) => {
  const contract = worldOf(SHORT).purchaseFixed.id;
  await openCommerce(page, `/comercial/compras/nova?contrato=${contract}`, SHORT, {
    "POST /purchases": () => ({ status: 422, body: errorBody("allocation_over_contract", "Confirme para lançar assim.") }),
  });
  await page.getByRole("textbox", { name: "Quantidade", exact: true }).fill("5000");
  await answerNote(page);
  await expect(page.getByRole("textbox", { name: "Preço das sacas acima do contrato" })).toBeVisible();
  const save = page.getByRole("button", { name: "Registrar compra", exact: true });
  await fitsThePhone(page, "11-compra-acima-do-contrato", save);
  await save.click();
  const dialog = page.getByRole("alertdialog", { name: "Lançar acima do contrato?" });
  await fitsThePhone(page, "12-pergunta-acima-do-contrato", dialog.getByRole("button", { name: "Lançar assim mesmo" }), dialog);
});

test("a payment and its reversal", async ({ page }) => {
  await openWith(page, `/financeiro/contas-a-receber/${TITLE_ID}`, paidTitle());
  const pay = page.getByRole("button", { name: /^Dar baixa/ }).first();
  await fitsThePhone(page, "13-conta", pay);
  await pay.click();
  const dialog = page.getByRole("dialog", { name: /^Dar baixa em/ });
  await fitsThePhone(page, "14-dar-baixa", dialog.getByRole("button", { name: "Dar baixa", exact: true }), dialog);
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();

  await page.getByRole("button", { name: "Estornar a baixa de 25/09/2026" }).click();
  const reversal = page.getByRole("alertdialog").or(page.getByRole("dialog"));
  await fitsThePhone(page, "15-estornar-baixa", reversal.getByRole("button", { name: /^Estornar/ }), reversal);
});

test("sale divided between contracts", async ({ page }) => {
  const sale = aTicketToSplit();
  await openWith(page, `/comercial/vendas/${SALE_ID}/dividir`, {
    ...signedIn(),
    "GET /sales/*": () => ({ status: 200, body: { data: sale } }),
    "GET /sales/*/allocation-suggestion": () => ({
      status: 200,
      body: {
        data: {
          candidates: [aSplitCandidate(), aSplitCandidate({ contract_id: SPLIT_CONTRACT_B, number: "038/2026" })],
          lines: [
            { contract_id: SPLIT_CONTRACT_A, quantity: 19_219_800 },
            { contract_id: SPLIT_CONTRACT_B, quantity: 57_280_200 },
          ],
        },
      },
    }),
    "GET /invoices": () => ({ status: 200, body: pageOf([]) }),
  });
  await fitsThePhone(page, "16-dividir-a-venda", page.getByRole("button", { name: "Salvar divisão" }));
});

test("outdated harvest closing and the window that reopens it", async ({ page }) => {
  await openWith(page, `/comercial/fechamentos-de-safra/${CLOSING_ID}`, {
    ...signedIn(),
    "GET /harvest-closings/*": () => ({ status: 200, body: { data: aHarvestClosing({ outdated: true }) } }),
  });
  await expect(page.getByText("Este fechamento está desatualizado")).toBeVisible();
  const actions = page.getByRole("button", { name: "Mais ações do fechamento" });
  await fitsThePhone(page, "17-fechamento-desatualizado", actions);
  await actions.click();
  await page.getByRole("menuitem", { name: "Reabrir safra" }).click();
  const dialog = page.getByRole("dialog", { name: /^Reabrir a safra/ });
  await fitsThePhone(page, "18-reabrir-safra", dialog.getByRole("button", { name: "Reabrir safra" }), dialog);
});

test("tasks list, a task and the window of a step", async ({ page }) => {
  const task = aTask({ id: "task-1", status: "in_progress", responsibles: [JOAO] });
  const steps = [aStep("Pedir o preço de cada loja da cidade e das cidades vizinhas, com o frete de cada uma")];
  await openWith(page, "/tarefas", {
    ...signedIn({ user: aUser({ id: ME_ID, name: "Ana Souza" }) }),
    "GET /tasks": () => ({ status: 200, body: pageOf([task]) }),
    "GET /tasks/*": () => ({ status: 200, body: { data: task } }),
    "GET /tasks/*/steps": () => ({ status: 200, body: { data: steps } }),
    "GET /tasks/*/files": () => ({ status: 200, body: { data: [] } }),
    "GET /tasks/*/timeline": () => ({ status: 200, body: { data: [anEntry()], next_cursor: null } }),
    "GET /purchase-requests": () => ({ status: 200, body: pageOf([]) }),
  });
  await fitsThePhone(page, "19-tarefas", page.getByRole("link", { name: "Nova tarefa" }).first());

  await page.goto("/tarefas/task-1");
  await waitForHydration(page);
  const actions = page.getByRole("button", { name: /^Ações do passo Pedir/ });
  await fitsThePhone(page, "20-tarefa", actions);
  await actions.click();
  await page.getByRole("menuitem", { name: "Renomear" }).click();
  const dialog = page.getByRole("dialog", { name: "Renomear o passo" });
  await fitsThePhone(page, "21-renomear-passo", dialog.getByRole("button", { name: "Salvar" }), dialog);
});

test.describe("at 320 px, the boxes that scroll sideways", () => {
  test.use({ viewport: { width: 320, height: 700 } });

  async function noSideways(page: Page, name: string, loaded: Locator): Promise<void> {
    await expect(loaded).toBeVisible();
    await waitForAnimations(page);
    await photo(page, name);
    expect(await horizontalOverflow(page), "the page scrolls sideways").toBeLessThanOrEqual(0);
  }

  test("harvest comparison", async ({ page }) => {
    await openWith(page, "/lavoura/comparacao", farming(), "f1");
    await noSideways(page, "320-comparacao", page.getByText("Total da safra").first());
  });

  test("payments of an account", async ({ page }) => {
    await openWith(page, `/financeiro/contas-a-receber/${TITLE_ID}`, paidTitle());
    await noSideways(page, "320-baixas", page.getByRole("button", { name: "Estornar a baixa de 25/09/2026" }));
  });

  test("tax rules", async ({ page }) => {
    await openWith(page, "/fiscal/regras", {
      ...signedIn(),
      "GET /fiscal-profile": () => ({ status: 200, body: { data: aFiscalProfile() } }),
      "GET /tax-profiles": () => ({ status: 200, body: pageOf([cooperative, taxpayer, nonTaxpayer, ruralProducer]) }),
      "GET /tax-rules": () => ({ status: 200, body: pageOf([aTaxRule()]) }),
      "GET /products": () => ({ status: 200, body: pageOf([aProduct({ id: "p-soja", name: "Soja" })]) }),
      "GET /invoices": () => ({ status: 200, body: pageOf([]) }),
    });
    await noSideways(page, "320-regras-fiscais", page.getByText(/combinações têm regra/));
  });

  test("files of an invoice import", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, {
      ...signedIn(),
      "GET /fiscal-profile": () => ({ status: 200, body: { data: aFiscalProfile() } }),
      "GET /partners": () => ({ status: 200, body: pageOf([]) }),
    });
    await mockImports(page, { files: [aRow()] });
    await page.goto(`/fiscal/importar/${BATCH_ID}`);
    await waitForHydration(page);
    await noSideways(page, "320-importar-notas", page.getByText("Nova").first());
  });

  test("problems of a payroll file", async ({ page }) => {
    const problems = [
      {
        row: 2,
        column: "codigo_rubrica",
        code: "unknown_rubric",
        severity: "error",
        message: "A rubrica 9999 não está cadastrada. Cadastre a rubrica e envie o arquivo de novo.",
      },
    ];
    await openPayroll(page, "/folha/importar", {
      handlers: {
        "GET /payroll/runs": () => json({ data: [], meta: { page: 1, per_page: 20, total: 0 } }),
        "POST /payroll/imports": () =>
          json(
            {
              data: {
                id: "01960000-0000-7000-8000-0000000001a0",
                format: "xlsx",
                competence: "2026-10-01",
                run_type: "monthly",
                status: "failed",
                mapping: {},
                problems,
                validated_at: "2026-11-14T12:00:00Z",
                expires_at: "2026-11-15T12:00:00Z",
              },
              detected: { encoding: "utf-8", separator: ";", header: [] },
              employees: 1,
              totals: { earnings: 0, deductions: 0, net: 0 },
            },
            201,
          ),
      },
    });
    await page.getByLabel(/Arquivo \(CSV ou Excel\)/).setInputFiles({
      name: "folha.xlsx",
      mimeType: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
      buffer: Buffer.from("x"),
    });
    await page.getByRole("button", { name: "Continuar" }).click();
    await noSideways(page, "320-problemas-da-folha", page.getByText(/A rubrica 9999/));
  });
});
