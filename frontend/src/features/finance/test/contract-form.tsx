import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect } from "vitest";

import type { components } from "@/lib/api/schema";
import { addDays, todayInBrasilia } from "@/lib/period";
import { aHarvest, aPartner, aProduct } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { BROKER_ID, BUYER_ID, CONTRACT_ID, HARVEST_ID, PRODUCER_ID, SOY_ID, aContract } from "./factories";
import { serveHarvests, serveNextNumbers, servePartners, serveProducts, serveQualityStandards } from "./helpers";

type HarvestData = components["schemas"]["HarvestData"];
type QualityStandardData = components["schemas"]["QualityStandardData"];

export const TODAY = todayInBrasilia();
export const CURRENT_HARVEST = aHarvest({
  id: HARVEST_ID,
  name: "Soja 2026/27",
  starts_on: addDays(TODAY, -30),
  ends_on: addDays(TODAY, 120),
});

export const STEP_NAMES = {
  about: "O contrato",
  price: "Quantidade e preço",
  payment: "Pagamento",
  delivery: "Entrega",
  barter: "Troca por insumos (opcional)",
  saleExtras: "Corretor e classificação (opcional)",
  purchaseExtras: "Corretor (opcional)",
};

export function setupContractForm({
  harvests = [CURRENT_HARVEST],
  numbers = { sale: "004/2026", purchase: "012/2026" },
  standards = [],
}: {
  harvests?: HarvestData[];
  numbers?: Partial<Record<"sale" | "purchase", string>>;
  standards?: QualityStandardData[];
} = {}) {
  servePartners([
    aPartner({ id: BUYER_ID, name: "Empresa B", types: ["customer"] }),
    aPartner({ id: PRODUCER_ID, name: "Produtor A" }),
    aPartner({ id: BROKER_ID, name: "Vinicius", types: ["broker"] }),
  ]);
  serveProducts([aProduct({ id: SOY_ID })]);
  serveHarvests(harvests);
  const suggestions = serveNextNumbers(numbers);
  const standardsServed = serveQualityStandards(standards);
  const bodies: Record<string, unknown>[] = [];
  server.use(
    http.get("/input-purchases", ({ response }) =>
      response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
    ),
    http.post("/contracts", async ({ request, response }) => {
      const body = (await request.json()) as Record<string, unknown>;
      bodies.push(body);
      const number = typeof body.number === "string" ? body.number : "005/2026";
      return response(201).json({ data: aContract({ id: CONTRACT_ID, number }) });
    }),
  );
  return { bodies, suggestions, standards: standardsServed };
}

export function stepHeading(name: string) {
  return screen.findByRole("heading", { level: 2, name });
}

export async function continueTo(name: string) {
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  if (name === STEP_NAMES.delivery) {
    const heading = (step: string) => screen.queryByRole("heading", { level: 2, name: step });
    await waitFor(() => expect(heading(STEP_NAMES.barter) ?? heading(name)).not.toBeNull());
    if (heading(STEP_NAMES.barter)) await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  }
  await stepHeading(name);
}

export async function choose(field: string | RegExp, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

export async function fillAbout(kind: "Compra" | "Venda") {
  await stepHeading(STEP_NAMES.about);
  await userEvent.click(screen.getByRole("radio", { name: kind }));
  await choose(kind === "Compra" ? "Produtor" : "Comprador", kind === "Compra" ? "Produtor A" : "Empresa B");
  await choose("Produto", "Soja");
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
}

export async function fillFixedPrice(quantity = "500", price = "6000") {
  await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), quantity);
  await userEvent.type(screen.getByRole("textbox", { name: "Preço por saca" }), price);
}

export async function reachExtras(kind: "Compra" | "Venda") {
  await fillAbout(kind);
  await continueTo(STEP_NAMES.price);
  await fillFixedPrice();
  await continueTo(STEP_NAMES.payment);
  await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
  await continueTo(STEP_NAMES.delivery);
  await continueTo(kind === "Venda" ? STEP_NAMES.saleExtras : STEP_NAMES.purchaseExtras);
}
