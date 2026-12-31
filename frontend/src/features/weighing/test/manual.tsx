import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import type { ReactElement } from "react";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { accountKeys } from "@/lib/account/keys";
import type { components } from "@/lib/api/schema";
import { aHarvest, aPartner, aPartnerDetail, aPartnerListItem, aProduct, aUser, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient, renderInCompany } from "@/test/render";

import type { DuplicateCheck, DuplicateCheckBody, ManualInfo, ManualTicketBody } from "../lib/manual-ticket";
import { ME_ID, aTicket, aTicketParticipant, aTicketProduct, type TicketFixture } from "./factories";
import { activeCompany } from "./helpers";

type TicketData = components["schemas"]["TicketData"];
type ProductData = components["schemas"]["ProductData"];
type PartnerData = components["schemas"]["PartnerData"];
type HarvestData = components["schemas"]["HarvestData"];

export const manualHttp = http;

export const MANUAL_TICKET_ID = "01960000-0000-7000-8000-000000000e77";

export const soja = aProduct({ id: "01960000-0000-7000-8000-0000000000d1", name: "Soja" });
export const adubo = aProduct({
  id: "01960000-0000-7000-8000-0000000000d2",
  name: "Adubo",
  category: "fertilizer",
  subcategory: "npk",
  unit: "kilogram",
});
export const diesel = aProduct({
  id: "01960000-0000-7000-8000-0000000000d3",
  name: "Diesel",
  category: "fuel",
  subcategory: "diesel_s10",
  unit: "liter",
});
export const joao = aPartner({ id: "01960000-0000-7000-8000-000000000a91", name: "João da Silva" });
export const magno = aPartner({ id: "01960000-0000-7000-8000-000000000a92", name: "Magno Antonio" });
export const safra = aHarvest({ id: "01960000-0000-7000-8000-0000000000f1", name: "Soja 2026/27", starts_on: "2026-09-01", ends_on: "2099-04-30" });

export function aManualInfo(overrides: Partial<ManualInfo> = {}): ManualInfo {
  return {
    number: 12,
    reason: "other_scale",
    reason_text: null,
    source_document: "8841",
    created_by_user_id: ME_ID,
    created_by_name: "Lauro Tavares",
    via_assistant: false,
    ...overrides,
  };
}

export function aManualTicket(
  overrides: TicketFixture = {},
  manual: Partial<ManualInfo> = {},
): TicketData {
  return {
    ...aTicket({
      id: MANUAL_TICKET_ID,
      scale_id: "01960000-0000-7000-8000-000000000b99",
      scale_name: null,
      scale_responsible_name: null,
      scale_responsible_user_id: null,
      scale_code: "M-12",
      external_id: "M-12",
      discounts: [],
      discount_weight_kg: "0",
      final_weight_kg: "18000",
      stock_weight_kg: "18000",
      first_weighing_at: "2026-12-15T12:12:00Z",
      second_weighing_at: "2026-12-15T12:12:00Z",
      trailer_plates: ["DEF2G34"],
      product: aTicketProduct({
        name: null,
        external_id: null,
        product_id: soja.id,
        product_name: "Soja",
        product_subcategory: "soybean",
      }),
      participants: [aTicketParticipant({ name: null, external_id: null })],
      created_at: "2026-12-15T12:20:00Z",
      ...overrides,
    }),
    origin: "manual",
    manual: aManualInfo(manual),
  };
}

export type ManualServed = {
  created: ManualTicketBody[];
  checks: DuplicateCheckBody[];
};

export function serveRecords({
  products = [soja, adubo, diesel],
  partners = [joao, magno],
  harvests = [safra],
}: { products?: ProductData[]; partners?: PartnerData[]; harvests?: HarvestData[] } = {}) {
  server.use(
    http.get("/products", ({ response }) => response(200).json(pageOf(products))),
    http.get("/products/{id}", ({ params, response }) => {
      const product = products.find((each) => each.id === params.id);
      return product ? response(200).json({ data: product }) : response(404).json(errorBody("not_found", "Registro não encontrado."));
    }),
    http.get("/partners", ({ response }) => response(200).json(pageOf(partners.map(aPartnerListItem)))),
    http.get("/partners/{id}", ({ params, response }) => {
      const partner = partners.find((each) => each.id === params.id);
      return partner ? response(200).json({ data: aPartnerDetail(partner) }) : response(404).json(errorBody("not_found", "Registro não encontrado."));
    }),
    http.get("/harvests", ({ request, response }) => {
      const crop = new URL(request.url).searchParams.get("crop");
      return response(200).json(pageOf(harvests.filter((each) => !crop || each.crop === crop)));
    }),
    http.get("/harvests/{id}", ({ params, response }) => {
      const harvest = harvests.find((each) => each.id === params.id);
      return harvest ? response(200).json({ data: harvest }) : response(404).json(errorBody("not_found", "Registro não encontrado."));
    }),
  );
}

export function serveManual({
  answer = () => ({ status: 201, ticket: aManualTicket() }),
  duplicates = () => ({ count: 0 }),
}: {
  answer?: (body: ManualTicketBody, call: number) =>
    | { status: 201; ticket: TicketData }
    | { status: 403 | 404 | 422; code: string; message: string; field?: string };
  duplicates?: (body: DuplicateCheckBody) => DuplicateCheck;
} = {}): ManualServed {
  const served: ManualServed = { created: [], checks: [] };
  server.use(
    manualHttp.post("/manual-tickets", async ({ request, response }) => {
      const body = await request.json();
      served.created.push(body);
      const result = answer(body, served.created.length);
      if (result.status === 201) return response(201).json({ data: result.ticket });
      return response(result.status).json(errorBody(result.code, result.message, result.field));
    }),
    manualHttp.post("/manual-tickets/duplicate-check", async ({ request, response }) => {
      const body = await request.json();
      served.checks.push(body);
      return response(200).json({ data: duplicates(body) });
    }),
  );
  return served;
}

export function renderManual(
  ui: ReactElement,
  {
    membership,
    searchParams = "",
    onUrlUpdate,
  }: { membership?: ActiveCompany["membership"]; searchParams?: string; onUrlUpdate?: OnUrlUpdateFunction } = {},
) {
  const queryClient = createTestQueryClient();
  queryClient.setQueryData(accountKeys.me(), aUser({ id: ME_ID, name: "Lauro Tavares" }));
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      {ui}
    </NuqsTestingAdapter>,
    { company: activeCompany, queryClient, ...(membership ? { membership } : {}) },
  );
}

export function stepHeading(name: string) {
  return screen.findByRole("heading", { level: 2, name });
}

export async function next(heading: string) {
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  await stepHeading(heading);
}

export async function pick(combobox: string, option: RegExp) {
  await userEvent.click(await screen.findByRole("combobox", { name: combobox }));
  await userEvent.click(await screen.findByRole("option", { name: option }));
}

export async function fillStepOne({
  direction = "Entrada",
  product = /Soja/,
  producer = /João da Silva/,
  plate = "ABC1D23",
} = {}) {
  await stepHeading("O ticket");
  await userEvent.click(screen.getByRole("radio", { name: direction }));
  await pick("Produto", product);
  await pick("Produtor", producer);
  await userEvent.type(screen.getByRole("textbox", { name: "Placa do cavalo" }), plate);
}

export async function fillStepTwo({ gross = "32500", tare = "14500", time = "09:12" } = {}) {
  await userEvent.type(screen.getByRole("textbox", { name: "Peso bruto" }), gross);
  await userEvent.type(screen.getByRole("textbox", { name: "Tara" }), tare);
  await userEvent.type(screen.getByRole("textbox", { name: "Hora da 2ª pesagem" }), time);
}

const MORE_DATA = /^Mais dados \(opcional\)/;

export function moreData() {
  return screen.getByRole("button", { name: MORE_DATA });
}

export async function openMoreData() {
  const trigger = await screen.findByRole("button", { name: MORE_DATA });
  if (trigger.getAttribute("aria-expanded") === "false") await userEvent.click(trigger);
}

export async function chooseReason(reason: string) {
  await openMoreData();
  await userEvent.click(screen.getByRole("radio", { name: reason }));
}

export async function reachReview(
  options: { gross?: string; plate?: string; direction?: string; reason?: string } = {},
) {
  await fillStepOne({ direction: options.direction, plate: options.plate });
  await next("As pesagens");
  await fillStepTwo({ gross: options.gross });
  if (options.reason) await chooseReason(options.reason);
  await next("Conferir");
}
