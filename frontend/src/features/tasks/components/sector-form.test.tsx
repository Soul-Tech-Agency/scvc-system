import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { HttpResponse, http as mswHttp } from "msw";

import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { AREA_ID, JOAO, JOAO_ID, LUIZ_ID, PEDRO, SECTOR_ID, aSector, anArea } from "../test/factories";
import { errorJson, serveAreas, wire, serveMemberNames, servePeople, serveSectors } from "../test/helpers";
import { SECTOR_TEXTS, SectorCreatePage, SectorEditPage, changedSectorFields } from "./sector-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const SILOS = anArea();
const BARRACAO = anArea({ id: "area-b", name: "Barracão" });

function capturePost() {
  const bodies: unknown[] = [];
  server.use(
    http.post("/sectors", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(201).json({ data: wire(aSector()) });
    }),
  );
  return bodies;
}

describe("SectorCreatePage", () => {
  beforeEach(() => {
    resetNavigation();
    serveMemberNames();
    servePeople();
  });

  afterEach(() => {
    window.history.replaceState(null, "", "/");
  });

  it("registers a setor with the only área preselected and the default frequency", async () => {
    serveAreas([SILOS]);
    const bodies = capturePost();
    const user = userEvent.setup();
    renderInCompany(<SectorCreatePage />);

    const name = screen.getByRole("textbox", { name: "Nome" });
    expect(name).toHaveFocus();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Área" })).toHaveTextContent("Silos e Armazenagem"));
    expect(screen.getByRole("textbox", { name: "De quantos em quantos dias é vistoriado" })).toHaveValue("1");
    expect(await seriousAxeViolations()).toEqual([]);
    await user.type(name, " Moega ");
    await user.click(screen.getByRole("button", { name: "Cadastrar setor" }));

    await waitFor(() =>
      expect(bodies).toEqual([
        { name: "Moega", area_id: AREA_ID, caretakers: [], what_to_look_at: null, frequency_days: 1 },
      ]),
    );
    expect(router.push).toHaveBeenCalledWith("/tarefas/areas");
  });

  it("presets the área from the link", async () => {
    window.history.replaceState(null, "", "/tarefas/setores/novo?area=area-b");
    serveAreas([SILOS, BARRACAO]);
    renderInCompany(<SectorCreatePage />);

    await waitFor(() => expect(screen.getByRole("combobox", { name: "Área" })).toHaveTextContent("Barracão"));
  });

  it("validates the fields before sending", async () => {
    serveAreas([SILOS, BARRACAO]);
    const bodies = capturePost();
    const user = userEvent.setup();
    renderInCompany(<SectorCreatePage />);

    const frequency = screen.getByRole("textbox", { name: "De quantos em quantos dias é vistoriado" });
    await user.clear(frequency);
    await user.type(frequency, "0");
    await user.click(screen.getByRole("button", { name: "Cadastrar setor" }));

    expect(await screen.findByText("Informe o nome do setor.")).toBeInTheDocument();
    expect(screen.getByText("Escolha uma área ativa.")).toBeInTheDocument();
    expect(screen.getByText("Informe de quantos em quantos dias o setor é vistoriado.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("puts a repeated name under Nome and a 4th caretaker under its field", async () => {
    serveAreas([SILOS]);
    let calls = 0;
    server.use(
      http.post("/sectors", ({ response }) => {
        calls += 1;
        return calls === 1
          ? response(409).json(errorJson("sector_name_in_use", "Já existe um setor com este nome.", "name"))
          : response(422).json(errorJson("invalid", "Escolha no máximo 3 responsáveis pelo setor.", "caretakers"));
      }),
    );
    const user = userEvent.setup();
    renderInCompany(<SectorCreatePage />);

    await waitFor(() => expect(screen.getByRole("combobox", { name: "Área" })).toHaveTextContent("Silos e Armazenagem"));
    await user.type(screen.getByRole("textbox", { name: "Nome" }), "Moega");
    await user.click(screen.getByRole("button", { name: "Cadastrar setor" }));
    expect(await screen.findByText("Já existe um setor com este nome.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveFocus();

    await user.type(screen.getByRole("textbox", { name: "Nome" }), "2");
    await user.click(screen.getByRole("button", { name: "Cadastrar setor" }));
    expect(await screen.findByText("Escolha no máximo 3 responsáveis pelo setor.")).toBeInTheDocument();
  });

  it("chooses caretakers (members and employees) by name and sends {kind, id} references", async () => {
    serveAreas([SILOS]);
    const bodies = capturePost();
    const user = userEvent.setup();
    renderInCompany(<SectorCreatePage />);

    await waitFor(() => expect(screen.getByRole("combobox", { name: "Área" })).toHaveTextContent("Silos e Armazenagem"));
    await user.type(screen.getByRole("textbox", { name: "Nome" }), "Moega");
    await user.click(screen.getByRole("combobox", { name: /Responsáveis pelo setor/ }));
    await user.click(await screen.findByRole("option", { name: "João Silva" }));
    await user.click(await screen.findByRole("option", { name: /Luiz Rocha/ }));
    await user.keyboard("{Escape}");
    expect(screen.getByRole("button", { name: "Remover João Silva dos responsáveis" })).toBeInTheDocument();
    expect(screen.getByText("Luiz Rocha (sem acesso)")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Cadastrar setor" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ caretakers: [{ kind: "member", id: JOAO_ID }, { kind: "employee", id: LUIZ_ID }] });
  });

  it("blocks the form when the company has no área", async () => {
    serveAreas([]);
    renderInCompany(<SectorCreatePage />);

    expect(await screen.findByText(SECTOR_TEXTS.noAreas)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar áreas" })).toHaveAttribute("href", "/tarefas/areas");
    expect(screen.getByRole("button", { name: "Cadastrar setor" })).toBeDisabled();
    expect(screen.queryByRole("combobox", { name: "Área" })).not.toBeInTheDocument();
  });

  it("shows the frequency unit as visible text", async () => {
    serveAreas([SILOS]);
    renderInCompany(<SectorCreatePage />);
    const unit = await screen.findByText("dia(s)");
    expect(unit).not.toHaveAttribute("aria-hidden");
  });

  it("shows a missing área or caretaker in an alert with a refresh", async () => {
    serveAreas([SILOS]);
    server.use(
      mswHttp.post(`${API_URL}/sectors`, () => HttpResponse.json(errorJson("not_found", "Registro não encontrado."), { status: 404 })),
    );
    const user = userEvent.setup();
    renderInCompany(<SectorCreatePage />);

    await waitFor(() => expect(screen.getByRole("combobox", { name: "Área" })).toHaveTextContent("Silos e Armazenagem"));
    await user.type(screen.getByRole("textbox", { name: "Nome" }), "Moega");
    await user.click(screen.getByRole("button", { name: "Cadastrar setor" }));
    expect(await screen.findByText("Registro não encontrado.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Atualizar listas" })).toBeInTheDocument();
  });

  it("is forbidden without sector:create", () => {
    serveAreas([SILOS]);
    renderInCompany(<SectorCreatePage />, { membership: restrictedTo("sector:update") });
    expect(screen.queryByRole("textbox", { name: "Nome" })).not.toBeInTheDocument();
  });
});

describe("SectorEditPage", () => {
  const sector = aSector({ caretakers: [JOAO, { ...PEDRO, member: false, status: "removed" }], frequency_days: 7 });

  beforeEach(() => {
    resetNavigation();
    serveMemberNames();
    serveAreas([SILOS, BARRACAO]);
    serveSectors([sector]);
  });

  it("sends only the changed fields", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.patch("/sectors/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: wire(sector) });
      }),
    );
    const user = userEvent.setup();
    renderInCompany(<SectorEditPage id={SECTOR_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Moega" })).toBeInTheDocument();
    expect(screen.getByText("Pedro Lima (não é mais membro)")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
    const frequency = screen.getByRole("textbox", { name: "De quantos em quantos dias é vistoriado" });
    await user.clear(frequency);
    await user.type(frequency, "3");
    await user.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(bodies).toEqual([{ frequency_days: 3 }]));
    expect(router.push).toHaveBeenCalledWith("/tarefas/areas");
  });

  it("offers a refresh on a 409 conflict", async () => {
    server.use(
      http.patch("/sectors/{id}", ({ response }) =>
        response(409).json(errorJson("conflict", "O registro mudou enquanto você editava. Atualize e tente de novo.")),
      ),
    );
    const user = userEvent.setup();
    renderInCompany(<SectorEditPage id={SECTOR_ID} />);

    const name = await screen.findByRole("textbox", { name: "Nome" });
    await user.type(name, "s");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("O registro mudou enquanto você editava. Atualize e tente de novo.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Moega"));
  });

  it("tells where the observations go when the área changes", async () => {
    const user = userEvent.setup();
    renderInCompany(<SectorEditPage id={SECTOR_ID} />);

    const area = await screen.findByRole("combobox", { name: "Área" });
    expect(screen.queryByText(SECTOR_TEXTS.areaChanged)).not.toBeInTheDocument();
    await user.click(area);
    await user.click(await screen.findByRole("option", { name: "Barracão" }));
    expect(await screen.findByText(SECTOR_TEXTS.areaChanged)).toBeInTheDocument();
  });

  it("opens a removed setor read-only with its alert", async () => {
    serveSectors([{ ...sector, deleted_at: "2026-10-20T12:00:00Z" }]);
    const user = userEvent.setup();
    renderInCompany(<SectorEditPage id={SECTOR_ID} />);

    expect(await screen.findByText("Este setor foi removido.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Ações do setor Moega" }));
    expect(screen.queryByRole("menuitem", { name: "Remover setor" })).not.toBeInTheDocument();
  });

  it("is read-only without sector:update", async () => {
    renderInCompany(<SectorEditPage id={SECTOR_ID} />, { membership: restrictedTo() });

    expect(await screen.findByText(SECTOR_TEXTS.readOnly)).toBeInTheDocument();
    expect(screen.getByText("A cada 7 dias")).toBeInTheDocument();
    expect(screen.getByText("João Silva, Pedro Lima (não é mais membro)")).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Voltar" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("removes the setor from the header menu", async () => {
    const removed: string[] = [];
    server.use(
      http.delete("/sectors/{id}", ({ params, response }) => {
        removed.push(String(params.id));
        return response(200).json({ data: wire(sector) });
      }),
    );
    const user = userEvent.setup();
    renderInCompany(<SectorEditPage id={SECTOR_ID} />);

    await user.click(await screen.findByRole("button", { name: "Ações do setor Moega" }));
    await user.click(screen.getByRole("menuitem", { name: "Remover setor" }));
    const dialog = screen.getByRole("alertdialog", { name: "Remover o setor Moega?" });
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(removed).toEqual([SECTOR_ID]));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/tarefas/areas"));
  });

  it("says when the setor does not exist", async () => {
    renderInCompany(<SectorEditPage id="missing" />);
    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para Áreas e setores" })).toHaveAttribute("href", "/tarefas/areas");
  });
});

describe("changedSectorFields", () => {
  it("is empty when nothing changed and catches a cleared text", () => {
    const sector = aSector();
    const same = {
      name: sector.name,
      area_id: sector.area.id,
      caretakers: sector.caretakers.map(({ kind, id }) => ({ kind, id })),
      what_to_look_at: sector.what_to_look_at,
      frequency_days: sector.frequency_days,
    };
    expect(changedSectorFields(sector, same)).toEqual({});
    expect(changedSectorFields(sector, { ...same, what_to_look_at: null })).toEqual({ what_to_look_at: null });
  });
});
