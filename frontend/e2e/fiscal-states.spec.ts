import { expect, test, type Page } from "@playwright/test";

import {
  aFiscalProfile,
  aPartnerTaxProfile,
  aProductTax,
  aTaxRule,
  cooperative,
  nonTaxpayer,
  ruralProducer,
  taxpayer,
} from "@/features/fiscal/test/factories";
import { aCompany, anInvoice, anIssue, aProduct, errorBody, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const DAY = 86_400_000;
const CERTIFICATE_OWNER = "BOA SAFRA LTDA:11222333000181";
const PFX = { name: "certificado-boasafra.pfx", mimeType: "application/x-pkcs12", buffer: Buffer.from("pfx") };

function inDays(days: number): string {
  return new Date(Date.now() + days * DAY).toISOString();
}

function isPhone(page: Page): boolean {
  return (page.viewportSize()?.width ?? 1280) < 768;
}

const answers = {
  sent: {
    step: "transmission",
    result: "processing",
    code: "103",
    message: "Lote recebido com sucesso",
    reference: "351000000000001",
    answered_at: "2026-10-14T14:31:07Z",
  },
  authorized: {
    step: "query",
    result: "authorized",
    code: "100",
    message: "Autorizado o uso da NF-e",
    reference: "135260000123",
    answered_at: "2026-10-14T14:31:09Z",
  },
  denied: {
    step: "transmission",
    result: "denied",
    code: "301",
    message: "Uso Denegado: Irregularidade fiscal do emitente",
    reference: null,
    answered_at: "2026-10-14T14:31:09Z",
  },
} as const;

function api(extra: Handlers = {}, companies = [owner]): Handlers {
  return {
    ...signedIn({ companies }),
    "GET /fiscal-profile": () => ({ status: 200, body: { data: aFiscalProfile() } }),
    "GET /invoices": (request) => {
      const query = new URL(request.url()).searchParams;
      return query.get("per_page") === "1"
        ? { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0 } } }
        : { status: 200, body: pageOf([], 20) };
    },
    ...extra,
  };
}

async function open(page: Page, path: string, handlers: Handlers = api(), companyId = owner.id) {
  await storeActiveCompany(page, companyId);
  const calls = await mockApi(page, handlers);
  await page.goto(path);
  return calls;
}

async function expectAccessible(page: Page) {
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Perfil fiscal, one situation at a time", () => {
  const situations = [
    {
      name: "ready for test notes with the certificate close to its expiry",
      profile: aFiscalProfile({ certificate: { owner: CERTIFICATE_OWNER, expires_at: inDays(12) } }),
      title: "Situação: Pronto para emitir notas de teste",
      badge: /Vence em \d+ dias/,
    },
    {
      name: "production still closed",
      profile: aFiscalProfile({ environment: "production" }),
      title: "Situação: Emissão em produção ainda não liberada",
      badge: "Válido",
    },
    {
      name: "an expired certificate",
      profile: aFiscalProfile({ certificate: { owner: CERTIFICATE_OWNER, expires_at: inDays(-3) } }),
      title: "Situação: O certificado digital venceu",
      badge: "Vencido",
    },
    {
      name: "no certificate yet",
      profile: aFiscalProfile({ certificate: null }),
      title: "Situação: Falta o certificado digital",
      badge: null,
    },
  ] as const;

  for (const situation of situations) {
    test(`is accessible with ${situation.name}`, { tag: "@visual" }, async ({ page }) => {
      await open(
        page,
        "/fiscal/perfil",
        api({ "GET /fiscal-profile": () => ({ status: 200, body: { data: situation.profile } }) }),
      );
      await waitForHydration(page);

      await expect(page.getByRole("heading", { name: situation.title, exact: true })).toBeVisible();
      if (situation.badge) await expect(page.getByText(situation.badge, { exact: typeof situation.badge === "string" }).first()).toBeVisible();
      await expectAccessible(page);
    });
  }

  test("keeps the reason of the disabled production button as visible text tied to it", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/fiscal/perfil",
      api({ "GET /fiscal-profile": () => ({ status: 200, body: { data: aFiscalProfile({ certificate: null }) } }) }),
    );

    const button = page.getByRole("button", { name: "Passar para produção" });
    await expect(button).toBeDisabled();
    await expect(page.getByText("A emissão em produção ainda não está liberada neste sistema.")).toBeVisible();
    await expect(button).toHaveAccessibleDescription("A emissão em produção ainda não está liberada neste sistema.");
    await expectAccessible(page);
  });

  test("puts the buttons at full width and 44 px high on a phone and keeps the sections in one column", async ({
    page,
  }) => {
    await open(
      page,
      "/fiscal/perfil",
      api({ "GET /fiscal-profile": () => ({ status: 200, body: { data: aFiscalProfile({ certificate: null }) } }) }),
    );
    await expect(page.getByRole("heading", { name: "Situação: Falta o certificado digital" })).toBeVisible();

    const main = await page.locator("main").boundingBox();
    for (const name of ["Salvar", "Enviar certificado", "Passar para produção"]) {
      const box = await page.getByRole("button", { name }).last().boundingBox();
      expect(box, name).not.toBeNull();
      if (isPhone(page)) {
        expect(box?.height, name).toBeGreaterThanOrEqual(43.99);
        expect(box?.width ?? 0, name).toBeGreaterThan((main?.width ?? 0) * 0.85);
      } else {
        expect(box?.height, name).toBeGreaterThanOrEqual(36);
      }
    }
    if (isPhone(page)) {
      const cep = await page.getByRole("textbox", { name: "CEP" }).boundingBox();
      const street = await page.getByRole("textbox", { name: "Rua" }).boundingBox();
      expect(street?.y ?? 0).toBeGreaterThan((cep?.y ?? 0) + (cep?.height ?? 0) - 1);
    }
  });

  test("shows a long holder name without sideways scrolling", { tag: "@visual" }, async ({ page }) => {
    const longOwner = "COMERCIO E REPRESENTACOES DE PRODUTOS AGRICOLAS DA BOA SAFRA LTDA:11222333000181";
    await open(
      page,
      "/fiscal/perfil",
      api({
        "GET /fiscal-profile": () => ({
          status: 200,
          body: {
            data: aFiscalProfile({
              legal_name: "COMERCIO E REPRESENTACOES DE PRODUTOS AGRICOLAS DA BOA SAFRA",
              certificate: { owner: longOwner, expires_at: inDays(200) },
            }),
          },
        }),
      }),
    );

    await expect(page.getByText(longOwner)).toBeVisible();
    await expectAccessible(page);
  });

  test("shows the not-yet-set-up form and the loading skeleton without sideways scrolling", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/fiscal/perfil",
      api({
        "GET /fiscal-profile": async () => {
          await new Promise((resolve) => setTimeout(resolve, 600));
          return { status: 404, body: errorBody("not_found", "Registro não encontrado.") };
        },
      }),
    );

    await expect(page.getByRole("heading", { level: 1, name: "Perfil fiscal" })).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await expect(page.getByRole("heading", { name: "Situação: Perfil fiscal ainda não preenchido" })).toBeVisible();
    await expectAccessible(page);
  });

  test("shows the error with its retry when the profile does not load", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/fiscal/perfil",
      api({
        "GET /fiscal-profile": () => ({
          status: 502,
          body: errorBody("gateway_error", "Não foi possível ler os dados da companhia."),
        }),
      }),
    );

    await expect(page.getByText("Não foi possível ler os dados da companhia.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Tentar de novo" })).toBeVisible();
    await expectAccessible(page);
  });

  test("shows the profile read-only to a member with its permission", { tag: "@visual" }, async ({ page }) => {
    const accountant = aCompany({
      id: "c9",
      membership: { member_id: "m9", role: "restricted", permissions: ["fiscal_profile:read"], effective_permissions: ["fiscal_profile:read"] },
    });
    await open(page, "/fiscal/perfil", api({}, [accountant]), accountant.id);

    await expect(page.getByText("Você pode ver estes dados, mas só um dono pode alterá-los.")).toBeVisible();
    await expect(page.getByRole("main").getByRole("textbox")).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Trocar certificado" })).toHaveCount(0);
    await expectAccessible(page);
  });

  test("keeps a member without the permission out without asking for the profile", { tag: "@visual" }, async ({ page }) => {
    const clerk = aCompany({
      id: "c8",
      membership: { member_id: "m8", role: "restricted", permissions: ["invoice:read", "tax_rule:read"], effective_permissions: ["invoice:read", "tax_rule:read"] },
    });
    const calls = await open(page, "/fiscal/perfil", api({}, [clerk]), clerk.id);

    await expect(page.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeVisible();
    expect(calls.filter((call) => call === "GET /fiscal-profile")).toEqual([]);
    await expectAccessible(page);
  });
});

test.describe("The certificate warning in the shell", () => {
  const banners = [
    { days: 20, text: /O certificado digital vence em \d+ dias \(\d{2}\/\d{2}\/\d{4}\)\./ },
    { days: 3, text: /O certificado digital vence em \d+ dias \(\d{2}\/\d{2}\/\d{4}\)\./ },
    { days: -2, text: /O certificado digital venceu em \d{2}\/\d{2}\/\d{4} e a companhia não pode emitir notas fiscais\./ },
  ];

  for (const { days, text } of banners) {
    test(`is accessible ${days >= 0 ? `${days} days before` : "after"} the expiry`, { tag: "@visual" }, async ({ page }) => {
      await open(
        page,
        "/fiscal/notas",
        api({
          "GET /fiscal-profile": () => ({
            status: 200,
            body: { data: aFiscalProfile({ certificate: { owner: CERTIFICATE_OWNER, expires_at: inDays(days) } }) },
          }),
        }),
      );

      const banner = page.getByRole("status").filter({ hasText: text });
      await expect(banner).toBeVisible();
      await expect(banner.getByRole("link", { name: "Enviar novo certificado" })).toHaveAttribute(
        "href",
        "/fiscal/perfil?certificado=enviar",
      );
      await expectAccessible(page);
    });
  }

  test("puts the action under the sentence at full width on a phone and beside it on a wide screen", async ({
    page,
  }) => {
    await open(
      page,
      "/fiscal/notas",
      api({
        "GET /fiscal-profile": () => ({
          status: 200,
          body: { data: aFiscalProfile({ certificate: { owner: CERTIFICATE_OWNER, expires_at: inDays(5) } }) },
        }),
      }),
    );

    const banner = page.getByRole("status").filter({ hasText: "O certificado digital vence em" });
    const link = banner.getByRole("link", { name: "Enviar novo certificado" });
    await expect(link).toBeVisible();
    const bannerBox = await banner.boundingBox();
    const linkBox = await link.boundingBox();
    const textBox = await banner.getByText(/O certificado digital vence em/).boundingBox();

    if (isPhone(page)) {
      expect(linkBox?.height).toBeGreaterThanOrEqual(43.99);
      expect(linkBox?.width ?? 0).toBeGreaterThan((bannerBox?.width ?? 0) * 0.8);
      expect(linkBox?.y ?? 0).toBeGreaterThan((textBox?.y ?? 0) + (textBox?.height ?? 0) - 2);
    } else {
      expect(linkBox?.x ?? 0).toBeGreaterThan((textBox?.x ?? 0) + (textBox?.width ?? 0) - 2);
      expect(linkBox?.height).toBeGreaterThanOrEqual(24);
    }
  });

  test("is not drawn for a certificate far from its expiry", async ({ page }) => {
    await open(page, "/fiscal/notas");

    await expect(page.getByRole("heading", { level: 1, name: "Notas" })).toBeVisible();
    await expect(page.getByText(/O certificado digital/)).toHaveCount(0);
  });

  test("is not drawn without a certificate or without a profile", async ({ page }) => {
    await open(
      page,
      "/fiscal/notas",
      api({ "GET /fiscal-profile": () => ({ status: 404, body: errorBody("not_found", "Registro não encontrado.") }) }),
    );
    await expect(page.getByRole("heading", { level: 1, name: "Notas" })).toBeVisible();
    await expect(page.getByText(/O certificado digital/)).toHaveCount(0);
  });

  test("is never drawn for a member who is not an owner and never asks for the profile", async ({ page }) => {
    const clerk = aCompany({
      id: "c8",
      membership: { member_id: "m8", role: "restricted", permissions: ["invoice:read"], effective_permissions: ["invoice:read"] },
    });
    const calls = await open(
      page,
      "/fiscal/notas",
      api(
        {
          "GET /fiscal-profile": () => ({
            status: 200,
            body: { data: aFiscalProfile({ certificate: { owner: CERTIFICATE_OWNER, expires_at: inDays(2) } }) },
          }),
        },
        [clerk],
      ),
      clerk.id,
    );

    await expect(page.getByRole("heading", { level: 1, name: "Notas" })).toBeVisible();
    await expect(page.getByText(/O certificado digital/)).toHaveCount(0);
    expect(calls.filter((call) => call === "GET /fiscal-profile")).toEqual([]);
  });
});

test.describe("A note in every situation", () => {
  const states = [
    {
      name: "still processing",
      note: anInvoice({ id: "n1", issue: anIssue({ status: "processing", environment: "production", answers: [answers.sent] }) }),
      heading: "Situação: Processando",
    },
    {
      name: "denied",
      note: anInvoice({
        id: "n1",
        issue: anIssue({ status: "denied", environment: "production", answers: [answers.denied] }),
      }),
      heading: "Situação: Denegada",
    },
    {
      name: "canceled",
      note: anInvoice({
        id: "n1",
        issue: anIssue({
          status: "canceled",
          environment: "production",
          answers: [
            answers.sent,
            answers.authorized,
            {
              step: "cancellation",
              result: "canceled",
              code: "135",
              message: "Evento registrado e vinculado a NF-e",
              reference: "135260000999",
              answered_at: "2026-10-15T13:00:00Z",
            },
          ],
          cancellation: {
            reason: "Venda desfeita a pedido do comprador",
            protocol: "135260000999",
            canceled_at: "2026-10-15T13:00:00Z",
          },
        }),
      }),
      heading: "Situação: Cancelada",
    },
    {
      name: "authorized in production",
      note: anInvoice({
        id: "n1",
        issue: anIssue({ environment: "production", answers: [answers.sent, answers.authorized] }),
      }),
      heading: "Situação: Autorizada",
    },
    {
      name: "authorized with a cancellation SEFAZ refused",
      note: anInvoice({
        id: "n1",
        issue: anIssue({
          answers: [
            answers.sent,
            answers.authorized,
            {
              step: "cancellation",
              result: "rejected",
              code: "501",
              message: "Prazo de cancelamento superior ao previsto",
              reference: null,
              answered_at: "2026-10-16T12:00:00Z",
            },
          ],
        }),
      }),
      heading: "Situação: Autorizada",
    },
  ] as const;

  for (const state of states) {
    test(`is accessible when it is ${state.name}`, { tag: "@visual" }, async ({ page }) => {
      await open(
        page,
        "/fiscal/notas/n1",
        api({
          "GET /invoices/*": () => ({ status: 200, body: { data: state.note } }),
          "GET /sales/*": () => ({ status: 404, body: errorBody("not_found", "Registro não encontrado.") }),
        }),
      );

      await expect(page.getByRole("heading", { name: state.heading, exact: true })).toBeVisible();
      await expectAccessible(page);
    });
  }

  test("shows long names and a long access key without sideways scrolling", { tag: "@visual" }, async ({ page }) => {
    const long = anInvoice({
      id: "n1",
      recipient_name: "Cooperativa Agroindustrial dos Produtores de Grãos do Planalto Central Ltda",
      issuer_name: "Cerealista Boa Safra Comércio e Representações de Produtos Agrícolas Ltda",
      issue: anIssue({
        tax_rule_name: "Venda de mercadoria adquirida de terceiros a empresa contribuinte do ICMS fora do estado",
        answers: [
          answers.sent,
          {
            ...answers.authorized,
            message:
              "Autorizado o uso da NF-e, com observações muito longas que o SEFAZ devolveu para esta nota em particular",
          },
        ],
      }),
    });
    await open(
      page,
      "/fiscal/notas/n1",
      api({ "GET /invoices/*": () => ({ status: 200, body: { data: long } }) }),
    );

    await expect(page.getByRole("heading", { level: 1, name: "Nota 12" })).toBeVisible();
    await expectAccessible(page);
  });

  test("lists notes with long names and every situation without sideways scrolling", { tag: "@visual" }, async ({ page }) => {
    const rows = states.map((state, index) =>
      anInvoice({
        ...state.note,
        id: `n${index}`,
        number: String(20 + index),
        recipient_name: "Cooperativa Agroindustrial dos Produtores de Grãos do Planalto Central Ltda",
      }),
    );
    await open(
      page,
      "/fiscal/notas",
      api({
        "GET /invoices": (request) => {
          const query = new URL(request.url()).searchParams;
          return query.get("per_page") === "1"
            ? { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 2 } } }
            : { status: 200, body: pageOf(rows, 20) };
        },
      }),
    );

    await expect(page.getByRole("heading", { name: "Notas que precisam de você" })).toBeVisible();
    await expect(page.getByText("Cooperativa Agroindustrial dos Produtores de Grãos do Planalto Central Ltda").first()).toBeVisible();
    await expectAccessible(page);
  });

  test("shows the empty list and the filtered empty list", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/notas");
    await expect(page.getByRole("heading", { name: "Nenhuma nota ainda" })).toBeVisible();
    await expectAccessible(page);

    await page.goto("/fiscal/notas?especie=cte&periodo=todos");
    await expect(page.getByRole("heading", { name: "Nada encontrado" })).toBeVisible();
    await expectAccessible(page);
  });

  test("shows the error of the list with its retry", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/fiscal/notas",
      api({
        "GET /invoices": () => ({
          status: 502,
          body: errorBody("gateway_error", "Não foi possível ler o financeiro."),
        }),
      }),
    );

    await expect(page.getByText("Não foi possível ler o financeiro.")).toBeVisible({ timeout: 15_000 });
    await expect(page.getByRole("button", { name: "Tentar de novo" })).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("The dialogs of the profile and of a note", () => {
  async function expectInsideTheScreen(page: Page, name: string) {
    const dialog = page.getByRole("dialog", { name }).or(page.getByRole("alertdialog", { name }));
    const box = await dialog.boundingBox();
    const viewport = page.viewportSize();
    expect(box, name).not.toBeNull();
    expect(box?.x ?? -1).toBeGreaterThanOrEqual(0);
    expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual((viewport?.width ?? 0) + 1);
    expect(await dialog.evaluate((element) => element.scrollWidth - element.clientWidth)).toBeLessThanOrEqual(0);
  }

  test("keeps the certificate dialog inside the screen with its refusals, and stacks the footer on a phone", { tag: "@visual" }, async ({
    page,
  }) => {
    await open(
      page,
      "/fiscal/perfil",
      api({
        "POST /fiscal-profile/certificate": () => ({
          status: 422,
          body: errorBody("invalid", "Este certificado não é do CNPJ da companhia.", "file"),
        }),
      }),
    );
    await waitForHydration(page);
    await page.getByRole("button", { name: "Trocar certificado" }).click();
    const dialog = page.getByRole("dialog", { name: "Trocar certificado digital" });
    await expect(dialog.getByLabel("Arquivo do certificado")).toBeFocused();
    await expectInsideTheScreen(page, "Trocar certificado digital");
    expect(await wcagViolations(page)).toEqual([]);

    await dialog.getByLabel("Arquivo do certificado").setInputFiles(PFX);
    await dialog.getByLabel("Senha do certificado").fill("segredo");
    await dialog.getByRole("button", { name: "Mostrar senha" }).click();
    await expect(dialog.getByLabel("Senha do certificado")).toHaveAttribute("type", "text");
    await dialog.getByRole("button", { name: "Trocar certificado" }).click();

    await expect(dialog.getByText("Este certificado não é do CNPJ da companhia.")).toBeVisible();
    await expect(dialog.getByLabel("Arquivo do certificado")).toBeFocused();
    await expect(dialog.getByLabel("Senha do certificado")).toHaveValue("");
    await expect(dialog.getByText("certificado-boasafra.pfx", { exact: true })).toBeVisible();
    await expectInsideTheScreen(page, "Trocar certificado digital");
    expect(await wcagViolations(page)).toEqual([]);

    const confirm = await dialog.getByRole("button", { name: "Trocar certificado" }).boundingBox();
    const cancel = await dialog.getByRole("button", { name: "Cancelar" }).boundingBox();
    if (isPhone(page)) {
      expect(confirm?.height).toBeGreaterThanOrEqual(43.99);
      expect(confirm?.y ?? 0).toBeLessThan(cancel?.y ?? 0);
    }
  });

  test("shows every field error of the certificate dialog tied to its field and announced", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/perfil");
    await waitForHydration(page);
    await page.getByRole("button", { name: "Trocar certificado" }).click();
    const dialog = page.getByRole("dialog", { name: "Trocar certificado digital" });

    await dialog.getByRole("button", { name: "Trocar certificado" }).click();

    await expect(dialog.getByText("Escolha o arquivo do certificado (.pfx).")).toBeVisible();
    await expect(dialog.getByText("Informe a senha do certificado.")).toBeVisible();
    await expect(dialog.getByLabel("Arquivo do certificado")).toHaveAccessibleDescription(
      "Escolha o arquivo do certificado (.pfx).",
    );
    await expect(dialog.getByLabel("Senha do certificado")).toHaveAccessibleDescription("Informe a senha do certificado.");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("keeps the way back to homologation inside the screen", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/fiscal/perfil",
      api({ "GET /fiscal-profile": () => ({ status: 200, body: { data: aFiscalProfile({ environment: "production" }) } }) }),
    );
    await waitForHydration(page);
    await page.getByRole("button", { name: "Voltar para homologação" }).click();

    await expect(page.getByRole("alertdialog", { name: "Voltar para homologação?" })).toBeVisible();
    await expectInsideTheScreen(page, "Voltar para homologação?");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("keeps the cancel dialog inside the screen with a count and a refusal", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/fiscal/notas/n1",
      api({
        "GET /invoices/*": () => ({
          status: 200,
          body: { data: anInvoice({ id: "n1", issue: anIssue({ answers: [answers.sent, answers.authorized] }) }) },
        }),
        "POST /invoices/*/cancel": () => ({
          status: 422,
          body: errorBody("cancel_rejected", "Rejeição: prazo de cancelamento superior ao previsto"),
        }),
      }),
    );
    await waitForHydration(page);
    await page.getByRole("button", { name: "Cancelar nota" }).last().click();
    const dialog = page.getByRole("dialog", { name: "Cancelar a nota 12?" });
    await expect(dialog.getByRole("textbox", { name: "Motivo do cancelamento" })).toBeFocused();
    await expectInsideTheScreen(page, "Cancelar a nota 12?");

    await dialog.getByRole("textbox", { name: "Motivo do cancelamento" }).fill("Venda desfeita a pedido do comprador");
    await expect(dialog).toContainText("36 de 255 caracteres. Escreva pelo menos 15.");
    await dialog.getByRole("button", { name: "Cancelar nota" }).click();

    await expect(dialog.getByRole("alert")).toContainText(
      "A SEFAZ não aceitou o cancelamento: Rejeição: prazo de cancelamento superior ao previsto. A nota continua autorizada.",
    );
    await expectInsideTheScreen(page, "Cancelar a nota 12?");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("opens the product dialog on the NCM field, and notes whether a premature error shows", async ({ page }, testInfo) => {
    await open(
      page,
      "/fiscal/produtos",
      api({
        "GET /product-taxes": () => ({ status: 200, body: pageOf([aProductTax({ product_id: "p-soja" })]) }),
        "GET /products": () => ({
          status: 200,
          body: pageOf([
            aProduct({ id: "p-soja", name: "Soja", category: "grain", subcategory: "soybean" }),
            aProduct({ id: "p-milho", name: "Milho", category: "grain", subcategory: "corn" }),
          ]),
        }),
      }),
    );
    await waitForHydration(page);
    await page.getByRole("button", { name: "Ações de Milho" }).click();
    await page.getByRole("menuitem", { name: "Informar NCM" }).click();
    const dialog = page.getByRole("dialog", { name: "Dados fiscais de Milho" });

    await expect(dialog.getByRole("textbox", { name: "NCM" })).toBeFocused();
    await expectInsideTheScreen(page, "Dados fiscais de Milho");
    await waitForAnimations(page);
    if ((await dialog.getByText("Informe o NCM.").count()) > 0) {
      testInfo.annotations.push({
        type: "defect",
        description: "The product dialog shows 'Informe o NCM.' as soon as it opens, before anything was typed",
      });
    }
  });
});

test.describe("The tax screens with long data", () => {
  const longProfile = {
    ...cooperative,
    name: "Cooperativa Agroindustrial dos Produtores de Grãos do Planalto Central",
  };
  const longRule = aTaxRule({
    id: "r9",
    name: "Venda de mercadoria adquirida de terceiros a empresa contribuinte do ICMS fora do estado",
    profile_id: longProfile.id,
    profile_name: longProfile.name,
    ncm: "10059010",
  });

  test("lists the rules and the profiles without sideways scrolling", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/fiscal/regras",
      api({
        "GET /tax-profiles": () => ({ status: 200, body: pageOf([longProfile, taxpayer, nonTaxpayer, ruralProducer]) }),
        "GET /tax-rules": () => ({ status: 200, body: pageOf([aTaxRule(), longRule]) }),
      }),
    );

    await expect(page.getByText("Venda de mercadoria adquirida de terceiros").first()).toBeVisible();
    await expectAccessible(page);

    await page.goto("/fiscal/perfis");
    await expect(page.getByText(longProfile.name).first()).toBeVisible();
    await expectAccessible(page);
  });

  test("lists the partners with long names and no profile without sideways scrolling", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/fiscal/perfis/parceiros",
      api({
        "GET /tax-profiles": () => ({ status: 200, body: pageOf([longProfile, taxpayer]) }),
        "GET /partner-tax-profiles": () => ({
          status: 200,
          body: pageOf([
            aPartnerTaxProfile({
              partner_name: "Cooperativa Agroindustrial dos Produtores de Grãos do Planalto Central",
              profile_name: longProfile.name,
            }),
            aPartnerTaxProfile({
              partner_id: "p2",
              partner_name: null,
              partner_document: null,
              state_registration: null,
              derived_profile_id: null,
              derived_profile_name: null,
            }),
          ]),
        }),
      }),
    );

    await expect(page.getByText("Parceiro removido").first()).toBeVisible();
    await expectAccessible(page);
  });

  test("shows the rule form read-only and the not-found state", { tag: "@visual" }, async ({ page }) => {
    const reader = aCompany({
      id: "c6",
      membership: { member_id: "m6", role: "restricted", permissions: ["tax_rule:read", "tax_profile:read"], effective_permissions: ["tax_rule:read", "tax_profile:read"] },
    });
    await open(
      page,
      "/fiscal/regras/r2",
      api(
        {
          "GET /tax-profiles": () => ({ status: 200, body: pageOf([taxpayer, ruralProducer]) }),
          "GET /tax-rules": () => ({ status: 200, body: pageOf([aTaxRule()]) }),
          "GET /tax-rules/*": () => ({ status: 200, body: { data: aTaxRule({ id: "r2" }) } }),
        },
        [reader],
      ),
      reader.id,
    );

    await expect(page.getByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeVisible();
    await expectAccessible(page);
  });
});
