import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { SCALE_ID, aScale } from "../test/factories";
import { renderPage, serveMe, serveScales } from "../test/helpers";
import { ScalesPage } from "./scales-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const matriz = aScale();

async function openMenu(name = "Ações de Balança da matriz") {
  await userEvent.click(await screen.findByRole("button", { name }));
  return screen.findByRole("menu");
}

describe("ScalesPage states", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
    vi.restoreAllMocks();
  });

  it("keeps the real header and shows three skeleton rows while the first load runs", async () => {
    server.use(
      http.get("/scales", async ({ response }) => {
        await delay(300);
        return response(200).json({ data: [matriz], meta: { page: 1, per_page: 100, total: 1 } });
      }),
    );
    renderPage(<ScalesPage />);

    expect(screen.getByRole("heading", { level: 1, name: "Balanças" })).toBeInTheDocument();
    expect(screen.getAllByTestId("loading-row")).toHaveLength(3);
    expect(await screen.findByRole("table", { name: "Lista de balanças" })).toBeInTheDocument();
  });

  it("describes the page and counts one scale in the singular", async () => {
    serveScales([matriz]);
    renderPage(<ScalesPage />);

    expect(await screen.findByText("1 balança")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Cada balança tem a sua automação, que envia os tickets dela. O responsável recebe o aviso quando tickets ficam parados esperando vínculo.",
      ),
    ).toBeInTheDocument();
  });

  it("offers an owner every row action in the order of the spec, the removal last", async () => {
    serveScales([matriz]);
    renderPage(<ScalesPage />);

    const menu = await openMenu();
    const items = within(menu).getAllByRole("menuitem");
    expect(items.map((item) => item.textContent)).toEqual([
      "Editar",
      "Ver tickets",
      "Ver códigos",
      "Copiar identificador",
      "Ver histórico",
      "Remover",
    ]);
    expect(items[0]).toHaveAttribute("href", `/balanca/balancas/${matriz.id}`);
    expect(items[2]).toHaveAttribute("href", `/balanca/codigos/participantes?balanca=${matriz.id}`);
    expect(items[4]).toHaveAttribute("href", `/auditoria/alteracoes?entidade=scale&registro=${matriz.id}`);
    expect(within(menu).getByRole("separator")).toBeInTheDocument();
    expect(items[5]).toHaveAttribute("data-variant", "destructive");
  });

  it("offers only 'Ver' and the copy to a member with scale:read alone", async () => {
    serveScales([matriz]);
    renderPage(<ScalesPage />, { membership: restrictedTo("scale:read") });

    const menu = await openMenu();
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Ver",
      "Copiar identificador",
    ]);
  });

  it("shows the success toast when the identifier is copied", async () => {
    serveScales([matriz]);
    const user = userEvent.setup();
    const success = vi.spyOn(notify, "success");
    vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue(undefined);
    renderPage(<ScalesPage />);

    await user.click(await screen.findByRole("button", { name: "Ações de Balança da matriz" }));
    await user.click(await screen.findByRole("menuitem", { name: "Copiar identificador" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Identificador copiado."));
  });

  it("does not say it copied when the clipboard refuses", async () => {
    serveScales([matriz]);
    const user = userEvent.setup();
    const success = vi.spyOn(notify, "success");
    vi.spyOn(navigator.clipboard, "writeText").mockRejectedValue(new Error("denied"));
    renderPage(<ScalesPage />);

    await user.click(await screen.findByRole("button", { name: "Ações de Balança da matriz" }));
    await user.click(await screen.findByRole("menuitem", { name: "Copiar identificador" }));
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(success).not.toHaveBeenCalled();
  });

  it("names the actions column with the hidden word 'Ações' and keeps the caption", async () => {
    serveScales([matriz]);
    renderPage(<ScalesPage />);

    const table = await screen.findByRole("table", { name: "Lista de balanças" });
    expect(within(table).getByRole("columnheader", { name: "Ações" })).toBeInTheDocument();
    expect(within(table).getByRole("columnheader", { name: "Nome" })).toBeInTheDocument();
    expect(within(table).getByRole("columnheader", { name: "Responsável" })).toBeInTheDocument();
    expect(within(table).getByRole("columnheader", { name: "Último ticket" })).toBeInTheDocument();
  });

  it("confirms the removal with the spec's words and shows 'Removendo…' while it runs", async () => {
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    serveScales([matriz]);
    server.use(
      http.delete("/scales/{id}", async ({ response }) => {
        await hold;
        return response(200).json({ data: { ...matriz, deleted_at: "2026-10-15T10:00:00Z" } });
      }),
    );
    renderPage(<ScalesPage />);

    await userEvent.click(within(await openMenu()).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a balança Balança da matriz?" });
    expect(dialog).toHaveTextContent(
      "Ela deixa de aceitar tickets: a automação desta balança passa a ser recusada. Os tickets e os códigos dela continuam no sistema. Esta ação não pode ser desfeita.",
    );
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(await within(dialog).findByRole("button", { name: "Removendo…" })).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    release();
  });

  it("toasts 'Balança removida.' and puts the focus on the page heading after a removal", async () => {
    let rows = [matriz];
    const success = vi.spyOn(notify, "success");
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

    await userEvent.click(within(await openMenu()).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Balança removida."));
    await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: "Balanças" })).toHaveFocus());
  });

  it("closes the dialog, reads the list again, and shows the API's message when the scale is already gone", async () => {
    let reads = 0;
    const error = vi.spyOn(notify, "error");
    server.use(
      http.get("/scales", ({ response }) => {
        reads += 1;
        return response(200).json({ data: [matriz], meta: { page: 1, per_page: 100, total: 1 } });
      }),
      http.delete("/scales/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<ScalesPage />);

    await userEvent.click(within(await openMenu()).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(error).toHaveBeenCalledWith("Registro não encontrado.");
    await waitFor(() => expect(reads).toBeGreaterThan(1));
  });

  it("shows a server failure on removal as a toast and keeps the dialog open", async () => {
    serveScales([matriz]);
    const error = vi.spyOn(notify, "error");
    server.use(
      http.delete("/scales/{id}", ({ response }) => response(500).json(errorBody("internal", "Erro interno. Tente novamente."))),
    );
    renderPage(<ScalesPage />);

    await userEvent.click(within(await openMenu()).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it("offers 'Cadastrar balança' in the empty state to who may create", async () => {
    serveScales([]);
    renderPage(<ScalesPage />);

    expect(await screen.findByText("Nenhuma balança cadastrada")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Cadastre cada balança da companhia. A automação que lê a balança envia os tickets dela, e cada balança tem os seus próprios códigos de produtos e participantes.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar balança" })).toHaveAttribute("href", "/balanca/balancas/nova");
  });

  it("retries after an error", async () => {
    let attempt = 0;
    server.use(
      http.get("/scales", ({ response }) => {
        attempt += 1;
        return attempt === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: [matriz], meta: { page: 1, per_page: 100, total: 1 } });
      }),
    );
    renderPage(<ScalesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("table", { name: "Lista de balanças" })).toBeInTheDocument();
  });

  it("shows the forbidden state when the API answers 403", async () => {
    server.use(
      http.get("/scales", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<ScalesPage />);

    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("shows the pager only when there are more than 100 scales", async () => {
    serveScales([matriz], 150);
    renderPage(<ScalesPage />);

    await screen.findByRole("table", { name: "Lista de balanças" });
    expect(screen.getByRole("navigation", { name: /paginação/i })).toBeInTheDocument();
  });

  it("has no pager for a short list", async () => {
    serveScales([matriz]);
    renderPage(<ScalesPage />);

    await screen.findByRole("table", { name: "Lista de balanças" });
    expect(screen.queryByRole("navigation", { name: /paginação/i })).not.toBeInTheDocument();
  });

  it("keeps the primary button and the actions in the phone list item", async () => {
    setViewportWidth(360);
    serveScales([matriz]);
    renderPage(<ScalesPage />);

    const list = await screen.findByRole("list", { name: "Lista de balanças" });
    expect(within(list).getByRole("link", { name: "Balança da matriz" })).toHaveAttribute(
      "href",
      `/balanca/balancas/${SCALE_ID}`,
    );
    expect(list).toHaveTextContent(/Responsável:\s*Ana Souza/);
    expect(list).toHaveTextContent("Último ticket: 14/10/2026 09:12");
    expect(within(list).getByRole("button", { name: "Ações de Balança da matriz" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Nova balança" })).toBeInTheDocument();
  });
});
