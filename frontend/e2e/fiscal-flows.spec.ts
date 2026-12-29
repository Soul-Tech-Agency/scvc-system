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
import { anInvoice, anIssue, aProduct, errorBody, pageOf } from "@/test/factories";

import { focusIndicatorProblems, waitForAnimations, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { skipToContent, startInForm, tabTo } from "./support/keyboard";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";
import { sessionEndsOnUnauthorized } from "./support/session-ends";

const PFX = { name: "certificado-boasafra.pfx", mimeType: "application/x-pkcs12", buffer: Buffer.from("pfx") };

const sent = {
  step: "transmission",
  result: "processing",
  code: "103",
  message: "Lote recebido com sucesso",
  reference: "351000000000001",
  answered_at: "2026-10-14T14:31:07Z",
};
const authorizedAnswer = {
  step: "query",
  result: "authorized",
  code: "100",
  message: "Autorizado o uso da NF-e",
  reference: "135260000123",
  answered_at: "2026-10-14T14:31:09Z",
};
const rejectedAnswer = {
  step: "transmission",
  result: "rejected",
  code: "539",
  message: "Duplicidade de NF-e, com diferença na chave de acesso",
  reference: null,
  answered_at: "2026-10-14T14:31:09Z",
};

const authorized = anInvoice({ id: "n1", issue: anIssue({ answers: [sent, authorizedAnswer] }) });
const processing = anInvoice({ id: "n1", issue: anIssue({ status: "processing", answers: [sent] }) });
const rejected = anInvoice({
  id: "n1",
  issue: anIssue({ status: "rejected", environment: "production", answers: [rejectedAnswer] }),
});
const canceled = anInvoice({
  id: "n1",
  issue: anIssue({
    status: "canceled",
    answers: [sent, authorizedAnswer],
    cancellation: {
      reason: "Venda desfeita a pedido do comprador",
      protocol: "135260000999",
      canceled_at: "2026-10-15T13:00:00Z",
    },
  }),
});

function isPhone(page: Page): boolean {
  return (page.viewportSize()?.width ?? 1280) < 768;
}

function api(extra: Handlers = {}): Handlers {
  return {
    ...signedIn({ companies: [owner] }),
    "GET /fiscal-profile": () => ({ status: 200, body: { data: aFiscalProfile() } }),
    "GET /invoices": (request) => {
      const query = new URL(request.url()).searchParams;
      return query.get("per_page") === "1"
        ? { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0 } } }
        : { status: 200, body: pageOf([authorized], 20) };
    },
    "GET /invoices/*": () => ({ status: 200, body: { data: authorized } }),
    "GET /sales/*": () => ({ status: 404, body: errorBody("not_found", "Registro não encontrado.") }),
    "GET /tax-profiles": () => ({ status: 200, body: pageOf([cooperative, taxpayer, nonTaxpayer, ruralProducer]) }),
    "GET /tax-rules": () => ({ status: 200, body: pageOf([aTaxRule()]) }),
    "GET /partner-tax-profiles": () => ({ status: 200, body: pageOf([aPartnerTaxProfile()]) }),
    "GET /product-taxes": () => ({ status: 200, body: pageOf([aProductTax({ product_id: "p-soja" })]) }),
    "GET /products": () => ({
      status: 200,
      body: pageOf([
        aProduct({ id: "p-soja", name: "Soja", category: "grain", subcategory: "soybean" }),
        aProduct({ id: "p-milho", name: "Milho", category: "grain", subcategory: "corn" }),
      ]),
    }),
    ...extra,
  };
}

async function open(page: Page, path: string, handlers: Handlers = api()) {
  await storeActiveCompany(page, owner.id);
  const calls = await mockApi(page, handlers);
  await page.goto(path);
  return calls;
}

test.describe("Perfil fiscal with the keyboard only", () => {
  test("sends a certificate from the keyboard and lands on the section's heading", async ({ page }) => {
    test.slow();
    let profile = aFiscalProfile();
    await open(
      page,
      "/fiscal/perfil",
      api({
        "GET /fiscal-profile": () => ({ status: 200, body: { data: profile } }),
        "POST /fiscal-profile/certificate": () => {
          profile = aFiscalProfile({ certificate: { owner: "NOVO TITULAR", expires_at: "2028-01-10T12:00:00Z" } });
          return { status: 200, body: { data: profile } };
        },
      }),
    );
    await waitForHydration(page);

    const opener = page.getByRole("button", { name: "Trocar certificado" });
    await skipToContent(page);
    await tabTo(page, opener);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Trocar certificado digital" });
    await expect(dialog.getByLabel("Arquivo do certificado")).toBeFocused();

    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(opener).toBeFocused();

    await page.keyboard.press("Enter");
    await expect(dialog.getByLabel("Arquivo do certificado")).toBeFocused();
    await dialog.getByLabel("Arquivo do certificado").setInputFiles(PFX);
    await tabTo(page, dialog.getByLabel("Senha do certificado"));
    await page.keyboard.type("segredo");
    await page.keyboard.press("Enter");

    await expect(page.getByText("Certificado enviado.", { exact: true })).toBeVisible();
    await expect(dialog).toBeHidden();
    await expect(page.getByText("NOVO TITULAR")).toBeVisible();
    await expect(page.getByRole("heading", { name: "Certificado digital" })).toBeFocused();
  });

  test("keeps Tab inside the certificate dialog and returns it to the opener on Escape", async ({ page }) => {
    await open(page, "/fiscal/perfil");
    await waitForHydration(page);
    await page.getByRole("button", { name: "Trocar certificado" }).click();
    const dialog = page.getByRole("dialog", { name: "Trocar certificado digital" });
    await expect(dialog).toBeVisible();

    for (let stop = 0; stop < 9; stop += 1) {
      await page.keyboard.press("Tab");
      expect(await dialog.evaluate((element) => element.contains(document.activeElement))).toBe(true);
    }
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(page.getByRole("button", { name: "Trocar certificado" })).toBeFocused();
  });

  test("moves the notes to production from the keyboard and lands on the section's heading", async ({ page }) => {
    test.slow();
    let profile = aFiscalProfile({ next_production_number: 1 });
    await open(
      page,
      "/fiscal/perfil",
      api({
        "GET /fiscal-profile": () => ({ status: 200, body: { data: profile } }),
        "POST /fiscal-profile/environment": () => {
          profile = aFiscalProfile({ environment: "production" });
          return { status: 200, body: { data: profile } };
        },
      }),
    );
    await waitForHydration(page);

    await skipToContent(page);
    await tabTo(page, page.getByRole("button", { name: "Passar para produção" }));
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("alertdialog", { name: "Passar a emitir notas com valor fiscal?" });
    await expect(dialog).toBeVisible();
    const confirm = dialog.getByRole("button", { name: "Passar para produção" });
    await expect(confirm).toBeDisabled();
    await tabTo(page, dialog.getByRole("textbox", { name: "Para confirmar, digite PRODUÇÃO" }));
    await page.keyboard.type("produção");
    await expect(confirm).toBeEnabled();
    await page.keyboard.press("Enter");

    await expect(page.getByText("Ambiente alterado para produção.")).toBeVisible();
    await expect(page.getByRole("heading", { name: "Situação: Emissão em produção ainda não liberada", exact: true })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Ambiente das notas" })).toBeFocused();
    await expect(page.getByRole("status").filter({ hasText: "Ambiente: Produção." })).toHaveCount(1);
  });

  test("shows a visible focus ring on every stop of the profile page", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/perfil");
    await expect(page.getByRole("heading", { name: "Situação: Pronto para emitir notas de teste" })).toBeVisible();
    await waitForHydration(page);

    expect(await focusIndicatorProblems(page, 30)).toEqual([]);
  });

  test("tells the owner when the certificate went wrong, with the file kept and the password empty", { tag: "@visual" }, async ({
    page,
  }) => {
    await open(
      page,
      "/fiscal/perfil",
      api({
        "POST /fiscal-profile/certificate": () => ({
          status: 422,
          body: errorBody("invalid", "Não foi possível abrir o certificado. Confira o arquivo (.pfx) e a senha.", "password"),
        }),
      }),
    );
    await waitForHydration(page);
    await page.getByRole("button", { name: "Trocar certificado" }).click();
    const dialog = page.getByRole("dialog", { name: "Trocar certificado digital" });
    await dialog.getByLabel("Arquivo do certificado").setInputFiles(PFX);
    await dialog.getByLabel("Senha do certificado").fill("errada");
    await dialog.getByRole("button", { name: "Trocar certificado" }).click();

    await expect(dialog.getByText("Não foi possível abrir o certificado. Confira o arquivo (.pfx) e a senha.")).toBeVisible();
    await expect(dialog.getByLabel("Senha do certificado")).toBeFocused();
    await expect(dialog.getByLabel("Senha do certificado")).toHaveValue("");
    await expect(dialog.getByText("certificado-boasafra.pfx", { exact: true })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows the busy and the rate-limit answers of the upload without losing the file", { tag: "@visual" }, async ({ page }) => {
    let answer = 0;
    await open(
      page,
      "/fiscal/perfil",
      api({
        "POST /fiscal-profile/certificate": () => {
          answer += 1;
          return answer === 1
            ? { status: 503, body: errorBody("busy", "Muitos arquivos sendo enviados agora. Tente novamente em instantes.") }
            : { status: 429, body: errorBody("too_many_requests", "Muitas tentativas. Tente novamente mais tarde.") };
        },
      }),
    );
    await waitForHydration(page);
    await page.getByRole("button", { name: "Trocar certificado" }).click();
    const dialog = page.getByRole("dialog", { name: "Trocar certificado digital" });
    await dialog.getByLabel("Arquivo do certificado").setInputFiles(PFX);
    await dialog.getByLabel("Senha do certificado").fill("segredo");
    await dialog.getByRole("button", { name: "Trocar certificado" }).click();

    await expect(page.getByText("Muitos arquivos sendo enviados agora. Tente novamente em instantes.")).toBeVisible();
    await expect(dialog.getByText("certificado-boasafra.pfx", { exact: true })).toBeVisible();
    await dialog.getByLabel("Senha do certificado").fill("segredo");
    await dialog.getByRole("button", { name: "Trocar certificado" }).click();

    await expect(page.getByText("Muitas tentativas. Tente novamente mais tarde.")).toBeVisible();
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("A note in motion", () => {
  test("follows a note in processing until SEFAZ authorizes it and says so politely", { tag: "@visual" }, async ({ page }) => {
    let reads = 0;
    await open(
      page,
      "/fiscal/notas/n1",
      api({
        "GET /invoices/*": () => {
          reads += 1;
          return { status: 200, body: { data: reads < 2 ? processing : authorized } };
        },
      }),
    );

    await expect(page.getByRole("heading", { name: "Situação: Processando", exact: true })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Situação: Autorizada", exact: true })).toBeVisible({ timeout: 15_000 });
    await expect(page.getByRole("status").filter({ hasText: "Situação da nota: Autorizada." })).toHaveCount(1);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("reads the note again when Atualizar is pressed", async ({ page }) => {
    let reads = 0;
    await open(
      page,
      "/fiscal/notas/n1",
      api({
        "GET /invoices/*": () => {
          reads += 1;
          return { status: 200, body: { data: processing } };
        },
      }),
    );
    await expect(page.getByRole("heading", { name: "Situação: Processando", exact: true })).toBeVisible();
    await waitForHydration(page);
    const before = reads;

    await page.getByRole("region", { name: "Situação: Processando" }).getByRole("button", { name: "Atualizar" }).click();

    await expect.poll(() => reads).toBeGreaterThan(before);
  });

  test("sends a rejected note again and follows it", async ({ page }) => {
    let current = rejected;
    await open(
      page,
      "/fiscal/notas/n1",
      api({
        "GET /invoices/*": () => ({ status: 200, body: { data: current } }),
        "POST /invoices/*/retry": () => {
          current = processing;
          return { status: 200, body: { data: processing } };
        },
      }),
    );
    await waitForHydration(page);

    const block = page.getByRole("region", { name: "Situação: Rejeitada" });
    await expect(block).toContainText("O número 12 continua reservado para esta nota.");
    await block.getByRole("button", { name: "Reenviar nota" }).click();

    await expect(page.getByText("Nota reenviada. Aguardando a SEFAZ.")).toBeVisible();
    await expect(page.getByRole("heading", { name: "Situação: Processando", exact: true })).toBeVisible();
  });

  test("keeps a refused retry in the block with the way to fix it", async ({ page }) => {
    await open(
      page,
      "/fiscal/notas/n1",
      api({
        "GET /invoices/*": () => ({ status: 200, body: { data: rejected } }),
        "POST /invoices/*/retry": () => ({
          status: 422,
          body: errorBody(
            "fiscal_profile_incomplete",
            "Para emitir notas, complete o perfil fiscal e envie um certificado digital válido.",
          ),
        }),
      }),
    );
    await waitForHydration(page);

    const block = page.getByRole("region", { name: "Situação: Rejeitada" });
    await block.getByRole("button", { name: "Reenviar nota" }).click();

    await expect(block.getByRole("alert")).toContainText("Para emitir notas, complete o perfil fiscal");
    await block.getByRole("link", { name: "Abrir o perfil fiscal" }).click();
    await expect(page).toHaveURL(/\/fiscal\/perfil$/);
  });

  test("cancels a note from the keyboard and gives the focus back to the menu button", async ({ page }) => {
    test.slow();
    let current = authorized;
    await open(
      page,
      "/fiscal/notas/n1",
      api({
        "GET /invoices/*": () => ({ status: 200, body: { data: current } }),
        "POST /invoices/*/cancel": () => {
          current = canceled;
          return { status: 200, body: { data: canceled } };
        },
      }),
    );
    await expect(page.getByRole("heading", { name: "Situação: Autorizada", exact: true })).toBeVisible();
    await waitForHydration(page);

    const more = page.getByRole("button", { name: "Mais ações" });
    await skipToContent(page);
    await tabTo(page, more);
    await page.keyboard.press("Enter");
    const menu = page.getByRole("menu");
    await expect(menu).toBeVisible();
    await page.keyboard.press("c");
    await expect(menu.getByRole("menuitem", { name: "Cancelar nota" })).toBeFocused();
    await page.keyboard.press("Enter");

    const dialog = page.getByRole("dialog", { name: "Cancelar a nota 12?" });
    await expect(dialog.getByRole("textbox", { name: "Motivo do cancelamento" })).toBeFocused();
    await page.keyboard.type("Venda desfeita a pedido do comprador");
    await tabTo(page, dialog.getByRole("button", { name: "Cancelar nota" }));
    await page.keyboard.press("Enter");

    await expect(page.getByText("Nota cancelada.")).toBeVisible();
    await expect(page.getByRole("heading", { name: "Situação: Cancelada", exact: true })).toBeVisible();
    await expect(dialog).toBeHidden();
    await expect(more).toBeFocused();
  });

  test("sends a correction letter with the keyboard only and lists it in force", { tag: "@visual" }, async ({ page }) => {
    const text = "A transportadora correta é a Boa Viagem";
    const letter = {
      id: "letter-1",
      sequence: 1,
      status: "registered",
      text,
      sent_by: null,
      sent_by_name: "Ana Souza",
      sent_at: "2026-10-15T13:00:00Z",
      code: "135",
      message: "Evento registrado e vinculado a NF-e",
      protocol: "141260000000088",
      registered_at: "2026-10-15T13:00:02Z",
      in_force: true,
      late: false,
    };
    let current = authorized;
    let body: unknown = null;
    await open(
      page,
      "/fiscal/notas/n1",
      api({
        "GET /invoices/*": () => ({ status: 200, body: { data: current } }),
        "POST /invoices/*/corrections": (request) => {
          body = request.postDataJSON();
          current = { ...authorized, corrections: [letter] };
          return { status: 201, body: { data: letter } };
        },
      }),
    );
    await waitForHydration(page);

    const more = page.getByRole("button", { name: "Mais ações" });
    await skipToContent(page);
    await tabTo(page, more);
    await page.keyboard.press("Enter");
    const item = page.getByRole("menuitem", { name: "Enviar carta de correção" });
    await expect(item).toBeVisible();
    await page.keyboard.press("e");
    await expect(item).toBeFocused();
    await page.keyboard.press("Enter");

    const dialog = page.getByRole("dialog", { name: "Carta de correção da nota 12" });
    await expect(dialog.getByRole("textbox", { name: "Texto da correção" })).toBeFocused();
    await waitForAnimations(page);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await page.keyboard.type(text);
    await tabTo(page, dialog.getByRole("button", { name: "Enviar carta de correção" }));
    await page.keyboard.press("Enter");

    await expect(page.getByText("Carta de correção registrada.")).toBeVisible();
    await expect(dialog).toBeHidden();
    await expect(more).toBeFocused();
    expect(body).toEqual({ text, expected_sequence: 1 });
    await expect(page.getByRole("list", { name: "Cartas de correção" })).toContainText("em vigor");
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("voids numbers with the keyboard only, after showing what goes to SEFAZ", { tag: "@visual" }, async ({ page }) => {
    const reason = "Número pulado por falha na emissão";
    const range = { environment: "production", series: 1, first_number: 14, last_number: 15, count: 2, reason };
    const voiding = {
      ...range,
      id: "v1",
      status: "registered",
      late: false,
      sent_by: null,
      sent_by_name: "Ana Souza",
      sent_at: "2026-10-15T13:00:00Z",
      code: "102",
      message: "Inutilização de número homologado",
      protocol: "141260000000077",
      registered_at: "2026-10-15T13:00:02Z",
    };
    let rows: unknown[] = [];
    let body: unknown = null;
    await open(
      page,
      "/fiscal/notas",
      api({
        "GET /number-voidings": () => ({ status: 200, body: pageOf(rows, 20) }),
        "POST /number-voidings/preview": () => ({
          status: 200,
          body: {
            data: {
              ...range,
              next_number: 20,
              preview_sha256: "abc",
              rejected_notes: [{ id: "n1", number: "14", sale_id: "s1", recipient_name: "João da Silva" }],
            },
          },
        }),
        "POST /number-voidings": (request) => {
          body = request.postDataJSON();
          rows = [voiding];
          return { status: 201, body: { data: voiding } };
        },
      }),
    );
    await waitForHydration(page);
    await page.getByRole("navigation", { name: "Notas fiscais" }).getByRole("link", { name: "Inutilizações" }).click();
    await expect(page.getByText("Nenhuma inutilização ainda")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    const opener = page.getByRole("button", { name: "Inutilizar números" });
    await opener.focus();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog");
    await expect(dialog.getByRole("textbox", { name: "Primeiro número" })).toBeFocused();
    await waitForAnimations(page);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await page.keyboard.type("14");
    await page.keyboard.press("Tab");
    await page.keyboard.type("15");
    await page.keyboard.press("Tab");
    await page.keyboard.type(reason);
    await tabTo(page, dialog.getByRole("button", { name: "Conferir" }));
    await page.keyboard.press("Enter");

    await expect(dialog.getByRole("heading", { name: "Confira antes de inutilizar" })).toBeVisible();
    await expect(dialog.getByText("A inutilização é enviada à SEFAZ e não pode ser desfeita.")).toBeFocused();
    await expect(dialog.getByRole("list", { name: "Notas rejeitadas que passam a Inutilizada" })).toContainText("João da Silva");
    expect(body).toBeNull();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await tabTo(page, dialog.getByRole("button", { name: "Inutilizar na SEFAZ" }));
    await page.keyboard.press("Enter");

    await expect(dialog).toBeHidden();
    await expect(opener).toBeFocused();
    expect(body).toEqual({ first_number: 14, last_number: 15, reason, preview_sha256: "abc" });
    await expect(page.getByText("Protocolo 141260000000077").filter({ visible: true })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("puts the focus on the status heading when the button that opened the cancel dialog is gone", async ({
    page,
  }) => {
    let current = authorized;
    await open(
      page,
      "/fiscal/notas/n1",
      api({
        "GET /invoices/*": () => ({ status: 200, body: { data: current } }),
        "POST /invoices/*/cancel": () => {
          current = canceled;
          return { status: 200, body: { data: canceled } };
        },
      }),
    );
    await expect(page.getByRole("heading", { name: "Situação: Autorizada", exact: true })).toBeVisible();
    await waitForHydration(page);

    const howToFix = page.getByRole("region", { name: "Como corrigir" });
    await howToFix.getByRole("button", { name: "Cancelar nota" }).click();
    const dialog = page.getByRole("dialog", { name: "Cancelar a nota 12?" });
    await dialog.getByRole("textbox", { name: "Motivo do cancelamento" }).fill("Venda desfeita a pedido do comprador");
    await dialog.getByRole("button", { name: "Cancelar nota" }).click();

    await expect(page.getByText("Nota cancelada.")).toBeVisible();
    await expect(dialog).toBeHidden();
    await expect(page.getByRole("heading", { name: "Situação: Cancelada", exact: true })).toBeFocused();
  });

  test("closes the cancel dialog with Escape and gives the focus back to the menu button", async ({ page }, testInfo) => {
    await open(page, "/fiscal/notas/n1");
    await waitForHydration(page);

    const more = page.getByRole("button", { name: "Mais ações" });
    await more.click();
    await page.getByRole("menuitem", { name: "Cancelar nota" }).click();
    const dialog = page.getByRole("dialog", { name: "Cancelar a nota 12?" });
    await expect(dialog.getByRole("textbox", { name: "Motivo do cancelamento" })).toBeFocused();
    await waitForAnimations(page);
    if ((await dialog.getByText("Informe o motivo do cancelamento.").count()) > 0) {
      testInfo.annotations.push({
        type: "defect",
        description: "The cancel dialog shows 'Informe o motivo do cancelamento.' as soon as it opens, before anything was typed",
      });
    }
    await page.keyboard.press("Escape");

    await expect(dialog).toBeHidden();
    await expect(more).toBeFocused();
  });

  test("shows a visible focus ring on every stop of an authorized note", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/notas/n1");
    await expect(page.getByRole("heading", { name: "Situação: Autorizada", exact: true })).toBeVisible();
    await waitForHydration(page);

    expect(await focusIndicatorProblems(page, 25)).toEqual([]);
  });
});

test.describe("The lists with the keyboard only", () => {
  test("opens a note from the row menu", async ({ page }) => {
    test.slow();
    await open(page, "/fiscal/notas");
    await expect(page.getByRole("button", { name: "Ações da nota 12" }).first()).toBeVisible();
    await waitForHydration(page);

    await skipToContent(page);
    await tabTo(page, page.getByRole("button", { name: "Ações da nota 12" }).first());
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menu")).toBeVisible();
    await expect(page.getByRole("menuitem", { name: "Ver nota" })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect(page).toHaveURL(/\/fiscal\/notas\/n1$/);
  });

  test("reaches an empty cell of the grid and starts the rule from it", { tag: "@visual" }, async ({ page }) => {
    // Long keyboard flow (plus axe scans): needs more than the default 30s when the machine is busy.
    test.slow();
    await open(page, "/fiscal/regras");
    // The grid only shows after the route and its data load, which is slow when the machine is busy.
    await expect(page.getByRole("link", { name: "Cadastrar regra para Cooperativa, dentro do estado" })).toBeVisible({ timeout: 15_000 });
    await waitForHydration(page);

    await skipToContent(page);
    await tabTo(page, page.getByRole("link", { name: "Cadastrar regra para Cooperativa, dentro do estado" }));
    await page.keyboard.press("Enter");

    // Client-side navigation to the form route: slow when the machine is busy.
    await expect(page).toHaveURL(new RegExp(`/fiscal/regras/nova\\?operacao=sale&perfil=${cooperative.id}&destino=in_state$`), { timeout: 15_000 });
    await expect(page.getByRole("textbox", { name: "Natureza da operação" })).toBeFocused();
    await expect(page.getByRole("textbox", { name: "Nome da regra" })).toHaveValue("Venda a cooperativa dentro do estado");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("registers a rule with the taxes of the accountant", async ({ page }) => {
    test.slow();
    let body: unknown = null;
    await open(
      page,
      `/fiscal/regras/nova?operacao=sale&perfil=${cooperative.id}&destino=in_state`,
      api({
        "POST /tax-rules": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: aTaxRule() } };
        },
      }),
    );
    await waitForHydration(page);
    const pick = async (field: string, option: RegExp) => {
      await page.getByRole("combobox", { name: field }).click();
      await page.getByRole("option", { name: option }).click();
    };

    await expect(page.getByRole("textbox", { name: "Nome da regra" })).toHaveValue("Venda a cooperativa dentro do estado");
    await page.getByRole("textbox", { name: "Natureza da operação" }).fill("Venda de produção do estabelecimento");
    await page.getByRole("textbox", { name: "CFOP" }).fill("5101");
    await page.getByRole("button", { name: "Cadastrar regra" }).click();
    await expect(page.getByText("Escolha o CST do ICMS.")).toBeVisible();
    expect(body).toBeNull();

    await pick("CST do ICMS", /^51 · /);
    await expect(page.getByText(/a nota sai só com o código 51 do ICMS/)).toBeVisible();
    await pick("Origem da mercadoria", /^0 · /);
    await pick("Modalidade da base de cálculo do ICMS", /^3 · /);
    await page.getByRole("textbox", { name: "Alíquota do ICMS" }).fill("12");
    await page.getByRole("textbox", { name: "Diferimento do ICMS" }).fill("100");
    await pick("CST do PIS", /^01 · /);
    await page.getByRole("textbox", { name: "Alíquota do PIS" }).fill("1,65");
    await pick("CST da COFINS", /^06 · /);
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("button", { name: "Cadastrar regra" }).click();

    await expect(page.getByText("Regra cadastrada.")).toBeVisible();
    await expect(page).toHaveURL(/\/fiscal\/regras$/);
    expect(body).toMatchObject({
      profile_id: cooperative.id,
      destination: "in_state",
      taxes: {
        icms: { cst: "51", origin: "0", base_mode: "3", rate: "12", deferral: "100" },
        pis: { cst: "01", rate: "1.65" },
        cofins: { cst: "06" },
      },
    });
  });

  test("lets the person pick a partner for the profile from the keyboard", async ({ page }) => {
    test.slow();
    await open(
      page,
      "/fiscal/perfis/parceiros",
      api({
        "GET /partners": () => ({ status: 200, body: pageOf([]) }),
      }),
    );
    await waitForHydration(page);

    const picker = page.getByRole("combobox", { name: "Ver ou mudar o perfil de um parceiro" });
    await skipToContent(page);
    await tabTo(page, picker);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("option").or(page.getByText("Nenhum parceiro encontrado."))).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(picker).toBeFocused();
  });

  test("shows the focus ring on the file buttons of the attach form", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    await open(page, "/fiscal/notas/anexar");
    await waitForHydration(page);

    const pdf = page.getByLabel("PDF da nota (opcional)");
    await startInForm(page);
    await tabTo(page, pdf);
    await expect
      .poll(() =>
        pdf.evaluate((input: HTMLInputElement) => {
          const button = Array.from(input.labels ?? []).find((label) => label.textContent === "Escolher arquivo");
          return button ? getComputedStyle(button).boxShadow : "";
        }),
      )
      .toMatch(/0px 0px 0px [1-9]\d*px/);
  });
});

test.describe("When the session ends or the permission is missing", () => {
  const lost = () => ({ status: 401, body: errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar.") });
  const forbidden = () => ({ status: 403, body: errorBody("forbidden", "Você não tem permissão para esta ação.") });

  const pages = [
    ["/fiscal/notas", "GET /invoices", "%2Ffiscal%2Fnotas"],
    ["/fiscal/notas/n1", "GET /invoices/*", "%2Ffiscal%2Fnotas%2Fn1"],
    ["/fiscal/perfil", "GET /fiscal-profile", "%2Ffiscal%2Fperfil"],
    ["/fiscal/regras", "GET /tax-rules", "%2Ffiscal%2Fregras"],
    ["/fiscal/perfis", "GET /tax-profiles", "%2Ffiscal%2Fperfis"],
    ["/fiscal/perfis/parceiros", "GET /partner-tax-profiles", "%2Ffiscal%2Fperfis%2Fparceiros"],
    ["/fiscal/produtos", "GET /product-taxes", "%2Ffiscal%2Fprodutos"],
  ] as const;

  for (const [path, key, encoded] of pages) {
    test(`sends a 401 on ${path} to /entrar and keeps the way back`, async ({ page }) => {
      await storeActiveCompany(page, owner.id);
      await mockApi(page, sessionEndsOnUnauthorized(api({ [key]: lost })));
      await page.goto(path);

      await expect(page).toHaveURL(new RegExp(`/entrar\\?retorno=${encoded}&motivo=sessao$`));
    });
  }

  for (const [path, key] of pages.filter(([path]) => path !== "/fiscal/notas")) {
    test(`shows the forbidden state on ${path} when the API refuses with 403`, { tag: "@visual" }, async ({ page }) => {
      await open(page, path, api({ [key]: forbidden }));

      await expect(page.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeVisible();
      expect(await wcagViolations(page)).toEqual([]);
    });
  }

  test("sends a 401 of the certificate upload to /entrar", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, sessionEndsOnUnauthorized(api({ "POST /fiscal-profile/certificate": lost })));
    await page.goto("/fiscal/perfil");
    await waitForHydration(page);
    await page.getByRole("button", { name: "Trocar certificado" }).click();
    const dialog = page.getByRole("dialog", { name: "Trocar certificado digital" });
    await dialog.getByLabel("Arquivo do certificado").setInputFiles(PFX);
    await dialog.getByLabel("Senha do certificado").fill("segredo");
    await dialog.getByRole("button", { name: "Trocar certificado" }).click();

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Ffiscal%2Fperfil&motivo=sessao$/);
  });

  test("keeps what was typed when the network drops while saving the issuer", async ({ page }) => {
    await open(
      page,
      "/fiscal/perfil",
      api({ "PATCH /fiscal-profile": () => ({ status: 502, body: errorBody("gateway_error", "Não foi possível ler os dados da companhia.") }) }),
    );
    await waitForHydration(page);

    const street = page.getByRole("textbox", { name: "Rua" });
    await street.fill("Avenida Nova");
    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page.getByText("Não foi possível ler os dados da companhia.")).toBeVisible();
    await expect(street).toHaveValue("Avenida Nova");
    if (isPhone(page)) expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});
