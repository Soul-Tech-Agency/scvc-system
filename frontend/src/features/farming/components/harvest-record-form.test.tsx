import { act, configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aHarvest } from "@/test/factories";

import {
  HARVEST_ID,
  HARVEST_RECORD_ID,
  LOAD_ERROR,
  PLANTING_ID,
  aHarvestRecord,
  aPlanting,
  holdPlanting,
  leaveWindowAndComeBack,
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

  it("says that a ticket the cerealista typed by hand has a number of its own, not the paper's", async () => {
    renderPage(<HarvestRecordCreatePage />, { searchParams: `?plantio=${PLANTING_ID}` });

    expect(await screen.findByRole("textbox", { name: "Código do ticket (opcional)" })).toHaveAccessibleDescription(
      "O número que está no ticket da cerealista. Um ticket que ela digitou à mão tem número próprio, que começa com M, diferente do papel.",
    );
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

  it("asks to confirm from 60 t: Voltar sends nothing, confirming saves once", async () => {
    const bodies = serveRegister();
    renderPage(<HarvestRecordCreatePage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "A carga" });
    await typeWeights("60000", "58000");

    await userEvent.click(screen.getByRole("button", { name: "Registrar colheita" }));
    const dialog = await screen.findByRole("alertdialog", { name: /Confirmar o peso líquido de 60\.000\skg\?/ });
    expect(dialog).toHaveTextContent(/São 1\.000,00\ssc/);
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(bodies).toHaveLength(0);
    expect(screen.getByRole("textbox", { name: "Peso líquido" })).toHaveValue("60000");

    await userEvent.click(await screen.findByRole("button", { name: "Registrar colheita" }));
    await userEvent.click(await screen.findByRole("button", { name: "Confirmar e registrar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(bodies).toHaveLength(1);
    expect(bodies[0]).toMatchObject({ net_grams: 60_000_000, weight_confirmed: true });
  });

  it("does not ask below 60 t", async () => {
    const bodies = serveRegister();
    renderPage(<HarvestRecordCreatePage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "A carga" });
    await typeWeights("59999", "58000");
    await userEvent.click(screen.getByRole("button", { name: "Registrar colheita" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).not.toHaveProperty("weight_confirmed");
  });

  it("shows the colheita that already has the ticket and saves it only when confirmed", async () => {
    const message =
      "O ticket 48213 já está em outra colheita: 02/04/2026, Talhão B, 18.000 kg de peso líquido. Confirme para salvar assim mesmo.";
    let asked = false;
    const bodies = serveRegister(() => {
      if (asked) return undefined;
      asked = true;
      return Response.json(errorBody("ticket_code_confirmation_required", message, "ticket_code"), { status: 422 });
    });
    renderPage(<HarvestRecordCreatePage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "A carga" });
    await userEvent.type(screen.getByRole("textbox", { name: "Código do ticket (opcional)" }), "48213");
    await typeWeights("18000", "17460");
    await userEvent.click(screen.getByRole("button", { name: "Registrar colheita" }));

    const dialog = await screen.findByRole("alertdialog", { name: "Este ticket já está em outra colheita" });
    expect(dialog).toHaveTextContent(message);
    await userEvent.click(screen.getByRole("button", { name: "Confirmar e registrar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(bodies).toHaveLength(2);
    expect(bodies[0]).not.toHaveProperty("ticket_code_confirmed");
    expect(bodies[1]).toMatchObject({ ticket_code: "48213", ticket_code_confirmed: true });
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

  it("offers the talhões of the chosen safra and clears the talhão when the safra changes", async () => {
    const corn = aHarvest({ id: "h2", name: "Milho 2026", crop: "corn", starts_on: "2026-02-01", ends_on: "2026-08-30" });
    serveHarvests([aHarvest({ id: HARVEST_ID, name: "Soja 2025/26" }), corn]);
    servePlantings([aPlanting(), aPlanting({ id: "p2", harvest_id: "h2", harvest_name: "Milho 2026", crop: "corn" })]);
    renderPage(<HarvestRecordCreatePage />, { searchParams: `?safra=${HARVEST_ID}` });

    expect(await screen.findByRole("heading", { name: "De onde e para onde" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    await userEvent.click(screen.getByRole("combobox", { name: "Talhão" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Talhão A/ }));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Talhão" })).toHaveTextContent("Talhão A"));

    await userEvent.click(screen.getByRole("combobox", { name: "Safra" }));
    await userEvent.click(await screen.findByRole("option", { name: /Milho 2026/ }));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Milho 2026"));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Talhão" })).not.toHaveTextContent("Talhão A"));
  });

  it("starts on the safra of ?safra=, and ?plantio wins over it", async () => {
    const corn = aHarvest({ id: "h2", name: "Milho 2026", crop: "corn", starts_on: "2026-02-01", ends_on: "2026-08-30" });
    serveHarvests([aHarvest({ id: HARVEST_ID, name: "Soja 2025/26" }), corn]);
    servePlantings([aPlanting(), aPlanting({ id: "p2", harvest_id: "h2", harvest_name: "Milho 2026", crop: "corn" })]);
    const view = renderPage(<HarvestRecordCreatePage />, { searchParams: "?safra=h2" });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Milho 2026"));
    view.unmount();

    renderPage(<HarvestRecordCreatePage />, { searchParams: `?safra=h2&plantio=${PLANTING_ID}` });
    expect(await screen.findByRole("heading", { name: "A carga" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByText(/^Talhão A · Soja 2025\/26 · /)).toBeInTheDocument());
  });

  it("offers to refresh the lists when the plantio is not found (404 without a field)", async () => {
    serveRegister(() => Response.json(errorBody("not_found", "Plantio não encontrado."), { status: 404 }));
    renderPage(<HarvestRecordCreatePage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "A carga" });
    await typeWeights("1000", "900");
    await userEvent.click(screen.getByRole("button", { name: "Registrar colheita" }));
    expect(await screen.findByText("Plantio não encontrado.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Atualizar listas" })).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("says that the stock does not change on the first step", async () => {
    renderPage(<HarvestRecordCreatePage />);
    expect(await screen.findByRole("heading", { name: "De onde e para onde" })).toBeInTheDocument();
    expect(screen.getByText("Aqui é só o registro: a colheita não muda o estoque.")).toBeInTheDocument();
  });

  it("stays open while the date is typed key by key and cleared", async () => {
    renderPage(<HarvestRecordCreatePage />);
    await screen.findByRole("heading", { name: "De onde e para onde" });
    const date = screen.getByRole("textbox", { name: "Data da colheita" });
    await userEvent.clear(date);
    await userEvent.type(date, "02042026");
    expect(screen.getByRole("textbox", { name: "Data da colheita" })).toHaveValue("02/04/2026");
    await userEvent.clear(date);
    expect(screen.getByRole("textbox", { name: "Data da colheita" })).toHaveValue("");
  });

  it("is forbidden without field_harvest:create", () => {
    renderPage(<HarvestRecordCreatePage />, { membership: restrictedTo("field_harvest:read") });
    expect(screen.getByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});

describe("HarvestRecordCreatePage, typing while the plantio loads", () => {
  const open = async () => {
    renderPage(<HarvestRecordCreatePage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "De onde e para onde" });
  };
  const fill = async () => {
    const date = screen.getByRole("textbox", { name: "Data da colheita" });
    await userEvent.clear(date);
    await userEvent.type(date, "02042026");
    await userEvent.click(screen.getByRole("combobox", { name: "Destino (opcional)" }));
    await userEvent.click(await screen.findByRole("option", { name: /Cerealista Boa Safra/ }));
  };
  const expectFilled = () => {
    expect(screen.getByRole("textbox", { name: "Data da colheita" })).toHaveValue("02/04/2026");
    expect(screen.getByRole("combobox", { name: "Destino (opcional)" })).toHaveTextContent("Cerealista Boa Safra");
  };
  const talhaoShows = (text: string) =>
    waitFor(() => expect(screen.getByRole("combobox", { name: "Talhão" })).toHaveTextContent(text));

  it("keeps the date and the destination, and fills the safra and the talhão (AC-2)", async () => {
    const planting = holdPlanting();
    await open();
    await fill();
    expect(screen.getByRole("button", { name: "Continuar" })).toBeDisabled();
    await planting.answer("found");

    await talhaoShows("Talhão A");
    expect(screen.getByRole("heading", { name: "De onde e para onde" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26");
    expectFilled();
  });

  it("keeps the safra chosen by hand and leaves the talhão to be chosen (AC-3)", async () => {
    serveHarvests([
      aHarvest({ id: HARVEST_ID, name: "Soja 2025/26" }),
      aHarvest({ id: "h2", name: "Milho 2026", crop: "corn", starts_on: "2026-02-01", ends_on: "2026-08-30" }),
    ]);
    const planting = holdPlanting();
    await open();
    await userEvent.click(screen.getByRole("combobox", { name: "Safra" }));
    await userEvent.click(await screen.findByRole("option", { name: /Milho 2026/ }));
    await planting.answer("found");

    await talhaoShows("Escolha o talhão");
    expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Milho 2026");
  });

  it("keeps the form under the error, and through the loads that follow (AC-4, AC-5)", async () => {
    const planting = holdPlanting();
    await open();
    await fill();
    await planting.answer("failed");
    expect(await screen.findByText(LOAD_ERROR)).toBeInTheDocument();
    expectFilled();

    leaveWindowAndComeBack();
    await planting.waiting();
    expectFilled();
    await planting.answer("failed");
    await userEvent.click(await screen.findByRole("button", { name: "Tentar de novo" }));
    await planting.answer("found");

    await talhaoShows("Talhão A");
    expectFilled();
  });

  it("leaves the talhão to be chosen when the plantio is not found, keeping what was typed (AC-4)", async () => {
    const planting = holdPlanting();
    await open();
    await fill();
    await planting.answer("missing");

    await talhaoShows("Escolha o talhão");
    expectFilled();
  });

  it("opens on the load when nothing was typed (AC-7)", async () => {
    const planting = holdPlanting();
    await open();
    await planting.answer("found");
    expect(await screen.findByRole("heading", { name: "A carga" })).toBeInTheDocument();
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

  it("says how to change the talhão or the safra, by who can remove the record and register another", async () => {
    serveRecord();
    const { unmount } = renderPage(<HarvestRecordPage id={HARVEST_RECORD_ID} />);
    expect(
      await screen.findByText(
        "O talhão e a safra não podem ser trocados. Para isso, remova a colheita e registre outra.",
      ),
    ).toBeInTheDocument();
    unmount();

    renderPage(<HarvestRecordPage id={HARVEST_RECORD_ID} />, {
      membership: restrictedTo(
        "field_harvest:read",
        "field_harvest:update",
        "field_harvest:create",
        "harvest:read",
        "field:read",
      ),
    });
    expect(
      await screen.findByText(
        "O talhão e a safra não podem ser trocados. Para isso, peça a quem pode remover a colheita e registrar outra.",
      ),
    ).toBeInTheDocument();
  });

  it("edits the notes of an old heavy record without asking about its weight", async () => {
    const patches = serveRecord(aHarvestRecord({ net_grams: 110_000_000, final_grams: 104_000_000 }));
    renderPage(<HarvestRecordPage id={HARVEST_RECORD_ID} />);
    await screen.findByText(/O talhão e a safra não podem ser trocados/);
    await userEvent.type(screen.getByRole("textbox", { name: "Observações (opcional)" }), "Conferida");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toEqual([{ notes: "Conferida" }]));
  });

  it("asks to confirm a net weight changed to 60 t or more", async () => {
    const patches = serveRecord();
    renderPage(<HarvestRecordPage id={HARVEST_RECORD_ID} />);
    await screen.findByText(/O talhão e a safra não podem ser trocados/);
    const net = screen.getByRole("textbox", { name: "Peso líquido" });
    await userEvent.clear(net);
    await userEvent.type(net, "65000");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Confirmar e salvar" }));
    await waitFor(() => expect(patches).toEqual([{ net_grams: 65_000_000, weight_confirmed: true }]));
  });

  it("sends null to clear the destination and the ticket", async () => {
    const patches = serveRecord();
    renderPage(<HarvestRecordPage id={HARVEST_RECORD_ID} />);
    await screen.findByText(/O talhão e a safra não podem ser trocados/);
    await userEvent.click(await screen.findByRole("button", { name: "Sem destino" }));
    await userEvent.clear(screen.getByRole("textbox", { name: "Código do ticket (opcional)" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toEqual([{ destination_id: null, ticket_code: null }]));
  });

  it("saves a record whose safra is missing, since the safra is not editable", async () => {
    const patches = serveRecord(aHarvestRecord({ harvest_id: null, harvest_name: null }));
    renderPage(<HarvestRecordPage id={HARVEST_RECORD_ID} />);
    await screen.findByText(/O talhão e a safra não podem ser trocados/);
    const ticket = screen.getByRole("textbox", { name: "Código do ticket (opcional)" });
    await userEvent.clear(ticket);
    await userEvent.type(ticket, "9");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toEqual([{ ticket_code: "9" }]));
  });

  it("offers Atualizar when the record changed meanwhile (409)", async () => {
    serveRecord();
    server.use(
      http.patch("/harvest-records/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "A colheita foi alterada por outra pessoa.")),
      ),
    );
    renderPage(<HarvestRecordPage id={HARVEST_RECORD_ID} />);
    await screen.findByText(/O talhão e a safra não podem ser trocados/);
    const ticket = screen.getByRole("textbox", { name: "Código do ticket (opcional)" });
    await userEvent.clear(ticket);
    await userEvent.type(ticket, "7");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("A colheita foi alterada por outra pessoa.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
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

describe("the ticket of the cerealista", () => {
  const MERCHANT_ID = "01960000-0000-7000-8000-0000000000c1";
  const TICKET_ID = "01960000-0000-7000-8000-0000000000c2";
  const CHOSEN = {
    grain_merchant_id: MERCHANT_ID,
    grain_merchant_name: "Cerealista Boa Safra",
    code: "4521",
    weighed_on: "2026-03-10",
    net_grams: 30_000_000,
    final_grams: 29_000_000,
  };
  const OPEN = { name: "Escolher ticket da cerealista" };

  const TAKEN = [
    {
      harvest_record_id: HARVEST_RECORD_ID,
      harvested_on: "2026-03-10",
      field_name: "Talhão A",
      harvest_name: "Soja 2025/26",
      net_grams: 10_000_000,
      final_grams: 9_500_000,
    },
  ];

  function serveTickets(uses: typeof TAKEN = []) {
    const queries: string[] = [];
    server.use(
      http.get("/harvest-records/grain-merchant-tickets", ({ request, response }) => {
        queries.push(new URL(request.url).search);
        return response(200).json({
          data: [
            {
              grain_merchant_id: MERCHANT_ID,
              grain_merchant_name: "Cerealista Boa Safra",
              access: "ok",
              more: false,
              tickets: [
                {
                  id: TICKET_ID,
                  code: "4521",
                  product_name: "Soja",
                  weighed_on: "2026-03-10",
                  net_grams: 30_000_000,
                  final_grams: 29_000_000,
                  used: uses.length > 0,
                  uses,
                },
              ],
            },
            {
              grain_merchant_id: "01960000-0000-7000-8000-0000000000c3",
              grain_merchant_name: "Cerealista B",
              access: "forbidden",
              more: false,
              tickets: [],
            },
          ],
        });
      }),
    );
    return queries;
  }

  it("fills the date, the code and the weights from the chosen ticket, and saves only when sent", async () => {
    const bodies = serveRegister();
    const queries = serveTickets();
    renderPage(<HarvestRecordCreatePage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "A carga" });

    await userEvent.click(screen.getByRole("button", OPEN));
    const choice = await screen.findByRole("button", { name: /^Ticket 4521 · 10\/03\/2026 · Soja/ });
    expect(
      screen.getByText(
        "Você não tem permissão para ver os tickets desta cerealista. Peça ao dono da cerealista, ou preencha a colheita à mão.",
      ),
    ).toBeInTheDocument();
    expect(queries[0]).toMatch(/weighed_from=\d{4}-\d{2}-\d{2}&weighed_to=\d{4}-\d{2}-\d{2}/);
    await userEvent.click(choice);

    expect(await screen.findByText(/^Ticket da cerealista: Cerealista Boa Safra · ticket 4521/)).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Código do ticket (opcional)" })).toHaveValue("4521");
    expect(bodies).toHaveLength(0);

    await userEvent.click(screen.getByRole("button", { name: "Registrar colheita" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      planting_id: PLANTING_ID,
      harvested_on: "2026-03-10",
      net_grams: 30_000_000,
      final_grams: 29_000_000,
      ticket_code: "4521",
      ticket: { grain_merchant_id: MERCHANT_ID, id: TICKET_ID },
    });
  });

  it("fills only what another colheita left of the ticket, and says which one took the rest", async () => {
    serveTickets(TAKEN);
    const bodies = serveRegister();
    renderPage(<HarvestRecordCreatePage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "A carga" });

    await userEvent.click(screen.getByRole("button", OPEN));
    const choice = await screen.findByRole("button", { name: /^Ticket 4521/ });
    expect(choice).toHaveTextContent(/Já usado: líquido 10\.000\skg · final 9\.500\skg · colheita de 10\/03\/2026 · Talhão A/);
    await userEvent.click(choice);

    expect(
      (await screen.findAllByText("Parte deste ticket já está em outra colheita. Preenchemos só o peso que falta."))
        .length,
    ).toBeGreaterThan(0);
    expect(screen.getByText(/^Já usado: líquido 10\.000\skg/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar colheita" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ net_grams: 20_000_000, final_grams: 19_500_000 });
  });

  it("marks a ticket corrected later, changes nothing by itself, and sends null to unlink", async () => {
    const patches = serveRecord(aHarvestRecord({ ticket: { ...CHOSEN, state: "changed" } }));
    renderPage(<HarvestRecordPage id={HARVEST_RECORD_ID} />);

    expect(await screen.findByText(/^A cerealista corrigiu este ticket depois\./)).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Código do ticket (opcional)" })).toHaveValue("48213");

    await userEvent.click(screen.getByRole("button", { name: "Tirar a ligação com o ticket" }));
    expect(screen.queryByText(/^A cerealista corrigiu/)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toEqual([{ ticket: null }]));
  });

  it("says that the farm's record there has another document, not that nothing is linked", async () => {
    server.use(
      http.get("/harvest-records/grain-merchant-tickets", ({ response }) =>
        response(200).json({
          data: [
            {
              grain_merchant_id: MERCHANT_ID,
              grain_merchant_name: "Cerealista Boa Safra",
              access: "document_mismatch",
              more: false,
              tickets: [],
            },
          ],
        }),
      ),
    );
    renderPage(<HarvestRecordCreatePage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "A carga" });
    await userEvent.click(screen.getByRole("button", OPEN));

    expect(await screen.findByRole("region", { name: "Cerealista Boa Safra" })).toHaveTextContent(
      "O cadastro da fazenda nesta cerealista está com outro documento.",
    );
    expect(screen.queryByText("Nenhuma cerealista está vinculada a esta fazenda.")).not.toBeInTheDocument();
  });

  it("keeps the ticket that someone else chose after this person opened the page", async () => {
    const opened = aHarvestRecord({
      ticket: { ...CHOSEN, state: "same" },
      ticket_code: "4521",
      harvested_on: "2026-03-10",
      net_grams: 30_000_000,
      final_grams: 29_000_000,
    });
    serveRecord(opened);
    const { queryClient } = renderPage(<HarvestRecordPage id={HARVEST_RECORD_ID} />);
    await screen.findByRole("heading", { name: "Colheita de 10/03/2026" });

    const other = { code: "4522", weighed_on: "2026-03-11", net_grams: 31_000_000, final_grams: 30_000_000 };
    const patches = serveRecord({
      ...opened,
      ticket: { ...CHOSEN, ...other, state: "same" },
      ticket_code: other.code,
      harvested_on: other.weighed_on,
      net_grams: other.net_grams,
      final_grams: other.final_grams,
    });
    await act(() => queryClient.refetchQueries());
    await screen.findByRole("heading", { name: "Colheita de 11/03/2026" });
    await userEvent.type(screen.getByRole("textbox", { name: "Observações (opcional)" }), "Conferida");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(patches).toEqual([{ notes: "Conferida" }]));
  });

  it("sends whole a ticket that was redone there with the same code, day and weights", async () => {
    const patches = serveRecord(
      aHarvestRecord({
        ticket: { ...CHOSEN, state: "gone" },
        ticket_code: "4521",
        harvested_on: "2026-03-10",
        net_grams: 30_000_000,
        final_grams: 29_000_000,
      }),
    );
    serveTickets();
    renderPage(<HarvestRecordPage id={HARVEST_RECORD_ID} />);
    expect(await screen.findByText(/^Este ticket não está mais entre os da fazenda/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", OPEN));
    await userEvent.click(await screen.findByRole("button", { name: /^Ticket 4521/ }));
    expect(screen.queryByText(/^Este ticket não está mais/)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() =>
      expect(patches).toEqual([
        {
          harvested_on: "2026-03-10",
          ticket_code: "4521",
          ticket: { grain_merchant_id: MERCHANT_ID, id: TICKET_ID },
          net_grams: 30_000_000,
          final_grams: 29_000_000,
        },
      ]),
    );
  });

  it("sends the same ticket again when it is chosen with the corrected weights", async () => {
    const old = { ...CHOSEN, net_grams: 31_000_000, state: "changed" as const };
    const patches = serveRecord(
      aHarvestRecord({
        ticket: old,
        ticket_code: "4521",
        harvested_on: "2026-03-10",
        net_grams: 31_000_000,
        final_grams: 29_000_000,
      }),
    );
    serveTickets(TAKEN);
    renderPage(<HarvestRecordPage id={HARVEST_RECORD_ID} />);
    await userEvent.click(await screen.findByRole("button", OPEN));
    await userEvent.click(await screen.findByRole("button", { name: /^Ticket 4521/ }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(patches).toEqual([
        {
          harvested_on: "2026-03-10",
          ticket_code: "4521",
          ticket: { grain_merchant_id: MERCHANT_ID, id: TICKET_ID },
          net_grams: 30_000_000,
          final_grams: 29_000_000,
        },
      ]),
    );
  });
});
