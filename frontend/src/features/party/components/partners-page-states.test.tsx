import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { companyKeys } from "@/lib/account/keys";
import { notify } from "@/lib/notify";
import { aPartner, aPartnerListItem, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { serveOpenItems } from "../test/partner-open-items";
import { PartnersPage } from "./partners-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

configure({ asyncUtilTimeout: 5_000 });

const joao = aPartner({ id: "p1" });
const alfa = aPartner({
  id: "p2",
  name: "Transportes Alfa",
  document: "12ABC34501DE35",
  phone: "+551433332222",
  types: ["carrier", "grain_merchant"],
});

function servePartners(
  pick: (query: URLSearchParams) => ReturnType<typeof aPartner>[] = () => [joao, alfa],
  total?: (query: URLSearchParams, rows: ReturnType<typeof aPartner>[]) => number,
) {
  const queries: URLSearchParams[] = [];
  server.use(
    http.get("/partners", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      queries.push(query);
      const rows = pick(query);
      return response(200).json({
        data: rows.map(aPartnerListItem),
        meta: {
          page: Number(query.get("page")),
          per_page: Number(query.get("per_page")),
          total: total ? total(query, rows) : rows.length,
        },
      });
    }),
  );
  return queries;
}

function renderPartners({
  membership,
  searchParams = "",
  onUrlUpdate,
}: {
  membership?: ActiveCompany["membership"];
  searchParams?: string;
  onUrlUpdate?: OnUrlUpdateFunction;
} = {}) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      <PartnersPage />
    </NuqsTestingAdapter>,
    membership ? { membership } : {},
  );
}

async function openActions(name: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Ações de ${name}` }));
  return screen.getByRole("menu");
}

async function chooseRemove(name: string) {
  serveOpenItems();
  const menu = await openActions(name);
  await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
  const dialog = screen.getByRole("alertdialog");
  await waitFor(() => expect(within(dialog).getByRole("button", { name: "Remover" })).toBeEnabled());
  return dialog;
}

describe("PartnersPage, the list and the filters", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("shows an alphanumeric CNPJ masked", async () => {
    servePartners();
    renderPartners();

    expect(await screen.findByText("12.ABC.345/01DE-35")).toBeInTheDocument();
  });

  it("offers the six types and all of them in the type filter", async () => {
    servePartners();
    renderPartners();

    await screen.findByRole("table", { name: "Lista de parceiros" });
    await userEvent.click(screen.getByRole("combobox", { name: "Tipo: Todos" }));

    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "Todos os tipos",
      "Cliente",
      "Produtor",
      "Transportadora",
      "Cerealista",
      "Motorista",
      "Corretor",
    ]);
  });

  it("sends the search as typed, with punctuation, and keeps the type", async () => {
    const queries = servePartners();
    renderPartners({ searchParams: "?tipo=driver" });

    await screen.findByRole("table", { name: "Lista de parceiros" });
    await userEvent.type(screen.getByRole("textbox", { name: "Buscar parceiros" }), "529.982");

    await waitFor(() => expect(queries.at(-1)?.get("search")).toBe("529.982"));
    expect(queries.at(-1)?.get("type")).toBe("driver");
  });

  it("clears a search by the box's own clear button and goes back to every partner", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const queries = servePartners((query) => (query.get("search") ? [] : [joao, alfa]));
    renderPartners({ searchParams: "?busca=zzz&tipo=carrier", onUrlUpdate });

    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Nenhum parceiro corresponde à busca ou ao tipo escolhido. Confira o que você digitou ou limpe os filtros.",
      ),
    ).toBeInTheDocument();
    const clear = screen.getAllByRole("button", { name: "Limpar filtros" });
    await userEvent.click(clear[clear.length - 1]);

    await waitFor(() => expect(queries.at(-1)?.get("search")).toBeNull());
    expect(queries.at(-1)?.get("type")).toBeNull();
    expect(await screen.findByRole("link", { name: "Transportes Alfa" })).toBeInTheDocument();
  });

  it("says nothing was found for a type alone", async () => {
    servePartners((query) => (query.get("type") ? [] : [joao]));
    renderPartners({ searchParams: "?tipo=driver" });

    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Nenhum parceiro cadastrado" })).not.toBeInTheDocument();
  });

  it("counts one partner in the singular", async () => {
    servePartners(() => [joao]);
    renderPartners();

    expect(await screen.findByText("1 parceiro")).toBeInTheDocument();
  });

  it("shows a network failure with Tentar de novo", async () => {
    server.use(http.get("/partners", () => HttpResponse.error()));
    renderPartners();

    expect(
      await screen.findByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("stacks the search and the type on a phone with the primary button in the page", async () => {
    setViewportWidth(360);
    servePartners();
    renderPartners();

    await screen.findByRole("list", { name: "Lista de parceiros" });
    expect(screen.getByRole("search", { name: "Buscar parceiros" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Novo parceiro" })).toBeInTheDocument();
  });
});

describe("PartnersPage, removing", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("goes back one page when the removed partner was the only row of the last page", async () => {
    let gone = false;
    const queries = servePartners(
      (query) => {
        const page = Number(query.get("page"));
        if (page === 1) return [joao, alfa];
        return gone ? [] : [alfa];
      },
      (_query, rows) => (gone ? 20 : rows.length === 0 ? 20 : 21),
    );
    server.use(
      http.delete("/partners/{id}", ({ response }) => {
        gone = true;
        return response(200).json({ data: { ...alfa, deleted_at: "2026-10-15T10:00:00Z" } });
      }),
    );
    renderPartners({ searchParams: "?pagina=2" });

    const dialog = await chooseRemove("Transportes Alfa");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(queries.at(-1)?.get("page")).toBe("1"));
    expect(await screen.findByRole("link", { name: "João da Silva" })).toBeInTheDocument();
  });

  it("returns focus to the actions button when the removal is cancelled", async () => {
    servePartners();
    renderPartners();

    const dialog = await chooseRemove("João da Silva");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Ações de João da Silva" })).toHaveFocus(),
    );
  });

  it("shows a conflict in a toast and keeps the dialog open", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    servePartners();
    server.use(
      http.delete("/partners/{id}", ({ response }) =>
        response(409).json(
          errorBody(
            "conflict",
            "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.",
          ),
        ),
      ),
    );
    renderPartners();

    const dialog = await chooseRemove("João da Silva");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(error).toHaveBeenCalled());
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it("shows a refused removal in a toast and asks the permissions again", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    servePartners();
    server.use(
      http.delete("/partners/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    const { queryClient } = renderPartners({
      membership: restrictedTo("partner:read", "partner:delete"),
    });
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");

    const dialog = await chooseRemove("João da Silva");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("Você não tem permissão para esta ação."),
    );
    expect(invalidate).toHaveBeenCalledWith({ queryKey: companyKeys.all });
  });

  it("shows a network failure in a toast and keeps the dialog open", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    servePartners();
    server.use(http.delete("/partners/{id}", () => HttpResponse.error()));
    renderPartners();

    const dialog = await chooseRemove("João da Silva");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith(
        "Sem conexão com o servidor. Confira a internet e tente de novo.",
      ),
    );
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it("leaves an ended session to the shell, with no toast", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    servePartners();
    server.use(
      http.delete("/partners/{id}", ({ response }) =>
        response(401).json(
          errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."),
        ),
      ),
    );
    renderPartners();

    const dialog = await chooseRemove("João da Silva");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() =>
      expect(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Remover" })).toBeEnabled(),
    );
    expect(error).not.toHaveBeenCalled();
  });

  it("names the pending state of the removal button", async () => {
    servePartners();
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.delete("/partners/{id}", async ({ response }) => {
        await gate;
        return response(200).json({ data: { ...joao, deleted_at: "2026-10-15T10:00:00Z" } });
      }),
    );
    renderPartners();

    const dialog = await chooseRemove("João da Silva");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(await within(dialog).findByRole("button", { name: "Removendo…" })).toBeDisabled();
    release();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });
});
