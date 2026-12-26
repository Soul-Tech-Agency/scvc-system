import { expect, test, type Page } from "@playwright/test";

import { aCompany, aMember, errorBody, pageOf } from "@/test/factories";

import { focusIndicatorProblems, wcagViolations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { tabTo } from "./support/keyboard";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const CATALOG = [
  "member:create",
  "member:read",
  "member:update",
  "member:delete",
  "partner:read",
  "partner:create",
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

const outsider = aCompany({
  id: "c6",
  name: "Cerealista Sem Acesso",
  membership: { member_id: "m6", role: "restricted", permissions: ["partner:read"], effective_permissions: ["partner:read"] },
});

const reader = aCompany({
  id: "c7",
  name: "Cerealista Leitura",
  membership: { member_id: "m9", role: "restricted", permissions: ["member:read"], effective_permissions: ["member:read"] },
});

const manager = aCompany({
  id: "c8",
  name: "Cerealista Gerência",
  membership: {
    member_id: "m8",
    role: "restricted",
    permissions: ["member:read", "member:update", "member:delete"], effective_permissions: ["member:read", "member:update", "member:delete"],
  },
});

function isPhone(page: Page): boolean {
  return (page.viewportSize()?.width ?? 1280) < 768;
}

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

function membersApi(overrides: Handlers = {}, companies = [owner]): Handlers {
  let members = [lauro, ana];
  return {
    ...signedIn({ companies }),
    "GET /permissions": () => ({ status: 200, body: { data: CATALOG } }),
    "GET /members": () => ({ status: 200, body: pageOf(members, 20) }),
    "GET /members/*": (_request, [id]) => {
      const member = members.find((each) => each.id === id);
      return member
        ? { status: 200, body: { data: member } }
        : { status: 404, body: errorBody("not_found", "Registro não encontrado.") };
    },
    "POST /members": () => ({ status: 201, body: { data: record(ana) } }),
    "PATCH /members/*": () => ({ status: 200, body: { data: record(ana) } }),
    "DELETE /members/*": (_request, [id]) => {
      const removed = members.find((each) => each.id === id) ?? ana;
      members = members.filter((each) => each.id !== id);
      return { status: 200, body: { data: record(removed, true) } };
    },
    ...overrides,
  };
}

test.describe("Membros: states", () => {
  test("shows the forbidden state to who may not read the members", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, outsider.id);
    const calls = await mockApi(page, membersApi({}, [outsider]));
    await page.goto("/membros");

    await expect(
      page.getByRole("heading", { level: 1, name: "Sem permissão para ver esta página" }),
    ).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(calls).not.toContain("GET /members");
  });

  test("shows the not-found state for a member that does not exist", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, membersApi());
    await page.goto("/membros/00000000-0000-7000-8000-000000000000");

    await expect(page.getByRole("heading", { level: 1, name: "Registro não encontrado" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Voltar para membros" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows the API message with Tentar de novo and recovers in the same page", { tag: "@visual" }, async ({ page }) => {
    let attempts = 0;
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      membersApi({
        "GET /members": () => {
          attempts += 1;
          return attempts <= 3
            ? { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }
            : { status: 200, body: pageOf([lauro, ana], 20) };
        },
      }),
    );
    await page.goto("/membros");

    await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible({ timeout: 10_000 });
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("button", { name: "Tentar de novo" }).click();

    await expect(page.getByText("Ana Pereira").first()).toBeVisible();
    await expect(page.getByText("Erro interno. Tente novamente.")).toHaveCount(0);
  });

  test("shows a reader the list with no link on the names and only the own leaving", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, reader.id);
    await mockApi(page, membersApi({}, [reader]));
    await page.goto("/membros");

    await expect(page.getByText("Lauro Tavares").first()).toBeVisible();
    await expect(page.getByRole("link", { name: "Ana Pereira" })).toHaveCount(0);
    await expect(page.getByRole("link", { name: "Adicionar membro" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Ações de Lauro Tavares" })).toHaveCount(0);
    await page.getByRole("button", { name: "Ações de Ana Pereira" }).click();
    await expect(page.getByRole("menuitem")).toHaveText(["Deixar a companhia"]);
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
  });

  test("offers a manager no change on an owner's row", async ({ page }) => {
    await storeActiveCompany(page, manager.id);
    await mockApi(page, membersApi({}, [manager]));
    await page.goto("/membros");

    await expect(page.getByText("Lauro Tavares").first()).toBeVisible();
    await expect(page.getByRole("link", { name: "Lauro Tavares" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Ações de Lauro Tavares" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Ações de Ana Pereira" })).toBeVisible();
  });

  test("shows a reader the member page read-only", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, reader.id);
    await mockApi(page, membersApi({}, [reader]));
    await page.goto("/membros/m9");

    await expect(page.getByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeVisible();
    await expect(page.getByText("Parceiros: Ver")).toBeVisible();
    await expect(page.getByRole("button", { name: "Salvar" })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("keeps a long name and e-mail inside the screen", { tag: "@visual" }, async ({ page }) => {
    const long = aMember({
      id: "m10",
      name: "Maria Aparecida de Fátima Nascimento Albuquerque Siqueira de Carvalho Filho",
      email: "contabilidade.fazenda.santa.luzia.administracao@fazendasantaluzia.com.br",
    });
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      membersApi({ "GET /members": () => ({ status: 200, body: pageOf([lauro, long], 20) }) }),
    );
    await page.goto("/membros");

    await expect(page.getByText("Maria Aparecida", { exact: false }).first()).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("Membros: the add form", () => {
  test("announces the account that was not found under the contact and focuses it", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      membersApi({
        "POST /members": () => ({
          status: 422,
          body: errorBody(
            "user_not_found",
            "Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro.",
          ),
        }),
      }),
    );
    await page.goto("/membros/novo");
    await waitForHydration(page);
    const contact = page.getByRole("textbox", { name: "E-mail ou celular da pessoa" });

    await contact.fill("ninguem@example.com");
    await page.getByRole("button", { name: "Adicionar membro" }).click();

    await expect(contact).toHaveAccessibleDescription(
      "Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro.",
    );
    await expect(contact).toBeFocused();
    await expect(contact).toHaveAttribute("aria-invalid", "true");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("announces that the person is already a member, with a link to the members", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      membersApi({
        "POST /members": () => ({
          status: 409,
          body: errorBody("member_already_exists", "Esta pessoa já é membro da companhia."),
        }),
      }),
    );
    await page.goto("/membros/novo");
    await waitForHydration(page);
    const contact = page.getByRole("textbox", { name: "E-mail ou celular da pessoa" });

    await contact.fill("ana@fazenda.com.br");
    await page.getByRole("button", { name: "Adicionar membro" }).click();

    await expect(page.getByText("Esta pessoa já é membro da companhia.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Ver membros" })).toBeVisible();
    await expect(contact).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows the contact validation accessibly and keeps the focus on the field", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, membersApi());
    await page.goto("/membros/novo");
    await waitForHydration(page);
    const contact = page.getByRole("textbox", { name: "E-mail ou celular da pessoa" });

    await page.getByRole("button", { name: "Adicionar membro" }).click();

    await expect(contact).toHaveAccessibleDescription("Informe o e-mail ou celular da pessoa.");
    await expect(contact).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("masks a phone while typing and sends it with +55", async ({ page }) => {
    let sent: unknown = null;
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      membersApi({
        "POST /members": async (request) => {
          sent = request.postDataJSON();
          return { status: 201, body: { data: record(ana) } };
        },
      }),
    );
    await page.goto("/membros/novo");
    await waitForHydration(page);
    const contact = page.getByRole("textbox", { name: "E-mail ou celular da pessoa" });

    await contact.pressSequentially("14999999999", { delay: 10 });
    await expect(contact).toHaveValue("(14) 99999-9999");
    await page.getByRole("button", { name: "Adicionar membro" }).click();

    await expect(page).toHaveURL(/\/membros$/);
    expect(sent).toEqual({ contact: "+5514999999999", role: "restricted", permissions: [] });
  });

  test("asks before discarding what was typed, and returns to the field on Continuar editando", { tag: "@visual" }, async ({
    page,
  }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, membersApi());
    await page.goto("/membros/novo");
    await waitForHydration(page);
    await page.getByRole("textbox", { name: "E-mail ou celular da pessoa" }).fill("ana");

    await page.getByRole("button", { name: "Cancelar" }).click();

    const dialog = page.getByRole("alertdialog", { name: "Descartar as alterações?" });
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Continuar editando" }).click();
    await expect(dialog).toBeHidden();
    await expect(page.getByRole("button", { name: "Cancelar" })).toBeFocused();
  });

  test("adds a member with the keyboard only", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, membersApi());
    await page.goto("/membros/novo");
    await waitForHydration(page);

    await expect(page.getByRole("textbox", { name: "E-mail ou celular da pessoa" })).toBeFocused();
    await page.keyboard.type("ana@example.com");
    await page.keyboard.press("Tab");
    await expect(page.getByRole("radio", { name: "Restringido" })).toBeFocused();
    await page.keyboard.press("ArrowUp", { delay: 60 });
    await expect(page.getByRole("radio", { name: "Dono" })).toBeChecked();
    await expect(page.getByText("Donos têm todas as permissões.")).toBeVisible();
    await page.keyboard.press("ArrowDown", { delay: 60 });
    await expect(page.getByRole("radio", { name: "Restringido" })).toBeChecked();

    const view = page.getByRole("checkbox", { name: "Ver Parceiros", exact: true });
    await tabTo(page, view, 80);
    await page.keyboard.press("Space");
    await expect(view).toBeChecked();
    await tabTo(page, page.getByRole("button", { name: "Adicionar membro" }), 80);
    await page.keyboard.press("Enter");

    await expect(page).toHaveURL(/\/membros$/);
    await expect(page.getByText("Membro adicionado.")).toBeVisible();
    expect(calls).toContain("POST /members");
  });

  test("shows a focus indicator on every stop of the add form", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, membersApi());
    await page.goto("/membros/novo");
    await waitForHydration(page);
    await expect(page.getByRole("checkbox", { name: "Ver Parceiros", exact: true })).toBeVisible();
    await page.getByRole("textbox", { name: "E-mail ou celular da pessoa" }).focus();

    expect(await focusIndicatorProblems(page, 30)).toEqual([]);
  });

  test("keeps the actions and the role cards usable at the phone's width", async ({ page }) => {
    test.skip(!isPhone(page), "phone only");
    await storeActiveCompany(page, owner.id);
    await mockApi(page, membersApi());
    await page.goto("/membros/novo");
    await waitForHydration(page);

    const sizes = await Promise.all(
      [
        page.getByRole("textbox", { name: "E-mail ou celular da pessoa" }),
        page.getByRole("button", { name: "Adicionar membro" }),
        page.getByRole("button", { name: "Cancelar" }),
        page.locator("label", { has: page.getByRole("radio", { name: "Dono" }) }),
        page.locator("label", { has: page.getByRole("radio", { name: "Restringido" }) }),
      ].map((target) => target.boundingBox()),
    );
    for (const box of sizes) expect(box?.height ?? 0).toBeGreaterThanOrEqual(43.5);
    await expect(page.getByRole("button", { name: "Adicionar membro" })).toBeInViewport();
    await expect(page.getByRole("textbox", { name: "E-mail ou celular da pessoa" })).toHaveAttribute(
      "inputmode",
      "email",
    );
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});

test.describe("Membros: removing and editing", () => {
  test("removes a member with the keyboard and returns the focus to the heading", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, membersApi());
    await page.goto("/membros");
    await waitForHydration(page);
    await expect(page.getByText("Ana Pereira").first()).toBeVisible();

    const trigger = page.getByRole("button", { name: "Ações de Ana Pereira" });
    await page.getByRole("link", { name: "Adicionar membro" }).focus();
    await tabTo(page, trigger, 12);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menuitem", { name: "Editar" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("menuitem", { name: "Remover" })).toBeFocused();
    await page.keyboard.press("Enter");

    const dialog = page.getByRole("alertdialog", { name: "Remover Ana Pereira da companhia?" });
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Remover" })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect(page.getByText("Membro removido.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 1, name: "Membros" })).toBeFocused();
    expect(calls).toContain("DELETE /members/m9");
  });

  test("cancels the removal with Esc and returns the focus to the actions button", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, membersApi());
    await page.goto("/membros");
    await waitForHydration(page);
    const trigger = page.getByRole("button", { name: "Ações de Ana Pereira" });
    await expect(trigger).toBeVisible();

    await trigger.click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    await expect(page.getByRole("alertdialog")).toBeVisible();
    await page.keyboard.press("Escape");

    await expect(page.getByRole("alertdialog")).toBeHidden();
    await expect(trigger).toBeFocused();
    expect(calls).not.toContain("DELETE /members/m9");
  });

  test("shows the last owner refusal inside the leaving dialog", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      membersApi({
        "DELETE /members/*": () => ({
          status: 422,
          body: errorBody("last_owner", "A companhia precisa ter pelo menos um dono."),
        }),
      }),
    );
    await page.goto("/membros");
    await waitForHydration(page);
    await expect(page.getByText("Lauro Tavares").first()).toBeVisible();

    await page.getByRole("button", { name: "Ações de Lauro Tavares" }).click();
    await page.getByRole("menuitem", { name: "Deixar a companhia" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Deixar a companhia Cerealista Boa Safra?" });
    await dialog.getByRole("button", { name: "Deixar a companhia" }).click();

    await expect(dialog.getByRole("alert")).toContainText("A companhia precisa ter pelo menos um dono.");
    await expect(dialog.getByRole("alert")).toContainText("Torne outra pessoa dona antes, ou apague a companhia.");
    await expect(dialog.getByRole("button", { name: "Fechar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("puts the role back on Dono and explains when the last owner would be demoted", { tag: "@visual" }, async ({ page }) => {
    const second = aMember({ id: "m11", name: "Bia Souza", email: "bia@fazenda.com.br", role: "owner", permissions: [] });
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      membersApi({
        "GET /members/*": () => ({ status: 200, body: { data: second } }),
        "PATCH /members/*": () => ({
          status: 422,
          body: errorBody("last_owner", "A companhia precisa ter pelo menos um dono."),
        }),
      }),
    );
    await page.goto("/membros/m11");
    await waitForHydration(page);
    await expect(page.getByRole("radio", { name: "Dono" })).toBeChecked();

    await page.getByRole("radio", { name: "Restringido" }).click();
    await page.getByRole("button", { name: "Salvar" }).click();

    const alert = page.getByRole("alert").filter({ hasText: "A companhia precisa ter pelo menos um dono." });
    await expect(alert).toBeVisible();
    await expect(alert).toBeFocused();
    await expect(page.getByRole("radio", { name: "Dono" })).toBeChecked();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows the conflict of an edit with Atualizar and loads the member again", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(
      page,
      membersApi({
        "PATCH /members/*": () => ({
          status: 409,
          body: errorBody(
            "conflict",
            "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.",
          ),
        }),
      }),
    );
    await page.goto("/membros/m9");
    await waitForHydration(page);

    await page.getByRole("checkbox", { name: "Criar Parceiros", exact: true }).click();
    await page.getByRole("button", { name: "Salvar" }).click();

    const alert = page.getByRole("alert").filter({ hasText: "alterado por outra pessoa" });
    await expect(alert).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    const reads = calls.filter((call) => call === "GET /members/m9").length;
    await alert.getByRole("button", { name: "Atualizar" }).click();

    await expect.poll(() => calls.filter((call) => call === "GET /members/m9").length).toBe(reads + 1);
    await expect(page.getByRole("checkbox", { name: "Criar Parceiros", exact: true })).not.toBeChecked();
    await expect(alert).toHaveCount(0);
  });
});
