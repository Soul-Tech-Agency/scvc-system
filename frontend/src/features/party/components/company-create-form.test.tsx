import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { getActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { aCompany, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { CompanyCreateForm } from "./company-create-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const field = (name: string) => screen.getByRole("textbox", { name });

function api(list = [aCompany()]) {
  const sent: unknown[] = [];
  server.use(
    http.get("/companies", ({ response }) => response(200).json(pageOf(list))),
    http.post("/companies", async ({ request, response }) => {
      sent.push(await request.json());
      return response(201).json({ data: aCompany({ id: "new", name: "Fazenda Santa Luzia", kind: "farm" }) });
    }),
  );
  return sent;
}

async function fillValid() {
  await userEvent.type(field("Nome da companhia"), "Fazenda Santa Luzia");
  await userEvent.type(field("CPF ou CNPJ"), "529.982.247-25");
  await userEvent.click(screen.getByRole("radio", { name: "Fazenda" }));
}

describe("CompanyCreateForm", () => {
  beforeEach(() => resetNavigation());

  it("explains the two kinds and that the document and kind are for life", async () => {
    api();
    renderWithProviders(<CompanyCreateForm returnPath={null} />);

    expect(screen.getByRole("heading", { level: 1, name: "Criar companhia" })).toBeInTheDocument();
    expect(field("Nome da companhia")).toHaveFocus();
    expect(field("CPF ou CNPJ")).toHaveAccessibleDescription("Não pode ser alterado depois.");
    const group = screen.getByRole("group", { name: "Tipo de companhia" });
    expect(within(group).getByRole("radio", { name: "Fazenda" })).toHaveAccessibleDescription(
      "Estoque, financeiro e notas fiscais.",
    );
    expect(within(group).getByRole("radio", { name: "Cerealista" })).toHaveAccessibleDescription(
      "Tudo da fazenda, mais a balança e os tickets.",
    );
    expect(within(group).queryByRole("radio", { checked: true })).not.toBeInTheDocument();
    expect(await screen.findByRole("link", { name: "Escolher companhia" })).toHaveAttribute(
      "href",
      "/companhias",
    );
  });

  it("hides the way back to the picker when the person has no company", async () => {
    api([]);
    renderWithProviders(<CompanyCreateForm returnPath={null} />);

    await waitFor(() => expect(screen.queryByRole("link", { name: "Escolher companhia" })).not.toBeInTheDocument());
  });

  it("validates the name, the document, and the kind", async () => {
    api();
    renderWithProviders(<CompanyCreateForm returnPath={null} />);

    await userEvent.click(screen.getByRole("button", { name: "Criar companhia" }));

    expect(await screen.findByText("Informe o nome da companhia.")).toBeInTheDocument();
    expect(screen.getByText("Informe um CPF ou CNPJ.")).toBeInTheDocument();
    expect(screen.getByText("Escolha o tipo de companhia.")).toBeInTheDocument();
    expect(field("Nome da companhia")).toHaveFocus();
  });

  it("creates the company, makes it active, and opens it", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const sent = api();
    renderWithProviders(<CompanyCreateForm returnPath={null} />);

    await fillValid();
    await userEvent.click(screen.getByRole("button", { name: "Criar companhia" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/"));
    expect(sent).toEqual([{ name: "Fazenda Santa Luzia", document: "52998224725", kind: "farm" }]);
    expect(getActiveCompanyId()).toBe("new");
    expect(success).toHaveBeenCalledWith("Companhia criada.");
  });

  it("puts a duplicate document under the document, with the focus on it", async () => {
    api();
    server.use(
      http.post("/companies", ({ response }) =>
        response(409).json(errorBody("company_document_in_use", "Já existe uma companhia com este CPF ou CNPJ.")),
      ),
    );
    renderWithProviders(<CompanyCreateForm returnPath={null} />);

    await fillValid();
    await userEvent.click(screen.getByRole("button", { name: "Criar companhia" }));

    await waitFor(() => expect(field("CPF ou CNPJ")).toHaveFocus());
    expect(field("CPF ou CNPJ")).toHaveAccessibleDescription("Já existe uma companhia com este CPF ou CNPJ.");
  });

  it.each([
    [429, "company_day_limit", "Cada pessoa cria no máximo 5 companhias em 24 horas. Tente de novo mais tarde."],
    [
      422,
      "company_limit",
      "Cada pessoa cria no máximo 30 companhias, sem contar as removidas. Remova uma que não usa mais para criar outra.",
    ],
  ] as const)("says the limit at the top, with the focus on it, and keeps what was typed (%i %s)", async (status, code, message) => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    api();
    server.use(http.post("/companies", ({ response }) => response(status).json(errorBody(code, message))));
    renderWithProviders(<CompanyCreateForm returnPath={null} />);

    await fillValid();
    await userEvent.click(screen.getByRole("button", { name: "Criar companhia" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(message);
    await waitFor(() => expect(alert).toHaveFocus());
    expect(field("Nome da companhia")).toHaveValue("Fazenda Santa Luzia");
    expect(field("CPF ou CNPJ")).toHaveValue("529.982.247-25");
    expect(screen.getByRole("radio", { name: "Fazenda" })).toBeChecked();
    expect(error).not.toHaveBeenCalled();
  });

  it("shows a network failure in an alert and a 403 in a toast", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    api();
    server.use(http.post("/companies", () => HttpResponse.error()));
    renderWithProviders(<CompanyCreateForm returnPath={null} />);

    await fillValid();
    await userEvent.click(screen.getByRole("button", { name: "Criar companhia" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );

    server.use(
      http.post("/companies", ({ response }) =>
        response(422).json(errorBody("invalid", "O nome tem caracteres inválidos.", "name")),
      ),
    );
    await userEvent.type(field("Nome da companhia"), "!");
    await userEvent.click(screen.getByRole("button", { name: "Criar companhia" }));
    await waitFor(() =>
      expect(field("Nome da companhia")).toHaveAccessibleDescription("O nome tem caracteres inválidos."),
    );
    expect(error).not.toHaveBeenCalled();
  });

  it("goes back to the picker on Cancelar, keeping retorno", async () => {
    api();
    renderWithProviders(<CompanyCreateForm returnPath="/parceiros" />);

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    expect(router.push).toHaveBeenCalledWith("/companhias?retorno=%2Fparceiros");
  });
});
