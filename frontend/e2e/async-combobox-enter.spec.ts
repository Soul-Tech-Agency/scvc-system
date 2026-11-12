import { expect, test } from "@playwright/test";

import { aPartner, pageOf } from "@/test/factories";

import { SHORT, open } from "./finance-commerce-world";

// A person types and presses Enter after some gap, while the search answers after some latency.
// Whatever the timing, Enter must end up choosing the server's first result for what was typed.
const LATENCIES = [0, 400, 1500];
const GAPS = [0, 100, 250, 600];

const everyone = [
  aPartner({ id: "p-joana", name: "Joana", types: ["producer"] }),
  aPartner({ id: "p-ana", name: "Ana", types: ["producer"] }),
  aPartner({ id: "p-beto", name: "Beto", types: ["producer"] }),
];
const matching = [
  aPartner({ id: "p-ana", name: "Ana", types: ["producer"] }),
  aPartner({ id: "p-ana-filial", name: "Ana Filial", types: ["producer"] }),
];

for (const latency of LATENCIES) {
  for (const gap of GAPS) {
    test(`Enter after typing picks the server's first result (search latency ${latency} ms, Enter after ${gap} ms)`, async ({ page }) => {
      test.slow();
      await open(page, "/comercial/compras/nova", SHORT, {
        "GET /partners": async (request) => {
          const search = new URL(request.url()).searchParams.get("search") ?? "";
          await new Promise((resolve) => setTimeout(resolve, search === "" ? 0 : latency));
          return { status: 200, body: pageOf(search === "" ? everyone : matching) };
        },
      });

      const producer = page.getByRole("combobox", { name: "Produtor" });
      await expect(producer).toBeFocused();
      await page.keyboard.press("Enter");
      await expect(page.locator("[cmdk-input]")).toBeFocused();
      await page.keyboard.type("Ana", { delay: 90 });
      await page.waitForTimeout(gap);
      await page.keyboard.press("Enter");

      // "Joana" is the first option of the older list that also contains "ana": it must never win.
      await expect(producer).toHaveText("Ana", { timeout: 15_000 });
    });
  }
}
