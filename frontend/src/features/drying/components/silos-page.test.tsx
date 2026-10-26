import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aSilo } from "../test/factories";
import { errorJson, renderPage, serveSilos } from "../test/helpers";
import { SilosPage } from "./silos-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const SILO_3 = aSilo();

describe("SilosPage", () => {
  beforeEach(() => {
    resetNavigation();
    vi.restoreAllMocks();
  });

  it("lists the silos with their actions", async () => {
    serveSilos([aSilo({ id: "silo-1", name: "Silo 1" }), SILO_3]);
    const user = userEvent.setup();
    renderPage(<SilosPage />);
    expect(await screen.findByText("2 silos")).toBeInTheDocument();
    const table = screen.getByRole("table", { name: "Lista de silos" });
    expect(within(table).getByText("Silo 3")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
    await user.click(within(table).getByRole("button", { name: "Ações do silo Silo 3" }));
    expect(screen.getByRole("menuitem", { name: "Renomear" })).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Ver histórico" })).toHaveAttribute("href", "/auditoria/alteracoes?entidade=silo&registro=silo-3");
    expect(screen.queryByRole("menuitem", { name: "Ver turnos" })).not.toBeInTheDocument();
  });

  it("shows the empty state", async () => {
    serveSilos([]);
    renderPage(<SilosPage />);
    expect(await screen.findByRole("heading", { name: "Nenhum silo cadastrado" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("shows the filtered empty state", async () => {
    serveSilos([SILO_3]);
    renderPage(<SilosPage />, { searchParams: "?busca=zzz" });
    expect(await screen.findByText("Nenhum silo corresponde à busca. Confira o nome ou limpe a busca.")).toBeInTheDocument();
  });

  it("registers a silo and shows silo_name_in_use under Nome", async () => {
    serveSilos([]);
    let attempts = 0;
    server.use(
      http.post("/silos", async ({ request, response }) => {
        attempts += 1;
        const body = await request.json();
        if (attempts === 1) return response(409).json(errorJson("silo_name_in_use", "Já existe um silo com este nome."));
        return response(201).json({ data: aSilo({ id: "new", name: body.name }) });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<SilosPage />);
    await user.click(await screen.findByRole("button", { name: "Cadastrar silo" }));
    const dialog = screen.getByRole("dialog", { name: "Novo silo" });
    const name = within(dialog).getByRole("textbox", { name: "Nome" });
    await user.type(name, "Silo 3");
    await user.click(within(dialog).getByRole("button", { name: "Cadastrar silo" }));
    expect(await within(dialog).findByText("Já existe um silo com este nome.")).toBeInTheDocument();
    await user.type(name, "A");
    await user.click(within(dialog).getByRole("button", { name: "Cadastrar silo" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Silo cadastrado."));
  });

  it("renames a silo", async () => {
    serveSilos([SILO_3]);
    const patched: unknown[] = [];
    server.use(
      http.patch("/silos/{id}", async ({ request, response }) => {
        const body = await request.json();
        patched.push(body);
        return response(200).json({ data: { ...SILO_3, name: body.name ?? SILO_3.name } });
      }),
    );
    const user = userEvent.setup();
    renderPage(<SilosPage />);
    await user.click(await screen.findByRole("button", { name: "Ações do silo Silo 3" }));
    await user.click(screen.getByRole("menuitem", { name: "Renomear" }));
    const dialog = screen.getByRole("dialog", { name: "Renomear o silo Silo 3" });
    const name = within(dialog).getByRole("textbox", { name: "Nome" });
    await user.clear(name);
    await user.type(name, "Silo Norte");
    await user.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patched).toEqual([{ name: "Silo Norte" }]));
  });

  it("closes the removal and reloads when the silo is already gone", async () => {
    const served = serveSilos([SILO_3]);
    server.use(http.delete("/silos/{id}", ({ response }) => response(404).json(errorJson("not_found", "Registro não encontrado."))));
    const user = userEvent.setup();
    renderPage(<SilosPage />);
    await user.click(await screen.findByRole("button", { name: "Ações do silo Silo 3" }));
    await user.click(screen.getByRole("menuitem", { name: "Remover" }));
    const before = served.queries.length;
    await user.click(within(screen.getByRole("alertdialog", { name: "Remover o silo Silo 3?" })).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(served.queries.length).toBeGreaterThan(before));
  });

  it("shows the forbidden state without dryer:read", () => {
    renderPage(<SilosPage />, { membership: restrictedTo() });
    expect(screen.getByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});
