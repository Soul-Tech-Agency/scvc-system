import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aHarvest } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  FIELD_ID,
  HARVEST_ID,
  PLANTING_ID,
  PROPERTY_ID,
  aField,
  aPlanting,
  renderPage,
  serveFields,
  serveHarvests,
  servePlantings,
  soy,
} from "../test/helpers";
import { FieldFormPage } from "./field-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const corn = aHarvest({
  id: "01960000-0000-7000-8000-0000000000f2",
  name: "Milho safrinha 2026",
  crop: "corn",
  season: "second",
  starts_on: "2026-01-01",
  ends_on: "2026-08-31",
});

beforeEach(() => {
  router.push.mockReset();
  serveFields();
  serveHarvests([soy, corn]);
  servePlantings();
});

describe("FieldFormPage, new", () => {
  it("registers 100 alqueires paulistas as 2.420.000 m² and repeats keeping the propriedade (AC-1)", async () => {
    const success = vi.spyOn(notify, "success");
    const bodies: unknown[] = [];
    server.use(
      http.post("/fields", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aField() });
      }),
    );
    renderPage(<FieldFormPage />, { searchParams: `?propriedade=${PROPERTY_ID}` });

    await userEvent.type(await screen.findByRole("textbox", { name: "Nome" }), "Talhão A");
    await userEvent.type(screen.getByRole("textbox", { name: "Área" }), "100");
    expect(await screen.findByText("= 242,00 ha · 100,00 alq. paulista · 50,00 alq. mineiro")).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: "Salvar e cadastrar outro" })[0] ?? document.body);
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({ name: "Talhão A", area_m2: 2_420_000, property_id: PROPERTY_ID });
    expect(success).toHaveBeenCalledWith("Talhão cadastrado.");
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue(""));
    expect(router.push).not.toHaveBeenCalled();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("puts the name in use under Nome (AC-3) and refuses an area of zero (AC-2)", async () => {
    server.use(
      http.post("/fields", ({ response }) =>
        response(409).json({
          error: { code: "field_name_in_use", message: "Já existe um talhão com este nome nesta propriedade.", field: null },
        }),
      ),
    );
    renderPage(<FieldFormPage />);
    await userEvent.type(await screen.findByRole("textbox", { name: "Nome" }), "Talhão A");
    await userEvent.type(screen.getByRole("textbox", { name: "Área" }), "0");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar talhão" }));
    expect(await screen.findByText("A área deve ser maior que zero.")).toBeInTheDocument();
    await userEvent.clear(screen.getByRole("textbox", { name: "Área" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Área" }), "10");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar talhão" }));
    expect(await screen.findByText("Já existe um talhão com este nome nesta propriedade.")).toBeInTheDocument();
  });
});

describe("FieldFormPage, edit", () => {
  it("saves only what changed", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.patch("/fields/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aField({ name: "Talhão A1" }) });
      }),
    );
    renderPage(<FieldFormPage id={FIELD_ID} />);
    const name = await screen.findByRole("textbox", { name: "Nome" });
    expect(screen.getByText("Mudar a área do talhão não muda a área plantada dos plantios que ele já tem.")).toBeInTheDocument();
    await userEvent.clear(name);
    await userEvent.type(name, "Talhão A1");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ name: "Talhão A1" }]));
  });

  it("lists the plantios and adds one in a safra not taken yet (AC-6)", async () => {
    const success = vi.spyOn(notify, "success");
    const bodies: unknown[] = [];
    server.use(
      http.post("/plantings", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aPlanting({ id: "new", harvest_id: corn.id, harvest_name: corn.name }) });
      }),
    );
    renderPage(<FieldFormPage id={FIELD_ID} />);

    const table = await screen.findByRole("table", { name: "Plantios do talhão Talhão A" });
    expect(within(table).getByRole("link", { name: "Soja 2025/26" })).toHaveAttribute("href", `/lavoura/plantios/${PLANTING_ID}`);
    expect(within(table).getByText("BMX Desafio")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Adicionar plantio" }));
    const dialog = await screen.findByRole("dialog", { name: "Adicionar plantio" });
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Safra" })).toHaveTextContent("Milho safrinha 2026"));
    expect(within(dialog).getByText("Milho · 2ª safra (safrinha)")).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Área plantada" })).toHaveValue("100");
    await userEvent.click(within(dialog).getByRole("button", { name: "Adicionar plantio" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Plantio adicionado."));
    expect(bodies).toEqual([{ harvest_id: corn.id, field_id: FIELD_ID, planted_area_m2: 2_420_000 }]);
  });

  it("warns when the crops of the same period pass the talhão's area, and still saves", async () => {
    const saved = vi.spyOn(notify, "success");
    server.use(http.post("/plantings", ({ response }) => response(201).json({ data: aPlanting({ id: "new" }) })));
    renderPage(<FieldFormPage id={FIELD_ID} />);
    await screen.findByRole("table", { name: "Plantios do talhão Talhão A" });
    await userEvent.click(screen.getByRole("button", { name: "Adicionar plantio" }));
    const dialog = await screen.findByRole("dialog", { name: "Adicionar plantio" });

    expect(within(dialog).getByText(/^Cada cultura tem a própria safra/)).toBeInTheDocument();
    expect(await within(dialog).findByText(/somam 200,00\salq\. paulista no mesmo período/)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Adicionar plantio" }));
    await waitFor(() => expect(saved).toHaveBeenCalledWith("Plantio adicionado."));
  });

  it("does not warn when the plantios together fit the talhão, nor counts the edited one twice", async () => {
    servePlantings([aPlanting({ planted_area_m2: 1_210_000 })]);
    renderPage(<FieldFormPage id={FIELD_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações do plantio Soja 2025/26" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Editar plantio" }));
    const editing = await screen.findByRole("dialog", { name: "Editar plantio" });
    const area = within(editing).getByRole("textbox", { name: "Área plantada" });
    await userEvent.clear(area);
    await userEvent.type(area, "100");
    expect(within(editing).queryByText(/no mesmo período/)).not.toBeInTheDocument();
    await userEvent.click(within(editing).getByRole("button", { name: "Cancelar" }));

    await userEvent.click(screen.getByRole("button", { name: "Adicionar plantio" }));
    const adding = await screen.findByRole("dialog", { name: "Adicionar plantio" });
    await waitFor(() => expect(within(adding).getByRole("combobox", { name: "Safra" })).toHaveTextContent("Milho safrinha 2026"));
    expect(await within(adding).findByText(/somam 150,00\salq\. paulista/)).toBeInTheDocument();
    const added = within(adding).getByRole("textbox", { name: "Área plantada" });
    await userEvent.clear(added);
    await userEvent.type(added, "50");
    await waitFor(() => expect(within(adding).queryByText(/no mesmo período/)).not.toBeInTheDocument());
  });

  it("refuses a planted area above the talhão's", async () => {
    renderPage(<FieldFormPage id={FIELD_ID} />);
    await screen.findByRole("table", { name: "Plantios do talhão Talhão A" });
    await userEvent.click(screen.getByRole("button", { name: "Adicionar plantio" }));
    const dialog = await screen.findByRole("dialog", { name: "Adicionar plantio" });
    const area = within(dialog).getByRole("textbox", { name: "Área plantada" });
    await userEvent.clear(area);
    await userEvent.type(area, "101");
    await userEvent.click(within(dialog).getByRole("button", { name: "Adicionar plantio" }));
    expect(await within(dialog).findByText("A área plantada não pode passar da área do talhão.")).toBeInTheDocument();
  });

  it("keeps the removal dialog open with why a plantio in use can't go (AC-9)", async () => {
    server.use(
      http.delete("/plantings/{id}", ({ response }) =>
        response(422).json({
          error: {
            code: "planting_in_use",
            message: "O plantio já tem aplicações, colheitas ou despesas e não pode ser removido.",
            field: null,
          },
        }),
      ),
    );
    renderPage(<FieldFormPage id={FIELD_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações do plantio Soja 2025/26" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover plantio" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o plantio de Talhão A em Soja 2025/26?" });
    expect(dialog).toHaveTextContent("Só é possível se ele nunca teve aplicação nem colheita e não tem despesa.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(
      await within(dialog).findByText("O plantio já tem aplicações, colheitas ou despesas e não pode ser removido."),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "Se ele já teve aplicação ou colheita, não pode mais ser removido: as canceladas e as removidas também contam, porque continuam no histórico.",
      ),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "Se ele só tem despesas, pode ser removido depois que o talhão for tirado de cada uma, na edição da conta ou do lançamento.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Ver o plantio" })).toHaveAttribute("href", `/lavoura/plantios/${PLANTING_ID}`);
  });

  it("edits a plantio sending only what changed", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.patch("/plantings/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aPlanting({ cultivar: "Olimpo" }) });
      }),
    );
    renderPage(<FieldFormPage id={FIELD_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações do plantio Soja 2025/26" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Editar plantio" }));
    const dialog = await screen.findByRole("dialog", { name: "Editar plantio" });
    expect(within(dialog).queryByRole("combobox", { name: "Safra" })).not.toBeInTheDocument();
    const cultivar = within(dialog).getByRole("textbox", { name: "Cultivar (opcional)" });
    await userEvent.clear(cultivar);
    await userEvent.type(cultivar, "Olimpo");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ cultivar: "Olimpo" }]));
  });

  it("shows a read-only talhão without the plantio buttons", async () => {
    renderPage(<FieldFormPage id={FIELD_ID} />, { membership: restrictedTo("field:read") });
    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    await screen.findByRole("table", { name: "Plantios do talhão Talhão A" });
    expect(screen.queryByRole("button", { name: "Adicionar plantio" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ações do plantio Soja 2025/26" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver custos e colheita"]);
  });

  it("uses the safra id of the existing plantio as taken", async () => {
    renderPage(<FieldFormPage id={FIELD_ID} />);
    await screen.findByRole("table", { name: "Plantios do talhão Talhão A" });
    await userEvent.click(screen.getByRole("button", { name: "Adicionar plantio" }));
    const dialog = await screen.findByRole("dialog", { name: "Adicionar plantio" });
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Safra" }));
    const option = await screen.findByRole("option", { name: /^Soja 2025\/26/ });
    expect(option).toHaveTextContent("Já tem plantio");
    expect(option).toHaveAttribute("aria-disabled", "true");
    expect(HARVEST_ID).toBe(soy.id);
  });

  it("puts a second plantio of the talhão in the safra under Safra (AC-7)", async () => {
    server.use(
      http.post("/plantings", ({ response }) =>
        response(409).json({
          error: { code: "planting_exists", message: "O talhão já tem plantio nesta safra.", field: null },
        }),
      ),
    );
    renderPage(<FieldFormPage id={FIELD_ID} />);
    await screen.findByRole("table", { name: "Plantios do talhão Talhão A" });
    await userEvent.click(screen.getByRole("button", { name: "Adicionar plantio" }));
    const dialog = await screen.findByRole("dialog", { name: "Adicionar plantio" });
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Safra" })).toHaveTextContent("Milho safrinha 2026"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Adicionar plantio" }));
    expect(await within(dialog).findByText("O talhão já tem plantio nesta safra.")).toBeInTheDocument();
    expect(within(dialog).getByRole("combobox", { name: "Safra" })).toHaveAttribute("aria-invalid", "true");
  });

  it("shows a removed talhão in an alert inside the plantio dialog (AC-9)", async () => {
    server.use(
      http.post("/plantings", ({ response }) =>
        response(422).json({ error: { code: "field_removed", message: "Este talhão foi removido.", field: null } }),
      ),
    );
    renderPage(<FieldFormPage id={FIELD_ID} />);
    await screen.findByRole("table", { name: "Plantios do talhão Talhão A" });
    await userEvent.click(screen.getByRole("button", { name: "Adicionar plantio" }));
    const dialog = await screen.findByRole("dialog", { name: "Adicionar plantio" });
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Safra" })).toHaveTextContent("Milho safrinha 2026"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Adicionar plantio" }));
    expect(await within(dialog).findByText("Este talhão foi removido.")).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Atualizar listas" })).not.toBeInTheDocument();
  });

  it("offers Atualizar listas when the safra was removed meanwhile", async () => {
    server.use(
      http.post("/plantings", ({ response }) =>
        response(404).json({ error: { code: "not_found", message: "Safra não encontrada.", field: null } }),
      ),
    );
    renderPage(<FieldFormPage id={FIELD_ID} />);
    await screen.findByRole("table", { name: "Plantios do talhão Talhão A" });
    await userEvent.click(screen.getByRole("button", { name: "Adicionar plantio" }));
    const dialog = await screen.findByRole("dialog", { name: "Adicionar plantio" });
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Safra" })).toHaveTextContent("Milho safrinha 2026"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Adicionar plantio" }));
    expect(await within(dialog).findByText("Safra não encontrada.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Atualizar listas" })).toBeInTheDocument();
  });

  it("reads the plantio again on Atualizar after an edit conflict", async () => {
    let fresh = false;
    server.use(
      http.patch("/plantings/{id}", ({ response }) =>
        response(409).json({ error: { code: "conflict", message: "O plantio mudou enquanto você editava.", field: null } }),
      ),
      http.get("/plantings/{id}", ({ response }) =>
        response(200).json({ data: aPlanting(fresh ? { cultivar: "Olimpo" } : {}) }),
      ),
    );
    renderPage(<FieldFormPage id={FIELD_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações do plantio Soja 2025/26" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Editar plantio" }));
    const dialog = await screen.findByRole("dialog", { name: "Editar plantio" });
    const cultivar = within(dialog).getByRole("textbox", { name: "Cultivar (opcional)" });
    await userEvent.clear(cultivar);
    await userEvent.type(cultivar, "Outra");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await within(dialog).findByText("O plantio mudou enquanto você editava.")).toBeInTheDocument();
    fresh = true;
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Cultivar (opcional)" })).toHaveValue("Olimpo"));
    expect(within(dialog).queryByText("O plantio mudou enquanto você editava.")).not.toBeInTheDocument();
  });
});
