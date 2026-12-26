import { expect, test } from "@playwright/test";

import { aMember, pageOf } from "@/test/factories";

import { wcagViolations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const CATALOG = [
  "company:update",
  "member:create",
  "member:read",
  "member:update",
  "member:delete",
  "partner:create",
  "partner:read",
  "partner:update",
  "partner:delete",
  "ticket:read",
];

const lauro = aMember({
  id: "01960000-0000-7000-8000-0000000000a1",
  name: "Lauro Tavares",
  email: "lauro@fazenda.com.br",
  phone: "+5514999991111",
  role: "owner",
  permissions: [],
});
const ana = aMember({ id: "m9", permissions: ["partner:read"] });

function record(member: typeof ana, deleted = false) {
  return {
    id: member.id,
    user_id: member.user_id,
    role: member.role,
    permissions: member.permissions,
    created_at: member.created_at,
    deleted_at: deleted ? "2026-10-15T10:00:00Z" : null,
  };
}

function membersApi() {
  let members = [lauro, ana];
  return {
    ...signedIn(),
    "GET /permissions": () => ({ status: 200, body: { data: CATALOG } }),
    "GET /members": () => ({ status: 200, body: pageOf(members, 20) }),
    "GET /members/*": (_request: unknown, [id]: string[]) => {
      const member = members.find((each) => each.id === id);
      return member
        ? { status: 200, body: { data: member } }
        : { status: 404, body: { error: { code: "not_found", message: "Registro não encontrado." } } };
    },
    "POST /members": () => ({ status: 201, body: { data: record(ana) } }),
    "PATCH /members/*": () => ({ status: 200, body: { data: record(ana) } }),
    "DELETE /members/*": (_request: unknown, [id]: string[]) => {
      const removed = members.find((each) => each.id === id) ?? ana;
      members = members.filter((each) => each.id !== id);
      return { status: 200, body: { data: record(removed, true) } };
    },
  };
}

test.describe("Membros", () => {
  test("lists the members accessibly and removes one after confirming", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, membersApi());
    await page.goto("/membros");

    await expect(page).toHaveTitle("Membros · SCVC Sistemas");
    await expect(page.getByRole("heading", { level: 1, name: "Membros" })).toBeVisible();
    await expect(page.getByText("Ana Pereira").first()).toBeVisible();
    await expect(page.getByText("Você").first()).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await waitForHydration(page);
    await page.getByRole("button", { name: "Ações de Ana Pereira" }).click();
    await expect(page.getByRole("menuitem", { name: "Remover" })).toBeVisible();
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
    await page.getByRole("menuitem", { name: "Remover" }).click();

    const dialog = page.getByRole("alertdialog", { name: "Remover Ana Pereira da companhia?" });
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Remover" }).click();

    await expect(page.getByText("Membro removido.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Ana Pereira" })).toHaveCount(0);
    expect(calls).toContain("DELETE /members/m9");
  });

  test("adds a member by e-mail with a chosen permission", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, membersApi());
    await page.goto("/membros/novo");

    await expect(page).toHaveTitle("Adicionar membro · SCVC Sistemas");
    const contact = page.getByRole("textbox", { name: "E-mail ou celular da pessoa" });
    await expect(contact).toBeVisible();
    await expect(page.getByRole("checkbox", { name: "Ver Parceiros", exact: true })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await waitForHydration(page);
    await contact.fill("ana@example.com");
    await page.getByRole("checkbox", { name: "Ver Tickets" }).click();
    await page.getByRole("radio", { name: "Dono" }).click();
    await expect(page.getByText("Donos têm todas as permissões.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("radio", { name: "Restringido" }).click();
    await expect(page.getByRole("checkbox", { name: "Ver Tickets" })).toBeChecked();
    await page.getByRole("button", { name: "Adicionar membro" }).click();

    await expect(page).toHaveURL(/\/membros$/);
    await expect(page.getByText("Membro adicionado.")).toBeVisible();
    expect(calls).toContain("POST /members");
  });

  test("edits a member's permissions", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, membersApi());
    await page.goto("/membros/m9");

    await expect(page.getByRole("heading", { level: 1, name: "Ana Pereira" })).toBeVisible();
    await expect(page).toHaveTitle("Ana Pereira · SCVC Sistemas");
    await expect(page.getByRole("checkbox", { name: "Ver Parceiros", exact: true })).toBeChecked();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await waitForHydration(page);
    await page.getByRole("checkbox", { name: "Criar Parceiros", exact: true }).click();
    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page).toHaveURL(/\/membros$/);
    await expect(page.getByText("Alterações salvas.")).toBeVisible();
    expect(calls).toContain("PATCH /members/m9");
  });
});
