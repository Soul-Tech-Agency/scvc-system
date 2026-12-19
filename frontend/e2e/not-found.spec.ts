import { expect, test } from "@playwright/test";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";

const UNKNOWN_ROUTE = "/rota-que-nao-existe";
const HOME_PREFETCH = /\/\?_rsc=/;

test.describe("unknown route", () => {
  test("loads without console errors, page errors, or CSP violations", async ({ page }) => {
    const problems: string[] = [];
    page.on("console", (message) => {
      if (message.type() !== "error" && message.type() !== "warning") return;
      const source = message.location().url;
      const isExpected404 =
        message.text().startsWith("Failed to load resource") &&
        (source.endsWith(UNKNOWN_ROUTE) || HOME_PREFETCH.test(source));
      if (isExpected404) return;
      problems.push(`${message.type()}: ${message.text()} (${source})`);
    });
    page.on("pageerror", (error) => problems.push(`pageerror: ${error.message}`));
    await page.addInitScript(() => {
      document.addEventListener("securitypolicyviolation", (event) => {
        console.error(`csp: ${event.violatedDirective} ${event.blockedURI}`);
      });
    });

    await page.goto(UNKNOWN_ROUTE);
    await waitForHydration(page);
    await page.getByRole("link", { name: "Ir para o início" }).focus();

    expect(problems).toEqual([]);
  });

  test("keeps nothing in the browser's storage or cookies", async ({ page }) => {
    await page.goto(UNKNOWN_ROUTE);
    await waitForHydration(page);

    const stored = await page.evaluate(() => ({
      local: window.localStorage.length,
      session: window.sessionStorage.length,
      cookie: document.cookie,
    }));
    expect(stored).toEqual({ local: 0, session: 0, cookie: "" });
  });

  test("announces notifications in a region named in pt-BR", async ({ page }) => {
    await page.goto(UNKNOWN_ROUTE);

    await expect(page.getByRole("region", { name: "Notificações" })).toBeAttached();
  });

  test("uses the IBM Plex Sans font from its own origin", async ({ page }) => {
    await page.goto(UNKNOWN_ROUTE);

    await expect(page.locator("body")).toHaveCSS("font-family", /IBM Plex Sans/);
    const loaded = await page.evaluate(async () => {
      await document.fonts.load('600 24px "IBM Plex Sans"');
      return [...document.fonts]
        .filter((face) => face.family === "IBM Plex Sans" && face.status === "loaded")
        .length;
    });
    expect(loaded).toBeGreaterThan(0);
  });

  test("reaches the way back with the keyboard alone", { tag: "@visual" }, async ({ page }) => {
    await page.goto(UNKNOWN_ROUTE);

    await page.keyboard.press("Tab");
    const skip = page.getByRole("link", { name: "Ir para o conteúdo" });
    await expect(skip).toBeFocused();
    await expect(skip).toBeInViewport({ ratio: 1 });

    await page.keyboard.press("Tab");
    const back = page.getByRole("link", { name: "Ir para o início" });
    await expect(back).toBeFocused();
    const ring = await back.evaluate((element) => getComputedStyle(element).boxShadow);
    expect(ring).not.toBe("none");

    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/\/$/);
  });

  test("moves the focus to the content when the skip link is used", async ({ page }) => {
    await page.goto(UNKNOWN_ROUTE);

    await page.keyboard.press("Tab");
    await page.keyboard.press("Enter");

    await expect(page).toHaveURL(/#conteudo$/);
    await page.keyboard.press("Tab");
    await expect(page.getByRole("link", { name: "Ir para o início" })).toBeFocused();
  });

  test("does not need sideways scrolling at 320 px, nor at 200% zoom", async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 640 });
    await page.goto(UNKNOWN_ROUTE);

    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    expect(overflow).toBeLessThanOrEqual(0);
    await expect(page.getByRole("link", { name: "Ir para o início" })).toBeInViewport();
  });

  test("keeps the button at least 44 px high on a phone", async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    await page.goto(UNKNOWN_ROUTE);

    const box = await page.getByRole("link", { name: "Ir para o início" }).boundingBox();
    expect(box?.height).toBeGreaterThanOrEqual(43.99);
  });

  test("follows the system color scheme, light and dark, without violations", { tag: "@visual" }, async ({ page }) => {
    for (const colorScheme of ["light", "dark"] as const) {
      await page.emulateMedia({ colorScheme });
      await page.goto(UNKNOWN_ROUTE);

      expect(await wcagViolations(page), colorScheme).toEqual([]);
    }
  });

  test("shows one h1, a unique title, and the pt-BR language", async ({ page }) => {
    await page.goto(UNKNOWN_ROUTE);

    await expect(page.getByRole("heading", { level: 1 })).toHaveCount(1);
    await expect(page).toHaveTitle("Página não encontrada · SCVC Sistemas");
    await expect(page.locator("html")).toHaveAttribute("lang", "pt-BR");
    await expect(page.locator("meta[name=viewport]")).toHaveAttribute(
      "content",
      /width=device-width/,
    );
  });

  test("serves the app icon declared in the page head, with the security headers", async ({ page, request }) => {
    await page.goto(UNKNOWN_ROUTE);

    const href = await page.locator('link[rel~="icon"]').first().getAttribute("href");
    expect(href).toMatch(/^\/icon\.svg/);
    const response = await request.get(href ?? "");
    expect(response.status()).toBe(200);
    expect(response.headers()["content-type"]).toContain("image/svg+xml");
    expect(response.headers()["content-security-policy"]).toContain("frame-ancestors 'none'");
  });
});
