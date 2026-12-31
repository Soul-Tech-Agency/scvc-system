import { expect, type Page } from "@playwright/test";

import {
  aDiscountAlias,
  aParticipantAlias,
  aProductAlias,
  aScale,
  aTicket,
  aTicketDiscount,
  aTicketParticipant,
  aTicketProduct,
} from "@/features/weighing/test/factories";
import {
  aCompany,
  aHarvest,
  aMember,
  aPartner,
  aProduct,
  aStockBalance,
  aUser,
  errorBody,
  pageOf,
} from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import {
  farm,
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

export const user = aUser();

export const clerk = aCompany({
  id: "c3",
  name: "Cerealista Restrita",
  membership: { member_id: "m3", role: "restricted", permissions: ["ticket:read", "scale:read"], effective_permissions: ["ticket:read", "scale:read"] },
});
export const noTickets = aCompany({
  id: "c4",
  name: "Cerealista Sem Acesso",
  membership: { member_id: "m4", role: "restricted", permissions: ["partner:read"], effective_permissions: ["partner:read"] },
});

export const matriz = aScale({ id: "s1", responsible_user_id: user.id, responsible_name: user.name });
export const filial = aScale({ id: "s2", name: "Balança da filial", last_ticket_at: null });
export const porto = aScale({
  id: "s3",
  name: "Balança do porto",
  responsible_user_id: "01960000-0000-7000-8000-0000000000ff",
  responsible_name: null,
});

const correction = {
  corrected_at: "2026-10-14T17:40:00Z",
  user_id: "u2",
  user_name: "Ana Souza",
  reason: "Placa digitada errada",
  fields: ["tractor_plate", "trailer_plates"],
};

export const posted = aTicket({ id: "t1", corrected: true, corrections: [correction], harvest_id: "h1", harvest_name: "Soja 2025/26" });
export const awaiting = aTicket({
  id: "t2",
  scale_code: "48212",
  direction: "outbound",
  stock_status: "awaiting_links",
  stock_movement_id: null,
  alerted_at: "2026-10-15T13:00:00Z",
  product: aTicketProduct({ product_id: null, product_name: null }),
  participants: [aTicketParticipant({ name: "Magno", partner_id: null, partner_name: null })],
});
export const rejected = aTicket({
  id: "t3",
  scale_code: "48210",
  stock_status: "rejected",
  stock_rejection: "insufficient_stock",
  stock_movement_id: null,
  direction: "outbound",
});
export const reverted = aTicket({ id: "t4", scale_code: "48209", stock_status: "reverted", stock_movement_id: null });
export const requested = aTicket({ id: "t5", scale_code: "48208", stock_status: "requested", stock_movement_id: null });
export const skipped = aTicket({
  id: "t6",
  scale_code: "48207",
  stock_status: "skipped",
  stock_movement_id: null,
  third_party: true,
  tractor_plate: null,
  trailer_plates: [],
  product: null,
  participants: [],
  discounts: [],
});
export const fuel = aTicket({
  id: "t7",
  scale_code: "48206",
  product: aTicketProduct({ product_category: "fuel", product_subcategory: "diesel_s10", product_unit: "liter" }),
  discounts: [aTicketDiscount({ name: null, measured_value: null, discount_percentage: null })],
});
export const tickets = [posted, awaiting, rejected, reverted, requested, skipped, fuel];

export const magno = aParticipantAlias({ id: "a15" });
export const joao = aParticipantAlias({
  id: "a8",
  external_id: "8",
  name: "João da Silva",
  partner_id: "p1",
  partner_name: "João da Silva",
});
export const milho = aProductAlias({ id: "a3" });
export const soja = aProductAlias({
  id: "a1",
  external_id: "1",
  name: "SOJA",
  product_id: "p9",
  product_name: "Soja",
  product_category: "grain",
  product_subcategory: "soybean",
  product_unit: "kilogram",
});
export const umidade = aDiscountAlias();

export const notFound = () => ({ status: 404, body: errorBody("not_found", "Registro não encontrado.") });

export function weighing(extra: Handlers = {}): Handlers {
  return {
    ...signedIn({ companies: [owner, farm, clerk, noTickets] }),
    "GET /scales": () => ({ status: 200, body: pageOf([matriz, filial, porto]) }),
    "GET /scales/*": (_request, [id]) => {
      const scale = [matriz, filial, porto].find((each) => each.id === id);
      return scale ? { status: 200, body: { data: scale } } : notFound();
    },
    "GET /scale-program": () => ({ status: 200, body: { data: { status: "not_configured" } } }),
    "GET /members": () => ({
      status: 200,
      body: pageOf([
        aMember({ id: "m1", user_id: user.id, name: user.name, role: "owner", permissions: [] }),
        aMember({ permissions: ["ticket:read"] }),
      ]),
    }),
    "GET /tickets": (request) => {
      const query = new URL(request.url()).searchParams;
      if (query.get("per_page") === "1") {
        return { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0 } } };
      }
      return { status: 200, body: pageOf(tickets, 20) };
    },
    "GET /tickets/*": (_request, [id]) => {
      const ticket = tickets.find((each) => each.id === id);
      return ticket ? { status: 200, body: { data: ticket } } : notFound();
    },
    "GET /tickets/*/links": () => ({ status: 200, body: { data: [] } }),
    "GET /invoices": () => ({ status: 200, body: pageOf([], 1) }),
    "GET /sales": () => ({ status: 200, body: pageOf([]) }),
    "GET /participant-aliases": () => ({ status: 200, body: pageOf([magno, joao], 20) }),
    "GET /participant-aliases/*": () => ({ status: 200, body: { data: magno } }),
    "GET /product-aliases": () => ({ status: 200, body: pageOf([milho, soja], 20) }),
    "GET /product-aliases/*": () => ({ status: 200, body: { data: milho } }),
    "GET /discount-aliases": () => ({ status: 200, body: pageOf([umidade], 20) }),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ id: "p1" }), aPartner({ id: "p7", name: "Pedro Transportes" })], 20) }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ id: "p1" }) } }),
    "GET /products": () => ({ status: 200, body: pageOf([aProduct({ id: "p1", name: "Milho" }), aProduct({ id: "d1", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" })], 20) }),
    "GET /products/*": () => ({ status: 200, body: { data: aProduct({ id: "p1", name: "Milho" }) } }),
    "GET /harvests": () => ({
      status: 200,
      body: pageOf([aHarvest({ id: "h2", name: "Milho 2026", crop: "corn" }), aHarvest({ id: "h1", name: "Milho 2025", crop: "corn" })], 100),
    }),
    "GET /stock-balances": (request) => ({
      status: 200,
      body:
        new URL(request.url()).searchParams.get("negative") === "true"
          ? pageOf([], 1)
          : pageOf([aStockBalance({ harvest_id: "h2", quantity: 12_500_000 })], 100),
    }),
    ...extra,
  };
}

export async function openAs(
  page: Page,
  path: string,
  handlers: Handlers = weighing(),
  companyId: string = owner.id,
): Promise<string[]> {
  await storeActiveCompany(page, companyId);
  const calls = await mockApi(page, handlers);
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

export async function expectAccessible(page: Page) {
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

export const widthOf = (page: Page) => page.viewportSize()?.width ?? 1280;
export const isPhone = (page: Page) => widthOf(page) < 768;
export const isTablet = (page: Page) => widthOf(page) >= 768 && widthOf(page) < 1024;
export const isDesktop = (page: Page) => widthOf(page) >= 1024;
