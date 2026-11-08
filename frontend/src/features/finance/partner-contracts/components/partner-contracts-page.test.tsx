import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../../test/helpers";
import { someSettings } from "../../test/factories";
import { SACK, aPartnerContractItem } from "../test/factories";
import { partnerHttp, servePartnerContracts, serveSellers } from "../test/serve";
import { PartnerContractsPage } from "./partner-contracts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const SHAREHOLDER = { partner_id: "01960000-0000-7000-8000-0000000000c1", partner_name: "Marco" };

function serveSettings(shareholders = [SHAREHOLDER]) {
  server.use(
    http.get("/finance/settings", ({ response }) =>
      response(200).json({ data: someSettings({ shareholders }) }),
    ),
  );
}

describe("PartnerContractsPage", () => {
  it("lists open contracts with the label, parties and delivered progress", async () => {
    serveSettings();
    serveSellers([]);
    const served = servePartnerContracts([
      aPartnerContractItem(),
      aPartnerContractItem({
        id: "01960000-0000-7000-8000-0000000000f2",
        number: "002/2026",
        seller_name: "Carlos",
        buyer_name: "Trading Z",
        quantity: 3000 * SACK,
        delivered: 3150 * SACK,
        to_deliver: 0,
        over_delivered: 150 * SACK,
      }),
    ]);
    renderPage(<PartnerContractsPage />);

    expect(await screen.findByRole("link", { name: "Contrato de sócio 004/2026 · Marco para Trading Y" })).toHaveAttribute(
      "href",
      "/comercial/contratos-de-socios/01960000-0000-7000-8000-0000000000c5",
    );
    expect(screen.getAllByText("Entregue acima").length).toBeGreaterThan(0);
    expect(screen.getByText("2 contratos")).toBeInTheDocument();
    expect(served.queries[0]?.get("status")).toBe("open");
  });

  it("sends the filters from the URL to the API", async () => {
    serveSettings();
    serveSellers([]);
    const served = servePartnerContracts([aPartnerContractItem()]);
    renderPage(<PartnerContractsPage />, { searchParams: "situacao=todos&socio=abc&comprador=def&numero=004%2F2026" });
    await screen.findByText("1 contrato");
    const query = served.queries.at(-1);
    expect(query?.get("status")).toBeNull();
    expect(query?.get("seller_id")).toBe("abc");
    expect(query?.get("buyer_id")).toBe("def");
    expect(query?.get("number")).toBe("004/2026");
    expect((await screen.findAllByText(/Parceiro não encontrado/)).length).toBeGreaterThan(0);
  });

  it("explains that no sócio is set when the company has no contracts", async () => {
    serveSettings([]);
    serveSellers([]);
    servePartnerContracts([]);
    renderPage(<PartnerContractsPage />);
    expect(await screen.findByText(/Nenhum sócio foi informado ainda/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Informar os sócios" })).toHaveAttribute(
      "href",
      "/financeiro/configuracoes#socios",
    );
  });

  it("shows the empty state with a register button for a member who can create", async () => {
    serveSettings();
    serveSellers([]);
    servePartnerContracts([]);
    renderPage(<PartnerContractsPage />);
    expect(await screen.findByText("Nenhum contrato de sócio aberto")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar contrato de sócio" })).toBeInTheDocument();
  });

  it("shows the forbidden state without partner_contract:read", async () => {
    renderPage(<PartnerContractsPage />, { membership: restrictedTo("contract:read") });
    expect(await screen.findByRole("heading", { name: /permissão|acesso/i })).toBeInTheDocument();
  });

  it("shows the API error with a retry", async () => {
    serveSettings();
    serveSellers([]);
    server.use(
      partnerHttp.get("/partner-contracts", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderPage(<PartnerContractsPage />);
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
  });

  it("disables Remover with the hint when loads are linked, and closes a contract", async () => {
    serveSettings();
    serveSellers([]);
    servePartnerContracts([aPartnerContractItem()]);
    let body: unknown = null;
    server.use(
      partnerHttp.post("/partner-contracts/{id}/close", async ({ request, response }) => {
        body = await request.json();
        return response(200).json({ data: { ...aPartnerContractItem(), status: "closed", version: 2 } as never });
      }),
    );
    const user = userEvent.setup();
    renderPage(<PartnerContractsPage />);
    await user.click(await screen.findByRole("button", { name: "Ações do contrato de sócio 004/2026" }));
    const remove = await screen.findByRole("menuitem", { name: /Remover/ });
    expect(remove).toHaveAttribute("aria-disabled", "true");
    expect(within(remove).getByText("Tem cargas ligadas. Encerre o contrato.")).toBeInTheDocument();
    await user.click(screen.getByRole("menuitem", { name: "Encerrar contrato" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByText("Encerrar o contrato de sócio 004/2026, de Marco para Trading Y?")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Encerrar contrato" }));
    await waitFor(() => expect(body).toEqual({ version: 1 }));
  });
});
