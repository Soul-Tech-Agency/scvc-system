import { expect, test } from "@playwright/test";

import { TITLE_ID, aTitle } from "@/features/finance/test/factories";
import { REASON, aPreview } from "@/features/finance/test/not-charged";
import { errorBody, pageOf } from "@/test/factories";
import { documentsOf } from "@/test/finance-documents/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";

test("tells the owner his own Não cobrar was saved when the answer was cut", async ({ page }, info) => {
  const sent: { key: string | undefined; body: string | null }[] = [];
  const checks: number[] = [];
  const open = aTitle({
    kind: "receivable",
    description: "Manutenção L200",
    partner_name: "Parceiro A",
    amount: 140_500,
    open_amount: 140_500,
  });
  const title = () =>
    sent.length > 0 ? { ...open, open_amount: 0, status: "settled", can_not_charge: false, version: open.version + 1 } : open;
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn({ companies: [owner] }),
    "GET /documents": () => ({ status: 200, body: pageOf([]) }),
    "GET /titles/*": () => ({ status: 200, body: { data: title() } }),
    "GET /titles/*/documents": () => ({ status: 200, body: { data: documentsOf({ own: [], settlements: [] }) } }),
    "POST /titles/*/not-charged/preview": () => {
      checks.push(sent.length > 0 ? 409 : 200);
      return sent.length > 0
        ? { status: 409, body: errorBody("conflict", "Este registro mudou. Atualize a página e tente de novo.") }
        : { status: 200, body: { data: aPreview() } };
    },
    "POST /titles/*/not-charged": (request) => {
      sent.push({ key: request.headers()["idempotency-key"], body: request.postData() });
      return { status: 200, body: { data: title() } };
    },
  });
  await page.route("**/titles/*/not-charged", async (route) => {
    const request = route.request();
    if (request.method() !== "POST" || sent.length > 0) return route.fallback();
    sent.push({ key: request.headers()["idempotency-key"], body: request.postData() });
    return route.abort("connectionreset");
  });

  await page.goto(`/financeiro/contas-a-receber/${TITLE_ID}`);
  await waitForHydration(page);
  await page.getByRole("button", { name: "Mais ações" }).click();
  await page.getByRole("menuitem", { name: "Não cobrar" }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByRole("textbox", { name: "Valor que não será cobrado" })).toHaveValue("1.405,00");
  await dialog.getByRole("button", { name: "Hoje" }).click();
  await dialog.getByRole("textbox", { name: "Motivo" }).fill(REASON);
  await dialog.getByRole("button", { name: "Conferir" }).click();
  await dialog.getByRole("button", { name: "Confirmar" }).click();

  await expect(dialog.getByRole("alert")).toContainText(LOST);
  await expect(dialog.getByRole("button", { name: "Confirmar" })).toBeFocused();
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  await page.screenshot({ path: info.outputPath("lost.png") });

  await dialog.getByRole("button", { name: "Voltar" }).click();
  await dialog.getByRole("button", { name: "Conferir" }).click();

  await expect(page.getByText("Este registro já tinha sido salvo. Nada foi duplicado.")).toBeVisible();
  await expect(dialog).toBeHidden();
  expect(checks).toEqual([200, 409]);
  expect(sent).toHaveLength(2);
  expect(sent[0].key).toMatch(/^[0-9a-f-]{36}$/);
  expect(sent[1]).toEqual(sent[0]);
});
