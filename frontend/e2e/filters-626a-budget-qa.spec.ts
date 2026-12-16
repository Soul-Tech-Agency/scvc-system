import { expect, test, type Locator, type Page } from "@playwright/test";

import { aTotalsGroup } from "@/features/finance/test/contracts-totals";
import { aContract } from "@/features/finance/test/factories";
import { aTask, aSummary, anArea } from "@/features/tasks/test/factories";
import { aPartner, aProduct, aHarvest, aUser, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const empty = () => ({ status: 200, body: pageOf([], 20) });

async function open(page: Page, path: string) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn({ user: aUser({ name: "Ana Souza" }) }),
    "GET /products": () => ({ status: 200, body: pageOf([aProduct({ name: "Soja" })]) }),
    "GET /products/*": () => ({ status: 200, body: { data: aProduct({ name: "Soja" }) } }),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ name: "Cooperativa Agropecuária do Vale do Alto Paranapanema" })]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ name: "Cooperativa Agropecuária do Vale do Alto Paranapanema" }) } }),
    "GET /harvests": () => ({ status: 200, body: pageOf([aHarvest({ name: "Soja 2025/26" })]) }),
    "GET /contracts": () => ({ status: 200, body: pageOf([aContract({ number: "004/2026" })], 20) }),
    "GET /finance/reports/contracts-totals": () => ({ status: 200, body: { company_kind: "grain_merchant", groups: [aTotalsGroup()] } }),
    "GET /areas": () => ({ status: 200, body: pageOf([anArea()]) }),
    "GET /sectors": empty,
    "GET /member-names": empty,
    "GET /tasks/summary": () => ({ status: 200, body: { data: aSummary() } }),
    "GET /tasks": () => ({ status: 200, body: pageOf([aTask({ title: "Trocar lâmpada" })], 20) }),
    "GET /tickets": empty,
    "GET /input-purchases": empty,
    "GET /purchases": empty,
    "GET /audit/requests": empty,
    "GET /audit/change-records": empty,
  });
  await page.goto(path);
  await waitForHydration(page);
  await page.getByRole("group", { name: "Filtros da lista" }).waitFor();
}

const PARTNER_NOTE = /^Mostra os contratos em que /;

async function expectPartnerNote(page: Page, width: number) {
  const group = page.getByRole("group", { name: "Filtros da lista" });
  const note = page.getByText(PARTNER_NOTE);
  await expect(note).toBeVisible();
  await expect(group.getByText(PARTNER_NOTE)).toHaveCount(0);
  const next = page.getByRole("region", { name: "Totais dos contratos" });
  await next.waitFor();
  const groupBox = (await group.boundingBox())!;
  const nextBox = (await next.boundingBox())!;
  const noteBox = (await note.boundingBox())!;
  const together = nextBox.y - groupBox.y;
  console.log(`NOTE contracts w=${width} note=${Math.round(noteBox.height)} together=${Math.round(together)}`);
  if (width >= 1280) {
    expect(together).toBeLessThanOrEqual(124.5);
    expect(noteBox.height).toBeLessThanOrEqual(20.5);
  } else if (width >= 768) {
    expect(together).toBeLessThanOrEqual(192.5);
    expect(noteBox.height).toBeLessThanOrEqual(40.5);
  } else {
    expect(together).toBeLessThanOrEqual(232.5);
    expect(noteBox.height).toBeLessThanOrEqual(60.5);
  }
}

const SCREENS: [string, string, string][] = [
  ["contracts", "/comercial/contratos", "/comercial/contratos?situacao=todos&produto=00000000-0000-4000-8000-000000000001&parceiro=00000000-0000-4000-8000-000000000002"],
  ["tickets", "/balanca/tickets", "/balanca/tickets"],
  ["tasks", "/tarefas", "/tarefas"],
  ["purchases", "/comercial/compras", "/comercial/compras"],
  ["audit", "/auditoria/requisicoes", "/auditoria/requisicoes"],
];

for (const [name, path, filtered] of SCREENS) {
  test.describe(`6.26a budget ${name}`, () => {
    test(`default state`, { tag: "@visual" }, async ({ page }, info) => {
      await open(page, path);
      const box = (await page.getByRole("group", { name: "Filtros da lista" }).boundingBox())!;
      const width = page.viewportSize()!.width;
      console.log(`BUDGET ${name} default ${info.project.name} w=${width} h=${Math.round(box.height)}`);
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
      if (width >= 1280) expect(box.height).toBeLessThanOrEqual(40.5);
      else if (width >= 768) expect(box.height).toBeLessThanOrEqual(88.5);
      else expect(box.height).toBeLessThanOrEqual(96.5);
      if (name === "contracts") await expect(page.getByText(PARTNER_NOTE)).toHaveCount(0);
      await waitForAnimations(page);
      expect(await wcagViolations(page)).toEqual([]);
    });
    test(`filtered state`, async ({ page }, info) => {
      await open(page, filtered);
      const box = (await page.getByRole("group", { name: "Filtros da lista" }).boundingBox())!;
      const width = page.viewportSize()!.width;
      console.log(`BUDGET ${name} filtered ${info.project.name} w=${width} h=${Math.round(box.height)}`);
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
      if (width >= 1280) expect(box.height).toBeLessThanOrEqual(80.5);
      else if (width >= 768) expect(box.height).toBeLessThanOrEqual(128.5);
      else expect(box.height).toBeLessThanOrEqual(148.5);
      if (name === "contracts") await expectPartnerNote(page, width);
    });
  });
}

async function settled(page: Page, group: Locator): Promise<void> {
  await page.evaluate(() => document.fonts.ready);
  await waitForAnimations(page);
  let last = -1;
  await expect
    .poll(async () => {
      const height = (await group.boundingBox())?.height ?? -1;
      const same = height >= 0 && height === last;
      last = height;
      return same;
    })
    .toBe(true);
}

const PARTNER = "parceiro=00000000-0000-4000-8000-000000000002";
const PRODUCT = "produto=00000000-0000-4000-8000-000000000001";
const CHIP_SETS: [number, string][] = [
  [1, PARTNER],
  [4, `${PARTNER}&${PRODUCT}&tipo=sale&pagamento=term`],
  [5, `${PARTNER}&${PRODUCT}&tipo=sale&pagamento=term&corretor=00000000-0000-4000-8000-000000000002`],
];
const WIDTHS: [number, number][] = [[1920, 1080], [1440, 900], [1280, 720], [1024, 768], [768, 1024], [360, 800]];

function ceiling(width: number, chips: number): number {
  if (width >= 1280) return chips >= 5 ? 120.5 : 80.5;
  if (width >= 768) return chips >= 5 ? 208.5 : 168.5;
  return 148.5;
}

test.describe("6.26a measured heights contracts", () => {
  for (const [width, height] of WIDTHS) {
    test(`measure ${width}`, async ({ page }, info) => {
      test.skip(info.project.name !== "desktop", "measured once per viewport size");
      test.slow();
      await page.setViewportSize({ width, height });
      const group = page.getByRole("group", { name: "Filtros da lista" });
      const heights: string[] = [];
      const limits: boolean[] = [];
      await open(page, "/comercial/contratos");
      heights.push(`default=${Math.round((await group.boundingBox())!.height)}`);
      for (const [chips, query] of CHIP_SETS) {
        await page.goto(`/comercial/contratos?${query}`);
        await group.waitFor();
        await page.getByRole("list", { name: "Filtros aplicados" }).waitFor();
        await expect(page.getByRole("list", { name: "Filtros aplicados" })).not.toContainText("0000");
        await settled(page, group);
        const box = (await group.boundingBox())!;
        heights.push(`${chips}chips=${Math.round(box.height)}`);
        expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
        const clear = await page.getByRole("button", { name: "Limpar filtros" }).boundingBox();
        const first = await page.getByRole("list", { name: "Filtros aplicados" }).boundingBox();
        if (width >= 768) expect(clear!.y).toBeLessThan(first!.y + first!.height);
        limits.push(box.height <= ceiling(width, chips));
      }
      console.log(`MEASURE w=${width} ${heights.join(" ")}`);
      expect(limits).not.toContain(false);
    });
  }
});
