import { expect, test } from "@playwright/test";

import { aPartner, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const maria = aPartner({
  id: "p9",
  name: "Maria Souza",
  phone: "+5514999991111",
  phones: [
    { phone: "+5514999991111", label: null, is_main: true },
    { phone: "+551433332222", label: null, is_main: false },
  ],
});

const trio = aPartner({
  id: "p8",
  name: "Maria Souza",
  phone: "+5514999991111",
  phones: [
    { phone: "+5514999991111", label: null, is_main: true },
    { phone: "+551433332222", label: null, is_main: false },
    { phone: "+551433334444", label: null, is_main: false },
  ],
});

function api(sent: unknown[], partner = maria) {
  return {
    ...signedIn({ companies: [owner] }),
    "GET /partners": () => ({ status: 200, body: pageOf([maria], 20) }),
    "GET /partners/*": () => ({ status: 200, body: { data: partner } }),
    "PATCH /partners/*": async (request: { postDataJSON: () => unknown }) => {
      sent.push(request.postDataJSON());
      return { status: 200, body: { data: maria } };
    },
  };
}

test.describe("Partner phones", () => {
  test("the list shows the principal with +N and no sideways scroll", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, api([]));
    await page.goto("/parceiros");
    await expect(page.getByText("(14) 99999-1111").filter({ visible: true })).toBeVisible();
    await expect(page.getByText("+1", { exact: true }).filter({ visible: true })).toBeVisible();
    await expect(page.getByText("e mais 1 telefone")).toBeAttached();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the form edits the phones, chooses the principal and stays accessible", { tag: "@visual" }, async ({ page }) => {
    const sent: unknown[] = [];
    await storeActiveCompany(page, owner.id);
    await mockApi(page, api(sent));
    await page.goto("/parceiros/p9");
    await waitForHydration(page);
    await expect(page.getByRole("textbox", { name: "Telefone 2" })).toHaveValue("(14) 3333-2222");
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("button", { name: "Adicionar telefone" }).click();
    await expect(page.getByRole("textbox", { name: "Telefone 3" })).toBeFocused();
    await page.getByRole("textbox", { name: "Telefone 3" }).fill("14988887777");
    await page.getByRole("radio", { name: "Principal, telefone 3" }).click();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page).toHaveURL(/\/parceiros$/);
    expect(sent).toEqual([
      {
        phones: [
          { phone: "+5514999991111", label: null, is_main: false },
          { phone: "+551433332222", label: null, is_main: false },
          { phone: "+5514988887777", label: null, is_main: true },
        ],
      },
    ]);
  });

  test("removing the principal asks to choose one, accessibly", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, api([], trio));
    await page.goto("/parceiros/p8");
    await waitForHydration(page);
    await page.getByRole("button", { name: "Remover telefone 1" }).click();
    await expect(page.getByText("Escolha qual telefone é o principal.")).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("a new partner needs no phone: empty line, optional legend, accessible", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, api([]));
    await page.goto("/parceiros/novo");
    await waitForHydration(page);
    await expect(page.getByText("Telefones (opcional)")).toBeVisible();
    await expect(page.getByText("Nenhum telefone cadastrado.")).toBeVisible();
    await page.getByRole("button", { name: "Adicionar telefone" }).click();
    await expect(page.getByRole("textbox", { name: "Telefone" })).toBeFocused();
    await page.getByRole("button", { name: "Remover telefone 1" }).click();
    await expect(page.getByText("Nenhum telefone cadastrado.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Adicionar telefone" })).toBeFocused();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });
});
