import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { expect, test, type Page } from "@playwright/test";

import { ISSUED_ID, anIssuedForm } from "@/features/printable_forms/test/factories";
import { aCompany } from "@/test/factories";

import { waitForHydration } from "./support/hydration";
import { API_URL, mockApi, signedIn, storeActiveCompany } from "./support/mock-api";

const merchant = aCompany({ id: "g1", name: "Cerealista Dona", kind: "grain_merchant" });
const PDF = readFileSync(resolve(process.cwd(), "../backend/crates/printable_forms/tests/golden/documents/ac_71_0001.pdf"));
const issuedWire = { ...anIssuedForm(), issued_by: "01960000-0000-7000-8000-0000000000a1", page_count: 1 };

async function openIssued(page: Page, { stubPrint = false }: { stubPrint?: boolean } = {}) {
  await page.addInitScript((stub) => {
    const store = window as unknown as { __csp: string[]; __printed: number };
    store.__csp = [];
    store.__printed = 0;
    document.addEventListener("securitypolicyviolation", (event) => store.__csp.push(`${event.violatedDirective} ${event.blockedURI}`));
    if (!stub) return;
    const original = Object.getOwnPropertyDescriptor(HTMLIFrameElement.prototype, "contentWindow");
    Object.defineProperty(HTMLIFrameElement.prototype, "contentWindow", {
      configurable: true,
      get() {
        const target = original?.get?.call(this) as Window | null;
        if (!target) return target;
        return new Proxy(target, {
          get(real, key) {
            if (key === "print") return () => (store.__printed += 1);
            const value = Reflect.get(real, key) as unknown;
            return typeof value === "function" ? (value as () => unknown).bind(real) : value;
          },
        });
      },
    });
  }, stubPrint);
  await storeActiveCompany(page, merchant.id);
  await mockApi(page, {
    ...signedIn({ companies: [merchant] }),
    "GET /printable-forms/issued/*": () => ({ status: 200, body: { data: issuedWire } }),
  });
  await page.route(`${API_URL}/printable-forms/issued/${ISSUED_ID}/pdf`, async (route) => {
    const origin = route.request().headers().origin ?? "";
    await route.fulfill({
      status: 200,
      headers: {
        "content-type": "application/pdf",
        "content-disposition": 'attachment; filename="contrato-0001.pdf"',
        "access-control-allow-origin": origin,
        "access-control-allow-credentials": "true",
        "access-control-expose-headers": "content-disposition",
      },
      body: PDF,
    });
  });
  await page.goto(`/formularios/emitidos/${ISSUED_ID}`);
  await waitForHydration(page);
}

test.use({ channel: "chromium" });

test.describe("Issued document PDF", () => {
  test("Reimprimir loads the PDF viewer in the hidden blob frame under the page CSP, calls print and shows no failure toast", async ({ page }) => {
    test.skip((page.viewportSize()?.width ?? 1280) < 768, "phones print through a new tab");
    await openIssued(page, { stubPrint: true });
    await page.getByRole("button", { name: "Reimprimir" }).click();
    await expect.poll(() => page.evaluate(() => (window as unknown as { __printed: number }).__printed)).toBe(1);
    await expect.poll(() => page.frames().some((frame) => frame.url().startsWith("chrome-extension://"))).toBe(true);
    await expect(page.getByText("Não foi possível abrir o PDF")).toHaveCount(0);
    expect(await page.evaluate(() => (window as unknown as { __csp: string[] }).__csp)).toEqual([]);
    await expect(page.getByRole("button", { name: "Reimprimir" })).toBeEnabled();
  });

  test("Baixar PDF downloads the file with the name the API gives", async ({ page }) => {
    await openIssued(page);
    const download = page.waitForEvent("download");
    await page.getByRole("button", { name: "Baixar PDF" }).click();
    expect((await download).suggestedFilename()).toBe("contrato-0001.pdf");
    await expect(page.getByText("Arquivo baixado.")).toBeAttached();
  });
});
