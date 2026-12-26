import { expect, test, type Page } from "@playwright/test";

import { KEY_CATALOG, SCALE_KEY_SECRET } from "@/features/auth/test/integration-key-factories";
import { anIntegrationKey, pageOf } from "@/test/factories";

import { pressBack } from "./support/back";
import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const scale = anIntegrationKey();
const SECRET_PART = "q8ZkR2w1x9VbN3mP0aYtLcE7uJ5sHdG4iKoQrTfWzA1b";

type Seen = { requests: string[]; console: string[]; errors: string[] };

function handlers(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /permissions": () => ({ status: 200, body: { data: KEY_CATALOG } }),
    "GET /integration-keys": () => ({ status: 200, body: pageOf([scale]) }),
    "GET /integration-keys/*": () => ({ status: 200, body: { data: scale } }),
    "POST /integration-keys": () => ({ status: 201, body: { data: scale, key: SCALE_KEY_SECRET } }),
    ...extra,
  };
}

function watch(page: Page): Seen {
  const seen: Seen = { requests: [], console: [], errors: [] };
  page.on("request", (request) =>
    seen.requests.push(
      JSON.stringify([request.method(), request.url(), request.headers(), request.postData()]),
    ),
  );
  page.on("console", (message) => seen.console.push(message.text()));
  page.on("pageerror", (error) => seen.errors.push(`${error.message}\n${error.stack ?? ""}`));
  return seen;
}

async function startCreating(page: Page, path = "/chaves-de-integracao/nova") {
  await storeActiveCompany(page, owner.id);
  const calls = await mockApi(page, handlers());
  const seen = watch(page);
  await page.goto(path);
  await waitForHydration(page);
  return { calls, seen };
}

async function submitNewKey(page: Page) {
  await page.getByRole("textbox", { name: "Nome da chave" }).fill("Automação da balança");
  await page.getByRole("checkbox", { name: "Criar Tickets" }).click();
  await page.getByRole("button", { name: "Criar chave" }).click();
  const dialog = page.getByRole("dialog", { name: "Chave criada" });
  await expect(dialog).toBeVisible();
  return dialog;
}

async function whatTheBrowserRemembers(page: Page) {
  const context = page.context();
  const inPage = await page.evaluate(() =>
    JSON.stringify({
      address: window.location.href,
      history: window.history.state,
      local: { ...window.localStorage },
      session: { ...window.sessionStorage },
      entries: performance.getEntries().map((entry) => entry.name),
      title: document.title,
    }),
  );
  return JSON.stringify([inPage, await context.cookies()]);
}

test.describe("The full key of an integration key in the browser", () => {
  test("is never in the address, the storage, the requests, or the console while it is shown", async ({
    page,
  }) => {
    const { seen } = await startCreating(page);

    const dialog = await submitNewKey(page);
    await expect(dialog.getByRole("textbox", { name: "Chave de integração" })).toHaveValue(
      SCALE_KEY_SECRET,
    );

    expect(page.url()).not.toContain(SECRET_PART);
    expect(await whatTheBrowserRemembers(page)).not.toContain(SECRET_PART);
    expect(seen.requests.join("\n")).not.toContain(SECRET_PART);
    expect(seen.console.join("\n")).not.toContain(SECRET_PART);
    expect(seen.errors.join("\n")).not.toContain(SECRET_PART);
  });

  test("is gone from the page, the storage, the requests, and the console after Concluir", async ({
    page,
  }) => {
    const { seen } = await startCreating(page);
    const dialog = await submitNewKey(page);

    await dialog.getByRole("checkbox", { name: "Guardei a chave em um lugar seguro" }).click();
    await dialog.getByRole("button", { name: "Concluir" }).click();

    await expect(page).toHaveURL(/\/chaves-de-integracao$/);
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(page.getByRole("link", { name: "Automação da balança" }).first()).toBeVisible();
    expect(await page.content()).not.toContain(SECRET_PART);
    expect(await page.evaluate(() => document.body.innerText)).not.toContain(SECRET_PART);
    expect(await whatTheBrowserRemembers(page)).not.toContain(SECRET_PART);
    expect(seen.requests.join("\n")).not.toContain(SECRET_PART);
    expect(seen.console.join("\n")).not.toContain(SECRET_PART);
    expect(seen.errors.join("\n")).not.toContain(SECRET_PART);
  });

  test("asks the browser to warn before the tab is closed or reloaded while it is shown", async ({
    page,
  }) => {
    await startCreating(page);
    const dialog = await submitNewKey(page);

    const warnsWhileShown = await page.evaluate(() => {
      const event = new Event("beforeunload", { cancelable: true });
      window.dispatchEvent(event);
      return event.defaultPrevented;
    });
    expect(warnsWhileShown).toBe(true);

    await dialog.getByRole("checkbox", { name: "Guardei a chave em um lugar seguro" }).click();
    await dialog.getByRole("button", { name: "Concluir" }).click();
    await expect(page).toHaveURL(/\/chaves-de-integracao$/);

    const warnsAfterwards = await page.evaluate(() => {
      const event = new Event("beforeunload", { cancelable: true });
      window.dispatchEvent(event);
      return event.defaultPrevented;
    });
    expect(warnsAfterwards).toBe(false);
  });

  test("cannot be brought back with the browser's back and forward buttons", async ({ page }) => {
    await startCreating(page, "/chaves-de-integracao");
    await page.getByRole("link", { name: "Nova chave" }).click();
    await expect(page).toHaveURL(/\/chaves-de-integracao\/nova$/);
    const shown = await submitNewKey(page);

    await pressBack(page);
    await expect(shown).toBeVisible();
    await page.evaluate(() => history.back());

    await expect(page).toHaveURL(/\/chaves-de-integracao$/);
    await expect(page.getByRole("dialog")).toHaveCount(0);
    expect(await page.content()).not.toContain(SECRET_PART);

    await page.goForward();

    await expect(page).toHaveURL(/\/chaves-de-integracao\/nova$/);
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(page.getByRole("textbox", { name: "Nome da chave" })).toHaveValue("");
    expect(await page.content()).not.toContain(SECRET_PART);
  });

  test("announces the copy politely and goes back to Copiar chave after 3 seconds", async ({
    page,
    context,
  }) => {
    await context.grantPermissions(["clipboard-read", "clipboard-write"]);
    await startCreating(page);
    const dialog = await submitNewKey(page);

    await dialog.getByRole("button", { name: "Copiar chave" }).click();

    const copied = dialog.getByRole("button", { name: "Chave copiada" });
    await expect(copied).toBeVisible();
    await expect(copied).toBeFocused();
    await expect(dialog.getByText("Chave copiada para a área de transferência.")).toHaveAttribute(
      "aria-live",
      "polite",
    );
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(SCALE_KEY_SECRET);
    await expect(dialog.getByRole("button", { name: "Copiar chave" })).toBeVisible({ timeout: 6_000 });
    await expect(dialog.getByRole("button", { name: "Concluir" })).toBeDisabled();
  });
});
