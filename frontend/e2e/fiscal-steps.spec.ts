import { expect, test, type Page } from "@playwright/test";

import { aFiscalProfile, aPurchase, aTaxRule, ruralProducer, taxpayer } from "@/features/fiscal/test/factories";
import { draftKey } from "@/lib/drafts";
import { anInvoice, aUser, pageOf } from "@/test/factories";

import { VALID_ACCESS_KEY, continueTo, seedDraft } from "./fiscal-steps";
import { wcagViolations } from "./support/axe";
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

const NOTE_DRAFT_KEY = draftKey(aUser().id, owner.id, "nota-recebida");
const ISSUER_CNPJ = "11444777000161";
const RECIPIENT_CPF = "52998224725";

const withPdf = anInvoice({
  id: "r1",
  direction: "received",
  number: "4821",
  series: null,
  issuer_name: "Agro Insumos Ltda",
  issuer_document: "11222333000181",
  recipient_name: null,
  recipient_document: null,
  operation: null,
  operation_id: null,
  issue: null,
  files: [{ kind: "received_pdf", content_type: "application/pdf", size: 310_000 }],
});
const withXml = { ...withPdf, files: [{ kind: "received_xml", content_type: "application/xml", size: 12_000 }] };

function api(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /fiscal-profile": () => ({ status: 200, body: { data: aFiscalProfile() } }),
    "GET /invoices": () => ({ status: 200, body: pageOf([]) }),
    "GET /tax-profiles": () => ({ status: 200, body: pageOf([taxpayer, ruralProducer]) }),
    "GET /tax-rules": () => ({ status: 200, body: pageOf([aTaxRule()]) }),
    ...extra,
  };
}

async function open(page: Page, path: string, extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  const calls = await mockApi(page, api(extra));
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

const isPhone = (page: Page) => (page.viewportSize()?.width ?? 1280) < 768;

test.describe("Anexar nota recebida, step by step", () => {
  test("walks the four steps of a typed note with the keyboard only and sends it", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    let body = "";
    await open(page, "/fiscal/notas/anexar", {
      "POST /invoices": (request) => {
        body = request.postData() ?? "";
        const data = anInvoice({ id: "n9", direction: "received", issue: null });
        return { status: 201, body: { data, ignored: [], restored: false } };
      },
      "GET /invoices/*": () => ({ status: 200, body: { data: withPdf } }),
    });

    await page.getByLabel("PDF da nota (opcional)").setInputFiles({
      name: "nf-4821.pdf",
      mimeType: "application/pdf",
      buffer: Buffer.from("%PDF"),
    });
    await tabTo(page, page.getByRole("button", { name: "Continuar" }));
    await page.keyboard.press("Enter");
    await expect(page.getByRole("heading", { level: 2, name: "A nota" })).toBeVisible();
    await expect(page.getByRole("status").filter({ hasText: "Etapa 2 de 4: A nota" })).toBeAttached();

    await tabTo(page, page.getByRole("textbox", { name: "Chave de acesso" }));
    await page.keyboard.type(VALID_ACCESS_KEY);
    await page.keyboard.press("Tab");
    await page.keyboard.type("4821");
    await page.keyboard.press("Enter");

    await expect(page.getByRole("heading", { level: 2, name: "Emitente e valor" })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Nome de quem emitiu" })).toBeFocused();
    await page.keyboard.type("Agro Insumos Ltda");
    await page.keyboard.press("Tab");
    await page.keyboard.type(ISSUER_CNPJ);
    await page.keyboard.press("Tab");
    await page.keyboard.press("Tab");
    await page.keyboard.type("14102026");
    await page.keyboard.press("Tab");
    await page.keyboard.press("Tab");
    await page.keyboard.type("2196000");
    await page.keyboard.press("Enter");

    await expect(page.getByRole("heading", { level: 2, name: "A que se refere (opcional)" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await tabTo(page, page.getByRole("button", { name: "Anexar nota" }));
    await page.keyboard.press("Enter");

    await expect(page.getByText("Nota anexada.")).toBeVisible();
    expect(body).toContain('name="pdf"; filename="nf-4821.pdf"');
    expect(body).toContain('name="number"');
    expect(body).toContain("4821");
    expect(body).toContain(ISSUER_CNPJ);
  });

  test("shows the progress as a list of steps from 768 px and as text with a bar on a phone", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/notas/anexar");

    await expect(page.getByText("Etapa 1 de 4", { exact: true })).toBeVisible();
    const steps = page.getByRole("navigation", { name: "Etapas" });
    if (isPhone(page)) {
      await expect(steps).toBeHidden();
      const next = await page.getByRole("button", { name: "Continuar" }).boundingBox();
      expect(next?.width ?? 0).toBeGreaterThan(300);
      expect(next?.height ?? 0).toBeGreaterThanOrEqual(43.5);
    } else {
      await expect(steps.getByRole("listitem")).toHaveCount(4);
      await expect(steps.locator("[aria-current='step']")).toContainText("Arquivos");
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("keeps the typed note in the draft of the tab, never the files nor the documents", async ({ page }) => {
    await open(page, "/fiscal/notas/anexar");

    await page.getByLabel("PDF da nota (opcional)").setInputFiles({
      name: "nf-4821.pdf",
      mimeType: "application/pdf",
      buffer: Buffer.from("%PDF"),
    });
    await continueTo(page, "A nota");
    await page.getByRole("textbox", { name: "Número" }).fill("4821");
    await page.getByRole("textbox", { name: "Série (opcional)" }).fill("7");
    await page.getByRole("textbox", { name: "Chave de acesso" }).fill(VALID_ACCESS_KEY);
    await continueTo(page, "Emitente e valor");
    await page.getByRole("textbox", { name: "Nome de quem emitiu" }).fill("Agro Insumos Ltda");
    await page.getByRole("textbox", { name: "CPF ou CNPJ de quem emitiu" }).fill(ISSUER_CNPJ);
    await page.getByRole("textbox", { name: "CPF ou CNPJ do destinatário (opcional)" }).fill(RECIPIENT_CPF);

    await expect
      .poll(() => page.evaluate((key) => window.sessionStorage.getItem(key), NOTE_DRAFT_KEY))
      .toContain("Agro Insumos Ltda");
    const stored = (await page.evaluate((key) => window.sessionStorage.getItem(key), NOTE_DRAFT_KEY)) ?? "";
    expect(stored).toContain("4821");
    for (const secret of [ISSUER_CNPJ, RECIPIENT_CPF, "11.444.777/0001-61", "529.982.247-25", "nf-4821.pdf", "%PDF"]) {
      expect(stored).not.toContain(secret);
    }
    expect(await page.evaluate((key) => window.localStorage.getItem(key), NOTE_DRAFT_KEY)).toBeNull();
  });

  test("keeps the access key out of the draft, since its middle digits are the issuer's CNPJ", async ({ page }) => {
    await open(page, "/fiscal/notas/anexar");

    await page.getByLabel("PDF da nota (opcional)").setInputFiles({
      name: "nf-4821.pdf",
      mimeType: "application/pdf",
      buffer: Buffer.from("%PDF"),
    });
    await continueTo(page, "A nota");
    await page.getByRole("textbox", { name: "Chave de acesso" }).fill(VALID_ACCESS_KEY);
    await page.getByRole("textbox", { name: "Número" }).fill("4821");

    await expect
      .poll(() => page.evaluate((key) => window.sessionStorage.getItem(key), NOTE_DRAFT_KEY))
      .toContain("4821");
    const stored = (await page.evaluate((key) => window.sessionStorage.getItem(key), NOTE_DRAFT_KEY)) ?? "";
    expect(stored).not.toContain(VALID_ACCESS_KEY);
    expect(stored).not.toContain("11222333000181");
  });

  test("restores the draft on its step, names what was not kept, and is accessible", { tag: "@visual" }, async ({ page }) => {
    await seedDraft(page, NOTE_DRAFT_KEY, {
      step: "emitente",
      furthest: "emitente",
      values: { kind: "nfe", number: "4821", issuer_name: "Agro Insumos Ltda" },
      omitted: ["xml", "pdf", "issuer_document", "recipient_document"],
    });
    await open(page, "/fiscal/notas/anexar");

    await expect(page.getByRole("heading", { level: 2, name: "Emitente e valor" })).toBeVisible();
    await expect(page.getByText("Recuperamos o que você digitou.", { exact: true })).toBeVisible();
    await expect(
      page.getByText(
        "Por segurança, não guardamos: CPF ou CNPJ de quem emitiu, CPF ou CNPJ do destinatário. Preencha de novo.",
      ),
    ).toBeVisible();
    await expect(page.getByText("Por segurança, não guardamos os arquivos. Escolha de novo.")).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Nome de quem emitiu" })).toHaveValue("Agro Insumos Ltda");
    await expect(page.getByRole("textbox", { name: "CPF ou CNPJ de quem emitiu" })).toHaveValue("");
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.getByRole("button", { name: "Voltar" }).click();
    await expect(page.getByRole("heading", { level: 2, name: "A nota" })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Número" })).toHaveValue("4821");
  });

  test("lets the link of an operation win over an old draft and opens on the files", async ({ page }) => {
    await seedDraft(page, NOTE_DRAFT_KEY, {
      step: "emitente",
      furthest: "emitente",
      values: { number: "999", issuer_name: "Outro emitente" },
    });
    await open(page, "/fiscal/notas/anexar?operacao=purchase&operacao_id=pu1", {
      "GET /purchases/*": () => ({ status: 404, body: { error: { code: "not_found", message: "Registro não encontrado.", field: null } } }),
    });

    await expect(page.getByRole("heading", { level: 2, name: "Arquivos" })).toBeVisible();
    await expect(page.getByText("Recuperamos o que você digitou.", { exact: true })).toHaveCount(0);
  });

  test("warns that the purchase already has notes, accessible at every width", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/notas/anexar?operacao=purchase&operacao_id=pu1", {
      "GET /purchases/*": () => ({ status: 200, body: { data: aPurchase() } }),
      "GET /invoices": () => ({ status: 200, body: pageOf([withPdf, { ...withPdf, id: "r2", number: "4820" }]) }),
    });
    await page.getByLabel("XML da nota (opcional)").setInputFiles({
      name: "nf-4822.xml",
      mimeType: "application/xml",
      buffer: Buffer.from("<nfeProc/>"),
    });
    await continueTo(page, "A que se refere (opcional)");

    await expect(
      page.getByText("Esta compra já tem as notas 4821 e 4820. Se esta é de outra carga, pode ligar também."),
    ).toBeVisible();
    await expect(page.getByRole("button", { name: "Anexar nota" })).toBeEnabled();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});

test.describe("Editar nota recebida, on one page with sections", () => {
  test("shows the files and the sections of a note with only a PDF, accessible at every width", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/notas/r1/editar", { "GET /invoices/*": () => ({ status: 200, body: { data: withPdf } }) });

    await expect(page.getByRole("heading", { level: 1, name: "Editar a nota 4821" })).toBeVisible();
    await expect(page.getByRole("heading", { level: 2 })).toHaveText([
      "Arquivos",
      "A nota",
      "Emitente e valor",
      "A que se refere (opcional)",
    ]);
    await expect(page.getByRole("navigation", { name: "Etapas" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Continuar" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Salvar" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("shows only the files and the link for a note read from its XML", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/notas/r1/editar", { "GET /invoices/*": () => ({ status: 200, body: { data: withXml } }) });

    await expect(page.getByRole("heading", { level: 2 })).toHaveText(["Arquivos", "A que se refere (opcional)"]);
    await expect(page.getByRole("textbox", { name: "Número" })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("opens with the purchase it came from already chosen, links it and goes back there", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    const purchase = aPurchase();
    await open(page, `/fiscal/notas/r1/editar?operacao=purchase&operacao_id=${purchase.id}&retorno=%2Ffiscal%2Fnotas`, {
      "GET /invoices/*": () => ({ status: 200, body: { data: withXml } }),
      "GET /purchases/*": () => ({ status: 200, body: { data: purchase } }),
      "PATCH /invoices/*": (request) => {
        body = request.postDataJSON();
        return { status: 200, body: { data: withXml } };
      },
    });

    await expect(page.getByText("Compra de Soja · Ana · 12/10/2026")).toBeVisible();
    await expect(page.getByText("Salve para ligar esta nota à compra.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page).toHaveURL(/\/fiscal\/notas(\?|$)/);
    expect(body).toEqual({ operation: "purchase", operation_id: purchase.id, expected_operation_id: null });
  });

  test("saves with Enter and sends only what changed", async ({ page }) => {
    let body: unknown = null;
    await open(page, "/fiscal/notas/r1/editar", {
      "GET /invoices/*": () => ({ status: 200, body: { data: withPdf } }),
      "PATCH /invoices/*": (request) => {
        body = request.postDataJSON();
        return { status: 200, body: { data: withPdf } };
      },
    });

    const number = page.getByRole("textbox", { name: "Número" });
    await number.fill("4822");
    await number.press("Enter");

    await expect(page.getByText("Alterações salvas.")).toBeVisible();
    await expect(page).toHaveURL(/\/fiscal\/notas\/r1$/);
    expect(body).toEqual({ number: "4822" });
  });
});

test.describe("Editar regra fiscal, on one page with sections", () => {
  test("shows the three sections of the registration without steps, accessible at every width", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/regras/r1", {
      "GET /tax-rules/*": () => ({ status: 200, body: { data: aTaxRule() } }),
    });

    await expect(page.getByRole("heading", { level: 2 })).toHaveText(["A que se aplica", "O que sai na nota", "Tributos"]);
    await expect(page.getByText("Mudar esta regra vale para as próximas notas. As notas já emitidas não mudam.")).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Etapas" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Continuar" })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("saves with Enter in the CFOP and asks before discarding a change", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await open(page, "/fiscal/regras/r1", {
      "GET /tax-rules/*": () => ({ status: 200, body: { data: aTaxRule() } }),
      "PATCH /tax-rules/*": (request) => {
        body = request.postDataJSON();
        return { status: 200, body: { data: aTaxRule() } };
      },
    });

    const nature = page.getByRole("textbox", { name: "Natureza da operação" });
    await nature.fill("Venda de produção");
    await page.getByRole("button", { name: "Cancelar" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Descartar as alterações?" });
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Continuar editando" }).click();
    await expect(dialog).toBeHidden();

    const cfop = page.getByRole("textbox", { name: "CFOP" });
    await cfop.fill("5102");
    await cfop.press("Enter");

    await expect(page.getByText("Alterações salvas.")).toBeVisible();
    await expect(page).toHaveURL(/\/fiscal\/regras$/);
    expect(body).toMatchObject({ cfop: "5102", nature: "Venda de produção" });
  });
});
