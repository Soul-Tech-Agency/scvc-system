import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aCompany, aHarvest, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { lastQuery, renderPage, serveHarvestClosings, serveHarvests } from "../test/helpers";
import { HarvestCostsPage } from "./harvest-costs-page";
import { HarvestCreatePage, HarvestEditPage } from "./harvest-form";
import { HarvestsPage } from "./harvests-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const soja = aHarvest({ id: "h1" });
const milho = aHarvest({ id: "h2", name: "Milho 2025", crop: "corn", starts_on: "2025-02-01", ends_on: "2025-07-31" });
const safrinha = aHarvest({
  id: "h3",
  name: "Milho safrinha 2026",
  crop: "corn",
  season: "second",
  starts_on: "2026-01-01",
  ends_on: "2026-08-31",
});

describe("HarvestsPage", () => {
  beforeEach(() => {
    resetNavigation();
    serveHarvestClosings(() => []);
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2025-10-15T15:00:00Z"));
  });

  afterEach(() => vi.useRealTimers());

  it("lists the harvests with the one in progress marked", async () => {
    serveHarvests(() => [soja, milho]);
    renderPage(<HarvestsPage />);

    const table = await screen.findByRole("table", { name: "Lista de safras" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).getByRole("link", { name: "Soja 2025/26" })).toHaveAttribute("href", "/estoque/safras/h1");
    expect(rows[1]).toHaveTextContent("Soja");
    expect(within(rows[1]).getByText("Em andamento")).toBeInTheDocument();
    expect(rows[1]).toHaveTextContent("01/09/2025");
    expect(rows[1]).toHaveTextContent("30/04/2026");
    expect(within(rows[2]).queryByText("Em andamento")).toBeNull();
    expect(screen.getByText("2 safras")).toBeInTheDocument();
  });

  it("shows the type, or a dash read as não informado", async () => {
    serveHarvests(() => [soja, safrinha]);
    renderPage(<HarvestsPage />);

    const table = await screen.findByRole("table", { name: "Lista de safras" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[0]).getByRole("columnheader", { name: "Tipo" })).toBeInTheDocument();
    expect(rows[1]).toHaveTextContent("—não informado");
    expect(rows[2]).toHaveTextContent("2ª safra (safrinha)");
  });

  it("filters by crop and by a date inside the period", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveHarvests(() => [soja]);
    renderPage(<HarvestsPage />, { onUrlUpdate });

    await screen.findByRole("table", { name: "Lista de safras" });
    await userEvent.click(screen.getByRole("combobox", { name: "Cultura: Todas" }));
    await userEvent.type(screen.getByRole("combobox", { name: "Buscar cultura" }), "soj");
    await userEvent.click(await screen.findByRole("option", { name: "Soja" }));
    await waitFor(() => expect(lastQuery(served).get("crop")).toBe("soybean"));

    const date = screen.getByRole("textbox", { name: "Vigente em" });
    await userEvent.type(date, "15022026");
    await waitFor(() => expect(lastQuery(served).get("date")).toBe("2026-02-15"));
    expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?cultura=soybean&vigente_em=2026-02-15");
  });

  it("says when a typed date is not valid", async () => {
    serveHarvests(() => [soja]);
    renderPage(<HarvestsPage />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Vigente em" }), "3102");
    await userEvent.tab();

    expect(screen.getByText("Data inválida. Use dd/mm/aaaa.")).toBeInTheDocument();
  });

  it("offers the harvest's ways in and removes it", async () => {
    let harvests = [soja];
    serveHarvests(() => harvests);
    server.use(
      http.delete("/harvests/{id}", ({ response }) => {
        harvests = [];
        return response(200).json({ data: soja });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<HarvestsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Soja 2025/26" }));
    const menu = screen.getByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Editar",
      "Ver custos",
      "Fechar safra",
      "Ver saldos",
      "Ver movimentos",
      "Ver contratos",
      "Ver histórico",
      "Remover",
    ]);
    expect(within(menu).getByRole("menuitem", { name: "Ver contratos" })).toHaveAttribute(
      "href",
      "/comercial/contratos?safra=h1&situacao=todos",
    );
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    await userEvent.click(within(screen.getByRole("alertdialog", { name: "Remover a safra Soja 2025/26?" })).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Safra removida."));
    expect(await screen.findByRole("heading", { name: "Nenhuma safra cadastrada" })).toBeInTheDocument();
  });

  it.each([
    ["leads the owner of a cerealista to the old exits", {}, "/estoque/safras/saidas-antigas"],
    ["says nothing of them to a member", { membership: restrictedTo("harvest:read", "movement:read") }, undefined],
    ["says nothing of them to the owner of a farm", { company: aCompany({ kind: "farm" }) }, undefined],
  ])("%s", async (_what, options, href) => {
    serveHarvests(() => [soja]);
    renderPage(<HarvestsPage />, options);

    await screen.findByRole("table", { name: "Lista de safras" });
    expect(screen.queryByRole("link", { name: "Saídas antigas e a safra" })?.getAttribute("href")).toBe(href);
  });

  it("explains a refusal while the harvest has stock", async () => {
    serveHarvests(() => [soja]);
    server.use(
      http.delete("/harvests/{id}", ({ response }) =>
        response(422).json(errorBody("harvest_has_stock", "A safra ainda tem estoque. Zere os saldos dela antes de remover.")),
      ),
    );
    renderPage(<HarvestsPage />, { membership: restrictedTo("harvest:read", "harvest:delete") });

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Soja 2025/26" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Remover" }));
    const dialog = screen.getByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(await within(dialog).findByText("Zere o estoque desta safra e tente de novo.")).toBeInTheDocument();
    expect(within(dialog).queryByRole("link", { name: "Ver saldos da safra" })).toBeNull();
  });

  it("shows list rows with the period on a phone", async () => {
    setViewportWidth(360);
    serveHarvests(() => [soja]);
    renderPage(<HarvestsPage />);

    const list = await screen.findByRole("list", { name: "Lista de safras" });
    expect(list).toHaveTextContent("01/09/2025 a 30/04/2026");
  });

  it("joins the type to the crop on a phone", async () => {
    setViewportWidth(360);
    serveHarvests(() => [soja, safrinha]);
    renderPage(<HarvestsPage />);

    const list = await screen.findByRole("list", { name: "Lista de safras" });
    expect(within(list).getByText("Milho · 2ª safra (safrinha)")).toBeInTheDocument();
    expect(within(list).getByText("Soja")).toBeInTheDocument();
  });
});

describe("HarvestCreatePage", () => {
  beforeEach(() => resetNavigation());

  it("suggests the name from the crop and the years and registers", async () => {
    let body: unknown = null;
    server.use(
      http.post("/harvests", async ({ request, response }) => {
        body = await request.json();
        return response(201).json({ data: soja });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<HarvestCreatePage />);

    await waitFor(() => expect(screen.getByRole("combobox", { name: "Cultura" })).toHaveFocus());
    expect(screen.getByRole("button", { name: "Escolher a data de início" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Escolher a data final" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("combobox", { name: "Cultura" }));
    await userEvent.click(await screen.findByRole("option", { name: "Soja" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Início" }), "01092025");
    await userEvent.type(screen.getByRole("textbox", { name: "Fim" }), "30042026");
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Soja 2025/26");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar safra" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/safras"));
    expect(body).toEqual({ crop: "soybean", starts_on: "2025-09-01", ends_on: "2026-04-30", name: "Soja 2025/26" });
    expect(success).toHaveBeenCalledWith("Safra cadastrada.");
  });

  it("offers the type, puts its word in the name, and sends it", async () => {
    let body: unknown = null;
    server.use(
      http.post("/harvests", async ({ request, response }) => {
        body = await request.json();
        return response(201).json({ data: safrinha });
      }),
    );
    renderPage(<HarvestCreatePage />);

    const group = screen.getByRole("group", { name: "Tipo da safra (opcional)" });
    expect(within(group).getAllByRole("radio").map((radio) => radio.getAttribute("aria-checked"))).toEqual([
      "true",
      "false",
      "false",
      "false",
    ]);
    const second = within(group).getByRole("radio", { name: "2ª safra (safrinha)" });
    expect(second).toHaveAccessibleDescription(
      "Use quando a mesma cultura tem mais de uma safra no ano, como o milho.",
    );
    await userEvent.click(screen.getByRole("combobox", { name: "Cultura" }));
    await userEvent.click(await screen.findByRole("option", { name: "Milho" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Início" }), "01012026");
    await userEvent.type(screen.getByRole("textbox", { name: "Fim" }), "31082026");
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Milho 2026");
    expect(screen.getByText("Nome sugerido: Milho 2026.")).toHaveAttribute("role", "status");
    await userEvent.click(second);
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Milho safrinha 2026");
    expect(screen.getByText("Nome sugerido: Milho safrinha 2026.")).toBeInTheDocument();
    await userEvent.clear(screen.getByRole("textbox", { name: "Nome" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Milho safrinha 2026");
    await userEvent.click(within(group).getByRole("radio", { name: "3ª safra (inverno)" }));
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Milho safrinha 2026");
    expect(screen.queryByText("Nome sugerido: Milho inverno 2026.")).not.toBeInTheDocument();
    await userEvent.click(second);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar safra" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/safras"));
    expect(body).toEqual({
      crop: "corn",
      season: "second",
      starts_on: "2026-01-01",
      ends_on: "2026-08-31",
      name: "Milho safrinha 2026",
    });
  });

  it("validates the period", async () => {
    renderPage(<HarvestCreatePage />);

    await userEvent.type(screen.getByRole("textbox", { name: "Início" }), "01092025");
    await userEvent.type(screen.getByRole("textbox", { name: "Fim" }), "01012025");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar safra" }));

    expect(await screen.findByText("A data final não pode ser antes da inicial.")).toBeInTheDocument();
    expect(screen.getByText("Escolha a cultura.")).toBeInTheDocument();
  });

  it("shows an overlap under the dates, marks both, and focuses Início", async () => {
    server.use(
      http.post("/harvests", ({ response }) =>
        response(422).json(errorBody("harvest_overlap", "O período se sobrepõe ao da safra Soja 2024/25, da mesma cultura.")),
      ),
    );
    renderPage(<HarvestCreatePage />);

    await userEvent.click(screen.getByRole("combobox", { name: "Cultura" }));
    await userEvent.click(await screen.findByRole("option", { name: "Soja" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Início" }), "01092024");
    await userEvent.type(screen.getByRole("textbox", { name: "Fim" }), "30042025");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar safra" }));

    expect(await screen.findByText("O período se sobrepõe ao da safra Soja 2024/25, da mesma cultura.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Início" })).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByRole("textbox", { name: "Fim" })).toHaveAttribute("aria-invalid", "true");
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Início" })).toHaveFocus());

    await userEvent.clear(screen.getByRole("textbox", { name: "Fim" }));
    expect(screen.queryByText("O período se sobrepõe ao da safra Soja 2024/25, da mesma cultura.")).toBeNull();
  });

  it("puts a duplicate name under Nome", async () => {
    server.use(
      http.post("/harvests", ({ response }) =>
        response(409).json(errorBody("harvest_name_in_use", "Já existe uma safra com este nome nesta companhia.")),
      ),
    );
    renderPage(<HarvestCreatePage />);

    await userEvent.click(screen.getByRole("combobox", { name: "Cultura" }));
    await userEvent.click(await screen.findByRole("option", { name: "Milho" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Início" }), "01022025");
    await userEvent.type(screen.getByRole("textbox", { name: "Fim" }), "31072025");
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Milho 2025");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar safra" }));

    expect(await screen.findByText("Já existe uma safra com este nome nesta companhia.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome" })).toHaveFocus());
  });
});

describe("HarvestEditPage", () => {
  beforeEach(() => resetNavigation());

  it("sends only what changed", async () => {
    let body: unknown = null;
    server.use(
      http.get("/harvests/{id}", ({ response }) => response(200).json({ data: soja })),
      http.patch("/harvests/{id}", async ({ request, response }) => {
        body = await request.json();
        return response(200).json({ data: soja });
      }),
    );
    renderPage(<HarvestEditPage id="h1" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Soja 2025/26" })).toBeInTheDocument();
    expect(screen.getByText("A cultura não pode ser alterada.")).toBeInTheDocument();
    const end = screen.getByRole("textbox", { name: "Fim" });
    await userEvent.clear(end);
    await userEvent.type(end, "15052026");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/safras"));
    expect(body).toEqual({ ends_on: "2026-05-15" });
  });

  it("sends null when the type is cleared", async () => {
    let body: unknown = null;
    server.use(
      http.get("/harvests/{id}", ({ response }) => response(200).json({ data: safrinha })),
      http.patch("/harvests/{id}", async ({ request, response }) => {
        body = await request.json();
        return response(200).json({ data: safrinha });
      }),
    );
    renderPage(<HarvestEditPage id="h3" />);

    expect(await screen.findByRole("radio", { name: "2ª safra (safrinha)" })).toBeChecked();
    await userEvent.click(screen.getByRole("radio", { name: "Sem tipo" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/safras"));
    expect(body).toEqual({ season: null });
  });

  it("shows an overlap of the same type under the dates in edit", async () => {
    const message = "O período se sobrepõe ao da safra Milho safrinha 2025, da mesma cultura e do mesmo tipo.";
    server.use(
      http.get("/harvests/{id}", ({ response }) => response(200).json({ data: milho })),
      http.patch("/harvests/{id}", ({ response }) => response(422).json(errorBody("harvest_overlap", message))),
    );
    renderPage(<HarvestEditPage id="h2" />);

    await userEvent.click(await screen.findByRole("radio", { name: "2ª safra (safrinha)" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Início" })).toHaveAttribute("aria-invalid", "true");
  });

  it("is read-only without harvest:update", async () => {
    server.use(http.get("/harvests/{id}", ({ response }) => response(200).json({ data: soja })));
    renderPage(<HarvestEditPage id="h1" />, { membership: restrictedTo("harvest:read") });

    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.getByText("01/09/2025")).toBeInTheDocument();
    expect(screen.getByText("Tipo da safra").nextElementSibling).toHaveTextContent("não informado");
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(screen.queryByRole("radio")).toBeNull();
  });

  it("shows the type in words when read-only", async () => {
    server.use(http.get("/harvests/{id}", ({ response }) => response(200).json({ data: safrinha })));
    renderPage(<HarvestEditPage id="h3" />, { membership: restrictedTo("harvest:read") });

    expect(await screen.findByText("2ª safra (safrinha)")).toBeInTheDocument();
  });

  it("offers Remover safra in the read-only view to who may delete", async () => {
    server.use(http.get("/harvests/{id}", ({ response }) => response(200).json({ data: soja })));
    renderPage(<HarvestEditPage id="h1" />, { membership: restrictedTo("harvest:read", "harvest:delete") });

    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Remover safra" })).toBeInTheDocument();
  });
});

describe("HarvestCostsPage", () => {
  const costs = {
    harvest_id: "h1",
    items: [
      { product_id: "d1", product_name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter", quantity: 1_200_000, cost: 732_000 },
      { product_id: "u1", product_name: null, category: "fertilizer", subcategory: "urea", unit: "kilogram", quantity: 5_000_000, cost: 1_100_000 },
    ],
    total: 1_832_000,
  };

  function serveCosts(data = costs) {
    server.use(
      http.get("/harvests/{id}", ({ response }) => response(200).json({ data: soja })),
      http.get("/harvests/{id}/costs", ({ response }) => response(200).json({ data })),
    );
  }

  it("shows the total from the API, each item, and the way to register usage", async () => {
    serveCosts();
    renderPage(<HarvestCostsPage id="h1" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Custos da safra Soja 2025/26" })).toBeInTheDocument();
    expect(screen.getByText("01/09/2025 a 30/04/2026")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Registrar uso" })).toHaveAttribute(
      "href",
      "/estoque/movimentos/novo?tipo=exit&usada_na_safra=h1",
    );
    const table = screen.getByRole("table", { name: "Insumos usados na safra Soja 2025/26" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).getByRole("link", { name: "Diesel S10" })).toHaveAttribute(
      "href",
      "/estoque/movimentos?produto=d1&usada_na_safra=h1",
    );
    expect(rows[1]).toHaveTextContent("1.200 L");
    expect(rows[1]).toHaveTextContent("R$ 7.320,00");
    expect(rows[2]).toHaveTextContent("Produto removido");
    expect(rows[3]).toHaveTextContent("Total");
    expect(rows[3]).toHaveTextContent("R$ 18.320,00");
    expect(screen.getAllByText("R$ 18.320,00")).toHaveLength(2);
  });

  it("invites to register usage when nothing was used", async () => {
    serveCosts({ harvest_id: "h1", items: [], total: 0 });
    renderPage(<HarvestCostsPage id="h1" />, { membership: restrictedTo("harvest:read") });

    expect(await screen.findByRole("heading", { name: "Nenhum insumo usado nesta safra" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Registrar uso" })).toBeNull();
  });

  it("shows the not-found state for a harvest that does not exist", async () => {
    server.use(
      http.get("/harvests/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
      http.get("/harvests/{id}/costs", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    renderPage(<HarvestCostsPage id="x" />);

    expect(await screen.findByRole("link", { name: "Voltar para safras" })).toBeInTheDocument();
  });
});
