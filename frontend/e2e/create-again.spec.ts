import { expect, test } from "@playwright/test";

import { ANA, JOAO, ME_ID, PEDRO, aTask, anArea } from "@/features/tasks/test/factories";
import { aPartner, aProduct, aUser, pageOf } from "@/test/factories";

import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

test("a partner registered, then another: the second form starts empty", async ({ page }) => {
  let partners = [aPartner({ id: "p1" })];
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /partners": () => ({ status: 200, body: pageOf(partners, 20) }),
    "POST /partners": () => {
      const created = aPartner({ id: "p3", name: "Maria Souza", document: "11144477735" });
      partners = [created, ...partners];
      return { status: 201, body: { data: created } };
    },
  });
  await page.goto("/parceiros/novo");
  await waitForHydration(page);

  await page.getByRole("textbox", { name: "Nome" }).fill("Maria Souza");
  await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill("11144477735");
  // AC-48 (contract-and-partner-improvements.md): a new partner starts with no phone row.
  await page.getByRole("button", { name: "Adicionar telefone" }).click();
  await page.getByRole("textbox", { name: "Telefone" }).fill("14988887777");
  await page.getByRole("checkbox", { name: "Cliente" }).click();
  await page.getByRole("button", { name: "Cadastrar parceiro" }).click();
  await expect(page).toHaveURL(/\/parceiros$/);
  await expect(page.getByRole("link", { name: "Maria Souza" })).toBeVisible();

  await page.getByRole("link", { name: "Novo parceiro" }).first().click();

  await expect(page).toHaveURL(/\/parceiros\/novo$/);
  await expect(page.getByRole("textbox", { name: "Nome" })).toHaveValue("");
  await expect(page.getByRole("textbox", { name: "CPF ou CNPJ" })).toHaveValue("");
  await expect(page.getByText("Nenhum telefone cadastrado.")).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Telefone" })).toHaveCount(0);
  await expect(page.getByRole("checkbox", { name: "Cliente" })).not.toBeChecked();
});

test("a product registered, then another: the second form starts empty", async ({ page }) => {
  const diesel = aProduct({
    id: "d1",
    name: "Diesel S10",
    category: "fuel",
    subcategory: "diesel_s10",
    unit: "liter",
  });
  let products = [aProduct({ id: "p1" })];
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /products": () => ({ status: 200, body: pageOf(products, 20) }),
    "POST /products": () => {
      products = [diesel, ...products];
      return { status: 201, body: { data: diesel } };
    },
  });
  await page.goto("/estoque/produtos/novo");
  await waitForHydration(page);

  await page.getByRole("combobox", { name: "Categoria" }).click();
  await page.getByRole("option", { name: "Combustíveis" }).click();
  await page.getByRole("combobox", { name: "Combustível" }).click();
  await page.getByRole("option", { name: "Diesel S10" }).click();
  await expect(page.getByRole("textbox", { name: "Nome" })).toHaveValue("Diesel S10");
  await page.getByRole("button", { name: "Cadastrar produto" }).click();
  await expect(page).toHaveURL(/\/estoque\/produtos$/);

  await page.getByRole("link", { name: "Novo produto" }).first().click();

  await expect(page).toHaveURL(/\/estoque\/produtos\/novo$/);
  await expect(page.getByRole("combobox", { name: "Categoria" })).not.toHaveText(/Combustíveis/);
  await expect(page.getByRole("textbox", { name: "Nome" })).toHaveValue("");
});

test("a task registered in steps, then another: the second starts empty at the first step", async ({
  page,
}) => {
  const created = aTask({ id: "new-task", title: "Trocar lâmpada da moega", responsibles: [JOAO] });
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn({ user: aUser({ id: ME_ID, name: "Ana Souza" }) }),
    "GET /areas": () => ({ status: 200, body: pageOf([anArea()]) }),
    "GET /areas/*": () => ({ status: 200, body: { data: anArea() } }),
    "GET /sectors": () => ({ status: 200, body: pageOf([]) }),
    "GET /member-names": () => ({
      status: 200,
      body: pageOf(
        [ANA, JOAO, PEDRO].map((person) => ({ user_id: person.user_id, name: person.name ?? "" })),
      ),
    }),
    "GET /tasks": () => ({ status: 200, body: pageOf([created], 20) }),
    "POST /tasks": () => ({ status: 201, body: { data: created } }),
    "GET /tasks/people": () => ({
      status: 200,
      body: {
        data: [
          { kind: "member", id: ANA.user_id, name: "Ana Souza", access: true },
          { kind: "member", id: JOAO.user_id, name: "João Silva", access: true },
          { kind: "employee", id: "01960000-0000-7000-8000-0000000000f1", name: "Luiz Rocha", access: false },
          { kind: "member", id: PEDRO.user_id, name: "Pedro Lima", access: true },
        ],
      },
    }),
    "GET /tasks/*": () => ({ status: 200, body: { data: created } }),
    "GET /tasks/*/files": () => ({ status: 200, body: { data: [] } }),
    "GET /tasks/*/steps": () => ({ status: 200, body: { data: [] } }),
  });
  await page.goto("/tarefas/nova");
  await waitForHydration(page);

  await page.getByRole("textbox", { name: "Tarefa" }).fill("Trocar lâmpada da moega");
  await expect(page.getByRole("combobox", { name: "Área" })).toHaveText(/Silos e Armazenagem/);
  await page.getByRole("button", { name: "Continuar" }).click();
  await page.getByRole("combobox", { name: "Responsáveis" }).click();
  await page.getByRole("option", { name: "João Silva" }).click();
  await page.keyboard.press("Escape");
  await page.getByRole("radio", { name: "Alta" }).click();
  await page.getByRole("button", { name: "Registrar tarefa" }).click();
  await expect(page).toHaveURL(/\/tarefas\/new-task$/);

  await page.getByRole("link", { name: "Tarefas", exact: true }).first().click();
  await expect(page).toHaveURL(/\/tarefas$/);
  await page.getByRole("link", { name: "Nova tarefa" }).first().click();

  await expect(page).toHaveURL(/\/tarefas\/nova$/);
  await expect(page.getByRole("textbox", { name: "Tarefa" })).toHaveValue("");
  await expect(page.getByRole("button", { name: "Continuar" })).toBeVisible();
});
