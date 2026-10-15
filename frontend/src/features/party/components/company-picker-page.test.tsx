import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { getActiveCompanyId, setActiveCompanyId } from "@/lib/active-company";
import { aCompany, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { CompanyPickerPage } from "./company-picker-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const merchant = aCompany({ id: "c1" });
const farm = aCompany({ id: "c2", name: "Fazenda Santa Luzia", kind: "farm" });

function companies(list: ReturnType<typeof aCompany>[]) {
  server.use(http.get("/companies", ({ response }) => response(200).json(pageOf(list))));
}

describe("CompanyPickerPage", () => {
  beforeEach(() => resetNavigation());

  it("shows skeleton rows under the real title while loading", () => {
    companies([merchant, farm]);
    renderWithProviders(<CompanyPickerPage returnPath={null} />);

    expect(screen.getByRole("heading", { level: 1, name: "Escolha a companhia" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Carregando…");
  });

  it("lists the companies, focuses the first, and opens the chosen one at retorno", async () => {
    companies([merchant, farm]);
    renderWithProviders(<CompanyPickerPage returnPath="/parceiros" />);

    const first = await screen.findByRole("button", { name: /Abrir Cerealista Boa Safra/ });
    await waitFor(() => expect(first).toHaveFocus());
    expect(screen.getByRole("link", { name: "Criar outra companhia" })).toHaveAttribute(
      "href",
      "/companhias/nova?retorno=%2Fparceiros",
    );

    await userEvent.click(screen.getByRole("button", { name: /Abrir Fazenda Santa Luzia/ }));

    expect(getActiveCompanyId()).toBe("c2");
    expect(router.push).toHaveBeenCalledWith("/parceiros");
  });

  it("goes straight in when there is one company and no stored choice", async () => {
    companies([merchant]);
    renderWithProviders(<CompanyPickerPage returnPath={null} />);

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/"));
    expect(getActiveCompanyId()).toBe("c1");
  });

  it("lists a single company when one was already chosen", async () => {
    companies([merchant]);
    setActiveCompanyId("c1");
    renderWithProviders(<CompanyPickerPage returnPath={null} />);

    expect(await screen.findByRole("button", { name: /Abrir Cerealista Boa Safra/ })).toBeInTheDocument();
    expect(router.replace).not.toHaveBeenCalled();
  });

  it("invites to create a company when there is none", async () => {
    companies([]);
    renderWithProviders(<CompanyPickerPage returnPath={null} />);

    expect(await screen.findByRole("heading", { name: "Você ainda não tem uma companhia" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Crie a sua ou peça a um dono para adicionar o seu e-mail ou celular a uma que já existe.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Criar companhia" })).toHaveAttribute("href", "/companhias/nova");
  });

  it("shows the error with the API's message and retries", async () => {
    let calls = 0;
    server.use(
      http.get("/companies", ({ response }) => {
        calls += 1;
        return calls === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json(pageOf([merchant, farm]));
      }),
    );
    renderWithProviders(<CompanyPickerPage returnPath={null} />);

    expect(
      await screen.findByText("Não foi possível carregar suas companhias. Erro interno. Tente novamente."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(await screen.findByRole("button", { name: /Abrir Fazenda Santa Luzia/ })).toBeInTheDocument();
  });
});
