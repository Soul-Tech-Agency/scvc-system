import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { lastQuery, renderPage, serveContracts } from "../test/helpers";
import { aContract } from "../test/factories";
import { aTotalsGroup, serveContractsTotals } from "../test/contracts-totals";
import { ContractsNotices } from "./unsigned-contracts-card";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });

describe("Avisos, the contracts without a signed copy", () => {
  beforeEach(() => {
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup()] }));
  });

  it("counts only open contracts without a copy and links to the filtered list", async () => {
    const served = serveContracts(() => [aContract()], () => 12);
    renderPage(<ContractsNotices />);

    expect(await screen.findByRole("heading", { level: 2, name: "Avisos" })).toBeInTheDocument();
    expect(await screen.findByText("12 contratos abertos sem via assinada")).toBeInTheDocument();
    const query = lastQuery(served);
    expect(query.get("signed")).toBe("false");
    expect(query.get("status")).toBe("open");
    expect(query.get("per_page")).toBe("1");
    expect(screen.getByRole("link", { name: "Ver contratos" })).toHaveAttribute(
      "href",
      "/comercial/contratos?assinado=nao&safra=todas",
    );
  });

  it("says everything is signed, with no link, when the count is zero", async () => {
    serveContracts(() => [], () => 0);
    renderPage(<ContractsNotices />);

    expect(await screen.findByText("Todos os contratos abertos têm via assinada.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver contratos" })).not.toBeInTheDocument();
  });

  it("shows an error in the card with a retry, without blocking the page", async () => {
    let calls = 0;
    server.use(
      http.get("/contracts", ({ request, response }) => {
        calls += 1;
        if (calls === 1) {
          return response(500).json({ error: { code: "internal", message: "Erro interno.", field: null } } as never);
        }
        const query = new URL(request.url).searchParams;
        return response(200).json({
          data: [aContract()],
          meta: { page: 1, per_page: Number(query.get("per_page")), total: 3 },
        });
      }),
    );
    renderPage(<ContractsNotices />);

    expect(await screen.findByText("Não foi possível contar os contratos.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Avisos" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByText("3 contratos abertos sem via assinada")).toBeInTheDocument();
  });

  it("draws nothing for a member who cannot read contracts, without asking the API", async () => {
    const served = serveContracts(() => []);
    const { container } = renderPage(<ContractsNotices attention={<p>Outro aviso</p>} />, {
      membership: restrictedTo("partner:read"),
    });

    expect(container).toHaveTextContent("");
    expect(screen.queryByRole("heading")).not.toBeInTheDocument();
    expect(served.queries).toHaveLength(0);
  });

  it("draws nothing when the API answers 403", async () => {
    server.use(
      http.get("/contracts", ({ response }) =>
        response(403).json({ error: { code: "forbidden", message: "Sem permissão.", field: null } } as never),
      ),
    );
    renderPage(<ContractsNotices />, { membership: restrictedTo("contract:read") });

    expect(screen.getByRole("status", { name: "Carregando" })).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("status", { name: "Carregando" })).not.toBeInTheDocument());
    expect(screen.queryByRole("heading")).not.toBeInTheDocument();
  });

  it("mounts the totals card under the same permission", async () => {
    serveContracts(() => [aContract()], () => 1);
    renderPage(<ContractsNotices />);

    expect(await screen.findByRole("heading", { level: 3, name: "Contratos: compra e venda" })).toBeInTheDocument();
  });

  it("places the cards it is given in the Avisos grid, after the contracts card", async () => {
    serveContracts(() => [aContract()]);
    renderPage(<ContractsNotices attention={<section aria-label="Outro aviso">Outro aviso</section>} />);

    const extra = await screen.findByRole("region", { name: "Outro aviso" });
    const grid = extra.parentElement;
    expect(grid?.firstElementChild).toHaveTextContent("Contratos sem via assinada");
    expect(grid?.children[1]).toBe(extra);
  });
});
