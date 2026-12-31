import { expect, test, type Page } from "@playwright/test";

import { PARTNER_ID, anEmployee } from "@/features/staff/test/factories";
import { aCompany, aPartnerDetail, errorBody } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const PERMISSIONS = ["employee:read", "employee:update", "partner:read", "time_punch:update", "member:create"];
const manager = aCompany({
  id: "c9",
  membership: { member_id: "m9", role: "restricted", permissions: PERMISSIONS, effective_permissions: PERMISSIONS },
});
const PHONE = "+5514999999999";
const INVITED = { state: "invited", phone: PHONE, invited_at: "2026-11-27T01:00:00Z", ready_from: null };

type Employee = ReturnType<typeof anEmployee>;

async function open(page: Page, access: object, extra: Handlers = {}) {
  const current: { access: object; employee: Employee } = { access, employee: anEmployee() };
  await page.clock.setFixedTime(new Date("2026-11-27T02:30:00Z"));
  await storeActiveCompany(page, manager.id);
  await page.context().route("https://wa.me/**", (route) => route.fulfill({ status: 200, contentType: "text/html", body: "WhatsApp" }));
  await mockApi(page, {
    ...signedIn({ companies: [manager] }),
    "GET /employees/*": () => ({ status: 200, body: { data: current.employee } }),
    "GET /employees/*/time-clock": () => ({ status: 200, body: { data: current.access } }),
    "GET /partners/*": () => ({
      status: 200,
      body: { data: aPartnerDetail({ id: PARTNER_ID, name: "José da Silva", phone: PHONE, types: ["employee"] }) },
    }),
    "POST /employees/*/time-clock/invitation": () => {
      current.access = INVITED;
      return { status: 200, body: { data: INVITED } };
    },
    "POST /employees/*/time-clock/account-name": () => ({
      status: 200,
      body: { data: { name: "José S.", phone: PHONE, reference: "01960000-0000-7000-8000-000000000abc" } },
    }),
    "POST /employees/*/time-clock/release": () => {
      current.employee = { ...current.employee, user_id: "u1", user_phone: PHONE, user_is_member: true, user_is_owner: false };
      return { status: 200, body: { data: { state: "ready", phone: PHONE, invited_at: null, ready_from: null } } };
    },
    ...extra,
  });
  await page.goto(`/funcionarios/${current.employee.id}`);
  await waitForHydration(page);
  return current;
}

test.describe("Inviting an employee to the time clock", () => {
  test("invites, and WhatsApp opens with the message", { tag: "@visual" }, async ({ page }) => {
    await open(page, { state: "not_invited", phone: null, invited_at: null, ready_from: null });
    await page.getByRole("button", { name: "Convidar para bater o ponto" }).click();
    const dialog = page.getByRole("dialog", { name: "Convidar José da Silva para bater o ponto" });
    await expect(dialog.getByLabel("Celular do funcionário")).toHaveValue("(14) 99999-9999");
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    const popup = page.waitForEvent("popup");
    await dialog.getByRole("button", { name: "Abrir o WhatsApp" }).click();
    const whatsApp = await popup;
    await whatsApp.waitForURL(/^https:\/\/wa\.me\/5514999999999\?text=/);
    expect(new URL(whatsApp.url()).searchParams.get("text")).toContain("Olá, José! Para bater o ponto da");
    expect(await whatsApp.evaluate(() => window.opener === null)).toBe(true);
    await expect(page.getByText("Convidado em 26/11/2026, no celular (14) 99999-9999. Ainda não criou a conta.")).toBeVisible();
    await expect(dialog).toBeHidden();
  });

  test("closes the tab when the invitation is refused", async ({ page, context }) => {
    await open(page, { state: "not_invited", phone: null, invited_at: null, ready_from: null }, {
      "POST /employees/*/time-clock/invitation": () => ({
        status: 429,
        body: errorBody("too_many_requests", "Muitas tentativas. Tente novamente mais tarde."),
      }),
    });
    await page.getByRole("button", { name: "Convidar para bater o ponto" }).click();
    await expect(page.getByLabel("Celular do funcionário")).toHaveValue("(14) 99999-9999");
    await page.getByRole("button", { name: "Abrir o WhatsApp" }).click();
    await expect(page.getByText("Muitas tentativas. Tente novamente mais tarde.")).toBeVisible();
    await expect.poll(() => context.pages().length).toBe(1);
  });

  test("moves the focus to the link when the browser blocks the tab", async ({ page }) => {
    await page.addInitScript(() => {
      window.open = () => null;
    });
    await open(page, { state: "not_invited", phone: null, invited_at: null, ready_from: null });
    await page.getByRole("button", { name: "Convidar para bater o ponto" }).click();
    await expect(page.getByLabel("Celular do funcionário")).toHaveValue("(14) 99999-9999");
    await page.getByRole("button", { name: "Abrir o WhatsApp" }).click();
    await expect(page.getByText("O navegador bloqueou o WhatsApp. Toque no botão para abrir.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Abrir o WhatsApp" })).toBeFocused();
    await expect(page.getByLabel("Celular do funcionário")).toHaveValue("(14) 99999-9999");
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("gives the focus back to the button when the confirmation is closed", async ({ page }) => {
    await open(page, { ...INVITED, state: "registered" });
    await page.getByRole("button", { name: "Liberar o ponto" }).click();
    await page.getByRole("button", { name: "Voltar" }).click();
    await expect(page.getByRole("alertdialog")).toBeHidden();
    await expect(page.getByRole("button", { name: "Liberar o ponto" })).toBeFocused();
  });

  test("shows the name, releases, and moves the focus to the section", { tag: "@visual" }, async ({ page }) => {
    await open(page, { ...INVITED, state: "registered", differs_from_register: true });
    await page.getByRole("button", { name: "Liberar o ponto" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Liberar o ponto para José da Silva?" });
    await expect(
      dialog.getByText("A conta do celular (14) 99999-9999 está no nome de José S. Confira se é a mesma pessoa. Ela vai ver só o que é dela."),
    ).toBeVisible();
    await expect(
      dialog.getByText("Este celular é diferente do que está no cadastro de José da Silva. Confira com a pessoa antes de liberar."),
    ).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await dialog.getByRole("button", { name: "É esta pessoa, liberar" }).click();
    await expect(page.getByText("Pronto para bater ponto, com o celular (14) 99999-9999.")).toBeVisible();
    await expect(page.getByRole("heading", { name: "Acesso ao sistema" })).toBeFocused();
  });
});
