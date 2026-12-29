import { expect, test, type Page } from "@playwright/test";

import { aFiscalProfile } from "@/features/fiscal/test/factories";
import { anInvoice, errorBody, pageOf } from "@/test/factories";

import { continueTo } from "./fiscal-steps";
import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const PFX = { name: "certificado-boasafra.pfx", mimeType: "application/x-pkcs12", buffer: Buffer.from("pfx") };

function profileApi(profile: ReturnType<typeof aFiscalProfile> | null, extra: Handlers = {}): Handlers {
  let current = profile;
  return {
    ...signedIn(),
    "GET /fiscal-profile": () =>
      current
        ? { status: 200, body: { data: current } }
        : { status: 404, body: errorBody("not_found", "Registro não encontrado.") },
    "GET /invoices": () => ({ status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0 } } }),
    "POST /fiscal-profile/environment": () => {
      current = aFiscalProfile({ environment: "production" });
      return { status: 200, body: { data: current } };
    },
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

  test("moves the notes to production after the typed confirmation", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/perfil", profileApi(aFiscalProfile({ next_production_number: 1235 })));

    await expect(page.getByRole("heading", { name: "Situação: Pronto para emitir notas de teste" })).toBeVisible();
    await waitForHydration(page);
    await page.getByRole("button", { name: "Passar para produção" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Passar a emitir notas com valor fiscal?" });
    await expect(dialog.getByRole("button", { name: "Passar para produção" })).toBeDisabled();
    await expect(dialog.getByText("A próxima nota em produção será a nº 1.235.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await dialog.getByRole("textbox", { name: "Para confirmar, digite PRODUÇÃO" }).fill("producao");
    await dialog.getByRole("button", { name: "Passar para produção" }).click();

    await expect(page.getByText("Ambiente alterado para produção.")).toBeVisible();
    await expect(page.getByRole("heading", { name: "Situação: Emissão em produção ainda não liberada" })).toBeVisible();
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

  test("refuses the switch to production while the production number is empty", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/perfil", profileApi(aFiscalProfile({ next_production_number: null })));

    await waitForHydration(page);
    await page.getByRole("button", { name: "Passar para produção" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Passar a emitir notas com valor fiscal?" });
    await expect(
      dialog.getByText(
        "Falta preencher o número da última nota emitida em produção. Preencha no Perfil fiscal antes de passar para produção.",
      ),
    ).toBeVisible();
    await expect(dialog.getByRole("textbox")).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);

    await dialog.getByRole("button", { name: "Fechar" }).click();
    await expect(
      page.getByRole("group", { name: "Produção" }).getByRole("textbox", { name: LAST_NUMBER }),
    ).toBeFocused();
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
        return { status: 201, body: { data: attached } };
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
