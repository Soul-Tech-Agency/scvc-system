import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aDryer } from "../test/factories";
import { errorJson, lastQuery, renderPage, serveDryers } from "../test/helpers";
import { DryersPage } from "./dryers-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const SECADOR_1 = aDryer();
const SECADOR_2 = aDryer({ id: "dryer-2", name: "Secador 2", temperature_names: ["Entrada do ar", "Massa", "Saída"] });

describe("DryersPage", () => {
  beforeEach(() => {
    resetNavigation();
    vi.restoreAllMocks();
  });

  it("lists the dryers with their temperature names and row actions", async () => {
    const served = serveDryers([SECADOR_1, SECADOR_2]);
    const user = userEvent.setup();
    renderPage(<DryersPage />);

    expect(await screen.findByText("2 secadores")).toBeInTheDocument();
    const table = screen.getByRole("table", { name: "Lista de secadores" });
    expect(within(table).getByText("Entrada do ar · Massa · Saída")).toBeInTheDocument();
    expect(within(table).getByText("Temperatura 1 · Temperatura 2 · Temperatura 3")).toBeInTheDocument();
    expect(lastQuery(served).get("per_page")).toBe("100");
    expect(screen.getByRole("navigation", { name: "Páginas de secadores e silos" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);

    await user.click(within(table).getByRole("button", { name: "Ações do secador Secador 2" }));
    expect(screen.getByRole("menuitem", { name: "Ver turnos" })).toHaveAttribute("href", "/secagem/turnos?secador=dryer-2&periodo=todos");
    expect(screen.getByRole("menuitem", { name: "Ver histórico" })).toHaveAttribute("href", "/auditoria/alteracoes?entidade=dryer&registro=dryer-2");
    expect(screen.getByRole("menuitem", { name: "Editar" })).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Remover" })).toBeInTheDocument();
  });

  it("shows the first-use empty state with the create button", async () => {
    serveDryers([]);
    renderPage(<DryersPage />);
    expect(await screen.findByRole("heading", { name: "Nenhum secador cadastrado" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cadastrar secador" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("searches by name through the URL and clears an empty search", async () => {
    const served = serveDryers([SECADOR_1]);
    const user = userEvent.setup();
    renderPage(<DryersPage />, { searchParams: "?busca=xyz" });
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(lastQuery(served).get("search")).toBe("xyz");
    await user.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0]);
    expect(await screen.findByText("Secador 1")).toBeInTheDocument();
  });

  it("registers a dryer with the default temperature names", async () => {
    serveDryers([]);
    const posted: unknown[] = [];
    server.use(
      http.post("/dryers", async ({ request, response }) => {
        const body = await request.json();
        posted.push(body);
        return response(201).json({ data: aDryer({ id: "new", name: body.name }) });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<DryersPage />);

    await user.click(await screen.findByRole("button", { name: "Cadastrar secador" }));
    const dialog = screen.getByRole("dialog", { name: "Novo secador" });
    expect(within(dialog).getByRole("textbox", { name: "Nome" })).toHaveFocus();
    expect(within(dialog).getByRole("group", { name: "Nomes das temperaturas" })).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Nome da temperatura 2" })).toHaveValue("Temperatura 2");
    await user.click(within(dialog).getByRole("button", { name: "Cadastrar secador" }));
    expect(await within(dialog).findByText("Informe o nome do secador.")).toBeInTheDocument();
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);

    await user.type(within(dialog).getByRole("textbox", { name: "Nome" }), "  Secador 1 ");
    await user.click(within(dialog).getByRole("button", { name: "Cadastrar secador" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Secador cadastrado."));
    expect(posted).toEqual([{ name: "Secador 1", temperature_names: ["Temperatura 1", "Temperatura 2", "Temperatura 3"] }]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("puts dryer_name_in_use under Nome", async () => {
    serveDryers([]);
    server.use(
      http.post("/dryers", ({ response }) => response(409).json(errorJson("dryer_name_in_use", "Já existe um secador com este nome."))),
    );
    const user = userEvent.setup();
    renderPage(<DryersPage />);
    await user.click(await screen.findByRole("button", { name: "Cadastrar secador" }));
    const dialog = screen.getByRole("dialog");
    await user.type(within(dialog).getByRole("textbox", { name: "Nome" }), "Secador 1");
    await user.click(within(dialog).getByRole("button", { name: "Cadastrar secador" }));
    expect(await within(dialog).findByText("Já existe um secador com este nome.")).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Nome" })).toHaveFocus();
  });

  it("edits a dryer sending only the changed fields", async () => {
    serveDryers([SECADOR_2]);
    const patched: unknown[] = [];
    server.use(
      http.patch("/dryers/{id}", async ({ request, response }) => {
        const body = await request.json();
        patched.push(body);
        return response(200).json({ data: { ...SECADOR_2, temperature_names: body.temperature_names ?? SECADOR_2.temperature_names } });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<DryersPage />);

    await user.click(await screen.findByRole("button", { name: "Ações do secador Secador 2" }));
    await user.click(screen.getByRole("menuitem", { name: "Editar" }));
    const dialog = screen.getByRole("dialog", { name: "Editar o secador Secador 2" });
    expect(within(dialog).getByText("Mudar um nome muda também as fichas antigas deste secador.")).toBeInTheDocument();
    const massa = within(dialog).getByRole("textbox", { name: "Nome da temperatura 2" });
    await user.clear(massa);
    await user.type(massa, "Grão");
    await user.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(patched).toEqual([{ temperature_names: ["Entrada do ar", "Grão", "Saída"] }]);
  });

  it("removes a dryer after confirming and focuses the heading", async () => {
    serveDryers([SECADOR_1]);
    let removed = false;
    server.use(
      http.delete("/dryers/{id}", ({ response }) => {
        removed = true;
        return response(200).json({ data: { ...SECADOR_1, deleted_at: "2026-03-20T10:00:00Z" } });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<DryersPage />);

    await user.click(await screen.findByRole("button", { name: "Ações do secador Secador 1" }));
    await user.click(screen.getByRole("menuitem", { name: "Remover" }));
    const dialog = screen.getByRole("alertdialog", { name: "Remover o secador Secador 1?" });
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Secador removido."));
    expect(removed).toBe(true);
    await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: "Secadores" })).toHaveFocus());
  });

  it("hides the actions a read-only member can't use", async () => {
    serveDryers([SECADOR_1]);
    renderPage(<DryersPage />, { membership: restrictedTo("dryer:read") });
    expect(await screen.findByText("Secador 1")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Novo secador" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ações do secador Secador 1" })).not.toBeInTheDocument();
  });

  it("shows the forbidden state without dryer:read", async () => {
    renderPage(<DryersPage />, { membership: restrictedTo("drying_shift:read") });
    expect(screen.getByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});
