import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aCompany } from "@/test/factories";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { AREA_ID, JOAO, PEDRO, aResponsible, aSector, anArea } from "../test/factories";
import { errorJson, serveAreas, serveSectors, wire } from "../test/helpers";
import { AREAS_READ_ONLY, AreasPage } from "./areas-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const BARRACAO = anArea({ id: "area-b", name: "Barracão" });
const ANIMAIS = anArea({ id: "area-a", name: "Animais" });
const GALINHEIRO = aSector({
  id: "s1",
  name: "Galinheiro",
  area: { id: "area-b", name: "Barracão" },
  caretakers: [JOAO, { ...PEDRO, member: false, status: "removed" }],
  what_to_look_at: "Comedouros, água, ovos",
});
const OFICINA = aSector({ id: "s2", name: "Oficina", area: { id: "area-b", name: "Barracão" }, caretakers: [], frequency_days: 7 });

describe("AreasPage", () => {
  beforeEach(() => {
    resetNavigation();
  });

  it("groups the setores by área with their caretakers and frequency", async () => {
    serveAreas([ANIMAIS, BARRACAO]);
    serveSectors([GALINHEIRO, OFICINA]);
    renderInCompany(<AreasPage />);

    expect(await screen.findByText("2 áreas · 2 setores")).toBeInTheDocument();
    const barracao = screen.getByRole("region", { name: /Barracão/ });
    const table = within(barracao).getByRole("table", { name: "Setores de Barracão" });
    expect(within(table).getByRole("link", { name: "Galinheiro" })).toHaveAttribute("href", "/tarefas/setores/s1");
    expect(within(table).getByText("João Silva, Pedro Lima (não é mais membro)")).toBeInTheDocument();
    expect(within(table).getByText("Todo dia")).toBeInTheDocument();
    expect(within(table).getByText("A cada 7 dias")).toBeInTheDocument();
    expect(within(table).getByText("Sem responsável")).toBeInTheDocument();
    const animais = screen.getByRole("region", { name: /Animais/ });
    expect(within(animais).getByText("Nenhum setor nesta área.")).toBeInTheDocument();
    expect(within(animais).getByRole("link", { name: "Cadastrar setor" })).toHaveAttribute("href", "/tarefas/setores/novo?area=area-a");
    expect(screen.getByRole("link", { name: "Novo setor" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Nova área" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("writes the marks of employee caretakers (no access, terminated, removed)", async () => {
    serveAreas([BARRACAO]);
    serveSectors([
      aSector({
        id: "s3",
        name: "Horta",
        area: { id: "area-b", name: "Barracão" },
        caretakers: [
          aResponsible({ kind: "employee", id: "e1", user_id: null, name: "Luiz Rocha", member: false, access: false }),
          aResponsible({ kind: "employee", id: "e2", user_id: null, name: "Ana", member: false, status: "terminated" }),
          aResponsible({ kind: "employee", id: "e3", user_id: null, name: null, member: false, status: "removed" }),
        ],
      }),
    ]);
    renderInCompany(<AreasPage />);

    expect(await screen.findByText("Luiz Rocha (sem acesso), Ana (desligado), Funcionário removido")).toBeInTheDocument();
  });

  it("shows the first-use card for a farm and creates the checked áreas one by one", async () => {
    serveAreas([]);
    serveSectors([]);
    const posted: string[] = [];
    server.use(
      http.post("/areas", async ({ request, response }) => {
        const body = await request.json();
        posted.push(body.name ?? "");
        if (body.name === "Sede") return response(409).json(errorJson("area_name_in_use", "Já existe uma área com este nome.", "name"));
        return response(201).json({ data: anArea({ id: `id-${body.name}`, name: body.name }) });
      }),
    );
    const user = userEvent.setup();
    renderInCompany(<AreasPage />, { company: aCompany({ kind: "farm" }) });

    expect(await screen.findByRole("heading", { name: "Nenhuma área cadastrada" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Criar 6 áreas" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Novo setor" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("checkbox", { name: "Frota" }));
    await user.type(screen.getByRole("textbox", { name: "Outra área" }), "Pomar");
    await user.click(screen.getByRole("button", { name: "Adicionar" }));
    expect(screen.getByRole("checkbox", { name: "Pomar" })).toBeChecked();
    expect(await seriousAxeViolations()).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Criar 6 áreas" }));

    await waitFor(() => expect(posted).toEqual(["Barracão", "Animais", "Sede", "Campo", "Silo", "Pomar"]));
    expect(await screen.findByText("Já existe uma área com este nome.")).toBeInTheDocument();
  });

  it("suggests the cerealista's áreas and moves the counter past a repeated name", async () => {
    serveAreas([]);
    serveSectors([]);
    let release = () => {};
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.post("/areas", async ({ request, response }) => {
        const body = await request.json();
        if (body.name === "Silos e Armazenagem") return response(409).json(errorJson("area_name_in_use", "Já existe uma área com este nome.", "name"));
        if (body.name === "Balança e Recepção") await gate;
        return response(201).json({ data: anArea({ id: `id-${body.name}`, name: body.name }) });
      }),
    );
    const user = userEvent.setup();
    renderInCompany(<AreasPage />, { company: aCompany({ kind: "grain_merchant" }) });

    await screen.findByRole("button", { name: "Criar 6 áreas" });
    expect(screen.getAllByRole("checkbox")).toHaveLength(6);
    for (const name of ["Silos e Armazenagem", "Balança e Recepção", "Pátio e Limpeza", "Escritório", "Manutenção", "Geral"]) {
      expect(screen.getByRole("checkbox", { name })).toBeChecked();
    }
    for (const name of ["Escritório", "Manutenção", "Geral"]) await user.click(screen.getByRole("checkbox", { name }));
    await user.type(screen.getByRole("textbox", { name: "Outra área" }), "Expedição{Enter}");
    expect(screen.getByRole("checkbox", { name: "Expedição" })).toBeChecked();
    await user.click(screen.getByRole("button", { name: "Criar 4 áreas" }));

    expect(await screen.findByRole("button", { name: /Criando… 2 de 4/ })).toBeInTheDocument();
    release();
    expect(await screen.findByText("Já existe uma área com este nome.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("status", { name: "" })).toHaveTextContent("3 áreas criadas."));
  });

  it("stops at the first failure and keeps what was created", async () => {
    serveAreas([]);
    serveSectors([]);
    let calls = 0;
    server.use(
      http.post("/areas", async ({ request, response }) => {
        calls += 1;
        const body = await request.json();
        if (calls === 2) return response(500).json(errorJson("internal", "Erro interno. Tente novamente."));
        return response(201).json({ data: anArea({ id: `id-${body.name}`, name: body.name }) });
      }),
    );
    const user = userEvent.setup();
    renderInCompany(<AreasPage />);

    await user.click(await screen.findByRole("button", { name: "Criar 6 áreas" }));
    expect(await screen.findByText("Criamos 1 de 6 áreas. Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: "Silos e Armazenagem" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Criar 5 áreas" })).toBeInTheDocument();
    expect(calls).toBe(2);
  });

  it("tells a member who cannot create to ask an owner", async () => {
    serveAreas([]);
    serveSectors([]);
    renderInCompany(<AreasPage />, { membership: restrictedTo() });

    expect(await screen.findByText(/Peça a um dono para cadastrar as áreas./)).toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Nova área" })).not.toBeInTheDocument();
  });

  it("is read-only without sector permissions", async () => {
    serveAreas([BARRACAO]);
    serveSectors([GALINHEIRO]);
    const user = userEvent.setup();
    renderInCompany(<AreasPage />, { membership: restrictedTo() });

    expect(await screen.findByText(AREAS_READ_ONLY)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Novo setor" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ações da área Barracão" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Ações do setor Galinheiro" }));
    expect(screen.getByRole("menuitem", { name: "Ver" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Remover" })).not.toBeInTheDocument();
  });

  it("creates an área in the dialog and shows a repeated name under the field", async () => {
    serveAreas([BARRACAO]);
    serveSectors([]);
    server.use(
      http.post("/areas", ({ response }) =>
        response(409).json(errorJson("area_name_in_use", "Já existe uma área com este nome.", "name")),
      ),
    );
    const user = userEvent.setup();
    renderInCompany(<AreasPage />);

    await user.click(await screen.findByRole("button", { name: "Nova área" }));
    const dialog = await screen.findByRole("dialog", { name: "Nova área" });
    await user.click(within(dialog).getByRole("button", { name: "Cadastrar área" }));
    expect(await within(dialog).findByText("Informe o nome da área.")).toBeInTheDocument();
    await user.type(within(dialog).getByRole("textbox", { name: "Nome" }), "Barracão");
    await user.click(within(dialog).getByRole("button", { name: "Cadastrar área" }));
    expect(await within(dialog).findByText("Já existe uma área com este nome.")).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Nome" })).toHaveFocus();
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it("renames an área with PATCH", async () => {
    serveAreas([BARRACAO]);
    serveSectors([]);
    const bodies: unknown[] = [];
    server.use(
      http.patch("/areas/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: { ...BARRACAO, name: "Galpão" } });
      }),
    );
    const user = userEvent.setup();
    renderInCompany(<AreasPage />);

    await user.click(await screen.findByRole("button", { name: "Ações da área Barracão" }));
    await user.click(screen.getByRole("menuitem", { name: "Renomear" }));
    const dialog = await screen.findByRole("dialog", { name: "Renomear a área Barracão" });
    const name = within(dialog).getByRole("textbox", { name: "Nome" });
    await user.clear(name);
    await user.type(name, "Galpão");
    await user.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ name: "Galpão" }]));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("keeps the remove dialog open when the área still has setores", async () => {
    serveAreas([anArea({ id: AREA_ID, name: "Barracão" })]);
    serveSectors([]);
    server.use(
      http.delete("/areas/{id}", ({ response }) =>
        response(422).json(errorJson("area_in_use", "Esta área tem setores ativos. Desative os setores antes.")),
      ),
    );
    const user = userEvent.setup();
    renderInCompany(<AreasPage />);

    await user.click(await screen.findByRole("button", { name: "Ações da área Barracão" }));
    await user.click(screen.getByRole("menuitem", { name: "Remover" }));
    const dialog = screen.getByRole("alertdialog", { name: "Remover a área Barracão?" });
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(await within(dialog).findByText("Esta área tem setores ativos. Desative os setores antes.")).toBeInTheDocument();
    expect(within(dialog).getByText("Remova os setores da área ou mude-os para outra área e tente de novo.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Fechar" })).toBeInTheDocument();
  });

  it("removes a setor after confirming", async () => {
    serveAreas([BARRACAO]);
    serveSectors([GALINHEIRO]);
    const removed: string[] = [];
    server.use(
      http.delete("/sectors/{id}", ({ params, response }) => {
        removed.push(String(params.id));
        return response(200).json({ data: wire({ ...GALINHEIRO, deleted_at: "2026-10-17T12:00:00Z" }) });
      }),
    );
    const user = userEvent.setup();
    renderInCompany(<AreasPage />);

    await user.click(await screen.findByRole("button", { name: "Ações do setor Galinheiro" }));
    await user.click(screen.getByRole("menuitem", { name: "Remover" }));
    const dialog = screen.getByRole("alertdialog", { name: "Remover o setor Galinheiro?" });
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(removed).toEqual(["s1"]));
  });

  it("shows the API's message with a retry when loading fails", async () => {
    serveSectors([]);
    server.use(http.get("/areas", ({ response }) => response(500).json(errorJson("internal", "Erro interno. Tente novamente."))));
    renderInCompany(<AreasPage />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });
});
