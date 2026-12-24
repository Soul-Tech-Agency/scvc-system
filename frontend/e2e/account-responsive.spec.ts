import { expect, test, type Page } from "@playwright/test";

import { aCompany, aSession, aUser, pageOf } from "@/test/factories";

import { waitForHydration } from "./support/hydration";
import { farm, horizontalOverflow, mockApi, owner, signedIn, signedOut, storeActiveCompany } from "./support/mock-api";

const LONG_EMAIL = "contabilidade.fazenda.santa.luzia@fazendasantaluzia.com.br";

async function rightEdgeOf(page: Page, selector: string): Promise<number> {
  return page.locator(selector).first().evaluate((element) => element.getBoundingClientRect().right);
}

const DRAWN_EDGE = /rgba?\((?!0, 0, 0, 0\))|color\(|oklch\(|oklab\(/;

test.describe("Public screens at every width", () => {
  test("keeps the six slots of the code at 44 by 44 px and inside the card", async ({ page }) => {
    await mockApi(page, signedOut);
    await page.goto("/confirmar");
    await expect(page.getByRole("heading", { level: 1, name: "Digite o código" })).toBeVisible();

    const slots = await page.evaluate(() =>
      [...document.querySelectorAll("[data-slot=input-otp-slot]")].map((slot) => {
        const box = slot.getBoundingClientRect();
        return { width: Math.round(box.width), height: Math.round(box.height), right: box.right };
      }),
    );
    expect(slots).toHaveLength(6);
    for (const slot of slots) expect([slot.width, slot.height]).toEqual([44, 44]);
    const card = await rightEdgeOf(page, "[data-slot=card]");
    expect(slots[5].right).toBeLessThanOrEqual(card);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("draws the card with an edge from 640 px, and without edge or background below it", { tag: "@visual" }, async ({ page }) => {
    await mockApi(page, signedOut);
    await page.goto("/entrar");
    await expect(page.getByRole("heading", { level: 1, name: "Entrar" })).toBeVisible();
    const width = page.viewportSize()?.width ?? 0;

    const card = await page.locator("[data-slot=card]").evaluate((element) => {
      const style = getComputedStyle(element);
      return { edge: style.boxShadow, background: style.backgroundColor };
    });

    if (width < 640) {
      expect(card.background).toBe("rgba(0, 0, 0, 0)");
      expect(card.edge).not.toMatch(DRAWN_EDGE);
    } else {
      expect(card.edge).toMatch(DRAWN_EDGE);
    }
  });

  test("starts the content at the top on phones, and centers the card across the screen from 1024 px", async ({
    page,
  }) => {
    await mockApi(page, signedOut);
    await page.goto("/entrar");
    await expect(page.getByRole("heading", { level: 1, name: "Entrar" })).toBeVisible();
    const { width, height } = page.viewportSize() ?? { width: 0, height: 0 };

    const card = await page.locator("[data-slot=card]").evaluate((element) => {
      const box = element.getBoundingClientRect();
      return { top: box.top, bottom: box.bottom, left: box.left, right: box.right };
    });

    if (width < 640) expect(card.top).toBeLessThan(140);
    if (width >= 640) expect(Math.abs((card.left + card.right) / 2 - width / 2)).toBeLessThan(2);
    if (width >= 1024) expect(Math.abs((card.top + card.bottom) / 2 - height / 2)).toBeLessThan(height / 4);
  });

  test("keeps a long e-mail inside the radio options of the sign-up", async ({ page }) => {
    await mockApi(page, signedOut);
    await page.goto("/cadastro");
    await waitForHydration(page);
    await page.getByRole("textbox", { name: "E-mail" }).fill(LONG_EMAIL);

    const form = await rightEdgeOf(page, "form");
    for (const option of await page.locator("label:has([role=radio])").all()) {
      const right = await option.evaluate((element) => element.getBoundingClientRect().right);
      expect(right).toBeLessThanOrEqual(form + 1);
    }
  });

  test("keeps a long e-mail inside the card of the code step", async ({ page }) => {
    await mockApi(page, {
      ...signedOut,
      "POST /auth/codes": () => ({ status: 202, body: { data: { status: "accepted" } } }),
    });
    await page.goto("/entrar");
    await waitForHydration(page);
    await page.getByRole("textbox", { name: "E-mail ou celular" }).fill(LONG_EMAIL);
    await page.getByRole("button", { name: "Receber código" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Digite o código" })).toBeVisible();

    const card = await rightEdgeOf(page, "[data-slot=card]");
    const description = await page.getByText(`Se ${LONG_EMAIL} tiver uma conta`).evaluate((element) => {
      const range = document.createRange();
      range.selectNodeContents(element);
      return Math.max(...[...range.getClientRects()].map((rect) => rect.right));
    });
    expect(description).toBeLessThanOrEqual(card + 1);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});

test.describe("The screens of the app at every width", () => {
  test("keeps the table of sessions inside the page with a full IPv6 address", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, {
      ...signedIn(),
      "GET /auth/sessions": () => ({
        status: 200,
        body: pageOf([
          aSession({ ip: "2804:14c:5b81:1a2b:3c4d:5e6f:7a8b:9c0d" }),
          aSession({
            id: "s2",
            current: false,
            ip: "2804:14c:5b81:1a2b:3c4d:5e6f:7a8b:9c0d",
            user_agent:
              "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1",
          }),
        ]),
      }),
    });
    await page.goto("/perfil/sessoes");
    await expect(page.getByRole("heading", { level: 1, name: "Minhas sessões" })).toBeVisible();

    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    const action = page.getByRole("button", { name: "Encerrar a sessão de Safari em iPhone" });
    await expect(action).toBeInViewport({ ratio: 1 });
  });

  test("keeps the long names of a company and a person inside the page", async ({ page }) => {
    const name = "Cerealista e Armazéns Gerais Boa Safra de Grãos e Cereais do Oeste Paulista Ltda";
    const company = aCompany({ id: "c1", name });
    await storeActiveCompany(page, "c1");
    await mockApi(page, signedIn({ companies: [company, farm], user: aUser({ name, email: LONG_EMAIL }) }));

    for (const path of ["/companhia", "/perfil", "/companhias", "/companhias/nova"]) {
      await page.goto(path);
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
      expect(await horizontalOverflow(page), path).toBeLessThanOrEqual(0);
    }
  });

  test("makes every control at least 44 px high on phones", async ({ page }) => {
    test.skip((page.viewportSize()?.width ?? 0) >= 768, "Phones only");
    await storeActiveCompany(page, owner.id);
    await mockApi(page, {
      ...signedIn({ companies: [owner, farm] }),
      "GET /auth/sessions": () => ({ status: 200, body: pageOf([aSession(), aSession({ id: "s2", current: false })]) }),
    });
    const small: string[] = [];

    for (const path of ["/companhia", "/perfil", "/perfil/sessoes", "/companhias", "/companhias/nova"]) {
      await page.goto(path);
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
      const found = await page.evaluate(() =>
        [...document.querySelectorAll("main button, main a[href], main input:not([type=hidden]), header button")]
          .filter((element) => {
            const box = element.getBoundingClientRect();
            const inline =
              element.tagName === "A" &&
              getComputedStyle(element).display === "inline" &&
              element.closest("p, li, span") !== null;
            const slot = element.getAttribute("role") === "radio";
            const hidden = element.closest("[aria-hidden=true]") !== null;
            return box.width > 0 && box.height > 0 && box.height < 43.5 && !inline && !slot && !hidden;
          })
          .map((element) => `${element.tagName.toLowerCase()} "${(element.textContent ?? "").trim().slice(0, 30)}"`),
      );
      small.push(...found.map((label) => `${path}: ${label}`));
    }

    expect(small).toEqual([]);
  });
});
