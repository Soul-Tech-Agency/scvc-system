import { expect, test, type Page } from "@playwright/test";

import { PARTNER_ID, anEmployee } from "@/features/staff/test/factories";
import { aCompany, aPartnerDetail, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const PERMISSIONS = ["employee:read", "employee:update", "partner:read"];
const manager = aCompany({
  id: "c9",
  membership: { member_id: "m9", role: "restricted", permissions: PERMISSIONS, effective_permissions: PERMISSIONS },
});
const linked = {
  user_id: "u1",
  user_phone: "+5514999999999",
  user_is_member: true,
  user_is_owner: false,
  user_member_since: "2026-11-05",
};
const STILL = "Ele foi desligado e ainda tem acesso à companhia.";

type Employee = ReturnType<typeof anEmployee>;

async function open(page: Page, initial: Employee, extra: Handlers = {}, path = `/funcionarios/${initial.id}`) {
  let employee = initial;
  await page.clock.setFixedTime(new Date("2026-11-27T02:30:00Z"));
  await storeActiveCompany(page, manager.id);
  const calls = await mockApi(page, {
    ...signedIn({ companies: [manager] }),
    "GET /employees": () => ({ status: 200, body: pageOf([employee]) }),
    "GET /employees/*": () => ({ status: 200, body: { data: employee } }),
    "GET /partners/*": () => ({
      status: 200,
      body: { data: aPartnerDetail({ id: PARTNER_ID, name: "José da Silva", phone: "+5514999999999", types: ["employee"] }) },
    }),
    "POST /employees/*/terminate": (request) => {
      const { terminated_on } = request.postDataJSON() as { terminated_on: string };
      employee = { ...employee, terminated_on, status: terminated_on < "2026-11-26" ? "terminated" : "active" };
      return { status: 200, body: { data: employee } };
    },
    "PATCH /employees/*": () => {
      employee = { ...employee, terminated_on: null, status: "active" };
      return { status: 200, body: { data: employee } };
    },
    ...extra,
  });
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

async function openTerminate(page: Page) {
  await page.getByRole("button", { name: "Mais ações" }).click();
  await page.getByRole("menuitem", { name: "Desligar" }).click();
  const dialog = page.getByRole("dialog", { name: "Desligar José da Silva" });
  await expect(dialog).toBeVisible();
  return { dialog, date: dialog.getByLabel("Último dia de trabalho") };
}

test.describe("Access of a terminated employee", () => {
  test("the dialog says when the access ends and follows the date", { tag: "@visual" }, async ({ page }) => {
    const calls = await open(page, anEmployee(linked));
    const { dialog, date } = await openTerminate(page);
    await expect(date).toBeFocused();
    await expect(date).toHaveValue("26/11/2026");
    await expect(dialog.getByText("O acesso de José à companhia termina em 27/11/2026, no dia seguinte ao último dia de trabalho.")).toBeVisible();
    await date.fill("30/11/2026");
    await expect(dialog.getByText(/termina em 01\/12\/2026/)).toBeVisible();
    await date.fill("04/11/2026");
    await expect(dialog.getByText(/continua, porque ele foi adicionado como membro depois dessa data/)).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    const box = await dialog.boundingBox();
    const viewport = page.viewportSize();
    expect(box && viewport && box.x >= 0 && box.x + box.width <= viewport.width && box.y >= 0 && box.y + box.height <= viewport.height).toBe(true);
    await date.fill("20/11/2026");
    await expect(dialog.getByText("O acesso de José à companhia termina assim que você desligar.")).toBeVisible();
    await date.press("Enter");

    await expect(dialog).toBeHidden();
    await expect(page.getByText("Funcionário desligado.", { exact: true })).toBeVisible();
    await expect(page.getByText("Desligado em 20/11/2026")).toBeVisible();
    await expect(page.getByText(STILL)).toBeVisible();
    expect(calls.filter((call) => call.includes("/members"))).toEqual([]);
  });

  test("an owner gets the warning, the toast, and the line on the page", { tag: "@visual" }, async ({ page }) => {
    await open(page, anEmployee({ ...linked, user_is_owner: true }));
    const { dialog, date } = await openTerminate(page);
    await expect(
      dialog.getByText(
        "José está entre os donos da companhia e continua com o acesso depois do desligamento. O sistema nunca remove o acesso de um dono.",
      ),
    ).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await date.fill("20/11/2026");
    await dialog.getByRole("button", { name: "Desligar" }).click();
    await expect(page.getByText("Funcionário desligado. José continua com o acesso, porque está entre os donos da companhia.")).toBeVisible();
    await expect(page.getByText(`${STILL} Ele é dono da companhia.`)).toBeVisible();
    await expect(page.getByRole("button", { name: "Remover o acesso" })).toHaveCount(0);
  });

  test("undoing after the access ended says it does not come back", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      anEmployee({ ...linked, user_is_member: false, user_member_since: null, status: "terminated", terminated_on: "2026-11-20" }),
    );
    await page.getByRole("button", { name: "Mais ações" }).click();
    await page.getByRole("menuitem", { name: "Desfazer o desligamento" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Desfazer o desligamento de José da Silva?" });
    await expect(dialog).toContainText(
      "Desfazer o desligamento não devolve o acesso. Para José voltar a usar o sistema, adicione-o de novo como membro.",
    );
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await dialog.getByRole("button", { name: "Desfazer o desligamento" }).click();
    await expect(page.getByText("Desligamento desfeito.")).toBeVisible();
  });

  test("after a past date, the page reads the employee once more and shows the access ended", async ({ page }) => {
    let terminated = false;
    let reads = 0;
    const employee = anEmployee({ ...linked, status: "terminated", terminated_on: "2026-11-20" });
    await open(page, anEmployee(linked), {
      "GET /employees/*": () => {
        if (!terminated) return { status: 200, body: { data: anEmployee(linked) } };
        reads += 1;
        const removed = { ...employee, user_is_member: false, user_member_since: null };
        return { status: 200, body: { data: reads === 1 ? employee : removed } };
      },
      "POST /employees/*/terminate": () => {
        terminated = true;
        return { status: 200, body: { data: employee } };
      },
    });
    const { date } = await openTerminate(page);
    await date.fill("20/11/2026");
    await date.press("Enter");
    await expect(page.getByText(STILL)).toBeVisible();
    await expect(page.getByText(/não é mais membro da companhia, então ele não entra/)).toBeVisible({ timeout: 10_000 });
    await expect(page.getByText(STILL)).toHaveCount(0);
    expect(reads).toBe(2);
  });

  test("terminating from the list in Todos reads it once more and shows the access ended", async ({ page }) => {
    let terminated = false;
    let reads = 0;
    const employee = anEmployee({ ...linked, status: "terminated", terminated_on: "2026-11-20" });
    await open(
      page,
      anEmployee(linked),
      {
        "GET /employees": () => {
          if (!terminated) return { status: 200, body: pageOf([anEmployee(linked)]) };
          reads += 1;
          const removed = { ...employee, user_is_member: false, user_member_since: null };
          return { status: 200, body: pageOf([reads === 1 ? employee : removed]) };
        },
        "POST /employees/*/terminate": () => {
          terminated = true;
          return { status: 200, body: { data: employee } };
        },
      },
      "/funcionarios?situacao=all",
    );
    await page.getByRole("button", { name: "Ações de José da Silva" }).click();
    await page.getByRole("menuitem", { name: "Desligar" }).click();
    const dialog = page.getByRole("dialog", { name: "Desligar José da Silva" });
    await dialog.getByLabel("Último dia de trabalho").fill("20/11/2026");
    await dialog.getByRole("button", { name: "Desligar" }).click();
    await expect(dialog).toBeHidden();
    await expect(page.getByText("Funcionário desligado.", { exact: true })).toBeVisible();
    await expect(page.getByText("Desligado em 20/11/2026")).toBeVisible();
    await expect(page.getByText("(14) 99999-9999")).toBeVisible();
    await expect(page.getByText("Conta fora da companhia")).toBeVisible({ timeout: 10_000 });
    expect(reads).toBe(2);
  });

  test("the row menu of the list opens the same dialog, and a conflict offers Atualizar", async ({ page }) => {
    const message = "Este registro foi alterado por outra pessoa. Atualize e tente de novo.";
    await open(
      page,
      anEmployee(linked),
      { "POST /employees/*/terminate": () => ({ status: 409, body: errorBody("conflict", message) }) },
      "/funcionarios",
    );
    await page.getByRole("button", { name: "Ações de José da Silva" }).click();
    await page.getByRole("menuitem", { name: "Desligar" }).click();
    const dialog = page.getByRole("dialog", { name: "Desligar José da Silva" });
    await expect(dialog.getByText(/termina em 27\/11\/2026/)).toBeVisible();
    await dialog.getByRole("button", { name: "Desligar" }).click();
    await expect(dialog.getByText(message)).toBeVisible();
    await dialog.getByRole("button", { name: "Atualizar" }).click();
    await expect(dialog).toBeHidden();
  });

  test("an employee gone meanwhile closes the dialog and shows the not-found page", async ({ page }) => {
    let gone = false;
    const missing = { status: 404, body: errorBody("not_found", "Registro não encontrado.") };
    const employee = anEmployee(linked);
    await open(page, employee, {
      "GET /employees/*": () => (gone ? missing : { status: 200, body: { data: employee } }),
      "POST /employees/*/terminate": () => {
        gone = true;
        return missing;
      },
    });
    const { dialog } = await openTerminate(page);
    await dialog.getByRole("button", { name: "Desligar" }).click();
    await expect(dialog).toBeHidden();
    await expect(page.getByText("Registro não encontrado")).toBeVisible();
  });
});
