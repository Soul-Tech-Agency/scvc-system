import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";

import { aSummary, failure, shareholderHttp } from "../test/shareholder";
import { ShareholderPositionsPage } from "./shareholder-positions-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });

const ROWS = [
  aSummary(),
  aSummary({
    partner_id: "p2",
    partner_name: "Marco Filho",
    company_owes_total: 500000,
    shareholder_owes_total: 0,
    net: 500000,
    grain_value_missing: true,
  }),
  aSummary({ partner_id: "p3", partner_name: "Carlos", company_owes_total: 0, shareholder_owes_total: 0, net: 0 }),
];

function serve(answer: () => Response | typeof ROWS) {
  server.use(
    shareholderHttp.get("/shareholder-positions", ({ response }) => {
      const result = answer();
      return result instanceof Response ? response.untyped(result) : response(200).json({ data: result });
    }),
  );
}

beforeEach(() => setViewportWidth(1280));

describe("Posição dos sócios: accessibility, keyboard and states", () => {
  it("has no serious axe violation on desktop and on a phone", async () => {
    serve(() => ROWS);
    const desktop = renderInCompany(<ShareholderPositionsPage />);
    await screen.findByRole("link", { name: "Ver a posição de Carlos" });
    expect(await seriousAxeViolations(desktop.container)).toEqual([]);
    desktop.unmount();

    setViewportWidth(360);
    const phone = renderInCompany(<ShareholderPositionsPage />);
    await screen.findByRole("link", { name: "Ver a posição de Carlos" });
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(await seriousAxeViolations(phone.container)).toEqual([]);
  });

  it("has no serious axe violation on the empty and the error states", async () => {
    serve(() => []);
    const empty = renderInCompany(<ShareholderPositionsPage />);
    await screen.findByText("Nenhum sócio cadastrado");
    expect(await seriousAxeViolations(empty.container)).toEqual([]);
    empty.unmount();

    serve(() => failure(422, "invalid", "Os valores da posição passam do limite de cálculo.", "position"));
    const error = renderInCompany(<ShareholderPositionsPage />);
    await screen.findByText("Os valores da posição passam do limite de cálculo.");
    expect(await seriousAxeViolations(error.container)).toEqual([]);
  });

  it("has one tab stop per row, in order, and a named table", async () => {
    serve(() => ROWS);
    renderInCompany(<ShareholderPositionsPage />);
    await screen.findByRole("link", { name: "Ver a posição de Carlos" });
    expect(screen.getByRole("table")).toBeInTheDocument();
    const links = screen.getAllByRole("link");
    expect(links.map((link) => link.getAttribute("aria-label"))).toEqual([
      "Ver a posição de Marco Antônio Martins Ramos",
      "Ver a posição de Marco Filho",
      "Ver a posição de Carlos",
    ]);
    await userEvent.tab();
    expect(links[0]).toHaveFocus();
    await userEvent.tab();
    expect(links[1]).toHaveFocus();
  });

  it("shows the flag only on the row without a price, and the net words for each direction", async () => {
    serve(() => ROWS);
    renderInCompany(<ShareholderPositionsPage />);
    const second = (await screen.findByRole("link", { name: "Ver a posição de Marco Filho" })).closest("tr") as HTMLElement;
    expect(within(second).getByText("Sem preço de referência")).toBeInTheDocument();
    expect(within(second).getByText("sem o valor do grão")).toBeInTheDocument();
    expect(screen.getAllByText("Sem preço de referência")).toHaveLength(1);
    expect(screen.getByText("A favor da Cerealista")).toBeInTheDocument();
    expect(screen.getByText("A favor de Marco Filho")).toBeInTheDocument();
    expect(screen.getByText("Zerado")).toBeInTheDocument();
  });

  it("does not open the only sócio by itself", async () => {
    serve(() => [aSummary()]);
    renderInCompany(<ShareholderPositionsPage />);
    expect(await screen.findByRole("link", { name: /Ver a posição de/ })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "Posição dos sócios" })).toBeInTheDocument();
  });

  it("shows the API's message with a retry on a 500, then recovers", async () => {
    let fail = true;
    serve(() => (fail ? failure(500, "internal", "Erro interno.") : ROWS));
    renderInCompany(<ShareholderPositionsPage />);
    expect(await screen.findByText("Erro interno.", undefined, { timeout: 15_000 })).toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("link", { name: "Ver a posição de Carlos" })).toBeInTheDocument();
  });

  it("shows the connection message when the network fails", async () => {
    server.use(shareholderHttp.get("/shareholder-positions", ({ response }) => response.untyped(Response.error())));
    renderInCompany(<ShareholderPositionsPage />);
    expect(
      await screen.findByText("Sem conexão com o servidor. Confira a internet e tente de novo.", undefined, {
        timeout: 15_000,
      }),
    ).toBeInTheDocument();
  });

  it("offers the settings button only to someone who can open them", async () => {
    serve(() => []);
    renderInCompany(<ShareholderPositionsPage />, { membership: restrictedTo("shareholder_account:read", "sale:read") });
    expect(await screen.findByRole("link", { name: "Abrir configurações" })).toHaveAttribute(
      "href",
      "/financeiro/configuracoes",
    );
  });

  it("shows the forbidden state to a member without the read permission and calls nothing", async () => {
    let calls = 0;
    server.use(
      shareholderHttp.get("/shareholder-positions", ({ response }) => {
        calls += 1;
        return response(200).json({ data: [] });
      }),
    );
    renderInCompany(<ShareholderPositionsPage />, { membership: restrictedTo("shareholder_account:post", "title:read") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    await waitFor(() => expect(calls).toBe(0));
  });
});
