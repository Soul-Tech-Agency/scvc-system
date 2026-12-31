import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { aMachine, lastQuery, renderPage, serveMachines } from "../test/helpers";
import { MachinesPage } from "./machines-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

describe("MachinesPage", () => {
  it("lists the machines with the type, the plate and the situation, and filters the active ones", async () => {
    const list = serveMachines([
      aMachine(),
      aMachine({ id: "b", name: "Caminhão velho", kind: "truck", identification: "ABC1D23", active: false }),
    ]);
    renderPage(<MachinesPage />);

    const table = await screen.findByRole("table", { name: "Lista de máquinas" });
    expect(screen.getByText("2 máquinas")).toBeInTheDocument();
    expect(within(table).getByText("Trator")).toBeInTheDocument();
    expect(within(table).getByText("ABC1D23")).toBeInTheDocument();
    expect(within(table).getByText("Inativa")).toBeInTheDocument();
    expect(lastQuery(list).get("active")).toBeNull();
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.click(screen.getByRole("combobox", { name: "Situação: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: "Ativas" }));
    await waitFor(() => expect(lastQuery(list).get("active")).toBe("true"));
  });

  it("asks for the name and the type, then registers the machine", async () => {
    const success = vi.spyOn(notify, "success");
    serveMachines([]);
    const bodies: unknown[] = [];
    server.use(
      http.post("/machines", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aMachine() });
      }),
    );
    renderPage(<MachinesPage />);
    expect(await screen.findByRole("heading", { name: "Nenhuma máquina cadastrada" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Nova máquina" }));
    const dialog = await screen.findByRole("dialog", { name: "Nova máquina" });
    const save = within(dialog).getByRole("button", { name: "Cadastrar máquina" });
    await userEvent.click(save);
    expect(await within(dialog).findByText("Informe o nome da máquina.")).toBeInTheDocument();
    expect(within(dialog).getByText("Escolha o tipo da máquina.")).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await userEvent.type(within(dialog).getByRole("textbox", { name: "Nome" }), "Trator azul");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Tipo" }));
    await userEvent.click(await screen.findByRole("option", { name: "Trator" }));
    await userEvent.click(save);
    await waitFor(() => expect(success).toHaveBeenCalledWith("Máquina cadastrada."));
    expect(bodies).toEqual([{ name: "Trator azul", kind: "tractor", identification: null }]);
  });

  it("puts the name in use under the field", async () => {
    serveMachines();
    server.use(
      http.patch("/machines/{id}", ({ response }) =>
        response(409).json({
          error: { code: "machine_name_in_use", message: "Já existe uma máquina com este nome.", field: null },
        }),
      ),
    );
    renderPage(<MachinesPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações da máquina Trator azul" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Editar" }));
    const dialog = await screen.findByRole("dialog", { name: "Editar a máquina Trator azul" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await within(dialog).findByText("Já existe uma máquina com este nome.")).toBeInTheDocument();
  });

  it("deactivates a machine after confirming, sending only that", async () => {
    const success = vi.spyOn(notify, "success");
    serveMachines();
    const bodies: unknown[] = [];
    server.use(
      http.patch("/machines/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aMachine({ active: false }) });
      }),
    );
    renderPage(<MachinesPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações da máquina Trator azul" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Desativar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desativar a máquina Trator azul?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Desativar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Máquina desativada."));
    expect(bodies).toEqual([{ active: false }]);
  });

  it("leads who sees the contas to the ones of the machine, in any situation", async () => {
    serveMachines();
    const openMenu = async () =>
      userEvent.click(await screen.findByRole("button", { name: "Ações da máquina Trator azul" }));
    const { unmount } = renderPage(<MachinesPage />);
    await openMenu();
    expect(await screen.findByRole("menuitem", { name: "Ver contas desta máquina" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar?maquina=${aMachine().id}&situacao=todas`,
    );
    unmount();

    renderPage(<MachinesPage />, { membership: restrictedTo("field:read", "change_record:read") });
    await openMenu();
    expect(await screen.findByRole("menuitem", { name: "Ver histórico" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Ver contas desta máquina" })).not.toBeInTheDocument();
  });

  it("shows a reader the list without any action", async () => {
    serveMachines();
    renderPage(<MachinesPage />, { membership: restrictedTo("field:read") });
    expect(await screen.findByRole("table", { name: "Lista de máquinas" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Nova máquina" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ações da máquina Trator azul" })).not.toBeInTheDocument();
  });
});
