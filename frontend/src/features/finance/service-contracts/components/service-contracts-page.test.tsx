import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { notify } from "@/lib/notify";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../../test/helpers";
import { CONTRACT_ID, aServiceContract } from "../test/factories";
import { apiError, serveServiceContracts } from "../test/serve";
import { ServiceContractsPage } from "./service-contracts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

describe("ServiceContractsPage", () => {
  it("lists the open contracts with the figures, services and waiver", async () => {
    const served = serveServiceContracts([aServiceContract()]);
    renderPage(<ServiceContractsPage />);

    expect(await screen.findByRole("link", { name: "Contrato de serviço 001/2026 · Prado Cereais" })).toHaveAttribute(
      "href",
      `/comercial/contratos/servico/${CONTRACT_ID}`,
    );
    expect(screen.getByText("1 contrato")).toBeInTheDocument();
    expect(screen.getAllByText("Limpeza · R$ 1,50 / sc").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Secagem · R$ 1,00 / sc por ponto acima de 14%").length).toBeGreaterThan(0);
    expect(screen.queryByText(/Isenta até/)).not.toBeInTheDocument();
    expect(screen.getAllByText("Sem via assinada").length).toBeGreaterThan(0);
    expect(served.queries[0]?.get("status")).toBe("open");
    expect(screen.getByRole("navigation", { name: "Contratos" })).toBeInTheDocument();
  });

  it("sends the filters from the URL", async () => {
    const served = serveServiceContracts([aServiceContract()]);
    renderPage(<ServiceContractsPage />, {
      searchParams: "situacao=todos&cliente=c1&produto=p1&assinado=nao&numero=001%2F2026",
    });
    await screen.findByText("1 contrato");
    const query = served.queries.at(-1);
    expect(query?.get("status")).toBeNull();
    expect(query?.get("partner_id")).toBe("c1");
    expect(query?.get("product_id")).toBe("p1");
    expect(query?.get("signed")).toBe("false");
    expect(query?.get("number")).toBe("001/2026");
  });

  it("explains an empty company and offers to register", async () => {
    serveServiceContracts([]);
    renderPage(<ServiceContractsPage />);
    expect(await screen.findByText("Nenhum contrato de serviço")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar contrato de serviço" })).toHaveAttribute(
      "href",
      "/comercial/contratos/servico/novo",
    );
  });

  it("says no open contract when only closed ones exist", async () => {
    server.use(
      http.get("/service-contracts", ({ request, response }) => {
        const status = new URL(request.url).searchParams.get("status");
        const rows = status === "open" ? [] : [aServiceContract({ status: "closed" })];
        return response(200).json({ data: rows, meta: { page: 1, per_page: 20, total: rows.length } });
      }),
    );
    renderPage(<ServiceContractsPage />);
    expect(await screen.findByText("Nenhum contrato de serviço aberto")).toBeInTheDocument();
  });

  it("names the searched number when nothing is found", async () => {
    serveServiceContracts([]);
    renderPage(<ServiceContractsPage />, { searchParams: "numero=009%2F2026&situacao=todos" });
    expect(
      await screen.findByText("Nenhum contrato de serviço com o número 009/2026. Digite o número inteiro, como 001/2026."),
    ).toBeInTheDocument();
  });

  it("shows NotAvailableState on a farm without calling the API", async () => {
    const served = serveServiceContracts([aServiceContract()]);
    renderPage(<ServiceContractsPage />, { company: aCompany({ kind: "farm" }) });
    expect(await screen.findByText("Esta área não existe para a sua companhia")).toBeInTheDocument();
    expect(served.queries).toHaveLength(0);
  });

  it("shows ForbiddenState without service_contract:read", async () => {
    const served = serveServiceContracts([]);
    renderPage(<ServiceContractsPage />, { membership: restrictedTo("contract:read") });
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
    expect(served.queries).toHaveLength(0);
    expect(screen.queryByRole("navigation", { name: "Contratos" })).not.toBeInTheDocument();
  });

  it("offers only the actions the member may do", async () => {
    const user = userEvent.setup();
    serveServiceContracts([aServiceContract()]);
    renderPage(<ServiceContractsPage />, { membership: restrictedTo("service_contract:read") });
    const [menu] = await screen.findAllByRole("button", { name: "Ações do contrato de serviço 001/2026" });
    await user.click(menu as HTMLElement);
    expect(await screen.findByRole("menuitem", { name: "Ver contrato" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Gerar medição" })).not.toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Encerrar contrato" })).not.toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Remover" })).not.toBeInTheDocument();
  });

  it("closes a contract after the confirmation", async () => {
    const user = userEvent.setup();
    serveServiceContracts([aServiceContract()]);
    let closed = false;
    server.use(
      http.post("/service-contracts/{id}/close", ({ response }) => {
        closed = true;
        return response(200).json({ data: aServiceContract({ status: "closed" }) });
      }),
    );
    const success = vi.spyOn(notify, "success").mockImplementation(() => undefined as never);
    renderPage(<ServiceContractsPage />);
    const [menu] = await screen.findAllByRole("button", { name: "Ações do contrato de serviço 001/2026" });
    await user.click(menu as HTMLElement);
    await user.click(await screen.findByRole("menuitem", { name: "Encerrar contrato" }));
    const dialog = await screen.findByRole("alertdialog", {
      name: "Encerrar o contrato de serviço 001/2026 com Prado Cereais?",
    });
    await user.click(within(dialog).getByRole("button", { name: "Encerrar contrato" }));
    await waitFor(() => expect(closed).toBe(true));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Contrato encerrado."));
  });

  it("keeps the removal dialog open with the API's refusal", async () => {
    const user = userEvent.setup();
    serveServiceContracts([aServiceContract()]);
    const message =
      "Este contrato de serviço tem tickets vinculados ou medições (as estornadas também contam). Desvincule os tickets para trocar o cliente ou o produto. Para parar de usar o contrato, encerre-o.";
    server.use(
      http.delete("/service-contracts/{id}", ({ response }) =>
        response(422).json(apiError("service_contract_in_use", message)),
      ),
    );
    renderPage(<ServiceContractsPage />);
    const [menu] = await screen.findAllByRole("button", { name: "Ações do contrato de serviço 001/2026" });
    await user.click(menu as HTMLElement);
    await user.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
  });

  it("says in the window who removes a closed contract with signed copies", async () => {
    const user = userEvent.setup();
    serveServiceContracts([aServiceContract({ status: "closed", signed: true })]);
    const message =
      "Este contrato está encerrado e tem via assinada, que seria apagada de vez. Só o dono pode removê-lo, pela tela do contrato.";
    server.use(
      http.delete("/service-contracts/{id}", ({ response }) => response(403).json(apiError("forbidden", message))),
    );
    renderPage(<ServiceContractsPage />, {
      membership: restrictedTo("service_contract:read", "service_contract:delete"),
    });
    const [menu] = await screen.findAllByRole("button", { name: "Ações do contrato de serviço 001/2026" });
    await user.click(menu as HTMLElement);
    await user.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Remover" })).not.toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Fechar" })).toBeEnabled();
  });

  it("reopens a closed contract with its version and the reason", async () => {
    const user = userEvent.setup();
    serveServiceContracts([aServiceContract({ status: "closed", version: 7 })]);
    const bodies: unknown[] = [];
    server.use(
      http.post("/service-contracts/{id}/reopen", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aServiceContract() });
      }),
    );
    const success = vi.spyOn(notify, "success").mockImplementation(() => undefined as never);
    renderPage(<ServiceContractsPage />, { searchParams: "situacao=todos" });
    const [menu] = await screen.findAllByRole("button", { name: "Ações do contrato de serviço 001/2026" });
    await user.click(menu as HTMLElement);
    await user.click(await screen.findByRole("menuitem", { name: "Reabrir contrato" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir contrato" }));
    expect(
      await within(dialog).findByText("Informe o motivo da reabertura, com pelo menos 10 caracteres."),
    ).toBeInTheDocument();
    expect(bodies).toEqual([]);
    await user.type(within(dialog).getByRole("textbox", { name: /Motivo da reabertura/ }), "Encerrado por engano.");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir contrato" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Contrato reaberto."));
    expect(bodies).toEqual([{ version: 7, reason: "Encerrado por engano." }]);
  });

  it("offers to reopen only to the owner", async () => {
    serveServiceContracts([aServiceContract({ status: "closed" })]);
    renderPage(<ServiceContractsPage />, {
      searchParams: "situacao=todos",
      membership: restrictedTo("service_contract:read", "service_contract:update"),
    });
    const [menu] = await screen.findAllByRole("button", { name: "Ações do contrato de serviço 001/2026" });
    await userEvent.click(menu as HTMLElement);
    expect(await screen.findByRole("menuitem", { name: "Ver contrato" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Reabrir contrato" })).not.toBeInTheDocument();
  });
});
