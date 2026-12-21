import { expect, test } from "@playwright/test";

import { aProvisionBalance, aStatementRow, amounts } from "@/test/payroll/provisions";

import { wcagViolations } from "./support/axe";
import { horizontalOverflow } from "./support/mock-api";
import { aRunMeta, aRunSummary, fail, json, openPayroll, RUN_ID } from "./payroll-world";

const ANA = aProvisionBalance();
const ZE = aProvisionBalance({
  employee_id: "e-ze",
  employee_name: "José Lima",
  terminated_on: "2026-09-30",
  balance: amounts(0, 0, 61_250, 0),
  month: amounts(0, 0, 21_250, 0),
});
const LATE = aProvisionBalance({
  employee_id: "e-late",
  employee_name: "Carla Dias",
  terminated_on: "2026-12-15",
  balance: amounts(1_000, 0, 1_000, 0),
});
const MARIA = aProvisionBalance({
  employee_id: "e-maria",
  employee_name: "Maria Souza",
  balance: amounts(-12_000, 0, 70_000, 0),
  month: amounts(0, 0, 21_000, 0),
});
const REMOVED = aProvisionBalance({
  employee_id: "e-removed",
  employee_name: null,
  employee_purged: true,
  balance: amounts(5_000, 0, 5_000, 0),
});
const ROWS = [REMOVED, MARIA, ZE, ANA, LATE];
const monthly = aRunSummary({ id: RUN_ID, competence: "2026-10-01" });
const runs = (data = [monthly]) => json({ data, meta: aRunMeta({ total: data.length }) });
const statement = (rows = [aStatementRow()]) => json({ data: rows });
const isNarrow = (width: number | undefined) => (width ?? 1280) < 768;

test.describe("Provisões", () => {
  test("list: figures, sorted rows, removed last, Desligado rule, negative badge, axe + overflow", { tag: "@visual" }, async ({ page }) => {
    await openPayroll(page, "/folha/provisoes?competencia=2026-10", {
      handlers: { "GET /payroll/provisions": () => json({ data: ROWS }), "GET /payroll/runs": () => runs() },
    });
    await expect(page.getByRole("heading", { name: "Provisões", level: 1 })).toBeVisible();
    await expect(page.getByText(/Saldo no fim de 10\/2026/)).toBeVisible();
    await expect(page.getByText("Provisionado no mês").first()).toBeVisible();
    await expect(page.getByText(/Ainda não há folha mensal/)).toHaveCount(0);
    await expect(page.getByText("Funcionário removido").first()).toBeVisible();
    await expect(page.getByText("Saldo negativo").first()).toBeVisible();
    // Desligado only when terminated_on is on/before the last day of the competência
    const rowOf = (name: string) => page.locator("tr, li").filter({ hasText: name }).first();
    await expect(rowOf("José Lima")).toContainText("Desligado");
    await expect(rowOf("Carla Dias")).not.toContainText("Desligado");
    const text = await page.locator("main").innerText();
    expect(text.indexOf("Ana Souza")).toBeLessThan(text.indexOf("Funcionário removido"));
    expect(text.indexOf("Maria Souza")).toBeLessThan(text.indexOf("Funcionário removido"));
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("competência without a monthly run: carried balances + info note + link (AC-15 ruling)", { tag: "@visual" }, async ({ page }) => {
    await openPayroll(page, "/folha/provisoes?competencia=2026-11", {
      handlers: { "GET /payroll/provisions": () => json({ data: [ANA] }), "GET /payroll/runs": () => runs([]) },
    });
    const note = page.getByRole("status").filter({ hasText: "Ainda não há folha mensal de 11/2026" });
    await expect(note).toContainText("nada foi provisionado em 11/2026");
    await expect(note.getByRole("link", { name: "Registrar folha" })).toHaveAttribute("href", /\/folha\/nova\?competencia=2026-11/);
    await expect(page.getByText("Ana Souza").first()).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("only a reversed monthly run still shows the note; runs read failing shows no note and no error", async ({ page }) => {
    await openPayroll(page, "/folha/provisoes?competencia=2026-10", {
      handlers: {
        "GET /payroll/provisions": () => json({ data: [ANA] }),
        "GET /payroll/runs": () => runs([aRunSummary({ competence: "2026-10-01", void: true })]),
      },
    });
    await expect(page.getByText(/Ainda não há folha mensal de 10\/2026/)).toBeVisible();
    const failing = await page.context().newPage();
    await openPayroll(failing, "/folha/provisoes?competencia=2026-10", {
      handlers: { "GET /payroll/provisions": () => json({ data: [ANA] }), "GET /payroll/runs": () => fail(500, "internal", "x") },
    });
    await expect(failing.getByText("Ana Souza").first()).toBeVisible();
    await expect(failing.getByText(/Ainda não há folha mensal/)).toHaveCount(0);
    await expect(failing.locator("main").getByRole("alert")).toHaveCount(0);
  });

  test("empty, error with retry, forbidden", async ({ page, browser }) => {
    await openPayroll(page, "/folha/provisoes?competencia=2026-10", {
      handlers: { "GET /payroll/provisions": () => json({ data: [] }), "GET /payroll/runs": () => runs([]) },
    });
    await expect(page.getByText("Nenhuma provisão até 10/2026")).toBeVisible();
    await expect(page.getByRole("link", { name: "Registrar folha" })).toBeVisible();

    const bad = await browser.newPage({ locale: "pt-BR" });
    let ok = false;
    await openPayroll(bad, "/folha/provisoes?competencia=2026-10", {
      handlers: {
        "GET /payroll/provisions": () => (ok ? json({ data: [ANA] }) : fail(500, "internal", "x")),
        "GET /payroll/runs": () => runs(),
      },
    });
    await expect(bad.getByRole("button", { name: /Tentar de novo/ })).toBeVisible();
    ok = true;
    await bad.getByRole("button", { name: /Tentar de novo/ }).click();
    await expect(bad.getByText("Ana Souza").first()).toBeVisible();
    await bad.close();

    const none = await browser.newPage({ locale: "pt-BR" });
    await openPayroll(none, "/folha/provisoes", { role: "none" });
    await expect(none.getByText("Ana Souza")).toHaveCount(0);
    await expect(none.getByRole("heading", { name: /acesso|permiss/i }).first()).toBeVisible();
    await none.close();
  });

  test("reader (payroll:read) sees the list but no 'Registrar folha' in the note", async ({ page }) => {
    await openPayroll(page, "/folha/provisoes?competencia=2026-11", {
      role: "reader",
      handlers: { "GET /payroll/provisions": () => json({ data: [ANA] }), "GET /payroll/runs": () => runs([]) },
    });
    await expect(page.getByText(/Ainda não há folha mensal de 11\/2026/)).toBeVisible();
    await expect(page.getByRole("link", { name: "Registrar folha" })).toHaveCount(0);
  });

  test("filters: default Com saldo hides zero balances, Todos shows them, Saldo negativo, search without accents", async ({ page }) => {
    const ZERO = aProvisionBalance({ employee_id: "e-zero", employee_name: "Zero Silva", balance: amounts(0, 0, 0, 0), month: amounts(0, 0, 0, 0) });
    await openPayroll(page, "/folha/provisoes?competencia=2026-10", {
      handlers: { "GET /payroll/provisions": () => json({ data: [ANA, MARIA, ZERO] }), "GET /payroll/runs": () => runs() },
    });
    await expect(page.getByText("Zero Silva")).toHaveCount(0);
    await page.getByLabel("Mostrar").click();
    await page.getByRole("option", { name: "Todos" }).click();
    await expect(page.getByText("Zero Silva").first()).toBeVisible();
    await page.getByLabel("Mostrar").click();
    await page.getByRole("option", { name: "Saldo negativo" }).click();
    await expect(page.getByText("Maria Souza").first()).toBeVisible();
    await expect(page.getByText("Ana Souza")).toHaveCount(0);
    await page.getByLabel("Mostrar").click();
    await page.getByRole("option", { name: "Todos" }).click();
    await page.getByRole("textbox", { name: "Buscar funcionário" }).fill("jose");
    await expect(page.getByText("Nenhum funcionário corresponde")).toBeVisible();
    await page.getByRole("textbox", { name: "Buscar funcionário" }).fill("zero");
    await expect(page.getByText("Zero Silva").first()).toBeVisible();
  });

  test("statement sheet: movements, Ver a folha link, overpaid line, focus return, Esc closes", { tag: "@visual" }, async ({ page }) => {
    const rows = [
      aStatementRow({ competence: "2026-10-01", balance: amounts(-12_000, 0, 90_000, 8_000) }),
      aStatementRow({
        competence: "2026-09-01",
        kind: "consumption",
        run_type: "vacation",
        version: 1,
        run_id: RUN_ID,
        amounts: amounts(150_000, 20_000, 0, 0),
        balance: amounts(-12_000, 0, 90_000, 8_000),
      }),
      aStatementRow({ competence: "2026-08-01", kind: "opening", run_id: null }),
    ];
    await openPayroll(page, "/folha/provisoes?competencia=2026-10", {
      handlers: {
        "GET /payroll/provisions": () => json({ data: [ANA] }),
        "GET /payroll/provisions/*": () => statement(rows),
        "GET /payroll/runs": () => runs(),
      },
    });
    const opener = page.getByRole("button", { name: "Ver extrato de Ana Souza" });
    await opener.focus();
    await page.keyboard.press("Enter");
    const sheet = page.getByRole("dialog", { name: "Provisões de Ana Souza" });
    await expect(sheet).toBeVisible();
    await expect(page).toHaveURL(/funcionario=01960000/);
    await expect(sheet.getByText("Provisão do mês (1/12 + 1/3)").first()).toBeVisible();
    await expect(sheet.getByText(/Consumo: folha .* de 09\/2026 \(versão 1\)/).first()).toBeVisible();
    const link = sheet.getByRole("link", { name: /^Ver a folha .* de 09\/2026, versão 1$/ }).first();
    await expect(link).toHaveAttribute("href", `/folha/${RUN_ID}?versao=1`);
    await expect(sheet.getByRole("link", { name: /Ver a folha/ })).toHaveCount(1); // none on accrual/opening rows
    await expect(sheet.getByText("Pago além do provisionado.").first()).toBeVisible();
    await sheet.getByText("Como é calculado").click();
    await expect(sheet.getByText(/Férias: 1\/12 do mês mais 1\/3/)).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    if (!isNarrow(page.viewportSize()?.width)) expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await page.keyboard.press("Escape");
    await expect(sheet).toBeHidden();
    await expect(page).not.toHaveURL(/funcionario=/);
    await expect(opener).toBeFocused();
  });

  test("statement for a removed employee: title, info line, no name", async ({ page }) => {
    await openPayroll(page, "/folha/provisoes?competencia=2026-10&funcionario=e-removed", {
      handlers: {
        "GET /payroll/provisions": () => json({ data: [REMOVED] }),
        "GET /payroll/provisions/*": () => statement(),
        "GET /payroll/runs": () => runs(),
      },
    });
    const sheet = page.getByRole("dialog", { name: "Provisões de funcionário removido" });
    await expect(sheet).toBeVisible();
    await expect(sheet.getByText("Este funcionário foi removido do cadastro. O nome e o cargo não estão mais disponíveis; os valores continuam na folha.")).toBeVisible();
    await expect(sheet.getByText("e-removed")).toHaveCount(0);
  });
});
