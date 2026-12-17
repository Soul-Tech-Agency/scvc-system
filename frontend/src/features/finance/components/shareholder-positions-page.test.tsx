import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { setViewportWidth } from "@/test/match-media";
import { server } from "@/test/msw/server";
import { aCompany } from "@/test/factories";
import { renderInCompany, restrictedTo } from "@/test/render";

import { PARTNER_ID, aSummary, failure, shareholderHttp } from "../test/shareholder";
import { ShareholderPositionsPage } from "./shareholder-positions-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 20_000 });

function serve(read: () => Response | ReturnType<typeof aSummary>[]) {
  const calls: string[] = [];
  server.use(
    shareholderHttp.get("/shareholder-positions", ({ response }) => {
      calls.push("list");
      const result = read();
      return result instanceof Response ? response.untyped(result) : response(200).json({ data: result });
    }),
  );
  return calls;
}

describe("Posição dos sócios (list)", () => {
  it("shows each sócio with both totals and the net in words, never with a minus sign", async () => {
    serve(() => [
      aSummary(),
      aSummary({
        partner_id: "p2",
        partner_name: "Marco Filho",
        company_owes_total: 500000,
        shareholder_owes_total: 0,
        net: 500000,
      }),
      aSummary({ partner_id: "p3", partner_name: null, company_owes_total: 0, shareholder_owes_total: 0, net: 0 }),
    ]);
    renderInCompany(<ShareholderPositionsPage />);

    expect(await screen.findByRole("heading", { level: 1, name: "Posição dos sócios" })).toBeInTheDocument();
    const link = await screen.findByRole("link", { name: "Ver a posição de Marco Antônio Martins Ramos" });
    expect(link).toHaveAttribute("href", `/financeiro/posicao-de-socios/${PARTNER_ID}`);
    const first = link.closest("tr") as HTMLElement;
    expect(within(first).getByText("A favor da Cerealista")).toBeInTheDocument();
    expect(within(first).getByText("R$ 70.379,80")).toBeInTheDocument();
    expect(within(first).getByText("R$ 70.379,80")).not.toHaveClass("text-destructive");
    expect(first.textContent).not.toContain("−");
    expect(screen.getByText("A favor de Marco Filho")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a posição de Sem nome" })).toBeInTheDocument();
    expect(screen.getByText("Zerado")).toBeInTheDocument();
    expect(screen.getByText(/^Valores até hoje, \d{2}\/\d{2}\/\d{4}\. O grão que o sócio deve entra pelo preço de referência\.$/)).toBeInTheDocument();
  });

  it("flags a sócio whose grain has no reference price (AC-25)", async () => {
    serve(() => [aSummary({ grain_value_missing: true })]);
    renderInCompany(<ShareholderPositionsPage />);

    expect(await screen.findByText("Sem preço de referência")).toBeInTheDocument();
    expect(screen.getByText("sem o valor do grão")).toBeInTheDocument();
  });

  it("shows the empty state with the settings button only for who can open settings", async () => {
    serve(() => []);
    const { unmount } = renderInCompany(<ShareholderPositionsPage />);
    expect(await screen.findByRole("heading", { name: "Nenhum sócio cadastrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir configurações" })).toHaveAttribute("href", "/financeiro/configuracoes");
    unmount();

    renderInCompany(<ShareholderPositionsPage />, { membership: restrictedTo("shareholder_account:read") });
    expect(await screen.findByRole("heading", { name: "Nenhum sócio cadastrado" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Abrir configurações" })).not.toBeInTheDocument();
  });

  it("shows the API's message with a retry on error, including an overflow", async () => {
    let fail = true;
    serve(() =>
      fail ? failure(422, "invalid", "Os valores da posição passam do limite de cálculo.", "position") : [aSummary()],
    );
    renderInCompany(<ShareholderPositionsPage />);

    expect(await screen.findByText("Os valores da posição passam do limite de cálculo.")).toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("link", { name: /Ver a posição de/ })).toBeInTheDocument();
  });

  it("shows the forbidden state on a 403 and without the permission makes no call (AC-22)", async () => {
    serve(() => failure(403, "forbidden", "Sem permissão."));
    const { unmount } = renderInCompany(<ShareholderPositionsPage />, {
      membership: restrictedTo("shareholder_account:read"),
    });
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    unmount();

    const calls = serve(() => [aSummary()]);
    renderInCompany(<ShareholderPositionsPage />, {
      membership: restrictedTo("shareholder_account:post", "title:read"),
    });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(calls).toHaveLength(0);
  });

  it("is not available on a farm and calls nothing (AC-23)", async () => {
    const calls = serve(() => [aSummary()]);
    renderInCompany(<ShareholderPositionsPage />, { company: aCompany({ kind: "farm" }) });
    expect(screen.getByText("Esta área não existe para a sua companhia")).toBeInTheDocument();
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(calls).toHaveLength(0);
  });

  it("shows a skeleton while loading", async () => {
    serve(() => [aSummary()]);
    renderInCompany(<ShareholderPositionsPage />);
    expect(screen.getByRole("status")).toHaveAttribute("aria-busy", "true");
    await waitFor(() => expect(screen.getByRole("link", { name: /Ver a posição/ })).toBeInTheDocument());
  });

  it("lists each sócio as a link row with label pairs on a phone", async () => {
    setViewportWidth(360);
    serve(() => [aSummary()]);
    renderInCompany(<ShareholderPositionsPage />);
    const link = await screen.findByRole("link", { name: "Ver a posição de Marco Antônio Martins Ramos" });
    const row = link.closest("li") as HTMLElement;
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(within(row).getByText("A Cerealista deve")).toBeInTheDocument();
    expect(within(row).getByText("O sócio deve")).toBeInTheDocument();
    expect(within(row).getByText("A favor da Cerealista")).toBeInTheDocument();
  });
});
