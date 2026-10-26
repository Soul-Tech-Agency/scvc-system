import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { anEmployee } from "../test/factories";
import { renderPage, serveEmployees } from "../test/helpers";
import { EmployeesPage } from "./employees-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const jose = anEmployee({ user_id: "u1", user_phone: "+5514999999999", user_is_member: true });
const maria = anEmployee({ id: "e2", partner_name: "Maria Souza", job_title: "Balanceira", admitted_on: "2022-08-10" });
const antonio = anEmployee({
  id: "e3",
  partner_name: "Antônio Lima",
  kind: "day_laborer",
  job_title: "Colheita",
  admitted_on: "2026-05-05",
  terminated_on: "2026-10-31",
  user_id: "u3",
  user_phone: "+5514988887777",
  user_is_member: false,
});
const gone = anEmployee({ id: "e4", partner_name: null, job_title: "", status: "terminated", terminated_on: "2026-09-30" });

describe("EmployeesPage", () => {
  beforeEach(() => resetNavigation());

  it("lists the employees with kind, function, start, situation, and access, opening on Ativos", async () => {
    const served = serveEmployees([jose, maria, antonio, gone]);
    renderPage(<EmployeesPage />);

    const table = await screen.findByRole("table", { name: "Lista de funcionários" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).getByRole("link", { name: "José da Silva" })).toHaveAttribute("href", `/funcionarios/${jose.id}`);
    expect(rows[1]).toHaveTextContent("Registrado");
    expect(rows[1]).toHaveTextContent("01/03/2024");
    expect(rows[1]).toHaveTextContent("Ativo");
    expect(rows[1]).toHaveTextContent("(14) 99999-9999");
    expect(rows[2]).toHaveTextContent("Sem acesso");
    expect(rows[3]).toHaveTextContent("Diarista");
    expect(rows[3]).toHaveTextContent("Fim: 31/10/2026");
    expect(rows[3]).toHaveTextContent("Conta fora da companhia");
    expect(rows[4]).toHaveTextContent("Pessoa removida");
    expect(rows[4]).toHaveTextContent("Desligado em 30/09/2026");
    expect(rows[4]).toHaveTextContent("—");
    expect(screen.getByText("4 funcionários")).toBeInTheDocument();
    const query = served.queries[0];
    expect(query.get("status")).toBe("active");
    expect(query.get("per_page")).toBe("100");
    expect(screen.getByRole("link", { name: "Cadastrar funcionário" })).toHaveAttribute("href", "/funcionarios/novo");
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("filters by kind and by one person", async () => {
    const served = serveEmployees([antonio]);
    renderPage(<EmployeesPage />, { searchParams: "?tipo=day_laborer&parceiro=p9&situacao=all" });

    await screen.findByRole("table", { name: "Lista de funcionários" });
    const query = served.queries.at(-1);
    expect(query?.get("kind")).toBe("day_laborer");
    expect(query?.get("partner_id")).toBe("p9");
    expect(query?.get("status")).toBe("all");
    expect(screen.getByRole("button", { name: /Só este funcionário/ })).toBeInTheDocument();
  });

  it("says when nobody is registered, and when everybody was terminated", async () => {
    serveEmployees((query) => (query.get("status") === "all" ? [gone] : []));
    renderPage(<EmployeesPage />);
    expect(await screen.findByText("Nenhum funcionário ativo")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ver desligados" })).toBeInTheDocument();
  });

  it("offers to register the first employee", async () => {
    serveEmployees([]);
    renderPage(<EmployeesPage />);
    expect(await screen.findByText("Nenhum funcionário cadastrado")).toBeInTheDocument();
  });

  it("hides the actions the member cannot take and closes the page without employee:read", async () => {
    serveEmployees([maria]);
    const { unmount } = renderPage(<EmployeesPage />, { membership: restrictedTo("employee:read") });
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Ações de Maria Souza" }));
    expect(screen.getByRole("menuitem", { name: "Ver" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Desligar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Remover" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Cadastrar funcionário" })).not.toBeInTheDocument();
    unmount();

    renderPage(<EmployeesPage />, { membership: restrictedTo() });
    expect(await screen.findByText(/permissão/i)).toBeInTheDocument();
  });

  it("keeps the remove dialog open with the API's message when the employee has punches, and offers Desligar", async () => {
    serveEmployees([maria]);
    server.use(
      http.delete("/employees/{id}", ({ response }) =>
        response(422).json(errorBody("employee_has_records", "O funcionário já tem marcações de ponto. Use Desligar.")),
      ),
    );
    renderPage(<EmployeesPage />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Ações de Maria Souza" }));
    await user.click(screen.getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o funcionário Maria Souza?" });
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(await within(dialog).findByText("O funcionário já tem marcações de ponto. Use Desligar.")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Desligar" }));
    expect(await screen.findByRole("dialog", { name: "Desligar Maria Souza" })).toBeInTheDocument();
  });

  it("removes an employee registered by mistake", async () => {
    let rows = [maria];
    serveEmployees(() => rows);
    server.use(
      http.delete("/employees/{id}", ({ response }) => {
        rows = [];
        return response(200).json({ data: { ...maria, deleted_at: "2026-10-16T12:00:00Z" } });
      }),
    );
    renderPage(<EmployeesPage />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Ações de Maria Souza" }));
    await user.click(screen.getByRole("menuitem", { name: "Remover" }));
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(await screen.findByText("Nenhum funcionário cadastrado")).toBeInTheDocument();
  });
});
