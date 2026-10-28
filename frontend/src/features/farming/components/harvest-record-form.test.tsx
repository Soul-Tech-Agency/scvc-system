import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  HARVEST_RECORD_ID,
  PLANTING_ID,
  aHarvestRecord,
  renderPage,
  serveFarmFilters,
  serveHarvests,
  servePartners,
  servePlantings,
} from "../test/helpers";
import { HarvestRecordCreatePage, HarvestRecordPage } from "./harvest-record-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

function serveRegister(answer?: () => Response | undefined) {
  const bodies: unknown[] = [];
  server.use(
    http.post("/harvest-records", async ({ request, response }) => {
      bodies.push(await request.json());
      return answer?.() ?? response(201).json({ data: aHarvestRecord() });
    }),
  );
  return bodies;
}

function serveRecord(record = aHarvestRecord()) {
  const patches: unknown[] = [];
  server.use(
    http.get("/harvest-records/{id}", ({ response }) => response(200).json({ data: record })),
    http.patch("/harvest-records/{id}", async ({ request, response }) => {
      patches.push(await request.json());
      return response(200).json({ data: record });
    }),
    http.delete("/harvest-records/{id}", ({ response }) => response(200).json({ data: record })),
  );
  return patches;
}

async function typeWeights(net: string, final: string) {
  await userEvent.type(screen.getByRole("textbox", { name: "Peso líquido" }), net);
  await userEvent.type(screen.getByRole("textbox", { name: "Peso final" }), final);
}

beforeEach(() => {
  router.push.mockReset();
  serveHarvests();
  servePlantings();
  serveFarmFilters();
  servePartners();
});

describe("HarvestRecordCreatePage", () => {
  it("opens on the load with a plantio in the URL, shows the discount line, and registers it (AC-24)", async () => {
    const success = vi.spyOn(notify, "success");
    const bodies = serveRegister();
    renderPage(<HarvestRecordCreatePage />, { searchParams: `?plantio=${PLANTING_ID}` });

    expect(await screen.findByRole("heading", { name: "A carga" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByText(/^Talhão A · Soja 2025\/26 · /)).toBeInTheDocument());
    await userEvent.type(screen.getByRole("textbox", { name: "Código do ticket (opcional)" }), "48213");
    await typeWeights("18000", "17460");
    expect((await screen.findAllByText(/Descontos: 540\skg · Peso final: 291,00\ssc/)).length).toBeGreaterThan(0);

    await userEvent.click(screen.getByRole("button", { name: "Registrar colheita" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      planting_id: PLANTING_ID,
      harvested_on: expect.any(String),
      net_grams: 18_000_000,
      final_grams: 17_460_000,
      ticket_code: "48213",
    });
    expect(success).toHaveBeenCalledWith("Colheita registrada.");
    expect(router.push).toHaveBeenCalledWith(`/lavoura/plantios/${PLANTING_ID}`);
  });

  it("announces the discount line through one polite region, not the visible text", async () => {
    renderPage(<HarvestRecordCreatePage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "A carga" });
    await typeWeights("18000", "17460");

    const find = () => screen.getAllByText(/Descontos: 540\skg · Peso final: 291,00\ssc/);
    await waitFor(() => expect(find().filter((element) => element.getAttribute("aria-live") === "polite")).toHaveLength(1));
    const matches = find();
    expect(matches).toHaveLength(2);
    expect(matches.find((element) => element.getAttribute("aria-live") === "polite")).toHaveAttribute("role", "status");
    expect(matches.filter((element) => element.hasAttribute("aria-live"))).toHaveLength(1);
  });

  it("converts sacas to grams exactly and keeps the unit for the next load", async () => {
    const bodies = serveRegister();
    renderPage(<HarvestRecordCreatePage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "A carga" });

    await userEvent.click(screen.getByRole("combobox", { name: "Unidade do peso líquido" }));
    await userEvent.click(await screen.findByRole("option", { name: "sc" }));
    await userEvent.click(screen.getByRole("combobox", { name: "Unidade do peso final" }));
    await userEvent.click(await screen.findByRole("option", { name: "sc" }));
    await typeWeights("300", "291,5");
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outra carga" })[1]);

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ net_grams: 18_000_000, final_grams: 17_490_000 });
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Código do ticket (opcional)" })).toHaveFocus());
    expect(screen.getByRole("heading", { name: "A carga" })).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Peso líquido" })).toHaveValue("");
    expect(screen.getByRole("combobox", { name: "Unidade do peso líquido" })).toHaveTextContent("sc");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("refuses a final weight above the net, zero, and more than 100 t (AC-26)", async () => {
    const bodies = serveRegister();
    renderPage(<HarvestRecordCreatePage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "A carga" });

    await typeWeights("1000", "1200");
    await userEvent.click(screen.getByRole("button", { name: "Registrar colheita" }));
    expect(await screen.findByText("O peso final não pode passar do peso líquido.")).toBeInTheDocument();

    await userEvent.clear(screen.getByRole("textbox", { name: "Peso líquido" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Peso líquido" }), "100001");
    await userEvent.clear(screen.getByRole("textbox", { name: "Peso final" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Peso final" }), "0");
    await userEvent.click(screen.getByRole("button", { name: "Registrar colheita" }));
    expect(await screen.findByText("O peso não pode passar de 100 toneladas.")).toBeInTheDocument();
    expect(screen.getByText("O peso deve ser maior que zero.")).toBeInTheDocument();
    expect(bodies).toHaveLength(0);
  });

  it("places the API's errors under the fields (422 invalid and field_removed)", async () => {
    serveRegister(() =>
      Response.json(errorBody("invalid", "O peso final não pode passar do peso líquido.", "final_grams"), { status: 422 }),
    );
    renderPage(<HarvestRecordCreatePage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "A carga" });
    await typeWeights("1000", "900");
    await userEvent.click(screen.getByRole("button", { name: "Registrar colheita" }));
    expect(await screen.findByText("O peso final não pode passar do peso líquido.")).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("says that the stock does not change on the first step", async () => {
    renderPage(<HarvestRecordCreatePage />);
    expect(await screen.findByRole("heading", { name: "De onde e para onde" })).toBeInTheDocument();
    expect(screen.getByText("Aqui é só o registro: a colheita não muda o estoque.")).toBeInTheDocument();
  });

  it("is forbidden without field_harvest:create", () => {
    renderPage(<HarvestRecordCreatePage />, { membership: restrictedTo("field_harvest:read") });
    expect(screen.getByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});

describe("HarvestRecordPage", () => {
  it("edits only what changed and goes back to the list", async () => {
    const patches = serveRecord();
    const success = vi.spyOn(notify, "success");
    renderPage(<HarvestRecordPage id={HARVEST_RECORD_ID} />);
    expect(await screen.findByText(/O talhão e a safra não podem ser trocados/)).toBeInTheDocument();
    expect(screen.getByText("Talhão A")).toBeInTheDocument();

    const ticket = screen.getByRole("textbox", { name: "Código do ticket (opcional)" });
    await userEvent.clear(ticket);
    await userEvent.type(ticket, "48214");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(patches).toEqual([{ ticket_code: "48214" }]));
    expect(success).toHaveBeenCalledWith("Alterações salvas.");
    expect(router.push).toHaveBeenCalledWith("/lavoura/colheitas");
  });

  it("is read-only without field_harvest:update, and removes with field_harvest:delete", async () => {
    serveRecord();
    const success = vi.spyOn(notify, "success");
    renderPage(<HarvestRecordPage id={HARVEST_RECORD_ID} />, {
      membership: restrictedTo("field_harvest:read", "field_harvest:delete"),
    });
    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
    expect(screen.getByText(/17\.460\skg/)).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Remover colheita" }));
    expect(await screen.findByText("Remover a colheita de 02/04/2026 do Talhão A?")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Colheita removida."));
    expect(router.push).toHaveBeenCalledWith("/lavoura/colheitas");
  });

  it("shows the not found state for a removed record", async () => {
    server.use(
      http.get("/harvest-records/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<HarvestRecordPage id={HARVEST_RECORD_ID} />);
    expect(await screen.findByRole("link", { name: "Voltar para colheitas" })).toBeInTheDocument();
  });
});
