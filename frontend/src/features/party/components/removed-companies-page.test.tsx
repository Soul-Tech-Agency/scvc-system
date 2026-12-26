import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Company } from "@/lib/account/queries";
import { notify } from "@/lib/notify";
import type { CompanyPurgeRequest } from "@/lib/records/company-purge";
import { aCompany, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { RemovedCompaniesPage } from "./removed-companies-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

configure({ asyncUtilTimeout: 5_000 });

const PURGE_AT = "2026-10-17T17:30:00Z";

const santaLuzia = aCompany({
  id: "c1",
  name: "Fazenda Santa Luzia",
  kind: "farm",
  document: "52998224725",
  deleted_at: "2026-10-10T12:00:00Z",
});
const antiga = aCompany({
  id: "c2",
  name: "Cerealista Antiga",
  document: "98765432000198",
  deleted_at: "2026-09-02T12:00:00Z",
  purge: { status: "scheduled", purge_at: PURGE_AT, requested_by: "u1", requested_by_name: "Lauro Tavares" },
});
const velha = aCompany({
  id: "c3",
  name: "Cerealista Velha",
  deleted_at: "2026-08-01T12:00:00Z",
  purge: { status: "exporting", purge_at: PURGE_AT, requested_by: "u1", requested_by_name: null },
});

function canceledRequest(companyId: string): CompanyPurgeRequest {
  return {
    id: "p1",
    company_id: companyId,
    requested_by: "u1",
    channel: "whatsapp",
    status: "canceled",
    purge_at: PURGE_AT,
    canceled_by: "u1",
    created_at: "2026-10-16T17:30:00Z",
  };
}

function serveRemoved(initial: Company[] = [santaLuzia, antiga, velha]) {
  const state = { rows: initial, queries: [] as string[] };
  server.use(
    http.get("/companies", ({ request, response }) => {
      state.queries.push(new URL(request.url).search);
      return response(200).json({
        data: state.rows,
        meta: { page: 1, per_page: 100, total: state.rows.length },
      });
    }),
  );
  return state;
}

function renderPage(searchParams = "") {
  return renderWithProviders(
    <NuqsTestingAdapter searchParams={searchParams} hasMemory>
      <RemovedCompaniesPage />
    </NuqsTestingAdapter>,
  );
}

const rowOf = (name: string, hidden = false) =>
  screen.getByRole("row", { name: new RegExp(name), hidden });

describe("RemovedCompaniesPage", { timeout: 30_000 }, () => {
  beforeEach(() => {
    resetNavigation();
    setViewportWidth(1280);
  });

  it("lists the removed companies the user owns, with where each one stands", async () => {
    const state = serveRemoved();
    renderPage();

    expect(screen.getByRole("heading", { level: 1, name: "Companhias removidas" })).toBeInTheDocument();
    expect(screen.getAllByTestId("loading-row")).toHaveLength(3);
    expect(await screen.findByText("3 companhias")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Quando uma companhia é removida, ninguém mais a abre, mas os dados dela continuam guardados. Quem é dono pode pedir para apagá-los de vez: antes, os dados vão para um arquivo .zip que só você baixa.",
      ),
    ).toBeInTheDocument();
    for (const link of screen.getAllByRole("link", { name: "Companhias" })) {
      expect(link).toHaveAttribute("href", "/companhias");
    }
    expect(screen.getByRole("table", { name: "Lista de companhias removidas" })).toBeInTheDocument();
    expect(new URLSearchParams(state.queries[0]).get("removed")).toBe("true");
    expect(new URLSearchParams(state.queries[0]).get("per_page")).toBe("100");

    const first = rowOf("Fazenda Santa Luzia");
    expect(within(first).getByText("CPF 529.982.247-25")).toBeInTheDocument();
    expect(within(first).getByText("Fazenda")).toBeInTheDocument();
    expect(within(first).getByText("10/10/2026")).toBeInTheDocument();
    expect(within(first).getByText("Sem pedido")).toBeInTheDocument();
    expect(
      within(first).getByRole("link", { name: "Apagar os dados de Fazenda Santa Luzia" }),
    ).toHaveAttribute("href", "/companhias/removidas/c1/apagar");

    expect(within(rowOf("Cerealista Antiga")).getByText("Será apagada em 17/10/2026 14:30")).toBeInTheDocument();
    expect(within(rowOf("Cerealista Velha")).getByText("Preparando o arquivo")).toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "Paginação" })).not.toBeInTheDocument();
  });

  it("shows the pager only past 100 companies, with the page in the URL", async () => {
    const queries: string[] = [];
    server.use(
      http.get("/companies", ({ request, response }) => {
        queries.push(new URL(request.url).search);
        return response(200).json({
          data: [santaLuzia],
          meta: { page: 2, per_page: 100, total: 150 },
        });
      }),
    );
    renderPage("?pagina=2");

    expect(await screen.findByRole("navigation", { name: "Paginação" })).toBeInTheDocument();
    expect(new URLSearchParams(queries[0]).get("page")).toBe("2");
    expect(screen.queryByRole("combobox", { name: "Linhas por página" })).not.toBeInTheDocument();
  });

  it("offers in each row's menu what its request allows", async () => {
    serveRemoved();
    renderPage();

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Fazenda Santa Luzia" }));
    expect(screen.getByRole("menuitem", { name: "Apagar os dados" })).toHaveAttribute(
      "href",
      "/companhias/removidas/c1/apagar",
    );
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("button", { name: "Ações de Cerealista Antiga" }));
    expect(screen.getByRole("menuitem", { name: "Ver o pedido" })).toHaveAttribute(
      "href",
      "/companhias/removidas/c2/apagar",
    );
    expect(screen.getByRole("menuitem", { name: "Cancelar o pedido" })).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("button", { name: "Ações de Cerealista Velha" }));
    expect(screen.getByRole("menuitem", { name: "Ver dados exportados" })).toHaveAttribute(
      "href",
      "/companhias/exportacoes",
    );
    expect(screen.queryByRole("menuitem", { name: "Cancelar o pedido" })).not.toBeInTheDocument();
  });

  it("cancels a scheduled request, reads the list again, and takes the focus to the heading", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const state = serveRemoved();
    let canceled: string | null = null;
    server.use(
      http.post("/companies/{id}/purge/cancel", ({ params, response }) => {
        canceled = params.id;
        state.rows = state.rows.map((row) => (row.id === params.id ? { ...row, purge: null } : row));
        return response(200).json({ data: canceledRequest(params.id) });
      }),
    );
    renderPage();

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Cerealista Antiga" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Cancelar o pedido" }));
    const dialog = screen.getByRole("alertdialog", { name: "Cancelar o pedido para apagar Cerealista Antiga?" });
    expect(
      within(dialog).getByText(
        "Nada será apagado e a companhia continua removida, com os dados guardados. Os donos são avisados.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Pedido cancelado."));
    expect(canceled).toBe("c2");
    await waitFor(() => expect(within(rowOf("Cerealista Antiga")).getByText("Sem pedido")).toBeInTheDocument());
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: "Companhias removidas" })).toHaveFocus(),
    );
    success.mockRestore();
  });

  it("keeps the dialog open when the export already began, and the row says so", async () => {
    const state = serveRemoved();
    server.use(
      http.post("/companies/{id}/purge/cancel", ({ params, response }) => {
        state.rows = state.rows.map((row) =>
          row.id === params.id && row.purge ? { ...row, purge: { ...row.purge, status: "exporting" } } : row,
        );
        return response(422).json(
          errorBody(
            "purge_not_cancelable",
            "A exportação da companhia já começou e o pedido não pode mais ser cancelado.",
          ),
        );
      }),
    );
    renderPage();

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Cerealista Antiga" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Cancelar o pedido" }));
    const dialog = screen.getByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "A exportação da companhia já começou e o pedido não pode mais ser cancelado.",
    );
    await waitFor(() =>
      expect(within(rowOf("Cerealista Antiga", true)).getByText("Preparando o arquivo")).toBeInTheDocument(),
    );
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it("says a request canceled by another owner was already canceled", async () => {
    const info = vi.spyOn(notify, "info").mockImplementation(() => 1);
    serveRemoved();
    server.use(
      http.post("/companies/{id}/purge/cancel", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage();

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Cerealista Antiga" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Cancelar o pedido" }));
    await userEvent.click(
      within(screen.getByRole("alertdialog")).getByRole("button", { name: "Cancelar pedido" }),
    );

    await waitFor(() => expect(info).toHaveBeenCalledWith("Esse pedido já tinha sido cancelado."));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    info.mockRestore();
  });

  it("explains the empty list and goes back to the companies", async () => {
    serveRemoved([]);
    renderPage();

    expect(await screen.findByRole("heading", { name: "Nenhuma companhia removida" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "As companhias que você remover aparecem aqui, caso você queira apagar os dados delas.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar às companhias" })).toHaveAttribute("href", "/companhias");
  });

  it("shows the API's message with a retry when the list fails", async () => {
    let fail = true;
    server.use(
      http.get("/companies", ({ response }) =>
        fail
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: [santaLuzia], meta: { page: 1, per_page: 100, total: 1 } }),
      ),
    );
    renderPage();

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(await screen.findByText("1 companhia")).toBeInTheDocument();
  });

  it("shows list items on a phone, with the main button full width", async () => {
    setViewportWidth(360);
    serveRemoved([santaLuzia]);
    renderPage();

    const list = await screen.findByRole("list", { name: "Lista de companhias removidas" });
    const item = within(list).getByRole("listitem");
    expect(within(item).getByText("Removida em 10/10/2026")).toBeInTheDocument();
    expect(within(item).getByRole("link", { name: "Apagar os dados de Fazenda Santa Luzia" })).toHaveClass(
      "w-full",
    );
    expect(within(item).getByRole("button", { name: "Ações de Fazenda Santa Luzia" })).toBeInTheDocument();
  });
});
