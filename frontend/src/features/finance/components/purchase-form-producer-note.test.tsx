import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { todayInBrasilia } from "@/lib/period";
import { seriousAxeViolations } from "@/test/axe";
import { aHarvest, aPartner, aProduct, aStockBalance, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { HARVEST_ID, PRODUCER_ID, SOY_ID, aBoardPrice, aPurchase, sacks } from "../test/factories";
import {
  answerNote,
  renderPage,
  serveBoardPrices,
  serveContract,
  serveContracts,
  serveHarvests,
  servePartners,
  serveProducts,
} from "../test/helpers";
import { FUNRURAL_ID, aProducerTax, producerWithholdings, serveProducerWithholdings } from "../test/withholdings";
import { PurchaseFormPage } from "./purchase-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const OTHER_PRODUCER_ID = "01920000-0000-7000-8000-0000000000f2";
const CONFIRM = "Confirmar que não haverá retenção de Funrural";
const REQUIRED = "Diga se a compra tem nota do produtor.";
const TO_CONFIRM = "Confirme que não haverá retenção de Funrural.";
const FUNRURAL = "Funrural · 1,63%";

type Sent = Record<string, unknown>;

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/\u00a0/g, " ");
}

function setup(refusal?: { message: string; field: string }) {
  servePartners([
    aPartner({ id: PRODUCER_ID, name: "Pedro", types: ["producer"] }),
    aPartner({ id: OTHER_PRODUCER_ID, name: "Marta", types: ["producer"] }),
  ]);
  serveProducts([aProduct({ id: SOY_ID })]);
  serveHarvests([aHarvest({ id: HARVEST_ID })]);
  serveBoardPrices(() => [aBoardPrice({ effective_at: `${todayInBrasilia()}T11:00:00Z`, price_per_sack: 6_000 })]);
  serveContracts(() => []);
  serveContract(() => null);
  serveProducerWithholdings((producerId) => producerWithholdings([aProducerTax()], { producer_id: producerId }));
  const bodies: Sent[] = [];
  server.use(
    http.get("/stock-balances", ({ response }) =>
      response(200).json({
        data: [aStockBalance({ owner_id: PRODUCER_ID, harvest_id: HARVEST_ID, quantity: sacks(600) })],
        meta: { page: 1, per_page: 100, total: 1 },
      }),
    ),
    http.post("/purchases", async ({ request, response }) => {
      bodies.push((await request.json()) as Sent);
      if (refusal) return response(422).json(errorBody("invalid", refusal.message, refusal.field));
      return response(201).json({ negative_balances: [], data: aPurchase() });
    }),
  );
  return bodies;
}

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

async function fillWithoutAnswer() {
  renderPage(<PurchaseFormPage />);
  await choose("Produtor", "Pedro");
  await choose("Produto", "Soja");
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
  await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "500");
  await screen.findByText(/^Lousa usada: R\$/);
  await screen.findByRole("checkbox", { name: FUNRURAL });
}

function summary(): string {
  const section = screen.getByRole("heading", { name: "Resumo" }).closest("section");
  if (!section) throw new Error("no summary");
  return plain(section);
}

const submit = () => userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));

describe("PurchaseFormPage: the producer's note", () => {
  beforeEach(() => resetNavigation());

  it("starts with no answer and asks for one before sending", async () => {
    const bodies = setup();
    await fillWithoutAnswer();
    const group = screen.getByRole("group", { name: "A compra tem nota do produtor?" });
    const answers = within(group).getAllByRole("radio");
    expect(answers).toHaveLength(3);
    for (const answer of answers) expect(answer).not.toBeChecked();
    await submit();
    expect(await within(group).findByText(REQUIRED)).toBeInTheDocument();
    await waitFor(() => expect(answers).toContain(document.activeElement));
    expect(bodies).toEqual([]);
  });

  it("registers a note yet to come as one with a note, showing what goes to the guide", async () => {
    const bodies = setup();
    await fillWithoutAnswer();
    await answerNote("Sim, a nota ainda vai chegar");
    await waitFor(() => expect(summary()).toContain("A pagar ao produtorR$ 29.511,00"));
    expect(summary()).toContain("Vai para a guia do governo: R$ 489,00.");
    await submit();
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ producer_note: "with_note", withholding_tax_ids: [FUNRURAL_ID] });
  });

  it("without a note hides the taxes, pays the gross, and saves only after the confirmation", async () => {
    const bodies = setup();
    await fillWithoutAnswer();
    await answerNote("Não tem nota");
    expect(screen.queryByRole("heading", { name: "Impostos retidos" })).not.toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: FUNRURAL })).not.toBeInTheDocument();
    expect(plain(screen.getByText(/^O produtor recebe/, { ignore: "[role=status]" }))).toBe(
      "O produtor recebe o valor cheio da compra: R$ 30.000,00. Nada vai para a guia do governo.",
    );
    expect(summary()).toContain("A pagar ao produtorR$ 30.000,00");
    expect(summary()).toContain("Nada vai para a guia do governo.");
    expect(summary()).not.toContain("Funrural (");

    await submit();
    expect(await screen.findByText(TO_CONFIRM)).toBeInTheDocument();
    const confirm = screen.getByRole("button", { name: CONFIRM });
    await waitFor(() => expect(confirm).toHaveFocus());
    expect(confirm).toHaveAccessibleDescription(expect.stringContaining(TO_CONFIRM));
    expect(await seriousAxeViolations()).toEqual([]);
    expect(bodies).toEqual([]);

    await userEvent.click(confirm);
    expect(confirm).toHaveAttribute("aria-pressed", "true");
    await waitFor(() => expect(screen.queryByText(TO_CONFIRM)).not.toBeInTheDocument());
    await submit();
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ producer_note: "without_note", withholding_tax_ids: [] });
  });

  it("forgets the confirmation when the answer changes and brings the taxes back", async () => {
    const bodies = setup();
    await fillWithoutAnswer();
    await answerNote("Não tem nota");
    await userEvent.click(screen.getByRole("button", { name: CONFIRM }));
    await answerNote("Sim, a nota já está aqui");
    expect(screen.getByRole("checkbox", { name: FUNRURAL })).toBeChecked();
    expect(screen.queryByRole("button", { name: CONFIRM })).not.toBeInTheDocument();
    await answerNote("Não tem nota");
    expect(screen.getByRole("button", { name: CONFIRM })).toHaveAttribute("aria-pressed", "false");
    await submit();
    expect(await screen.findByText(TO_CONFIRM)).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("forgets the confirmation when the producer changes, and asks for it again", async () => {
    const bodies = setup();
    await fillWithoutAnswer();
    await answerNote("Não tem nota");
    await userEvent.click(screen.getByRole("button", { name: CONFIRM }));
    await choose("Produtor", "Marta");
    expect(screen.getByRole("radio", { name: "Não tem nota" })).toBeChecked();
    expect(screen.getByRole("button", { name: CONFIRM })).toHaveAttribute("aria-pressed", "false");
    await submit();
    expect(await screen.findByText(TO_CONFIRM)).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("closes the parcelas on the gross without a note", async () => {
    const bodies = setup();
    await fillWithoutAnswer();
    await userEvent.click(screen.getByRole("radio", { name: "Parcelar" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("29.511,00"));
    await answerNote("Não tem nota");
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("30.000,00"));
    await userEvent.click(screen.getByRole("button", { name: CONFIRM }));
    await submit();
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ installments: [{ due_on: todayInBrasilia(), amount: 3_000_000 }] });
  });

  it("says what happens before there is a price", async () => {
    setup();
    await fillWithoutAnswer();
    await userEvent.click(screen.getByRole("radio", { name: "Definir depois" }));
    await answerNote("Não tem nota");
    expect(
      screen.getByText(
        "O produtor recebe o valor cheio da compra, calculado quando houver preço e quantidade. Nada vai para a guia do governo.",
      ),
    ).toBeInTheDocument();
    expect(summary()).not.toContain("O valor retido é calculado");
  });

  it("asks again for the next purchase", async () => {
    const bodies = setup();
    await fillWithoutAnswer();
    await answerNote("Não tem nota");
    await userEvent.click(screen.getByRole("button", { name: CONFIRM }));
    const [another] = screen.getAllByRole("button", { name: "Registrar e adicionar outra" });
    if (!another) throw new Error("no button");
    await userEvent.click(another);
    await waitFor(() => expect(bodies).toHaveLength(1));
    await screen.findByText("Compra registrada. Formulário limpo.");
    expect(screen.getByRole("radio", { name: "Não tem nota" })).not.toBeChecked();
    expect(screen.queryByRole("button", { name: CONFIRM })).not.toBeInTheDocument();
  });

  it("puts the API's refusal of the answer under the question", async () => {
    setup({ message: "Diga se há nota.", field: "producer_note" });
    await fillWithoutAnswer();
    await answerNote();
    await submit();
    const group = screen.getByRole("group", { name: "A compra tem nota do produtor?" });
    expect(await within(group).findByText("Diga se há nota.")).toBeInTheDocument();
  });
});
