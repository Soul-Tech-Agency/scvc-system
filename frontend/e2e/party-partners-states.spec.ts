import { expect, test, type Page } from "@playwright/test";

import { aCompany, aPartner, errorBody, pageOf } from "@/test/factories";

import { focusIndicatorProblems, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { pressTo, tabTo } from "./support/keyboard";
import {
  horizontalOverflow,
  mockApi,
  nothingOpen,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const joao = aPartner({ id: "p1" });
const alfa = aPartner({
  id: "p2",
  name: "Transportes Alfa",
  document: "12ABC34501DE35",
  phone: "+551433332222",
  types: ["carrier", "grain_merchant"],
});

const reader = aCompany({
  id: "c5",
  name: "Cerealista Leitura",
  membership: { member_id: "m5", role: "restricted", permissions: ["partner:read"], effective_permissions: ["partner:read"] },
});

const outsider = aCompany({
  id: "c6",
  name: "Cerealista Sem Acesso",
  membership: { member_id: "m6", role: "restricted", permissions: ["member:read"], effective_permissions: ["member:read"] },
});

function isPhone(page: Page): boolean {
  return (page.viewportSize()?.width ?? 1280) < 768;
}

function partnersApi(overrides: Handlers = {}, companies = [owner]): Handlers {
  return {
    ...signedIn({ companies }),
    "GET /partners": () => ({ status: 200, body: pageOf([joao, alfa], 20) }),
    "GET /partners/*": (_request, [id]) => {
      const partner = [joao, alfa].find((each) => each.id === id);
      return partner
        ? { status: 200, body: { data: partner } }
        : { status: 404, body: errorBody("not_found", "Registro não encontrado.") };
    },
    "POST /partners": () => ({ status: 201, body: { data: aPartner({ id: "p3" }) } }),
    "PATCH /partners/*": () => ({ status: 200, body: { data: alfa } }),
    "DELETE /partners/*": () => ({
      status: 200,
      body: { data: { ...joao, deleted_at: "2026-10-15T10:00:00Z" } },
    }),
    ...overrides,
  };
}

async function fillRequired(page: Page, document = "11144477735") {
  await page.getByRole("textbox", { name: "Nome" }).fill("Maria Souza");
  await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill(document);
  await page.getByRole("button", { name: "Adicionar telefone" }).click();
  await page.getByRole("textbox", { name: "Telefone" }).fill("14988887777");
  await page.getByRole("checkbox", { name: "Cliente" }).click();
}

test.describe("Parceiros: the list", () => {
  test("shows the forbidden state to who may not read the partners", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, outsider.id);
    const calls = await mockApi(page, partnersApi({}, [outsider]));
    await page.goto("/parceiros");

    await expect(
      page.getByRole("heading", { level: 1, name: "Sem permissão para ver esta página" }),
    ).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(calls).not.toContain("GET /partners");
  });

  test("invites to register the first partner and passes axe", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, partnersApi({ "GET /partners": () => ({ status: 200, body: pageOf([], 20) }) }));
    await page.goto("/parceiros");

    await expect(page.getByRole("heading", { name: "Nenhum parceiro cadastrado" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Cadastrar parceiro" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("says nothing was found for a search and clears the filter", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      partnersApi({
        "GET /partners": (request) =>
          new URL(request.url()).searchParams.get("search")
            ? { status: 200, body: pageOf([], 20) }
            : { status: 200, body: pageOf([joao, alfa], 20) },
      }),
    );
    await page.goto("/parceiros?busca=zzz");

    await expect(page.getByRole("heading", { name: "Nada encontrado" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("button", { name: "Limpar filtros" }).last().click();

    await expect(page).toHaveURL(/\/parceiros$/);
    await expect(page.getByRole("link", { name: "Transportes Alfa" })).toBeVisible();
  });

  test("shows the API message with Tentar de novo and recovers in the same page", { tag: "@visual" }, async ({ page }) => {
    let attempts = 0;
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      partnersApi({
        "GET /partners": () => {
          attempts += 1;
          return attempts <= 3
            ? { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }
            : { status: 200, body: pageOf([joao, alfa], 20) };
        },
      }),
    );
    await page.goto("/parceiros");

    await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible({ timeout: 10_000 });
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("button", { name: "Tentar de novo" }).click();

    await expect(page.getByRole("link", { name: "Transportes Alfa" })).toBeVisible();
  });

  test("filters by type from the select with the keyboard and keeps it in the URL", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, partnersApi());
    await page.goto("/parceiros");
    await waitForHydration(page);
    await expect(page.getByRole("link", { name: "Transportes Alfa" })).toBeVisible();

    const select = page.getByRole("combobox", { name: "Tipo: Todos" });
    await select.focus();
    await page.keyboard.press("Enter");
    await page.getByRole("option", { name: "Transportadora" }).click();

    await expect(page).toHaveURL(/\?tipo=carrier$/);
    await expect(page.getByRole("combobox", { name: "Tipo: Transportadora" })).toBeVisible();
    await expect.poll(() => calls.filter((call) => call === "GET /partners").length).toBeGreaterThan(1);
  });

  test("shows an alphanumeric CNPJ masked and keeps long names inside the screen", { tag: "@visual" }, async ({ page }) => {
    const long = aPartner({
      id: "p9",
      name: "Transportes e Logística Internacional de Grãos do Centro-Oeste Sociedade Anônima Limitada",
      types: ["carrier", "grain_merchant", "customer", "producer", "driver"],
    });
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      partnersApi({ "GET /partners": () => ({ status: 200, body: pageOf([alfa, long], 20) }) }),
    );
    await page.goto("/parceiros");

    await expect(page.getByText("12.ABC.345/01DE-35")).toBeVisible();
    await expect(page.getByRole("link", { name: /Transportes e Logística Internacional/ })).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("removes a partner with the keyboard", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, partnersApi(nothingOpen));
    await page.goto("/parceiros");
    await waitForHydration(page);
    await expect(page.getByRole("link", { name: "João da Silva" })).toBeVisible();

    const trigger = page.getByRole("button", { name: "Ações de João da Silva" });
    await page.getByRole("textbox", { name: "Buscar parceiros" }).focus();
    await tabTo(page, trigger, 12);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menuitem", { name: "Editar" })).toBeFocused();
    await pressTo(page, "End", page.getByRole("menuitem", { name: "Remover" }));
    await page.keyboard.press("Enter");

    const dialog = page.getByRole("alertdialog", { name: "Remover o parceiro João da Silva?" });
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await expect(dialog.getByRole("button", { name: "Remover" })).toBeEnabled();
    await page.keyboard.press("Tab");
    await page.keyboard.press("Enter");

    await expect(page.getByText("Parceiro removido.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 1, name: "Parceiros" })).toBeFocused();
    expect(calls).toContain("DELETE /partners/p1");
  });

  test("warns about what the partner still has open, and removes him anyway", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(
      page,
      partnersApi({
        ...nothingOpen,
        "GET /titles": () => ({
          status: 200,
          body: {
            data: [],
            meta: { page: 1, per_page: 1, total: 2, totals: { open_amount: 150_000, overdue_amount: 0 } },
          },
        }),
        "GET /contracts": () => ({ status: 403, body: errorBody("forbidden", "Você não tem permissão para esta ação.") }),
      }),
    );
    await page.goto("/parceiros/p1");
    await waitForHydration(page);
    await page.getByRole("button", { name: "Remover parceiro" }).click();

    const dialog = page.getByRole("alertdialog", { name: "Remover o parceiro João da Silva?" });
    await expect(dialog.getByRole("link", { name: /^2 contas a receber em aberto \(R\$\s1\.500,00\)/ })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-receber?parceiro=p1",
    );
    await expect(dialog.getByText(/^Não foi possível conferir os contratos, porque você não tem permissão/)).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await dialog.getByRole("button", { name: "Remover mesmo assim" }).click();

    await expect(page).toHaveURL(/\/parceiros$/);
    await expect(page.getByText("Parceiro removido.")).toBeVisible();
    expect(calls).toContain("DELETE /partners/p1");
  });

  test("keeps the touch targets of the list at 44 px on the phone", async ({ page }) => {
    test.skip(!isPhone(page), "phone only");
    await storeActiveCompany(page, owner.id);
    await mockApi(page, partnersApi());
    await page.goto("/parceiros");
    await expect(page.getByRole("link", { name: "Transportes Alfa" })).toBeVisible();

    const sizes = await Promise.all(
      [
        page.getByRole("textbox", { name: "Buscar parceiros" }),
        page.getByRole("combobox", { name: "Tipo: Todos" }),
        page.getByRole("link", { name: "Novo parceiro" }),
        page.getByRole("button", { name: "Ações de João da Silva" }),
      ].map((target) => target.boundingBox()),
    );
    for (const box of sizes) expect(box?.height ?? 0).toBeGreaterThanOrEqual(43.5);
    expect((await page.getByRole("button", { name: "Ações de João da Silva" }).boundingBox())?.width ?? 0)
      .toBeGreaterThanOrEqual(43.5);
  });
});

test.describe("Parceiros: the form", () => {
  test("registers one partner after another with Salvar e cadastrar outro", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, partnersApi());
    await page.goto("/parceiros/novo");
    await waitForHydration(page);
    await expect(page.getByRole("textbox", { name: "Nome" })).toBeFocused();

    await fillRequired(page);
    await page.getByRole("button", { name: "Salvar e cadastrar outro" }).click();

    await expect(page.getByText("Parceiro cadastrado.", { exact: true })).toBeVisible();
    await expect(page).toHaveURL(/\/parceiros\/novo$/);
    await expect(page.getByRole("textbox", { name: "Nome" })).toHaveValue("");
    await expect(page.getByRole("textbox", { name: "Nome" })).toBeFocused();
    await expect(page.getByRole("textbox", { name: "CPF ou CNPJ" })).toHaveValue("");
    await expect(page.getByRole("checkbox", { name: "Cliente" })).not.toBeChecked();
    expect(calls.filter((call) => call === "POST /partners")).toHaveLength(1);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("announces a duplicate document under the field and focuses it", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      partnersApi({
        "POST /partners": () => ({
          status: 409,
          body: errorBody(
            "partner_document_in_use",
            "Já existe um parceiro com este CPF ou CNPJ nesta companhia.",
          ),
        }),
      }),
    );
    await page.goto("/parceiros/novo");
    await waitForHydration(page);
    await fillRequired(page);

    await page.getByRole("button", { name: "Cadastrar parceiro" }).click();

    const document = page.getByRole("textbox", { name: "CPF ou CNPJ" });
    await expect(document).toHaveAccessibleDescription(
      "Já existe um parceiro com este CPF ou CNPJ nesta companhia.",
    );
    await expect(document).toBeFocused();
    await expect(page.getByRole("textbox", { name: "Nome" })).toHaveValue("Maria Souza");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows the document and phone messages accessibly", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, partnersApi());
    await page.goto("/parceiros/novo");
    await waitForHydration(page);

    await page.getByRole("textbox", { name: "Nome" }).fill("Maria Souza");
    await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill("11144477734");
    await page.getByRole("button", { name: "Adicionar telefone" }).click();
    await page.getByRole("textbox", { name: "Telefone" }).fill("999");
    await page.getByRole("button", { name: "Cadastrar parceiro" }).click();

    await expect(page.getByRole("textbox", { name: "CPF ou CNPJ" })).toHaveAccessibleDescription(
      "CPF inválido. Confira os números.",
    );
    await expect(page.getByRole("textbox", { name: "Telefone" })).toHaveAccessibleDescription(
      "Informe o telefone com DDD.",
    );
    await expect(page.getByRole("textbox", { name: "CPF ou CNPJ" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("accepts an alphanumeric CNPJ in the mask", async ({ page }) => {
    let sent: unknown = null;
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      partnersApi({
        "POST /partners": (request) => {
          sent = request.postDataJSON();
          return { status: 201, body: { data: aPartner({ id: "p3" }) } };
        },
      }),
    );
    await page.goto("/parceiros/novo");
    await waitForHydration(page);

    await page.getByRole("textbox", { name: "Nome" }).fill("Transportes Alfa");
    await page.getByRole("textbox", { name: "CPF ou CNPJ" }).pressSequentially("12abc34501de35", { delay: 10 });
    await expect(page.getByRole("textbox", { name: "CPF ou CNPJ" })).toHaveValue("12.ABC.345/01DE-35");
    await page.getByRole("button", { name: "Adicionar telefone" }).click();
    await page.getByRole("textbox", { name: "Telefone" }).fill("1433332222");
    await expect(page.getByRole("textbox", { name: "Telefone" })).toHaveValue("(14) 3333-2222");
    await page.getByRole("checkbox", { name: "Transportadora" }).click();
    await page.getByRole("button", { name: "Cadastrar parceiro" }).click();

    await expect(page).toHaveURL(/\/parceiros$/);
    expect(sent).toMatchObject({
      name: "Transportes Alfa",
      document: "12ABC34501DE35",
      phones: [{ phone: "+551433332222", label: null, is_main: true }],
      types: ["carrier"],
    });
  });

  test("opens the address and marks the CEP the API refused", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      partnersApi({
        "POST /partners": () => ({
          status: 422,
          body: errorBody("invalid", "CEP inválido.", "zip"),
        }),
      }),
    );
    await page.goto("/parceiros/novo");
    await waitForHydration(page);
    await fillRequired(page);
    await page.getByRole("button", { name: "Endereço (opcional)" }).click();
    await page.getByRole("textbox", { name: "CEP" }).fill("17500000");
    await page.getByRole("textbox", { name: "Rua" }).fill("Rua das Flores");
    await page.getByRole("textbox", { name: "Número" }).fill("S/N");
    await page.getByRole("textbox", { name: "Bairro" }).fill("Centro");
    await page.getByRole("combobox", { name: "UF" }).click();
    await page.getByRole("option", { name: "SP · São Paulo" }).click();
    await page.getByRole("button", { name: "Digitar o município e o código" }).click();
    await page.getByRole("textbox", { name: "Município", exact: true }).fill("Marília");
    await page.getByRole("textbox", { name: "Código IBGE do município" }).fill("3529005");
    await page.getByRole("button", { name: "Endereço (opcional)" }).click();
    await expect(page.getByRole("textbox", { name: "CEP" })).toBeHidden();

    await page.getByRole("button", { name: "Cadastrar parceiro" }).click();

    await expect(page.getByRole("textbox", { name: "CEP" })).toHaveAccessibleDescription("CEP inválido.");
    await expect(page.getByRole("button", { name: "Endereço (opcional)" })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
    await expect(page.getByRole("textbox", { name: "CEP" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("chooses the city from the list, which downloads only then", { tag: "@visual" }, async ({ page }) => {
    const scripts: Promise<string>[] = [];
    page.on("response", (answer) => {
      if (answer.request().resourceType() === "script") scripts.push(answer.text().catch(() => ""));
    });
    const hasTheList = async () => (await Promise.all(scripts)).some((script) => script.includes("1200013"));
    await storeActiveCompany(page, owner.id);
    await mockApi(page, partnersApi());
    await page.goto("/parceiros/novo");
    await waitForHydration(page);
    await page.getByRole("button", { name: "Endereço (opcional)" }).click();
    const city = page.getByRole("combobox", { name: "Município", exact: true });
    await expect(city).toBeDisabled();
    await page.getByRole("combobox", { name: "UF" }).click();
    await page.getByRole("option", { name: "SP · São Paulo" }).click();
    expect(await hasTheList()).toBe(false);

    await city.click();
    await page.getByRole("combobox", { name: "Buscar município" }).fill("marilia");
    await expect(page.getByRole("option", { name: "Marília · SP" })).toBeVisible();
    await expect.poll(hasTheList).toBe(true);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page
      .getByRole("combobox", { name: "Município", exact: true, includeHidden: true })
      .evaluate((field) => field.scrollIntoView({ block: "center" }));
    await page.getByRole("option", { name: "Marília · SP" }).click();
    await expect(city).toHaveText("Marília");
    await expect(city).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("asks for the whole address once a field of it is filled", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, partnersApi());
    await page.goto("/parceiros/novo");
    await waitForHydration(page);
    await fillRequired(page);
    await page.getByRole("button", { name: "Endereço (opcional)" }).click();
    await page.getByRole("textbox", { name: "Rua" }).fill("Rua das Flores");

    await page.getByRole("button", { name: "Cadastrar parceiro" }).click();

    await expect(page.getByText("Informe o CEP.")).toBeVisible();
    await expect(page.getByText("Escolha a UF.")).toBeVisible();
    await expect(page.getByText("Informe o número. Use S/N se não houver.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("registers a partner with the keyboard only", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, partnersApi());
    await page.goto("/parceiros/novo");
    await waitForHydration(page);
    await expect(page.getByRole("textbox", { name: "Nome" })).toBeFocused();

    await page.keyboard.type("Maria Souza");
    await page.keyboard.press("Tab");
    await expect(page.getByRole("textbox", { name: "CPF ou CNPJ" })).toBeFocused();
    await page.keyboard.type("11144477735");
    await page.keyboard.press("Tab");
    await expect(page.getByRole("button", { name: "Adicionar telefone" })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("textbox", { name: "Telefone" })).toBeFocused();
    await page.keyboard.type("14988887777");
    await page.keyboard.press("Tab");
    await expect(page.getByRole("button", { name: "Remover telefone 1" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(page.getByRole("button", { name: "Adicionar telefone" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(page.getByRole("checkbox", { name: "Cliente" })).toBeFocused();
    await page.keyboard.press("Space");
    await page.keyboard.press("Tab");
    await page.keyboard.press("Tab");
    await expect(page.getByRole("checkbox", { name: "Transportadora" })).toBeFocused();
    await page.keyboard.press("Space");
    await expect(page.getByRole("checkbox", { name: "Cliente" })).toBeChecked();
    await expect(page.getByRole("checkbox", { name: "Transportadora" })).toBeChecked();
    await tabTo(page, page.getByRole("button", { name: "Cadastrar parceiro" }), 30);
    await page.keyboard.press("Enter");

    await expect(page).toHaveURL(/\/parceiros$/);
    await expect(page.getByText("Parceiro cadastrado.")).toBeVisible();
    expect(calls).toContain("POST /partners");
  });

  test("shows a focus indicator on every stop of the partner form", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, partnersApi());
    await page.goto("/parceiros/novo");
    await waitForHydration(page);
    await expect(page.getByRole("textbox", { name: "Nome" })).toBeFocused();

    expect(await focusIndicatorProblems(page, 14)).toEqual([]);
  });

  test("asks before discarding a change and goes back on Descartar", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, partnersApi());
    await page.goto("/parceiros/novo");
    await waitForHydration(page);
    await page.getByRole("textbox", { name: "Nome" }).fill("Maria");

    await page.getByRole("button", { name: "Cancelar" }).click();

    const dialog = page.getByRole("alertdialog", { name: "Descartar as alterações?" });
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Descartar" }).click();
    await expect(page).toHaveURL(/\/parceiros$/);
  });

  test("shows the conflict of an edit with Atualizar and loads the partner again", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(
      page,
      partnersApi({
        "PATCH /partners/*": () => ({
          status: 409,
          body: errorBody(
            "conflict",
            "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.",
          ),
        }),
      }),
    );
    await page.goto("/parceiros/p2");
    await waitForHydration(page);

    await page.getByRole("textbox", { name: "Nome" }).fill("Transportes Alfa Sul");
    await page.getByRole("button", { name: "Salvar" }).click();

    const alert = page.getByRole("alert").filter({ hasText: "alterado por outra pessoa" });
    await expect(alert).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    const reads = calls.filter((call) => call === "GET /partners/p2").length;
    await alert.getByRole("button", { name: "Atualizar" }).click();

    await expect.poll(() => calls.filter((call) => call === "GET /partners/p2").length).toBe(reads + 1);
    await expect(page.getByRole("textbox", { name: "Nome" })).toHaveValue("Transportes Alfa");
    await expect(alert).toHaveCount(0);
  });

  test("shows the not-found state for a partner that does not exist", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, partnersApi());
    await page.goto("/parceiros/00000000-0000-7000-8000-000000000000");

    await expect(page.getByRole("heading", { level: 1, name: "Registro não encontrado" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Voltar para parceiros" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows the forbidden state to who may not create partners", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, reader.id);
    await mockApi(page, partnersApi({}, [reader]));
    await page.goto("/parceiros/novo");

    await expect(
      page.getByRole("heading", { level: 1, name: "Sem permissão para ver esta página" }),
    ).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("keeps the actions in sight and the fields at 44 px on the phone", async ({ page }) => {
    test.skip(!isPhone(page), "phone only");
    await storeActiveCompany(page, owner.id);
    await mockApi(page, partnersApi());
    await page.goto("/parceiros/novo");
    await waitForHydration(page);

    await expect(page.getByRole("button", { name: "Adicionar telefone" })).toBeVisible();
    await page.getByRole("button", { name: "Adicionar telefone" }).click();
    const sizes = await Promise.all(
      [
        page.getByRole("textbox", { name: "Nome" }),
        page.getByRole("textbox", { name: "CPF ou CNPJ" }),
        page.getByRole("button", { name: "Adicionar telefone" }),
        page.getByRole("textbox", { name: "Telefone" }),
        page.getByRole("button", { name: "Remover telefone 1" }),
        page.getByRole("button", { name: "Endereço (opcional)" }),
        page.getByRole("button", { name: "Cadastrar parceiro" }),
        page.getByRole("button", { name: "Salvar e cadastrar outro" }),
        page.locator("label", { has: page.getByRole("checkbox", { name: "Cliente" }) }),
        page.locator("label", { has: page.getByRole("checkbox", { name: "Isento de inscrição estadual" }) }),
      ].map((target) => target.boundingBox()),
    );
    for (const box of sizes) expect(box?.height ?? 0).toBeGreaterThanOrEqual(43.5);
    await expect(page.getByRole("button", { name: "Cadastrar parceiro" })).toBeInViewport();
    await expect(page.getByRole("button", { name: "Salvar e cadastrar outro" })).toBeInViewport();
    await page.getByRole("button", { name: "Endereço (opcional)" }).click();
    await expect(page.getByRole("textbox", { name: "CEP" })).toBeInViewport();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});
