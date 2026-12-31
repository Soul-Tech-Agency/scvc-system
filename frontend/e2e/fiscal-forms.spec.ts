import { expect, test, type Page } from "@playwright/test";

import { aFiscalProfile } from "@/features/fiscal/test/factories";
import { anInvoice, errorBody, pageOf } from "@/test/factories";

import { continueTo } from "./fiscal-steps";
import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import {
  dialogOverflow,
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const PFX = { name: "certificado-boasafra.pfx", mimeType: "application/x-pkcs12", buffer: Buffer.from("pfx") };

function profileApi(profile: ReturnType<typeof aFiscalProfile> | null, extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /fiscal-profile": () =>
      profile
        ? { status: 200, body: { data: profile } }
        : { status: 404, body: errorBody("not_found", "Registro não encontrado.") },
    "GET /invoices": () => ({ status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0 } } }),
    ...extra,
  };
}

async function open(page: Page, path: string, handlers: Handlers) {
  await storeActiveCompany(page, owner.id);
  const calls = await mockApi(page, handlers);
  await page.goto(path);
  return calls;
}

async function expectAccessible(page: Page) {
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Perfil fiscal", () => {
  test("shows a company not set up yet, accessible at every width", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/perfil", profileApi(null));

    await expect(page).toHaveTitle("Perfil fiscal · SCVC Sistemas");
    await expect(page.getByRole("heading", { name: "Situação: Perfil fiscal ainda não preenchido" })).toBeVisible();
    await expect(page.getByText("Salve os dados do emitente primeiro.").first()).toBeVisible();
    await expectAccessible(page);

    await waitForHydration(page);
    await page.getByRole("textbox", { name: "Razão social" }).fill(" ");
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Informe a razão social.")).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Razão social" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("sends a certificate as multipart from the dialog", { tag: "@visual" }, async ({ page }) => {
    let body = "";
    let contentType = "";
    let profile = aFiscalProfile({ certificate: null });
    await open(page, "/fiscal/perfil", {
      ...profileApi(null),
      "GET /fiscal-profile": () => ({ status: 200, body: { data: profile } }),
      "POST /fiscal-profile/certificate": (request) => {
        body = request.postData() ?? "";
        contentType = request.headers()["content-type"] ?? "";
        profile = aFiscalProfile();
        return { status: 200, body: { data: profile } };
      },
    });

    await expect(page.getByRole("heading", { name: "Situação: Falta o certificado digital" })).toBeVisible();
    await waitForHydration(page);
    await page.getByRole("button", { name: "Enviar certificado" }).first().click();
    const dialog = page.getByRole("dialog", { name: "Enviar certificado digital" });
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await dialog.getByLabel("Arquivo do certificado").setInputFiles(PFX);
    await expect(dialog.getByText("certificado-boasafra.pfx", { exact: true })).toBeVisible();
    await dialog.getByLabel("Senha do certificado").fill("segredo");
    await dialog.getByRole("button", { name: "Enviar certificado" }).click();

    await expect(page.getByText("Certificado enviado.", { exact: true })).toBeVisible();
    await expect(page.getByText("BOA SAFRA LTDA:11222333000181")).toBeVisible();
    expect(contentType).toContain("multipart/form-data");
    expect(body).toContain('name="file"; filename="certificado-boasafra.pfx"');
    expect(body).toContain('name="password"');
  });

  test("opens the certificate dialog from the banner's link", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/perfil?certificado=enviar", profileApi(aFiscalProfile()));

    await expect(page.getByRole("dialog", { name: "Trocar certificado digital" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("keeps Passar para produção closed with its reason", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/perfil", profileApi(aFiscalProfile({ next_production_number: 1235 })));

    await expect(page.getByRole("heading", { name: "Situação: Pronto para emitir notas de teste" })).toBeVisible();
    const button = page.getByRole("button", { name: "Passar para produção" });
    await expect(button).toBeDisabled();
    await expect(button).toHaveAccessibleDescription("A emissão em produção ainda não está liberada neste sistema.");
    await expectAccessible(page);
  });
});

test.describe("Perfil fiscal numbering", () => {
  const LAST_NUMBER = "Número da última nota emitida nesta série";

  test("types the series and the last numbers and sends them, accessible at every width", { tag: "@visual" }, async ({ page }) => {
    let sent: unknown = null;
    const calls = await open(page, "/fiscal/perfil", {
      ...profileApi(aFiscalProfile({ series: null, next_number: null, next_production_number: null })),
      "PATCH /fiscal-profile": (request) => {
        sent = request.postDataJSON();
        return { status: 200, body: { data: aFiscalProfile({ series: 2, next_number: 13, next_production_number: 4501 }) } };
      },
    });

    const series = page.getByRole("textbox", { name: "Série", exact: true });
    await expect(series).toHaveValue("");
    const homologation = page.getByRole("group", { name: "Homologação" }).getByRole("textbox", { name: LAST_NUMBER });
    const production = page.getByRole("group", { name: "Produção" }).getByRole("textbox", { name: LAST_NUMBER });
    await expect(homologation).toHaveValue("");
    await expect(production).toHaveValue("");
    await expect(page.getByText("nenhuma nota emitida ainda nesta série")).toHaveCount(2);
    await expectAccessible(page);

    await waitForHydration(page);
    await series.fill("890");
    await series.blur();
    await expect(page.getByText("Informe uma série de 0 a 889.")).toBeVisible();
    await series.fill("2");
    await homologation.fill("12");
    await expect(page.getByText("A próxima nota será a nº 13.")).toBeVisible();
    await production.fill("4500");
    await expect(page.getByText("A próxima nota será a nº 4.501.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page.getByText("Alterações salvas.")).toBeVisible();
    expect(sent).toEqual({ series: 2, last_homologation_number: 12, last_production_number: 4500 });
    expect(calls.some((call) => call.startsWith("GET /invoices"))).toBe(false);
  });

  test("shows a locked counter as plain text", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/perfil", profileApi(aFiscalProfile({ next_number_locked: true })));

    await expect(page.getByRole("group", { name: "Homologação" })).toContainText("Próximo número: 13");
    await expect(page.getByRole("group", { name: "Homologação" }).getByRole("textbox")).toHaveCount(0);
    await expectAccessible(page);
  });
});

test.describe("Anexar nota recebida", () => {
  test("attaches a note from its XML in two steps and opens it", { tag: "@visual" }, async ({ page }) => {
    const attached = anInvoice({ id: "n9", direction: "received", number: "4821", issue: null, operation: null, operation_id: null });
    let body = "";
    await open(page, "/fiscal/notas/anexar", {
      ...signedIn(),
      "POST /invoices": (request) => {
        body = request.postData() ?? "";
        return { status: 201, body: { data: attached, ignored: [], restored: false } };
      },
      "GET /invoices/*": () => ({ status: 200, body: { data: attached } }),
      "GET /invoices": () => ({ status: 200, body: pageOf([]) }),
    });

    await expect(page).toHaveTitle("Anexar nota recebida · SCVC Sistemas");
    await expect(page.getByRole("heading", { level: 2, name: "Arquivos" })).toBeVisible();
    await expect(page.getByText("Etapa 1 de 4", { exact: true })).toBeVisible();
    await expectAccessible(page);

    await waitForHydration(page);
    await page.getByLabel("XML da nota (opcional)").setInputFiles({
      name: "nf-4821.xml",
      mimeType: "application/xml",
      buffer: Buffer.from("<nfeProc/>"),
    });
    await expect(
      page.getByText("Vamos ler os dados da nota no XML. Se houver diferença com o que está no sistema, avisamos."),
    ).toBeVisible();
    await expect(page.getByText("Etapa 1 de 2", { exact: true })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await continueTo(page, "A que se refere (opcional)");
    await expect(page.getByText("Estes dados são opcionais. Continue se não tiver agora.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("button", { name: "Anexar nota" }).click();

    await expect(page).toHaveURL(/\/fiscal\/notas\/n9$/);
    await expect(page.getByText("Nota anexada.")).toBeVisible();
    expect(body).toContain('name="xml"; filename="nf-4821.xml"');
    expect(body).not.toContain('name="number"');
  });

  test("a removed note comes back, and a window says what was done with it", { tag: "@visual" }, async ({ page }) => {
    const back = anInvoice({ id: "n9", direction: "received", number: "4821", issue: null, operation: null, operation_id: null });
    await open(page, "/fiscal/notas/anexar", {
      ...signedIn(),
      "POST /invoices": () => ({ status: 200, body: { data: back, restored: true, ignored: ["xml"] } }),
      "GET /invoices/*": () => ({ status: 200, body: { data: back } }),
      "GET /invoices": () => ({ status: 200, body: pageOf([]) }),
    });

    await waitForHydration(page);
    await page.getByLabel("XML da nota (opcional)").setInputFiles({
      name: "nf-4821.xml",
      mimeType: "application/xml",
      buffer: Buffer.from("<nfeProc/>"),
    });
    await continueTo(page, "A que se refere (opcional)");
    await page.getByRole("button", { name: "Anexar nota" }).click();

    const restored = page.getByRole("dialog", { name: "Nota restaurada" });
    await expect(
      restored.getByText("A nota 4821 estava removida e voltou para a lista com os arquivos que já tinha."),
    ).toBeVisible();
    await expect(restored.getByRole("button", { name: "Ver a nota" })).toBeFocused();
    expect(await dialogOverflow(restored)).toBeLessThanOrEqual(0);
    await expectAccessible(page);
    await restored.getByRole("button", { name: "Ver a nota" }).click();
    await expect(page).toHaveURL(/\/fiscal\/notas\/n9$/);
  });

  test("shows the validation of each step of a typed note accessibly", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/notas/anexar", { ...signedIn() });

    await waitForHydration(page);
    await page.getByRole("button", { name: "Continuar" }).click();
    await expect(page.getByText("Envie o XML, o PDF ou os dois.", { exact: true })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByLabel("PDF da nota (opcional)").setInputFiles({
      name: "nf-4821.pdf",
      mimeType: "application/pdf",
      buffer: Buffer.from("%PDF"),
    });
    await continueTo(page, "A nota");
    await page.getByRole("button", { name: "Continuar" }).click();
    await expect(page.getByText("Informe a chave de acesso.")).toBeVisible();
    await expect(page.getByText("Informe o número da nota.")).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Chave de acesso" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });
});
