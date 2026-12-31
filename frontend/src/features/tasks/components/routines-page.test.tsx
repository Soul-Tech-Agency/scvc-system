import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import type { Routine } from "../api/routines";
import { AREA_ID, LUIZ_ID, PEDRO_ID, ROUTINE_ID, SECTOR_ID, aResponsible, aRoutine, aSector, anArea } from "../test/factories";
import { NOT_FOUND, errorJson, lastQuery, serveAreas, serveMe, servePeople, serveRoutines, serveSectors, wire } from "../test/helpers";
import { RoutinesPage } from "./routines-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const JOAO = aResponsible({ name: "João" });
const MARIA = aResponsible({ id: PEDRO_ID, user_id: PEDRO_ID, name: "Maria", member: false, status: "removed" });
const JOSE = aResponsible({ kind: "employee", id: LUIZ_ID, user_id: null, name: "José", member: false, access: false });

const HENS = aRoutine({ sector: { id: SECTOR_ID, name: "Galinheiro" } });
const HOPPER = aRoutine({
  id: "r2",
  title: "Limpar a moega",
  responsibles: [JOAO, MARIA, JOSE],
  recurrence: { kind: "weekly", every_days: null, weekdays: [1, 4] },
  items: [],
});

function open({ membership, searchParams = "" }: { membership?: ActiveCompany["membership"]; searchParams?: string } = {}) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} hasMemory>
      <RoutinesPage />
    </NuqsTestingAdapter>,
    membership ? { membership } : {},
  );
}

const table = () => screen.findByRole("table", { name: "Lista de rotinas" });

async function openActions(title: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Ações da rotina ${title}` }));
  return screen.getAllByRole("menuitem").map((item) => item.textContent);
}

beforeEach(() => {
  resetNavigation();
  setViewportWidth(1280);
  serveMe();
  servePeople([
    { kind: "member", id: JOAO.id, name: "João", access: true },
    { kind: "employee", id: LUIZ_ID, name: "José", access: false },
  ]);
  serveAreas([anArea()]);
  serveSectors([aSector()]);
  vi.spyOn(notify, "success");
});

afterEach(() => vi.restoreAllMocks());

describe("RoutinesPage", () => {
  it("lists each routine with its place, people, repetition, and number of items (AC-26)", async () => {
    const served = serveRoutines([HENS, HOPPER]);
    open();

    const [, hens, hopper] = within(await table()).getAllByRole("row");
    expect(within(hens).getByRole("link", { name: "Tratar as galinhas" })).toHaveAttribute("href", `/tarefas/rotinas/${ROUTINE_ID}`);
    expect(within(hens).getAllByRole("cell").map((cell) => cell.textContent).slice(1, 5)).toEqual([
      "Silos e Armazenagem · Galinheiro",
      "João",
      "Todo dia",
      "3",
    ]);
    expect(within(hopper).getAllByRole("cell").map((cell) => cell.textContent).slice(1, 5)).toEqual([
      "Silos e Armazenagem",
      "João, Maria (não é mais membro) +1",
      "Semanal: seg, qui",
      "0",
    ]);
    expect(screen.getByText("2 rotinas")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Nova rotina" })).toHaveAttribute("href", "/tarefas/rotinas/nova");
    const pages = within(screen.getByRole("navigation", { name: "Páginas de rotinas" }));
    expect(pages.getByRole("link", { name: "Execuções" })).toHaveAttribute("href", "/tarefas/execucoes");
    expect(Object.fromEntries(lastQuery(served))).toEqual({ page: "1", per_page: "20" });
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("shows the same on a phone, with 44 px to touch", async () => {
    setViewportWidth(320);
    serveRoutines([HOPPER]);
    open();

    const link = await screen.findByRole("link", { name: "Limpar a moega" });
    expect(link).toHaveClass("min-h-11");
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.getByText(/Semanal: seg, qui · 0 itens/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ações da rotina Limpar a moega" })).toHaveClass("max-md:size-11");
  });

  it("turns the filters of the link into the API's, a member and an employee each in its own way", async () => {
    const served = serveRoutines([HENS]);
    const first = open({ searchParams: `?area=${AREA_ID}&setor=${SECTOR_ID}&responsavel=${JOAO.id}` });
    await table();
    expect(Object.fromEntries(lastQuery(served))).toEqual({
      page: "1",
      per_page: "20",
      area_id: AREA_ID,
      sector_id: SECTOR_ID,
      responsible_id: JOAO.id,
    });
    first.unmount();

    open({ searchParams: `?responsavel=f.${LUIZ_ID}` });
    await table();
    await waitFor(() => expect(lastQuery(served).get("responsible_kind")).toBe("employee"));
    expect(lastQuery(served).get("responsible_id")).toBe(LUIZ_ID);
  });

  it("does not offer who left the company: the API has no such filter for routines", async () => {
    const served = serveRoutines([HENS]);
    open({ searchParams: "?responsavel=ex" });
    await table();
    expect(Object.fromEntries(lastQuery(served))).toEqual({ page: "1", per_page: "20" });

    await userEvent.click(screen.getByRole("combobox", { name: /^Responsável/ }));
    expect(await screen.findByRole("option", { name: /José/ })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: "Quem saiu da companhia" })).not.toBeInTheDocument();
  });

  it("offers only what the member may do", async () => {
    serveRoutines([HENS]);
    const owner = open();
    expect(await openActions("Tratar as galinhas")).toEqual(["Editar", "Ver execuções", "Ver histórico", "Remover"]);
    expect(screen.getByRole("menuitem", { name: "Ver execuções" })).toHaveAttribute(
      "href",
      `/tarefas/execucoes?rotina=${ROUTINE_ID}`,
    );
    owner.unmount();

    open({ membership: restrictedTo("routine:read") });
    expect(await openActions("Tratar as galinhas")).toEqual(["Ver", "Ver execuções"]);
    expect(screen.queryByRole("link", { name: "Nova rotina" })).not.toBeInTheDocument();
  });

  it("removes a routine after confirming, says it, and goes back to the title", async () => {
    let rows: Routine[] = [HENS, HOPPER];
    const removed: string[] = [];
    server.use(
      http.get("/routines", ({ response }) => response(200).json(wire({ data: rows, meta: { page: 1, per_page: 20, total: rows.length } }))),
      http.delete("/routines/{id}", ({ params, response }) => {
        removed.push(params.id);
        rows = [HOPPER];
        return response(200).json(wire({ data: { ...HENS, deleted_at: "2026-10-17T12:00:00Z" } }));
      }),
    );
    open();

    await openActions("Tratar as galinhas");
    await userEvent.click(screen.getByRole("menuitem", { name: "Remover" }));
    const dialog = screen.getByRole("alertdialog", { name: "Remover a rotina Tratar as galinhas?" });
    expect(dialog).toHaveTextContent(
      "Ela deixa de gerar execuções a partir de agora. As execuções que já existem continuam em Execuções. Esta ação não pode ser desfeita.",
    );
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Rotina removida."));
    expect(removed).toEqual([ROUTINE_ID]);
    await waitFor(() => expect(screen.queryByRole("link", { name: "Tratar as galinhas" })).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: "Rotinas" })).toHaveFocus());
  });

  it("closes the dialog and reads the list again when somebody else had removed it", async () => {
    let rows: Routine[] = [HENS];
    server.use(
      http.get("/routines", ({ response }) => response(200).json(wire({ data: rows, meta: { page: 1, per_page: 20, total: rows.length } }))),
      http.delete("/routines/{id}", ({ response }) => {
        rows = [];
        return response(404).json(NOT_FOUND);
      }),
    );
    open();

    await openActions("Tratar as galinhas");
    await userEvent.click(screen.getByRole("menuitem", { name: "Remover" }));
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Remover" }));

    expect(await screen.findByText("Nenhuma rotina cadastrada")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(notify.success).not.toHaveBeenCalled();
  });

  it("explains the empty list, and tells it from filters that match nothing", async () => {
    serveRoutines([]);
    const empty = open();
    expect(await screen.findByText("Nenhuma rotina cadastrada")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar rotina" })).toHaveAttribute("href", "/tarefas/rotinas/nova");
    empty.unmount();

    open({ searchParams: `?area=${AREA_ID}` });
    expect(
      await screen.findByText("Nenhuma rotina corresponde aos filtros. Confira o que você escolheu ou limpe os filtros."),
    ).toBeInTheDocument();
  });

  it("shows the API's message with a retry when loading fails", async () => {
    server.use(http.get("/routines", ({ response }) => response(500).json(errorJson("internal", "Erro interno. Tente novamente."))));
    open();
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    serveRoutines([HENS]);
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("link", { name: "Tratar as galinhas" })).toBeInTheDocument();
  });

  it("is forbidden without routine:read, also when the API says so", async () => {
    const member = open({ membership: restrictedTo("routine:create") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    member.unmount();

    server.use(http.get("/routines", ({ response }) => response(403).json(errorJson("forbidden", "Você não tem permissão."))));
    open();
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});
