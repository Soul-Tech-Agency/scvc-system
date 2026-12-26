import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { companyKeys } from "@/lib/account/keys";
import type { ActiveCompany } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { aMember, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { MembersPage } from "./members-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

configure({ asyncUtilTimeout: 5_000 });

const OWNER_ID = "01960000-0000-7000-8000-0000000000a1";

const lauro = aMember({
  id: OWNER_ID,
  name: "Lauro Tavares",
  email: "lauro@fazenda.com.br",
  phone: "+5514999991111",
  role: "owner",
  permissions: [],
});
const ana = aMember({ id: "m2", permissions: ["partner:read"] });
const bia = aMember({
  id: "m3",
  name: "Bia Souza",
  email: "bia@fazenda.com.br",
  phone: "+551433334444",
  permissions: ["partner:read", "partner:create"],
});

function serveMembers(rows = [lauro, ana, bia], total = rows.length) {
  const queries: URLSearchParams[] = [];
  server.use(
    http.get("/members", ({ request, response }) => {
      queries.push(new URL(request.url).searchParams);
      return response(200).json({ data: rows, meta: { page: 1, per_page: 20, total } });
    }),
  );
  return queries;
}

function renderMembers({
  membership,
  searchParams = "",
}: { membership?: ActiveCompany["membership"]; searchParams?: string } = {}) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams}>
      <MembersPage />
    </NuqsTestingAdapter>,
    membership ? { membership } : {},
  );
}

async function openActions(name: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Ações de ${name}` }));
  return screen.getByRole("menu");
}

async function chooseRemove(name: string) {
  const menu = await openActions(name);
  await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
  return screen.getByRole("alertdialog");
}

describe("MembersPage, the list", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("keeps the order the API gave and shows a landline in its mask", async () => {
    serveMembers([bia, lauro, ana]);
    renderMembers();

    const table = await screen.findByRole("table", { name: "Lista de membros" });
    const [, ...rows] = within(table).getAllByRole("row");
    expect(rows.map((row) => within(row).getAllByRole("cell")[0]?.textContent)).toEqual([
      "Bia Souza",
      "Lauro TavaresVocê",
      "Ana Pereira",
    ]);
    expect(within(rows[0]).getByText("(14) 3333-4444")).toBeInTheDocument();
  });

  it("asks the page and the size the URL holds", async () => {
    const queries = serveMembers([lauro, ana], 45);
    renderMembers({ searchParams: "?pagina=2&por_pagina=50" });

    await screen.findByRole("table", { name: "Lista de membros" });
    expect(queries[0]?.toString()).toBe("page=2&per_page=50");
  });

  it("counts one member in the singular", async () => {
    serveMembers([lauro]);
    renderMembers();

    expect(await screen.findByText("1 membro")).toBeInTheDocument();
  });

  it("does not invite a reader who cannot add to add someone", async () => {
    serveMembers([ana]);
    renderMembers({ membership: { ...restrictedTo("member:read"), member_id: "m2" } });

    expect(
      await screen.findByText("Você é o único membro. Adicione quem trabalha com você."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Adicionar membro" })).not.toBeInTheDocument();
  });

  it("does not say the viewer is the only member when there are others", async () => {
    serveMembers();
    renderMembers();

    await screen.findByRole("table", { name: "Lista de membros" });
    expect(screen.queryByText(/único membro/)).not.toBeInTheDocument();
  });

  it("gives who can only update an Editar without Remover", async () => {
    serveMembers();
    renderMembers({ membership: restrictedTo("member:read", "member:update") });

    const menu = await openActions("Ana Pereira");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Editar"]);
  });

  it("gives who can only delete a Remover without Editar, and no link on the name", async () => {
    serveMembers();
    renderMembers({ membership: restrictedTo("member:read", "member:delete") });

    const menu = await openActions("Ana Pereira");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Remover"]);
    expect(screen.queryByRole("link", { name: "Ana Pereira" })).not.toBeInTheDocument();
  });

  it("shows the loading rows while the list is asked", async () => {
    server.use(
      http.get("/members", async ({ response }) => {
        await new Promise((resolve) => setTimeout(resolve, 100));
        return response(200).json({ data: [lauro], meta: { page: 1, per_page: 20, total: 1 } });
      }),
    );
    renderMembers();

    expect(screen.getAllByTestId("loading-row")).toHaveLength(5);
    expect(await screen.findByRole("table", { name: "Lista de membros" })).toBeInTheDocument();
    expect(screen.queryAllByTestId("loading-row")).toHaveLength(0);
  });

  it("shows a network failure with Tentar de novo", async () => {
    server.use(http.get("/members", () => HttpResponse.error()));
    renderMembers();

    expect(
      await screen.findByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });
});

describe("MembersPage, removing", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("returns focus to the actions button when the removal is cancelled", async () => {
    serveMembers();
    renderMembers();

    const dialog = await chooseRemove("Ana Pereira");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Ações de Ana Pereira" })).toHaveFocus(),
    );
  });

  it("asks nothing of the API when the removal is cancelled with Esc", async () => {
    serveMembers();
    let deleted = false;
    server.use(
      http.delete("/members/{id}", ({ response }) => {
        deleted = true;
        return response(200).json({ data: { ...ana, deleted_at: "2026-10-15T10:00:00Z" } });
      }),
    );
    renderMembers();

    await chooseRemove("Ana Pereira");
    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(deleted).toBe(false);
  });

  it("shows a refused removal in a toast and asks the permissions again", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveMembers();
    server.use(
      http.delete("/members/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    const { queryClient } = renderMembers();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");

    const dialog = await chooseRemove("Ana Pereira");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("Você não tem permissão para esta ação."),
    );
    expect(invalidate).toHaveBeenCalledWith({ queryKey: companyKeys.all });
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it("shows a member already gone in a toast and reads the list again", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const queries = serveMembers();
    server.use(
      http.delete("/members/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderMembers();

    const dialog = await chooseRemove("Ana Pereira");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Registro não encontrado."));
    await waitFor(() => expect(queries.length).toBe(2));
  });

  it("shows a network failure in a toast and keeps the dialog open", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveMembers();
    server.use(http.delete("/members/{id}", () => HttpResponse.error()));
    renderMembers();

    const dialog = await chooseRemove("Ana Pereira");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith(
        "Sem conexão com o servidor. Confira a internet e tente de novo.",
      ),
    );
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it("names the pending state of the removal button", async () => {
    serveMembers();
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.delete("/members/{id}", async ({ response }) => {
        await gate;
        return response(200).json({ data: { ...ana, deleted_at: "2026-10-15T10:00:00Z" } });
      }),
    );
    renderMembers();

    const dialog = await chooseRemove("Ana Pereira");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(await within(dialog).findByRole("button", { name: "Removendo…" })).toBeDisabled();
    release();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });
});

describe("MembersPage, leaving the company", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("keeps the dialog open with the API's message when the viewer is the last owner", async () => {
    serveMembers();
    server.use(
      http.delete("/members/{id}", ({ response }) =>
        response(422).json(errorBody("last_owner", "A companhia precisa ter pelo menos um dono.")),
      ),
    );
    renderMembers();

    const menu = await openActions("Lauro Tavares");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Deixar a companhia" }));
    const dialog = screen.getByRole("alertdialog", {
      name: "Deixar a companhia Cerealista Boa Safra?",
    });
    expect(dialog).toHaveAccessibleDescription(
      "Você perde o acesso a ela. Para voltar, um dono precisa adicionar você de novo.",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Deixar a companhia" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("A companhia precisa ter pelo menos um dono.");
    expect(alert).toHaveTextContent("Torne outra pessoa dona antes, ou apague a companhia.");
    expect(within(dialog).getByRole("button", { name: "Fechar" })).toBeInTheDocument();
    expect(router.replace).not.toHaveBeenCalled();
  });
});
