import { expect, test } from "@playwright/test";

import { aCamera, aCatalog, aViewerToken, CAMERA_ID, OTHER_CAMERA_ID, publishUrlsFor } from "@/features/monitoring/test/factories";
import { aCompany, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const MEDIA_ORIGIN = process.env.NEXT_PUBLIC_MEDIA_URL ? new URL(process.env.NEXT_PUBLIC_MEDIA_URL).origin : null;
const MEDIA_CONFIGURED = MEDIA_ORIGIN !== null;

const farmOwner = aCompany({ id: "c1", name: "Fazenda Boa Vista", kind: "farm" });

const portaria = aCamera();
const silo = aCamera({
  id: OTHER_CAMERA_ID,
  name: "Silo 2",
  location: "Ao lado do secador",
  audio_detected: true,
  status: { state: "offline", since: "2026-11-30T09:00:00Z", codec: "H265" },
  last_rejection: { reason: "codec_not_supported", codec: "H265", occurred_at: "2026-11-30T13:05:00Z" },
});

const offline = { state: "offline", since: null, codec: null };

function camerasApi(overrides: Handlers = {}, catalog: Parameters<typeof aCatalog>[0] = {}): Handlers {
  return {
    ...signedIn({ companies: [farmOwner] }),
    "GET /permissions": () => ({ status: 200, body: aCatalog(catalog) }),
    "GET /cameras": () => ({ status: 200, body: pageOf([portaria, silo]) }),
    "GET /cameras/*": (_request, [id]) => {
      const camera = [portaria, silo].find((item) => item.id === id);
      return camera ? { status: 200, body: { data: camera } } : { status: 404, body: errorBody("not_found", "Registro não encontrado.") };
    },
    "POST /cameras/*/viewer-tokens": () => ({ status: 200, body: { data: aViewerToken({ status: offline }) } }),
    ...overrides,
  };
}

test.describe("Câmeras", () => {
  test.beforeEach(async ({ page }) => {
    await storeActiveCompany(page, farmOwner.id);
  });

  test("shows the grid with each camera's status and notices, and opens a camera", { tag: "@visual" }, async ({ page }) => {
    await mockApi(page, camerasApi());
    await page.goto("/cameras");
    await waitForHydration(page);

    await expect(page.getByRole("heading", { level: 1, name: /Câmeras/ })).toBeVisible();
    await expect(page.getByText("O status de cada câmera atualiza sozinho.")).toBeVisible();
    const grid = page.getByRole("list", { name: "Câmeras da companhia" });
    await expect(grid.getByRole("heading", { level: 2 })).toHaveText(["Portaria", "Silo 2"]);
    await expect(grid.getByText("Envio recusado: H.265")).toBeVisible();
    await expect(grid.getByText("Microfone ligado")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.getByRole("link", { name: "Assistir Silo 2" }).click();
    await expect(page).toHaveURL(`/cameras/${OTHER_CAMERA_ID}`);
    await expect(page.getByRole("heading", { level: 1, name: "Silo 2" })).toBeVisible();
  });

  test("shows the offline player, the notices and the stream details on the camera's page", { tag: "@visual" }, async ({ page }) => {
    const calls = await mockApi(page, camerasApi());
    await page.goto(`/cameras/${OTHER_CAMERA_ID}`);
    await waitForHydration(page);

    const player = page.getByRole("region", { name: "Vídeo ao vivo da câmera Silo 2" });
    await expect(player.getByText("Câmera offline. A imagem volta sozinha quando a câmera reconectar.")).toBeVisible();
    await expect(player.getByText("Sem áudio")).toBeVisible();
    const since = await player.getByText(/^Offline há/).boundingBox();
    const controls = await player.getByText("Sem áudio").locator("..").boundingBox();
    const beside = since!.x + since!.width <= controls!.x;
    expect(beside || since!.y + since!.height <= controls!.y).toBe(true);
    await expect(page.getByText("A câmera está enviando H.265. Configure o fluxo extra em H.264.")).toBeVisible();
    await expect(page.getByText("Microfone ligado: o áudio é descartado; desligue o microfone na câmera.")).toBeVisible();
    const details = page.getByRole("region", { name: "Transmissão" });
    await expect(details.getByText("H.265 (última conexão)")).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Páginas da câmera" }).getByRole("link")).toHaveText(["Ao vivo", "Configuração"]);
    await expect.poll(() => calls.filter((call) => call === `POST /cameras/${OTHER_CAMERA_ID}/viewer-tokens`)).toHaveLength(1);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test(
    MEDIA_CONFIGURED
      ? "never says the video server is not configured for an online camera when the build has a media URL"
      : "says the video server is not configured for an online camera when the build has no media URL",
    { tag: "@visual" },
    async ({ page }) => {
      const calls = await mockApi(page, camerasApi({ "POST /cameras/*/viewer-tokens": () => ({ status: 200, body: { data: aViewerToken() } }) }));
      if (MEDIA_ORIGIN) await page.route(`${MEDIA_ORIGIN}/**`, (route) => route.abort());
      const mediaRequest = MEDIA_ORIGIN ? page.waitForRequest((request) => request.url().startsWith(`${MEDIA_ORIGIN}/cam/${CAMERA_ID}/`)) : null;
      await page.goto(`/cameras/${CAMERA_ID}`);
      await waitForHydration(page);
      const player = page.getByRole("region", { name: "Vídeo ao vivo da câmera Portaria" });
      await expect(player).toBeVisible();
      await expect.poll(() => calls.filter((call) => call === `POST /cameras/${CAMERA_ID}/viewer-tokens`).length).toBe(1);
      const notice = player.getByText("Servidor de vídeo não configurado", { exact: true });
      await (mediaRequest ? mediaRequest.then(() => expect(notice).toHaveCount(0)) : expect(notice.first()).toBeVisible());
      expect(await wcagViolations(page)).toEqual([]);
    },
  );

  test("registers a camera with the keyboard and shows the URL once", { tag: "@visual" }, async ({ page }) => {
    const registered = aCamera({ location: null });
    const bodies: unknown[] = [];
    await mockApi(
      page,
      camerasApi({
        "POST /cameras": (request) => {
          bodies.push(request.postDataJSON());
          return { status: 201, body: { data: registered, publish: publishUrlsFor(registered.id) } };
        },
      }),
    );
    await page.goto("/cameras/nova");
    await waitForHydration(page);

    const name = page.getByRole("textbox", { name: "Nome da câmera" });
    await expect(name).toBeFocused();
    await page.keyboard.type("Portaria");
    await name.press("Enter");

    const dialog = page.getByRole("dialog", { name: "Câmera cadastrada" });
    await expect(dialog).toBeVisible();
    expect(bodies).toEqual([{ name: "Portaria" }]);
    await expect(dialog.getByRole("button", { name: "Copiar URL da câmera" })).toBeFocused();
    await expect(dialog.getByLabel("URL da câmera", { exact: true })).toHaveText(publishUrlsFor(registered.id).url);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.keyboard.press("Escape");
    await expect(dialog).toBeVisible();

    const checkbox = dialog.getByRole("checkbox", { name: "Guardei a URL em um lugar seguro" });
    await checkbox.focus();
    await page.keyboard.press("Space");
    await expect(checkbox).toBeChecked();
    await dialog.getByRole("button", { name: "Concluir" }).focus();
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(`/cameras/${registered.id}`);
    await expect(page.getByText("Câmera cadastrada.")).toBeVisible();
  });

  test("removes a camera from the grid after confirming", { tag: "@visual" }, async ({ page }) => {
    let removed = false;
    await mockApi(
      page,
      camerasApi({
        "GET /cameras": () => ({ status: 200, body: pageOf(removed ? [silo] : [portaria, silo]) }),
        "DELETE /cameras/*": () => {
          removed = true;
          return { status: 200, body: { data: { ...portaria, deleted_at: "2026-11-30T13:00:00Z" } } };
        },
      }),
    );
    await page.goto("/cameras");
    await waitForHydration(page);

    await page.getByRole("button", { name: "Mais ações da câmera Portaria" }).click();
    await page.getByRole("menuitem", { name: "Remover câmera" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Remover a câmera Portaria?" });
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Remover" }).click();
    await expect(page.getByText("Câmera removida.")).toBeVisible();
    await expect(page.getByRole("list", { name: "Câmeras da companhia" }).getByRole("heading", { level: 2 })).toHaveText(["Silo 2"]);
  });

  test("shows the not-configured state without calling the cameras", { tag: "@visual" }, async ({ page }) => {
    const calls = await mockApi(page, camerasApi({}, { cameras: "not_configured" }));
    await page.goto("/cameras");
    await waitForHydration(page);
    await expect(page.getByRole("heading", { level: 1, name: "As câmeras ainda não estão ligadas" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Voltar ao início" })).toBeVisible();
    expect(calls).not.toContain("GET /cameras");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows the unknown-route page when the feature is off", { tag: "@visual" }, async ({ page }) => {
    const calls = await mockApi(page, camerasApi({}, { cameras: "off" }));
    await page.goto("/cameras");
    await waitForHydration(page);
    await expect(page.getByRole("heading", { level: 1, name: "Página não encontrada" })).toBeVisible();
    expect(calls).not.toContain("GET /cameras");
    expect(await wcagViolations(page)).toEqual([]);
  });
});
