import { expect, test, type Page } from "@playwright/test";

import { BUYER_ID, TICKET_ID } from "@/features/finance/test/factories";
import { NOTE_ID, aLoadOf, aNoteItem, aPurchaseDraft } from "@/features/finance/test/purchase-draft";

import {
  LONG,
  PURCHASE_ID,
  SHORT,
  UNBROKEN,
  anInvoice,
  errorBody,
  expectAccessible,
  open,
  pageOf,
} from "./finance-commerce-world";
import { waitForContent } from "./support/loading";

const PATH = `/comercial/compras/nova?nota=${NOTE_ID}`;
const FILLED = "Preenchido pela nota 4821. Confira antes de registrar: nada foi salvo ainda.";
const HAS_PURCHASE = "Esta nota já tem uma compra. Para usar a nota de novo, estorne a compra.";
const note = anInvoice({ id: NOTE_ID, number: "4821", direction: "received", issue: null, issuer_name: "Ana", operation: "purchase" });

const box = (page: Page, name: string) => page.getByRole("textbox", { name, exact: true });

test.beforeEach(() => {
  test.skip(test.info().project.name !== "desktop", "each test sets its own width and theme");
});

for (const width of [360, 1024]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test.describe(`A purchase from its note at ${width} px in ${colorScheme}`, () => {
      test.beforeEach(async ({ page }) => {
        await page.setViewportSize({ width, height: 800 });
        await page.emulateMedia({ colorScheme });
      });

      test("opens filled, registers one purchase that names the note, and shows the note arriving on it", async ({ page }) => {
        test.slow();
        let body: unknown = null;
        let linked = false;
        const { world } = await open(page, PATH, SHORT, ({ pendingPurchase }) => {
          const saved = { ...pendingPurchase, fiscal_note: { invoice_id: NOTE_ID, number: "4821" } };
          return {
            "GET /invoices/*/purchase-draft": () => ({ status: 200, body: { data: aPurchaseDraft() } }),
            "GET /invoices": () => ({ status: 200, body: pageOf(linked ? [note] : []) }),
            "GET /purchases/*": () => ({ status: 200, body: { data: saved } }),
            "POST /purchases": (request) => {
              body = request.postDataJSON();
              return { status: 201, body: { negative_balances: [], data: saved } };
            },
          };
        });
        await expect(page.getByText(FILLED)).toBeVisible();
        await expect(page.getByRole("combobox", { name: "Safra" })).toContainText("Soja 2025/26");
        await expect(box(page, "Quantidade")).toHaveValue("500,00");
        await expect(box(page, "Data da compra")).toHaveValue("10/03/2026");
        await expect(box(page, "Hora da compra")).toHaveValue("09:30");
        await expect(box(page, "Preço por saca")).toHaveValue("123,00");
        await expect(page.getByText("Sim, a nota já está aqui · Nota 4821")).toBeVisible();
        await expect(page.getByRole("button", { name: "Registrar e adicionar outra" })).toHaveCount(0);
        await expectAccessible(page);

        await page.getByRole("button", { name: "Registrar compra", exact: true }).click();
        await expect(page).toHaveURL(new RegExp(`/comercial/compras/${world.pendingPurchase.id}$`));
        expect(body).toMatchObject({ fiscal_invoice_id: NOTE_ID, producer_note: "with_note", price_per_sack: 12_300 });
        await expect(page.getByText("Ligando a nota 4821…")).toBeVisible();
        await expect(page.getByText("Nenhuma nota anexada a esta compra.")).toHaveCount(0);
        await expectAccessible(page);

        linked = true;
        await expect(page.getByText("Ligando a nota 4821…")).toHaveCount(0, { timeout: 15_000 });
        await expect(
          page.getByRole("region", { name: "Notas fiscais" }).getByRole("link", { name: /4821$/ }),
        ).toHaveAttribute("href", `/fiscal/notas/${NOTE_ID}`);
      });

      test("fits both names and both weights of a note tied to another producer's ticket", async ({ page }) => {
        await open(page, PATH, LONG, {
          "GET /invoices/*/purchase-draft": () => ({
            status: 200,
            body: { data: aPurchaseDraft({ issuer_name: LONG.partner, ticket_id: TICKET_ID }) },
          }),
          "GET /tickets/*": () => ({ status: 200, body: { data: aLoadOf(BUYER_ID, UNBROKEN) } }),
        });
        await expect(
          page.getByText("Preenchido pela nota 4821 e pelo ticket 48213. Confira antes de registrar: nada foi salvo ainda."),
        ).toBeVisible();
        await expect(page.getByText(`Na nota: ${LONG.partner}. No ticket: ${UNBROKEN}.`)).toBeVisible();
        await expect(box(page, "Quantidade")).toHaveValue("495,00");
        await expect(
          page.getByText(/^Peso na nota: 30\.000\skg\. Peso final do ticket 48213: 29\.700\skg, 300\skg a menos\.$/),
        ).toBeVisible();
        await expectAccessible(page);
      });

      test("fits a long issuer who isn't registered and a long item, and leads to the purchase of a note in use", async ({ page }) => {
        let used = false;
        const draft = aPurchaseDraft({
          note: { signature: "absent" },
          issuer_name: LONG.partner,
          producer: null,
          product: null,
          items: [aNoteItem({ description: UNBROKEN })],
        });
        await open(page, PATH, LONG, {
          "GET /invoices/*/purchase-draft": () =>
            used
              ? { status: 422, body: { error: { ...errorBody("invoice_has_purchase", HAS_PURCHASE).error, purchase_id: PURCHASE_ID } } }
              : { status: 200, body: { data: draft } },
        });
        await expect(page.getByText(`O emitente da nota não está cadastrado: ${LONG.partner}.`)).toBeVisible();
        await expect(page.getByText(`Na nota: ${UNBROKEN}, NCM 1201.90.00.`)).toBeVisible();
        const create = page.getByRole("link", { name: "Cadastrar parceiro" });
        await expect(create).toHaveAttribute("href", /^\/parceiros\/novo\?nota=/);
        if (width === 360) expect((await create.boundingBox())?.height ?? 0).toBeGreaterThanOrEqual(44);
        await expect(page.getByText("Assinatura não verificada")).toBeVisible();
        await expectAccessible(page);

        used = true;
        await page.reload();
        await waitForContent(page);
        await expect(page.getByText(HAS_PURCHASE)).toBeVisible();
        await expect(page.getByRole("combobox", { name: "Produtor" })).toHaveCount(0);
        await expect(page.getByRole("link", { name: "Ver a compra" })).toHaveAttribute(
          "href",
          `/comercial/compras/${PURCHASE_ID}`,
        );
        await expectAccessible(page);
      });
    });
  }
}
