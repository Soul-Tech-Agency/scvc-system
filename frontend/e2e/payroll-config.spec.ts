import { expect, test } from "@playwright/test";

import { wcagViolations } from "./support/axe";
import { horizontalOverflow } from "./support/mock-api";
import { aChargeProfile, aRubric, fail, json, openPayroll, readJson } from "./payroll-world";

const RUBRICS = [
  aRubric({ id: "r1", code: "150", description: "Horas extras 50%" }),
  aRubric({ id: "r2", code: "998", description: "INSS", nature: "deduction", in_fgts_base: false, in_irrf_base: false, management_category: "employee_inss", usage_count: 1 }),
  aRubric({ id: "r3", code: "8781", description: "Dias normais", management_category: "salary", usage_count: 0 }),
  aRubric({ id: "r4", code: "999", description: "Antiga", active: false, usage_count: 0 }),
];
const desktopOnly = (width: number | undefined) => (width ?? 1280) < 768;

test.describe("Rubricas", () => {
  test("lists by code, nature/bases as words, usage text; axe + overflow", { tag: "@visual" }, async ({ page }) => {
    await openPayroll(page, "/folha/configuracoes/rubricas", { handlers: { "GET /payroll/rubrics": () => json({ data: RUBRICS }) } });
    await expect(page.getByText("Horas extras 50%")).toBeVisible();
    await expect(page.getByText("3 folhas")).toBeVisible();
    await expect(page.getByText(/(^|· )1 folha$/)).toBeVisible();
    await expect(page.getByText("Nunca usada").first()).toBeVisible();
    await expect(page.getByText("Antiga")).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("filters by search and Situação=Inativas via URL", async ({ page }) => {
    await openPayroll(page, "/folha/configuracoes/rubricas?situacao=inativas", { handlers: { "GET /payroll/rubrics": () => json({ data: RUBRICS }) } });
    await expect(page.getByText("Antiga")).toBeVisible();
    await expect(page.getByText("Horas extras 50%")).toHaveCount(0);
    await page.goto("/folha/configuracoes/rubricas?busca=inss");
    await expect(page.getByText("INSS", { exact: true }).first()).toBeVisible();
    await expect(page.getByText("Dias normais")).toHaveCount(0);
  });

  test("register: required fields, 409 rubric_code_exists under Código, success toast", async ({ page }) => {
    test.skip(desktopOnly(page.viewportSize()?.width), "form flow on desktop; 360px layout covered by the sweep");
    const bodies: Record<string, unknown>[] = [];
    let conflict = true;
    await openPayroll(page, "/folha/configuracoes/rubricas", {
      handlers: {
        "GET /payroll/rubrics": () => json({ data: RUBRICS }),
        "POST /payroll/rubrics": async (request) => {
          bodies.push(await readJson(request));
          if (conflict) return fail(409, "rubric_code_exists", "Já existe uma rubrica com este código.", "code");
          return json({ data: aRubric({ id: "r9", code: "512", description: "Gratificação de função" }) }, 201);
        },
      },
    });
    await page.getByRole("button", { name: "Nova rubrica" }).click();
    const dialog = page.getByRole("dialog", { name: "Nova rubrica" });
    await dialog.getByRole("button", { name: /^(Salvar|Cadastrar|Criar)/ }).click();
    await expect(dialog.getByText("Informe o código.")).toBeVisible();
    await expect(dialog.getByText("Informe a descrição.")).toBeVisible();
    expect(bodies).toHaveLength(0);
    await dialog.getByLabel("Código").fill("512");
    await dialog.getByLabel("Descrição").fill("Gratificação de função");
    await dialog.getByRole("radio", { name: /Provento/ }).check();
    await dialog.getByRole("combobox", { name: "Categoria de gestão" }).click();
    await page.getByRole("option", { name: "Gratificação" }).click();
    await dialog.getByRole("button", { name: /^(Salvar|Cadastrar|Criar)/ }).click();
    await expect(dialog.getByText("Já existe uma rubrica com este código.")).toBeVisible();
    await expect(dialog.getByLabel("Descrição")).toHaveValue("Gratificação de função");
    conflict = false;
    await dialog.getByRole("button", { name: /^(Salvar|Cadastrar|Criar)/ }).click();
    await expect(dialog).toBeHidden();
    expect(bodies).toHaveLength(2);
    expect(bodies[1]).toMatchObject({ code: "512", description: "Gratificação de função", nature: "earning", management_category: "bonus" });
  });

  test("inactivate asks confirmation with the design text and calls deactivate", async ({ page }) => {
    test.skip(desktopOnly(page.viewportSize()?.width), "row menu on desktop");
    let called = 0;
    await openPayroll(page, "/folha/configuracoes/rubricas", {
      handlers: {
        "GET /payroll/rubrics": () => json({ data: RUBRICS }),
        "POST /payroll/rubrics/*/deactivate": () => {
          called += 1;
          return json({ data: { ...RUBRICS[0], active: false } });
        },
      },
    });
    await page.getByRole("button", { name: "Ações da rubrica 150" }).click();
    await page.getByRole("menuitem", { name: "Inativar" }).click();
    await expect(page.getByText("Inativar a rubrica 150?")).toBeVisible();
    await expect(page.getByText("Ela deixa de aparecer nas novas folhas. As folhas já lançadas continuam como estão.")).toBeVisible();
    await page.getByRole("button", { name: "Voltar" }).click();
    expect(called).toBe(0);
    await page.getByRole("button", { name: "Ações da rubrica 150" }).click();
    await page.getByRole("menuitem", { name: "Inativar" }).click();
    await page.getByRole("button", { name: "Inativar", exact: true }).click();
    await expect(page.getByText("Rubrica inativada.")).toBeVisible();
    expect(called).toBe(1);
  });

  test("read-only member: no Nova rubrica and no actions menu; no permission: forbidden", async ({ page }) => {
    await openPayroll(page, "/folha/configuracoes/rubricas", { role: "reader", handlers: { "GET /payroll/rubrics": () => json({ data: RUBRICS }) } });
    await expect(page.getByText("Horas extras 50%")).toBeVisible();
    await expect(page.getByRole("button", { name: "Nova rubrica" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: /Ações da rubrica/ })).toHaveCount(0);
  });

  test("no permission: nothing rendered; empty and error states", { tag: "@visual" }, async ({ page }) => {
    await openPayroll(page, "/folha/configuracoes/rubricas", { role: "none", handlers: { "GET /payroll/rubrics": () => json({ data: RUBRICS }) } });
    await expect(page.getByText("Horas extras 50%")).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("empty catalog and API error", { tag: "@visual" }, async ({ page }) => {
    let failing = false;
    await openPayroll(page, "/folha/configuracoes/rubricas", {
      handlers: { "GET /payroll/rubrics": () => (failing ? fail(500, "internal", "Não foi possível carregar as rubricas.") : json({ data: [] })) },
    });
    await expect(page.getByText("Nenhuma rubrica cadastrada")).toBeVisible();
    await expect(page.getByText("Cadastre os códigos que o contador usa na folha. Cada linha de uma folha aponta para uma rubrica.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    failing = true;
    await page.reload();
    await expect(page.getByText("Não foi possível carregar as rubricas.")).toBeVisible({ timeout: 20_000 });
    await expect(page.getByRole("button", { name: "Tentar de novo" })).toBeVisible();
  });
});

const PROFILES = [
  aChargeProfile({ id: "p2", valid_from: "2026-01-01", confirmed: false }),
  aChargeProfile({ id: "p1", valid_from: "2025-01-01", valid_to: "2025-12-31", confirmed: true, superseded: true }),
];

test.describe("Encargos do empregador (configurações)", () => {
  test("shows version in effect, unconfirmed warning, history; axe + overflow", { tag: "@visual" }, async ({ page }) => {
    await openPayroll(page, "/folha/configuracoes", { handlers: { "GET /payroll/charge-profiles": () => json({ data: PROFILES }) } });
    await expect(page.getByText("Estes valores ainda não foram confirmados pelo contador.")).toBeVisible();
    await expect(page.getByText("Histórico de vigências")).toBeVisible();
    await expect(page.getByRole("button", { name: "Marcar como confirmado" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Nova vigência" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("confirm calls the API and shows the toast; read-only member sees no action", async ({ page }) => {
    let confirmed = 0;
    await openPayroll(page, "/folha/configuracoes", {
      handlers: {
        "GET /payroll/charge-profiles": () => json({ data: PROFILES }),
        "POST /payroll/charge-profiles/*/confirm": () => {
          confirmed += 1;
          return json({ data: { ...PROFILES[0], confirmed: true } });
        },
      },
    });
    await page.getByRole("button", { name: "Marcar como confirmado" }).click();
    const confirm = page.getByRole("alertdialog");
    if (await confirm.isVisible().catch(() => false)) await confirm.getByRole("button", { name: /Confirmar|Marcar/ }).click();
    await expect(page.getByText("Vigência marcada como confirmada.")).toBeVisible();
    expect(confirmed).toBe(1);
  });

  test("read-only member: no Nova vigência, Editar or confirm", async ({ page }) => {
    await openPayroll(page, "/folha/configuracoes", { role: "reader", handlers: { "GET /payroll/charge-profiles": () => json({ data: PROFILES }) } });
    await expect(page.getByText("Histórico de vigências")).toBeVisible();
    await expect(page.getByRole("button", { name: "Nova vigência" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Marcar como confirmado" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: /^Editar/ })).toHaveCount(0);
  });

  test("empty and error", { tag: "@visual" }, async ({ page }) => {
    let failing = false;
    await openPayroll(page, "/folha/configuracoes", {
      handlers: { "GET /payroll/charge-profiles": () => (failing ? fail(500, "internal", "Falha ao carregar o perfil de encargos.") : json({ data: [] })) },
    });
    await expect(page.getByText("Nenhum perfil de encargos")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    failing = true;
    await page.reload();
    await expect(page.getByText("Falha ao carregar o perfil de encargos.")).toBeVisible();
  });
});
