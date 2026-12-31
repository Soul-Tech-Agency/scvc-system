import { expect, test } from "@playwright/test";

import { aCompany, aPartner, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, nothingOpen, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const joao = aPartner({ id: "p1" });
const alfa = aPartner({
  id: "p2",
  name: "Transportes Alfa",
  document: "11222333000181",
  phone: "+551433332222",
  types: ["carrier", "grain_merchant"],
  state_registration: "ISENTO",
  address: {
    zip: "17500000",
    street: "Rua das Flores",
    number: "100",
    complement: null,
    district: "Centro",
    state: "SP",
    city: "Marília",
    city_code: "3529005",
  },
});

const reader = aCompany({
  id: "c5",
  name: "Cerealista Leitura",
  membership: { member_id: "m5", role: "restricted", permissions: ["partner:read"], effective_permissions: ["partner:read"] },
});

function partnersApi(companies = [owner]) {
  let partners = [joao, alfa];
  return {
    ...signedIn({ companies }),
    "GET /partners": (request: { url: () => string }) => {
      const search = new URL(request.url()).searchParams.get("search")?.toLowerCase() ?? "";
      const rows = partners.filter((partner) => partner.name.toLowerCase().includes(search));
      return { status: 200, body: pageOf(rows, 20) };
    },
    "GET /partners/*": (_request: unknown, [id]: string[]) => {
      const partner = partners.find((each) => each.id === id);
      return partner
        ? { status: 200, body: { data: partner } }
        : { status: 404, body: { error: { code: "not_found", message: "Registro não encontrado." } } };
    },
    "POST /partners": () => {
      const created = aPartner({ id: "p3", name: "Maria Souza", document: "11144477735" });
      partners = [created, ...partners];
      return { status: 201, body: { data: created } };
    },
    "PATCH /partners/*": () => ({ status: 200, body: { data: alfa } }),
    "DELETE /partners/*": (_request: unknown, [id]: string[]) => {
      partners = partners.filter((each) => each.id !== id);
      return { status: 200, body: { data: { ...joao, deleted_at: "2026-10-15T10:00:00Z" } } };
    },
  };
}

test.describe("Parceiros", () => {
  test("lists the partners accessibly and keeps the search in the URL", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, partnersApi());
    await page.goto("/parceiros");

    await expect(page).toHaveTitle("Parceiros · SCVC Sistemas");
    await expect(page.getByRole("link", { name: "Transportes Alfa" })).toBeVisible();
    await expect(page.getByText("11.222.333/0001-81")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await waitForHydration(page);
    await page.getByRole("textbox", { name: "Buscar parceiros" }).fill("alfa");

    await expect(page).toHaveURL(/\?busca=alfa$/);
    await expect(page.getByRole("link", { name: "João da Silva" })).toHaveCount(0);
    await expect(page.getByRole("link", { name: "Transportes Alfa" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("registers a partner with the address block open", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, partnersApi());
    await page.goto("/parceiros/novo");

    await expect(page).toHaveTitle("Novo parceiro · SCVC Sistemas");
    await expect(page.getByRole("textbox", { name: "Nome" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await waitForHydration(page);
    await page.getByRole("textbox", { name: "Nome" }).fill("Maria Souza");
    await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill("11144477735");
    await page.getByRole("button", { name: "Adicionar telefone" }).click();
    await page.getByRole("textbox", { name: "Telefone" }).fill("14988887777");
    await page.getByRole("checkbox", { name: "Cliente" }).click();
    await page.getByRole("button", { name: "Endereço (opcional)" }).click();
    await expect(page.getByRole("textbox", { name: "CEP" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await page.getByRole("button", { name: "Endereço (opcional)" }).click();
    await page.getByRole("button", { name: "Cadastrar parceiro" }).click();

    await expect(page).toHaveURL(/\/parceiros$/);
    await expect(page.getByText("Parceiro cadastrado.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Maria Souza" })).toBeVisible();
    expect(calls).toContain("POST /partners");
  });

  test("shows the validation messages accessibly", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, partnersApi());
    await page.goto("/parceiros/novo");

    await waitForHydration(page);
    await page.getByRole("button", { name: "Cadastrar parceiro" }).click();

    await expect(page.getByText("Informe o nome.")).toBeVisible();
    await expect(page.getByText("Escolha pelo menos um tipo.")).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Nome" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("opens a partner to edit, with the removal in the header", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, { ...partnersApi(), ...nothingOpen });
    await page.goto("/parceiros/p2");

    await expect(page.getByRole("heading", { level: 1, name: "Transportes Alfa" })).toBeVisible();
    await expect(page.getByRole("textbox", { name: /Inscrição estadual/ })).toHaveValue("ISENTO");
    await expect(page.getByRole("textbox", { name: "CEP" })).toHaveValue("17500-000");
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await waitForHydration(page);
    await page.getByRole("button", { name: "Remover parceiro" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Remover o parceiro Transportes Alfa?" });
    await expect(dialog.getByRole("button", { name: "Remover" })).toBeEnabled();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Remover" }).click();

    await expect(page).toHaveURL(/\/parceiros$/);
    expect(calls).toContain("DELETE /partners/p2");
  });

  test("shows a reader the partner read-only", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, reader.id);
    await mockApi(page, partnersApi([reader]));
    await page.goto("/parceiros/p2");

    await expect(page.getByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeVisible();
    await expect(page.getByText("Isento", { exact: true })).toBeVisible();
    await expect(page.getByRole("link", { name: "Voltar" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Remover parceiro" })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});
