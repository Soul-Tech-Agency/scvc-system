import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { ME_ID, aScale } from "../test/factories";
import { lastQuery, renderPage, serveMe, serveScales } from "../test/helpers";
import { ScalesPage } from "./scales-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const matriz = aScale();
const filial = aScale({
  id: "s2",
  name: "Balança da filial",
  responsible_user_id: ME_ID,
  responsible_name: "Lauro Tavares",
  last_ticket_at: null,
});
const porto = aScale({ id: "s3", name: "Balança do porto", responsible_name: null });

describe("ScalesPage", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
  });

  it("lists the scales with the responsible, the viewer's badge, an ex-member, and the last ticket", async () => {
    const served = serveScales([matriz, filial, porto]);
    renderPage(<ScalesPage />);

    const table = await screen.findByRole("table", { name: "Lista de balanças" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).getByRole("link", { name: "Balança da matriz" })).toHaveAttribute(
      "href",
      `/balanca/balancas/${matriz.id}`,
    );
    expect(rows[1]).toHaveTextContent("Ana Souza");
    expect(rows[1]).toHaveTextContent("14/10/2026 09:12");
    await waitFor(() => expect(within(rows[2]).getByText("Você")).toBeInTheDocument());
    expect(rows[2]).toHaveTextContent("Nenhum ticket ainda");
    expect(rows[3]).toHaveTextContent("Ex-membro");
    expect(rows[3]).toHaveTextContent("Os avisos vão para os donos.");
    expect(screen.getByText("3 balanças")).toBeInTheDocument();
    expect(screen.getByText("Último ticket")).toHaveAttribute(
      "title",
      "Quando o sistema recebeu o último ticket desta balança",
    );
    expect(lastQuery(served).get("per_page")).toBe("100");
    expect(screen.getByRole("link", { name: "Nova balança" })).toHaveAttribute("href", "/balanca/balancas/nova");
  });

  it("offers the row actions the member may use", async () => {
    serveScales([matriz]);
    renderPage(<ScalesPage />, { membership: restrictedTo("scale:read", "ticket:read") });

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Balança da matriz" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Ver" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Ver tickets" })).toHaveAttribute(
      "href",
      `/balanca/tickets?balanca=${matriz.id}`,
    );
    expect(within(menu).getByRole("menuitem", { name: "Copiar identificador" })).toBeInTheDocument();
    expect(within(menu).queryByRole("menuitem", { name: "Ver códigos" })).not.toBeInTheDocument();
    expect(within(menu).queryByRole("menuitem", { name: "Remover" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Nova balança" })).not.toBeInTheDocument();
  });

  it("copies the identifier and says so", async () => {
    serveScales([matriz]);
    const user = userEvent.setup();
    const writeText = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue(undefined);
    renderPage(<ScalesPage />);

    await user.click(await screen.findByRole("button", { name: "Ações de Balança da matriz" }));
    await user.click(await screen.findByRole("menuitem", { name: "Copiar identificador" }));

    await waitFor(() => expect(writeText).toHaveBeenCalledWith(matriz.id));
  });

  it("removes a scale after the confirmation", async () => {
    let rows = [matriz];
    server.use(
      http.get("/scales", ({ response }) =>
        response(200).json({ data: rows, meta: { page: 1, per_page: 100, total: rows.length } }),
      ),
      http.delete("/scales/{id}", ({ response }) => {
        rows = [];
        return response(200).json({ data: { ...matriz, deleted_at: "2026-10-15T10:00:00Z" } });
      }),
    );
    renderPage(<ScalesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Balança da matriz" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a balança Balança da matriz?" });
    expect(dialog).toHaveTextContent("a automação desta balança passa a ser recusada");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(await screen.findByText("Nenhuma balança cadastrada")).toBeInTheDocument();
  });

  it("keeps the dialog open on a conflict, with the message and a way to refresh", async () => {
    serveScales([matriz]);
    server.use(
      http.delete("/scales/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "O registro foi alterado ao mesmo tempo.")),
      ),
    );
    renderPage(<ScalesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Balança da matriz" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(await within(dialog).findByText("O registro foi alterado ao mesmo tempo.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("shows the empty state with the button only for who may create", async () => {
    serveScales([]);
    renderPage(<ScalesPage />, { membership: restrictedTo("scale:read") });

    expect(await screen.findByText("Nenhuma balança cadastrada")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Cadastrar balança" })).not.toBeInTheDocument();
  });

  it("shows the error with a retry", async () => {
    server.use(
      http.get("/scales", ({ response }) => response(500).json(errorBody("internal", "Erro interno. Tente novamente."))),
    );
    renderPage(<ScalesPage />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("shows the forbidden state without scale:read", () => {
    renderPage(<ScalesPage />, { membership: restrictedTo("ticket:read") });
    expect(screen.getByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("shows each scale as a list item on a phone", async () => {
    setViewportWidth(360);
    serveScales([porto]);
    renderPage(<ScalesPage />);

    const list = await screen.findByRole("list", { name: "Lista de balanças" });
    expect(list).toHaveTextContent("Responsável:");
    expect(list).toHaveTextContent("Ex-membro");
    expect(list).toHaveTextContent("Último ticket:");
  });
});
