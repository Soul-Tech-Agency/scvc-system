import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { aMember, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { MembersPage } from "./members-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const OWNER_ID = "01960000-0000-7000-8000-0000000000a1";
const RESTRICTED_ID = "01960000-0000-7000-8000-0000000000a2";

const lauro = aMember({
  id: OWNER_ID,
  name: "Lauro Tavares",
  email: "lauro@fazenda.com.br",
  phone: "+5514999991111",
  role: "owner",
  permissions: [],
});
const ana = aMember({ id: RESTRICTED_ID, permissions: ["partner:read"] });
const bia = aMember({
  id: "m3",
  name: "Bia Souza",
  email: "bia@fazenda.com.br",
  phone: "+5514999994444",
  permissions: ["partner:read", "partner:create"],
});
const caio = aMember({
  id: "m4",
  name: "Caio Lima",
  email: "caio@fazenda.com.br",
  role: "restricted",
  permissions: [],
});

function serveMembers(rows = [lauro, ana, bia, caio], total = rows.length) {
  let reads = 0;
  server.use(
    http.get("/members", ({ response }) => {
      reads += 1;
      return response(200).json({ data: rows, meta: { page: 1, per_page: 20, total } });
    }),
  );
  return () => reads;
}

function renderMembers(membership?: ActiveCompany["membership"]) {
  return renderInCompany(
    <NuqsTestingAdapter>
      <MembersPage />
    </NuqsTestingAdapter>,
    membership ? { membership } : {},
  );
}

async function openActions(name: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Ações de ${name}` }));
  return screen.getByRole("menu");
}

describe("MembersPage", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("lists the members for an owner, with the viewer marked and the permissions counted", async () => {
    serveMembers();
    renderMembers();

    expect(screen.getByRole("heading", { level: 1, name: "Membros" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Carregando…");
    expect(screen.getAllByTestId("loading-row")).toHaveLength(5);
    const table = await screen.findByRole("table", { name: "Lista de membros" });

    expect(screen.getByText("4 membros")).toBeInTheDocument();
    const [, ...rows] = within(table).getAllByRole("row");
    expect(within(rows[0]).getByText("Você")).toBeInTheDocument();
    expect(within(rows[0]).getByText("Dono")).toBeInTheDocument();
    expect(within(rows[0]).getByText("Todas")).toBeInTheDocument();
    expect(within(rows[0]).getByText("(14) 99999-1111")).toBeInTheDocument();
    expect(within(rows[1]).getByText("Restringido")).toBeInTheDocument();
    expect(within(rows[1]).getByText("1 permissão")).toBeInTheDocument();
    expect(within(rows[2]).getByText("2 permissões")).toBeInTheDocument();
    expect(within(rows[3]).getByText("Nenhuma")).toBeInTheDocument();
    expect(within(table).getByRole("link", { name: "Ana Pereira" })).toHaveAttribute(
      "href",
      `/membros/${RESTRICTED_ID}`,
    );
    expect(within(table).getByRole("columnheader", { name: "Ações" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Adicionar membro" })).toHaveAttribute(
      "href",
      "/membros/novo",
    );
    expect(screen.queryByRole("navigation", { name: "Paginação" })).not.toBeInTheDocument();
  });

  it("shows 'Sem e-mail' for a member who signed up with the celular alone", async () => {
    serveMembers([lauro, { ...ana, email: null }]);
    renderMembers();

    const table = await screen.findByRole("table", { name: "Lista de membros" });
    const [, , row] = within(table).getAllByRole("row");
    expect(within(row).getByText("Sem e-mail")).toBeInTheDocument();
  });

  it("gives an owner Editar and Remover on others, and Deixar a companhia on the own row", async () => {
    serveMembers();
    renderMembers();

    const menu = await openActions("Ana Pereira");
    expect(within(menu).getByRole("menuitem", { name: "Editar" })).toHaveAttribute(
      "href",
      `/membros/${RESTRICTED_ID}`,
    );
    expect(within(menu).getByRole("menuitem", { name: "Remover" })).toBeInTheDocument();
    expect(within(menu).queryByRole("menuitem", { name: "Deixar a companhia" })).not.toBeInTheDocument();
    await userEvent.keyboard("{Escape}");

    const own = await openActions("Lauro Tavares");
    expect(within(own).getByRole("menuitem", { name: "Editar" })).toBeInTheDocument();
    expect(within(own).queryByRole("menuitem", { name: "Remover" })).not.toBeInTheDocument();
    expect(within(own).getByRole("menuitem", { name: "Deixar a companhia" })).toBeInTheDocument();
  });

  it("never offers a restricted member a change on an owner's row", async () => {
    serveMembers();
    renderMembers(restrictedTo("member:read", "member:update", "member:delete"));

    const table = await screen.findByRole("table", { name: "Lista de membros" });
    expect(within(table).queryByRole("link", { name: "Lauro Tavares" })).not.toBeInTheDocument();
    expect(within(table).getByText("Lauro Tavares")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ações de Lauro Tavares" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Adicionar membro" })).not.toBeInTheDocument();

    const menu = await openActions("Bia Souza");
    expect(within(menu).getByRole("menuitem", { name: "Editar" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Remover" })).toBeInTheDocument();
  });

  it("shows only a reader's own leaving, and names without links", async () => {
    serveMembers();
    renderMembers(restrictedTo("member:read"));

    const table = await screen.findByRole("table", { name: "Lista de membros" });
    expect(within(table).queryAllByRole("link")).toHaveLength(0);
    expect(screen.queryByRole("button", { name: "Ações de Bia Souza" })).not.toBeInTheDocument();
    const own = await openActions("Ana Pereira");
    expect(within(own).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Deixar a companhia",
    ]);
  });

  it("invites to add someone when the viewer is the only member", async () => {
    serveMembers([lauro]);
    renderMembers();

    expect(
      await screen.findByText("Você é o único membro. Adicione quem trabalha com você."),
    ).toBeInTheDocument();
    expect(screen.getByText("1 membro")).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Adicionar membro" })).toHaveLength(2);
  });

  it("removes a member after confirming, reads the list again, and focuses the heading", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const reads = serveMembers();
    let removed: string | undefined;
    server.use(
      http.delete("/members/{id}", ({ params, response }) => {
        removed = params.id;
        return response(200).json({
          data: { ...ana, deleted_at: "2026-10-15T10:00:00Z" },
        });
      }),
    );
    renderMembers();

    const menu = await openActions("Ana Pereira");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = screen.getByRole("alertdialog", { name: "Remover Ana Pereira da companhia?" });
    expect(dialog).toHaveAccessibleDescription(
      "Ana Pereira perde o acesso à companhia na hora. A conta da pessoa continua existindo.",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Membro removido."));
    expect(removed).toBe(RESTRICTED_ID);
    await waitFor(() => expect(reads()).toBe(2));
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: "Membros" })).toHaveFocus(),
    );
  });

  it("keeps the removal dialog open with the API's message when the last owner would go", async () => {
    serveMembers([lauro, caio, { ...ana, role: "owner", permissions: [] }]);
    server.use(
      http.delete("/members/{id}", ({ response }) =>
        response(422).json(errorBody("last_owner", "A companhia precisa ter pelo menos um dono.")),
      ),
    );
    renderMembers();

    const menu = await openActions("Ana Pereira");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = screen.getByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("A companhia precisa ter pelo menos um dono.");
    expect(alert).toHaveTextContent("Torne outra pessoa dona antes.");
    expect(within(dialog).getByRole("button", { name: "Fechar" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Remover" })).not.toBeInTheDocument();
  });

  it("shows a conflict in a toast and reads the list again", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const reads = serveMembers();
    server.use(
      http.delete("/members/{id}", ({ response }) =>
        response(409).json(
          errorBody("conflict", "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente."),
        ),
      ),
    );
    renderMembers();

    const menu = await openActions("Bia Souza");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Remover" }));

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith(
        "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.",
      ),
    );
    await waitFor(() => expect(reads()).toBe(2));
  });

  it("leaves the company from the own row and goes to the companies", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveMembers();
    let removed: string | undefined;
    server.use(
      http.delete("/members/{id}", ({ params, response }) => {
        removed = params.id;
        return response(200).json({ data: { ...lauro, deleted_at: "2026-10-15T10:00:00Z" } });
      }),
    );
    renderMembers();

    const menu = await openActions("Lauro Tavares");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Deixar a companhia" }));
    const dialog = screen.getByRole("alertdialog", {
      name: "Deixar a companhia Cerealista Boa Safra?",
    });
    await userEvent.click(within(dialog).getByRole("button", { name: "Deixar a companhia" }));

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/companhias"));
    expect(removed).toBe(OWNER_ID);
    expect(success).toHaveBeenCalledWith("Você deixou Cerealista Boa Safra.");
  });

  it("shows the API's message with Tentar de novo when the list fails", async () => {
    let fail = true;
    server.use(
      http.get("/members", ({ response }) =>
        fail
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: [lauro], meta: { page: 1, per_page: 20, total: 1 } }),
      ),
    );
    renderMembers();

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(await screen.findByRole("table", { name: "Lista de membros" })).toBeInTheDocument();
  });

  it("shows the empty state when the API returns no member", async () => {
    serveMembers([]);
    renderMembers();

    expect(await screen.findByRole("heading", { name: "Nenhum membro" })).toBeInTheDocument();
  });

  it("shows the forbidden state on a 403, and without member:read asks nothing", async () => {
    server.use(
      http.get("/members", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    const first = renderMembers(restrictedTo("member:read"));
    expect(
      await screen.findByRole("heading", { name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
    first.unmount();

    const reads = serveMembers();
    renderMembers(restrictedTo("partner:read"));
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    expect(reads()).toBe(0);
  });

  it("shows the pager past 20 members", async () => {
    serveMembers([lauro, ana, bia, caio], 45);
    renderMembers();

    expect(await screen.findByText("1–20 de 45")).toBeInTheDocument();
    expect(screen.getByText("45 membros")).toBeInTheDocument();
  });

  it("turns each member into a list item on a phone", async () => {
    setViewportWidth(360);
    serveMembers();
    renderMembers();

    const list = await screen.findByRole("list", { name: "Lista de membros" });
    const items = within(list).getAllByRole("listitem");
    expect(items).toHaveLength(4);
    expect(within(items[1]).getByRole("link", { name: "Ana Pereira" })).toBeInTheDocument();
    expect(within(items[1]).getByText("ana@fazenda.com.br")).toBeInTheDocument();
    expect(within(items[1]).getByText("1 permissão")).toBeInTheDocument();
    expect(within(items[1]).getByRole("button", { name: "Ações de Ana Pereira" })).toBeInTheDocument();
  });
});
