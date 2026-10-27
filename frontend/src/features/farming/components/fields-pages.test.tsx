import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { FIELD_ID, PROPERTY_ID, aField, lastQuery, parauna, renderPage, serveFields } from "../test/helpers";
import { FieldsPage } from "./fields-page";
import { PropertiesPage } from "./properties-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

describe("FieldsPage", () => {
  it("lists the talhões with the area in the three units (AC-1)", async () => {
    serveFields([aField(), aField({ id: "b", name: "Baixada", property_id: null, property_name: null, area_m2: 96_800 })]);
    renderPage(<FieldsPage />);

    const table = await screen.findByRole("table", { name: "Lista de talhões" });
    expect(within(table).getByRole("link", { name: "Talhão A" })).toHaveAttribute("href", `/lavoura/talhoes/${FIELD_ID}`);
    expect(within(table).getByText("242,00 ha")).toBeInTheDocument();
    expect(within(table).getByText("Sem propriedade")).toBeInTheDocument();
    expect(screen.getByText("2 talhões")).toBeInTheDocument();
    expect(screen.getByRole("navigation", { name: "Páginas de talhões e propriedades" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("filters by propriedade and by talhões without one", async () => {
    const list = serveFields();
    renderPage(<FieldsPage />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Propriedade: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: "Sem propriedade" }));
    await waitFor(() => expect(lastQuery(list).get("without_property")).toBe("true"));
  });

  it("removes a talhão after confirming", async () => {
    const success = vi.spyOn(notify, "success");
    serveFields();
    server.use(http.delete("/fields/{id}", ({ response }) => response(200).json({ data: aField({ deleted_at: "2026-10-27T12:00:00Z" }) })));
    renderPage(<FieldsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações do talhão Talhão A" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o talhão Talhão A?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Talhão removido."));
    await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: "Talhões" })).toHaveFocus());
  });

  it("shows the empty state without the create button for a reader", async () => {
    serveFields([], []);
    renderPage(<FieldsPage />, { membership: restrictedTo("field:read") });
    expect(await screen.findByRole("heading", { name: "Nenhum talhão cadastrado" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Cadastrar talhão" })).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Propriedade: Todas" })).not.toBeInTheDocument();
  });
});

describe("PropertiesPage", () => {
  it("registers a propriedade in a dialog", async () => {
    const success = vi.spyOn(notify, "success");
    serveFields();
    const bodies: unknown[] = [];
    server.use(
      http.post("/properties", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: { ...parauna, id: "new", name: "Santa Rita" } });
      }),
    );
    renderPage(<PropertiesPage />);
    expect(await screen.findByRole("table", { name: "Lista de propriedades" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Nova propriedade" }));
    const dialog = await screen.findByRole("dialog", { name: "Nova propriedade" });
    expect(dialog).toHaveAccessibleDescription("Use o nome que a fazenda tem para vocês. Exemplo: Paraúna.");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Nome" }), "Santa Rita");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cadastrar propriedade" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Propriedade cadastrada."));
    expect(bodies).toEqual([{ name: "Santa Rita" }]);
  });

  it("puts the name in use under the field", async () => {
    serveFields();
    server.use(
      http.patch("/properties/{id}", ({ response }) =>
        response(409).json({
          error: { code: "property_name_in_use", message: "Já existe uma propriedade com este nome.", field: null },
        }),
      ),
    );
    renderPage(<PropertiesPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações da propriedade Paraúna" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Renomear" }));
    const dialog = await screen.findByRole("dialog", { name: "Renomear a propriedade Paraúna" });
    const name = within(dialog).getByRole("textbox", { name: "Nome" });
    await userEvent.clear(name);
    await userEvent.type(name, "Santa Rita");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await within(dialog).findByText("Já existe uma propriedade com este nome.")).toBeInTheDocument();
  });

  it("links each propriedade to its talhões", async () => {
    serveFields();
    renderPage(<PropertiesPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações da propriedade Paraúna" }));
    expect(await screen.findByRole("menuitem", { name: "Ver talhões" })).toHaveAttribute(
      "href",
      `/lavoura/talhoes?propriedade=${PROPERTY_ID}`,
    );
  });
});
