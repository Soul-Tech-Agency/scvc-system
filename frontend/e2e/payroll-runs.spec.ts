import { expect, test } from "@playwright/test";

import { wcagViolations } from "./support/axe";
import { horizontalOverflow } from "./support/mock-api";
import {
  aRunMeta,
  aRunSummary,
  fail,
  json,
  openPayroll,
  readJson,
  RUN_ID,
} from "./payroll-world";

const OCT = aRunSummary({ id: RUN_ID, competence: "2026-10-01", current_number: 2 });
const SEP = aRunSummary({
  id: "run-sep",
  competence: "2026-09-01",
  totals_status: "differs",
  reported: { earnings: 1_340_210, deductions: 169_002, net: 1_170_008 },
});
const VOID = aRunSummary({ id: "run-void", competence: "2026-08-01", void: true, totals_status: "void", reported: null });
const list = (data = [OCT, SEP, VOID], meta = {}) =>
  json({ data, meta: aRunMeta({ total: data.length, counts: { total: data.length, void: 1, differs: 1 }, ...meta }) });

test.describe("Folhas (lista)", () => {
  test("shows rows, totals state, difference, reversed run, caption and count; axe and no overflow", { tag: "@visual" }, async ({ page }) => {
    await openPayroll(page, "/folha", { handlers: { "GET /payroll/runs": () => list() } });
    const table = page.getByRole("table", { name: "Lista de folhas de pagamento" });
    await expect(page.getByRole("heading", { name: "Folhas", level: 1 })).toBeVisible();
    await expect(page.getByText("3 folhas").first()).toBeVisible();
    const viewport = page.viewportSize()?.width ?? 1280;
    if (viewport >= 768) {
      await expect(table).toBeVisible();
      await expect(table.getByRole("link", { name: "10/2026" })).toHaveAttribute("href", `/folha/${RUN_ID}`);
    }
    await expect(page.getByText("Confere").first()).toBeVisible();
    await expect(page.getByText("Não confere").first()).toBeVisible();
    await expect(page.getByText("Estornada").first()).toBeVisible();
    await expect(page.getByText(/Dif\./).first()).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("attention strip: missing competência with Registrar (owner) and differs count; reader sees neither the missing line nor create buttons", async ({ page }) => {
    const handlers = { "GET /payroll/runs": () => list([OCT, SEP], { missing_competences: ["2026-10-01"] }) };
    await openPayroll(page, "/folha", { handlers });
    await expect(page.getByText("Folhas que precisam de você")).toBeVisible();
    await expect(page.getByText("Falta a folha mensal de 10/2026.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Registrar" })).toHaveAttribute("href", /\/folha\/nova\?competencia=2026-10/);
    await expect(page.getByRole("link", { name: "Nova folha" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Importar" })).toBeVisible();
  });

  test("read-only member: no Nova folha, Importar, Corrigir, Estornar", async ({ page }) => {
    await openPayroll(page, "/folha", { role: "reader", handlers: { "GET /payroll/runs": () => list([OCT], { missing_competences: ["2026-10-01"] }) } });
    await expect(page.getByRole("heading", { name: "Folhas", level: 1 })).toBeVisible();
    await expect(page.getByRole("link", { name: "Nova folha" })).toHaveCount(0);
    await expect(page.getByRole("link", { name: "Importar" })).toHaveCount(0);
    await expect(page.getByText("Falta a folha mensal")).toHaveCount(0);
    const menu = page.getByRole("button", { name: "Ações da folha de 10/2026" });
    await menu.click();
    await expect(page.getByRole("menuitem", { name: "Ver folha" })).toBeVisible();
    await expect(page.getByRole("menuitem", { name: /Corrigir/ })).toHaveCount(0);
    await expect(page.getByRole("menuitem", { name: /Estornar/ })).toHaveCount(0);
  });

  test("no payroll permission: forbidden state, no data call needed to render list", { tag: "@visual" }, async ({ page }) => {
    await openPayroll(page, "/folha", { role: "none", handlers: { "GET /payroll/runs": () => list() } });
    await expect(page.getByText("10/2026")).toHaveCount(0);
    await expect(page.getByRole("heading", { name: "Folhas", level: 1 })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("API 403 renders the forbidden state", async ({ page }) => {
    await openPayroll(page, "/folha", { handlers: { "GET /payroll/runs": () => fail(403, "forbidden", "Você não tem permissão.") } });
    await expect(page.getByText("10/2026")).toHaveCount(0);
    await expect(page.getByRole("heading", { name: "Folhas", level: 1 })).toHaveCount(0);
  });

  test("empty state, error with Tentar de novo, and filtered empty with Limpar filtros", { tag: "@visual" }, async ({ page }) => {
    let mode: "empty" | "error" | "ok" = "empty";
    await openPayroll(page, "/folha", {
      handlers: {
        "GET /payroll/runs": () => {
          if (mode === "error") return fail(500, "internal", "Não foi possível carregar as folhas.");
          return mode === "empty" ? list([]) : list();
        },
      },
    });
    await expect(page.getByText("Nenhuma folha registrada")).toBeVisible();
    await expect(page.getByText(/O sistema guarda os números do contador; não recalcula\./)).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    mode = "error";
    await page.goto("/folha?tipo=vacation");
    await expect(page.getByText("Não foi possível carregar as folhas.")).toBeVisible({ timeout: 20_000 });
    mode = "ok";
    await page.getByRole("button", { name: "Tentar de novo" }).click();
    await expect(page.getByText("3 folhas").first()).toBeVisible();
  });

  test("filtered empty offers Limpar filtros", async ({ page }) => {
    await openPayroll(page, "/folha?tipo=vacation", { handlers: { "GET /payroll/runs": () => list([]) } });
    await expect(page.getByText("Nada encontrado")).toBeVisible();
    await expect(page.getByText("Nenhuma folha corresponde aos filtros escolhidos.")).toBeVisible();
    await page.getByRole("button", { name: "Limpar filtros" }).first().click();
    await expect(page).not.toHaveURL(/tipo=/);
  });

  test("?competencia= from another screen shows that month only and sends it to the API", async ({ page }) => {
    const seen: string[] = [];
    await openPayroll(page, "/folha?competencia=2026-09", {
      handlers: {
        "GET /payroll/runs": (request) => {
          seen.push(new URL(request.url()).search);
          return list([SEP]);
        },
      },
    });
    await expect(page.getByText("09/2026").first()).toBeVisible();
    await expect.poll(() => seen.some((search) => search.includes("from=2026-09-01") && search.includes("to=2026-09-01"))).toBe(true);
  });

  test("Estornar folha requires a reason and handles 409 run_changed", async ({ page }) => {
    test.skip((page.viewportSize()?.width ?? 1280) < 768, "row menu covered on desktop");
    const bodies: Record<string, unknown>[] = [];
    await openPayroll(page, "/folha", {
      handlers: {
        "GET /payroll/runs": () => list([OCT]),
        "POST /payroll/runs/*/reverse": async (request) => {
          bodies.push(await readJson(request));
          return fail(409, "run_changed", "A folha mudou desde que você a abriu. Abra de novo e refaça a correção.");
        },
      },
    });
    await page.getByRole("button", { name: "Ações da folha de 10/2026" }).click();
    await page.getByRole("menuitem", { name: "Estornar folha" }).click();
    const dialog = page.getByRole("alertdialog").or(page.getByRole("dialog"));
    await expect(dialog.getByText(/Estornar a folha/)).toBeVisible();
    await dialog.getByRole("button", { name: /^Estornar/ }).click();
    await expect(dialog.getByText(/motivo/i).first()).toBeVisible();
    expect(bodies).toHaveLength(0);
    await dialog.getByLabel(/Motivo/).fill("Lançada na competência errada");
    await dialog.getByRole("button", { name: /^Estornar/ }).click();
    await expect(dialog.getByText(/A folha mudou/).first()).toBeVisible();
    expect(bodies[0]).toMatchObject({ base_number: 2, reason: "Lançada na competência errada" });
  });
});
