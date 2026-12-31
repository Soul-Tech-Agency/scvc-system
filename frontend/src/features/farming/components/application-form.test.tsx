import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { accountKeys } from "@/lib/account/keys";
import { draftKey, writeDraft } from "@/lib/drafts";
import { notify } from "@/lib/notify";
import { aHarvest, aUser, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { router } from "@/test/navigation";
import { createTestQueryClient, restrictedTo } from "@/test/render";

import {
  APPLICATION_ID,
  DISPERSE_ID,
  LOAD_ERROR,
  PLANTING_ID,
  aMachine,
  aPlanting,
  anApplication,
  disperseBalance,
  farm,
  holdPlanting,
  leaveWindowAndComeBack,
  renderPage,
  serveBalances,
  serveHarvests,
  serveMachines,
  servePlantings,
  serveProducts,
  somePlantingCosts,
  soy,
  withStatus,
} from "../test/helpers";
import { ApplicationFormPage, insufficientItem } from "./application-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

function plain(element: Element | null): string {
  return (element?.textContent ?? "").replace(/ /g, " ");
}

function serveRegister(answer?: () => Response | undefined) {
  const bodies: unknown[] = [];
  server.use(
    http.post("/field-applications", async ({ request, response }) => {
      bodies.push(await request.json());
      const custom = answer?.();
      if (custom) return custom;
      return response(201).json({ data: withStatus(anApplication(), "requested") });
    }),
  );
  return bodies;
}

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

beforeEach(() => {
  router.push.mockReset();
  serveHarvests();
  servePlantings();
  serveProducts();
  serveBalances([disperseBalance]);
  serveMachines([]);
});

describe("ApplicationFormPage", () => {
  it("opens on the products with a plantio in the URL and suggests the quantity from the dose (AC-10)", async () => {
    const success = vi.spyOn(notify, "success");
    const bodies = serveRegister();
    renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}` });

    expect(await screen.findByRole("heading", { name: "Produtos" })).toBeInTheDocument();
    expect(screen.getByText(/Talhão A · Soja 2025\/26 · área aplicada:/)).toBeInTheDocument();
    await choose("Produto do item 1", "Disperse");
    await userEvent.type(screen.getByRole("textbox", { name: "Dose do item 1" }), "100");
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Quantidade usada do item 1" })).toHaveValue("10"));
    expect(await screen.findByText("Disponível: 30 L")).toBeInTheDocument();
    expect(
      screen.getByText((_, element) => element?.tagName === "SPAN" && plain(element) === "Custo estimado: R$ 500,00"),
    ).toBeInTheDocument();
    expect(screen.getByText(/os produtos saem do estoque da fazenda ao custo médio/)).toHaveTextContent(
      "Talhão A em Soja 2025/26",
    );

    await userEvent.click(screen.getByRole("button", { name: "Registrar aplicação" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      planting_id: PLANTING_ID,
      started_on: expect.any(String),
      applied_area_m2: 2_420_000,
      items: [{ product_id: DISPERSE_ID, dose_per_area: 100, dose_area_unit: "alqueire_paulista", quantity: 10_000 }],
    });
    expect(success).toHaveBeenCalledWith("Aplicação registrada.");
    expect(router.push).toHaveBeenCalledWith(`/lavoura/aplicacoes/${APPLICATION_ID}`);
  });

  it("lists the expenses already linked to the talhão before registering, only to who reads the costs", async () => {
    let asked = 0;
    server.use(
      http.get("/plantings/{id}/costs", ({ response }) => {
        asked += 1;
        return response(200).json({ data: somePlantingCosts() });
      }),
    );
    const { unmount } = renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}` });

    expect(await screen.findByText("Este talhão já tem despesas ligadas a ele")).toBeInTheDocument();
    expect(plain(screen.getByRole("list", { name: "Despesas deste talhão" }))).toBe(
      "15/11/2025 · Pulverização aérea · Serviços · R$ 12.000,00",
    );
    expect(screen.getByText("Os valores abaixo já estão sem os descontos das contas.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Registrar aplicação" })).toBeEnabled();
    unmount();

    renderPage(<ApplicationFormPage />, {
      searchParams: `?plantio=${PLANTING_ID}`,
      membership: restrictedTo("field_application:create", "field:read", "harvest:read", "product:read"),
    });
    expect(await screen.findByRole("heading", { name: "Produtos" })).toBeInTheDocument();
    expect(asked).toBe(1);
  });

  it("says how to correct it later, by who can cancel an application", async () => {
    const { unmount } = renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}` });
    expect(
      await screen.findByText(/Para corrigir depois, cancele a aplicação e registre outra\.$/),
    ).toBeInTheDocument();
    unmount();

    renderPage(<ApplicationFormPage />, {
      searchParams: `?plantio=${PLANTING_ID}`,
      membership: restrictedTo("field_application:create", "field:read", "harvest:read", "product:read"),
    });
    expect(
      await screen.findByText(/Para corrigir depois, peça a quem pode cancelar a aplicação e registre outra\.$/),
    ).toBeInTheDocument();
  });

  it("keeps the quantity typed over the suggestion and offers it back (AC-12)", async () => {
    const bodies = serveRegister();
    renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "Produtos" });
    await choose("Produto do item 1", "Disperse");
    await userEvent.type(screen.getByRole("textbox", { name: "Dose do item 1" }), "100");
    const quantity = screen.getByRole("textbox", { name: "Quantidade usada do item 1" });
    await waitFor(() => expect(quantity).toHaveValue("10"));
    await userEvent.clear(quantity);
    await userEvent.type(quantity, "9,5");
    expect(await screen.findByText("Sugerida pela dose: 10 L")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Usar 10\sL$/ })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar aplicação" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ items: [{ dose_per_area: 100, quantity: 9_500 }] });
  });

  it("shows the dose per bomba and the bombas with an area per bomba", async () => {
    renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}&etapa=1` });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Talhão" })).toHaveTextContent("Talhão A"));
    expect(screen.getByRole("heading", { name: "O talhão e a data" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));
    await userEvent.type(screen.getByRole("textbox", { name: "Área por bomba (opcional)" }), "10");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Bombas: 10,00 (cada uma cobre 24,20 ha)")).toBeInTheDocument();
    await choose("Produto do item 1", "Disperse");
    await userEvent.type(screen.getByRole("textbox", { name: "Dose do item 1" }), "100");
    expect(await screen.findByText("Dose por bomba: 1 L")).toBeInTheDocument();
  });

  it("sends the machine chosen among the active ones", async () => {
    const machine = aMachine();
    const served = serveMachines([machine]);
    const bodies = serveRegister();
    renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}&etapa=1` });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Talhão" })).toHaveTextContent("Talhão A"));
    await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));
    await screen.findByRole("combobox", { name: /^Máquina/ });
    await choose("Máquina (opcional)", "Trator azul");
    expect(served.queries[0]?.get("active")).toBe("true");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await choose("Produto do item 1", "Disperse");
    await userEvent.type(screen.getByRole("textbox", { name: "Dose do item 1" }), "100");
    await userEvent.click(screen.getByRole("button", { name: "Registrar aplicação" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ machine_id: machine.id });
  });

  it("asks no machine of a farm without one", async () => {
    renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}&etapa=1` });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Talhão" })).toHaveTextContent("Talhão A"));
    await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));
    expect(screen.getByRole("combobox", { name: "Operação (opcional)" })).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: /^Máquina/ })).not.toBeInTheDocument();
  });

  it("puts the stock refusal under the product's quantity and writes nothing (AC-13)", async () => {
    serveRegister(() =>
      Response.json(
        { error: { code: "insufficient_stock", message: "Saldo insuficiente de Disperse no estoque.", field: null } },
        { status: 422 },
      ),
    );
    renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "Produtos" });
    await choose("Produto do item 1", "Disperse");
    await userEvent.type(screen.getByRole("textbox", { name: "Dose do item 1" }), "100");
    await userEvent.click(screen.getByRole("button", { name: "Registrar aplicação" }));
    expect(await screen.findByText("Saldo insuficiente de Disperse no estoque.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Quantidade usada do item 1" })).toHaveAttribute("aria-invalid", "true");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("refuses a start in the future and an end before the start (AC-15)", async () => {
    renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}&etapa=1` });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Talhão" })).toHaveTextContent("Talhão A"));
    const start = screen.getByRole("textbox", { name: "Início" });
    await userEvent.clear(start);
    await userEvent.type(start, "01012099");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("A data não pode ser no futuro.")).toBeInTheDocument();
    await userEvent.clear(start);
    await userEvent.type(start, "10112025");
    await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));
    await userEvent.type(screen.getByRole("textbox", { name: "Fim (opcional)" }), "09112025");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("A data final não pode ser antes da inicial.")).toBeInTheDocument();
  });

  it("chooses the safra in progress and the talhão of that safra", async () => {
    renderPage(<ApplicationFormPage />);
    expect(await screen.findByRole("heading", { name: "O talhão e a data" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    await userEvent.click(screen.getByRole("combobox", { name: "Talhão" }));
    const option = await screen.findByRole("option", { name: /^Talhão A/ });
    expect(plain(option)).toContain("Paraúna · 242,00 ha · 100,00 alq. paulista · 50,00 alq. mineiro plantados");
    await userEvent.click(option);
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByRole("heading", { name: "Produtos" })).toBeInTheDocument();
  });

  it("says there is no safra yet and keeps Continuar disabled", async () => {
    serveHarvests([]);
    renderPage(<ApplicationFormPage />);
    expect((await screen.findAllByText("Nenhuma safra encontrada.")).length).toBeGreaterThan(0);
    expect(screen.getByRole("link", { name: "Cadastrar safra" })).toHaveAttribute("href", "/estoque/safras/nova");
    expect(await screen.findByRole("button", { name: "Continuar" })).toBeDisabled();
  });

  it("tells a picker the member may not read and keeps Continuar disabled", async () => {
    renderPage(<ApplicationFormPage />, {
      membership: restrictedTo("field_application:create", "harvest:read", "product:read"),
    });
    expect((await screen.findAllByText("Você não tem permissão para ver os talhões.")).length).toBeGreaterThan(0);
    expect(await screen.findByRole("button", { name: "Continuar" })).toBeDisabled();
  });

  it("adds a plantio when the safra has none and selects it", async () => {
    servePlantings([]);
    server.use(
      http.get("/fields", ({ response }) =>
        response(200).json({
          data: [
            {
              id: "01960000-0000-7000-8000-000000000b11",
              name: "Talhão A",
              property_id: null,
              property_name: "Paraúna",
              area_m2: 2_420_000,
              created_at: "2025-09-01T12:00:00Z",
              deleted_at: null,
            },
          ],
          meta: { page: 1, per_page: 100, total: 1 },
        }),
      ),
      http.post("/plantings", ({ response }) => response(201).json({ data: aPlanting() })),
    );
    renderPage(<ApplicationFormPage />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Talhão" }));
    expect(await screen.findByText("Nenhum talhão nesta safra.")).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Adicionar plantio" }));
    const dialog = await screen.findByRole("dialog", { name: "Adicionar plantio" });
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Talhão" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Talhão A/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Adicionar plantio" }));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Talhão" })).toHaveTextContent("Talhão A"));
  });

  it("names the dose unit select of each item", async () => {
    renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "Produtos" });
    await choose("Produto do item 1", "Disperse");
    expect(await screen.findByRole("combobox", { name: "Unidade da dose do item 1" })).toBeInTheDocument();
  });

  it("ties the stock lines to the quantity field", async () => {
    renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "Produtos" });
    await choose("Produto do item 1", "Disperse");
    const available = await screen.findByText("Disponível: 30 L");
    const holder = available.closest("[id]");
    expect(screen.getByRole("textbox", { name: "Quantidade usada do item 1" }).getAttribute("aria-describedby")).toContain(
      holder?.id,
    );
  });

  it("shows a skeleton only in the talhão field while the preset loads", async () => {
    let release: () => void = () => {};
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.get("/plantings/{id}", async ({ params, response }) => {
        await gate;
        return params.id === PLANTING_ID
          ? response(200).json({ data: aPlanting() })
          : response(404).json(errorBody("not_found", "Plantio não encontrado."));
      }),
    );
    renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}&etapa=1` });
    await screen.findByTestId("planting-preset-skeleton");
    expect(screen.queryByRole("combobox", { name: "Talhão" })).not.toBeInTheDocument();
    release();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Talhão" })).toHaveTextContent("Talhão A"));
    expect(screen.queryByTestId("planting-preset-skeleton")).not.toBeInTheDocument();
  });

  it("says the whole talhão when the applied area is the planted area", async () => {
    renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "Produtos" });
    expect(screen.getByText(/área aplicada: o talhão inteiro,/)).toBeInTheDocument();
  });

  it("shows a stock refusal it can't tie to an item in an alert without Atualizar listas, focused", async () => {
    serveRegister(() =>
      Response.json(
        { error: { code: "insufficient_stock", message: "Saldo insuficiente de Roundup no estoque.", field: null } },
        { status: 422 },
      ),
    );
    renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "Produtos" });
    await choose("Produto do item 1", "Disperse");
    await userEvent.type(screen.getByRole("textbox", { name: "Dose do item 1" }), "100");
    await userEvent.click(screen.getByRole("button", { name: "Registrar aplicação" }));
    const message = await screen.findByText("Saldo insuficiente de Roundup no estoque.");
    expect(screen.queryByRole("button", { name: "Atualizar listas" })).not.toBeInTheDocument();
    await waitFor(() => expect(message.closest("[data-form-alert]")).toHaveFocus());
  });

  it("focuses the alert with Atualizar listas when the plantio was removed meanwhile", async () => {
    serveRegister(() =>
      Response.json({ error: { code: "not_found", message: "Plantio não encontrado.", field: null } }, { status: 404 }),
    );
    renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "Produtos" });
    await choose("Produto do item 1", "Disperse");
    await userEvent.type(screen.getByRole("textbox", { name: "Dose do item 1" }), "100");
    await userEvent.click(screen.getByRole("button", { name: "Registrar aplicação" }));
    const message = await screen.findByText("Plantio não encontrado.");
    expect(screen.getByRole("button", { name: "Atualizar listas" })).toBeInTheDocument();
    await waitFor(() => expect(message.closest("[data-form-alert]")).toHaveFocus());
  });

  it("focuses the quantity the stock refusal names", async () => {
    serveRegister(() =>
      Response.json(
        { error: { code: "insufficient_stock", message: "Saldo insuficiente de Disperse no estoque.", field: null } },
        { status: 422 },
      ),
    );
    renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "Produtos" });
    await choose("Produto do item 1", "Disperse");
    await userEvent.type(screen.getByRole("textbox", { name: "Dose do item 1" }), "100");
    await userEvent.click(screen.getByRole("button", { name: "Registrar aplicação" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Quantidade usada do item 1" })).toHaveFocus());
  });

  it("restores a draft with the plantio's name on the products step", async () => {
    const user = aUser();
    const queryClient = createTestQueryClient();
    queryClient.setQueryData(accountKeys.me(), user);
    writeDraft(draftKey(user.id, farm.id, "aplicacao"), {
      version: 1,
      savedAt: new Date().toISOString(),
      step: "produtos",
      furthest: "produtos",
      values: { harvest: aPlanting().harvest_id, planting: PLANTING_ID, plantedArea: 2_420_000, appliedArea: 2_420_000 },
      omitted: [],
    });
    renderPage(<ApplicationFormPage />, { queryClient });
    expect(await screen.findByRole("heading", { name: "Produtos" })).toBeInTheDocument();
    expect(await screen.findByText(/Talhão A · Soja 2025\/26 · área aplicada: o talhão inteiro,/)).toBeInTheDocument();
    expect(screen.getByText(/os produtos saem do estoque da fazenda ao custo médio/)).toHaveTextContent(
      "Talhão A em Soja 2025/26",
    );
  });

  it("registers and repeats in another talhão, keeping the products and clearing the talhão", async () => {
    const bodies = serveRegister();
    renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "Produtos" });
    await choose("Produto do item 1", "Disperse");
    await userEvent.type(screen.getByRole("textbox", { name: "Dose do item 1" }), "100");
    const [repeat] = screen.getAllByRole("button", { name: "Registrar e repetir em outro talhão" });
    if (!repeat) throw new Error("no repeat button");
    await userEvent.click(repeat);
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(await screen.findByRole("heading", { name: "O talhão e a data" })).toBeInTheDocument();
    const talhao = screen.getByRole("combobox", { name: "Talhão" });
    expect(talhao).toHaveTextContent("Escolha o talhão");
    await waitFor(() => expect(talhao).toHaveFocus());
    expect(router.push).not.toHaveBeenCalled();
  });
});

describe("ApplicationFormPage, typing while the plantio loads", () => {
  const open = async () => {
    renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "O talhão e a data" });
  };
  const typeStart = async () => {
    const start = screen.getByRole("textbox", { name: "Início" });
    await userEvent.clear(start);
    await userEvent.type(start, "10112025");
  };
  const typeNotes = async () => {
    await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));
    await userEvent.type(screen.getByRole("textbox", { name: "Observações (opcional)" }), "Vento fraco");
  };
  const talhaoShows = (text: string) =>
    waitFor(() => expect(screen.getByRole("combobox", { name: "Talhão" })).toHaveTextContent(text));

  it("keeps what was typed and the focus, and fills the safra, the talhão, and the area (AC-1)", async () => {
    const planting = holdPlanting();
    await open();
    await typeStart();
    await typeNotes();
    expect(screen.getByRole("button", { name: "Continuar" })).toBeDisabled();
    await planting.answer("found");

    await talhaoShows("Talhão A");
    expect(screen.getByRole("heading", { name: "O talhão e a data" })).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Início" })).toHaveValue("10/11/2025");
    expect(screen.getByRole("textbox", { name: "Observações (opcional)" })).toHaveValue("Vento fraco");
    expect(screen.getByRole("textbox", { name: "Observações (opcional)" })).toHaveFocus();
    expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26");
    expect(screen.getByRole("textbox", { name: "Área aplicada" })).toHaveValue("100");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByRole("heading", { name: "Produtos" })).toBeInTheDocument();
  });

  it("never overwrites a typed area (AC-3)", async () => {
    const planting = holdPlanting();
    await open();
    await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));
    await userEvent.type(screen.getByRole("textbox", { name: "Área aplicada" }), "30");
    await planting.answer("found");

    await talhaoShows("Talhão A");
    expect(screen.getByRole("textbox", { name: "Área aplicada" })).toHaveValue("30");
  });

  it("keeps the safra chosen by hand and leaves the talhão to be chosen (AC-3)", async () => {
    serveHarvests([
      soy,
      aHarvest({ id: "h2", name: "Milho 2026", crop: "corn", starts_on: "2026-02-01", ends_on: "2026-08-30" }),
    ]);
    const planting = holdPlanting();
    await open();
    await choose("Safra", "Milho 2026");
    await planting.answer("found");

    await talhaoShows("Escolha o talhão");
    expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Milho 2026");
  });

  it("keeps the form under the error, and through the loads that follow (AC-4, AC-5)", async () => {
    const planting = holdPlanting();
    await open();
    await typeStart();
    await typeNotes();
    await planting.answer("failed");
    expect(await screen.findByText(LOAD_ERROR)).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Observações (opcional)" })).toHaveValue("Vento fraco");

    leaveWindowAndComeBack();
    await planting.waiting();
    expect(screen.getByRole("textbox", { name: "Observações (opcional)" })).toHaveValue("Vento fraco");
    await planting.answer("failed");
    await userEvent.click(await screen.findByRole("button", { name: "Tentar de novo" }));
    await planting.answer("found");

    await talhaoShows("Talhão A");
    expect(screen.queryByText(LOAD_ERROR)).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Início" })).toHaveValue("10/11/2025");
    expect(screen.getByRole("textbox", { name: "Observações (opcional)" })).toHaveValue("Vento fraco");
  });

  it("leaves the talhão to be chosen when the plantio is not found, keeping what was typed (AC-4)", async () => {
    const planting = holdPlanting();
    await open();
    await typeStart();
    await planting.answer("missing");

    await talhaoShows("Escolha o talhão");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    expect(screen.getByRole("textbox", { name: "Início" })).toHaveValue("10/11/2025");
    expect(screen.queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
  });

  it("opens on the products when nothing was typed (AC-7)", async () => {
    const planting = holdPlanting();
    await open();
    expect(screen.getByRole("button", { name: "Continuar" })).toBeDisabled();
    await planting.answer("found");
    expect(await screen.findByRole("heading", { name: "Produtos" })).toBeInTheDocument();
    expect(await screen.findByText(/Talhão A · Soja 2025\/26 · área aplicada: o talhão inteiro,/)).toBeInTheDocument();
  });
});

describe("insufficientItem", () => {
  it("takes the longest product name in the message", () => {
    expect(insufficientItem("Saldo insuficiente de Disperse Max no estoque.", ["Disperse", "Disperse Max"])).toBe(1);
    expect(insufficientItem("Saldo insuficiente de Disperse no estoque.", ["Disperse Max", "Disperse"])).toBe(1);
    expect(insufficientItem("Saldo insuficiente de Roundup no estoque.", ["Disperse", undefined])).toBe(-1);
  });
});
