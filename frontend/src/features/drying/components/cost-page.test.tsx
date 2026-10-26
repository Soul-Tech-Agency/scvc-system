import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aCostReport } from "../test/factories";
import { errorJson, lastQuery, renderPage, type Served } from "../test/helpers";
import { CostPage } from "./cost-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Report = ReturnType<typeof aCostReport>;

function serveReport(report: Report | ((query: URLSearchParams) => Report)): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/drying/reports/cost", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      return response(200).json({ data: typeof report === "function" ? report(query) : report });
    }),
  );
  return served;
}

const nbsp = (text: string) => new RegExp(`^${text.replace(/[().$]/g, "\\$&").replace(/ /g, "\\s")}$`);

const partial = (text: string) => new RegExp(text.replace(/[().$]/g, "\\$&").replace(/ /g, "\\s"));

describe("CostPage", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-05-10T12:00:00-03:00") });
  });

  it("answers whether the fee covers the cost and shows what the cost is made of", async () => {
    const served = serveReport(aCostReport());
    renderPage(<CostPage />);

    const fee = await screen.findByRole("heading", { level: 2, name: nbsp("A taxa cobre o custo: sobram R$ 0,70 por saca.") });
    expect(fee).toBeInTheDocument();
    expect(screen.getByText("Taxa de secagem e limpeza: R$ 1,20 por saca. Custo por saca recebida: R$ 0,50.")).toBeInTheDocument();
    expect(lastQuery(served).get("from")).toBe("2026-04-01");
    expect(lastQuery(served).get("to")).toBe("2026-04-30");
    expect(screen.getByText("R$ 100.000,00", { selector: "p" })).toBeInTheDocument();
    expect(screen.getByText("R$ 0,80")).toBeInTheDocument();

    const items = screen.getByRole("table", { name: "Categorias que entram no custo da secagem" });
    const energia = within(items).getByRole("row", { name: /Energia/ });
    expect(within(energia).getByText("R$ 30.000,00")).toBeInTheDocument();
    expect(within(energia).getByText("80%")).toBeInTheDocument();
    expect(within(energia).getByText("R$ 24.000,00")).toBeInTheDocument();
    expect(within(items).getByRole("row", { name: /Custo da secagem/ })).toHaveTextContent("R$ 100.000,00");

    const grain = screen.getByRole("table", { name: "Grão recebido e grão que passou no secador" });
    const soja = within(grain).getByRole("row", { name: /Soja/ });
    expect(soja).toHaveTextContent(partial("150.000,00 sc (9.000.000 kg)"));
    expect(soja).toHaveTextContent(partial("90.000,00 sc (5.400.000 kg)"));
    expect(within(grain).getByRole("row", { name: /Total/ })).toHaveTextContent(partial("200.000,00 sc (12.000.000 kg)"));
    expect(screen.getByRole("link", { name: "Mudar o que entra no custo" })).toHaveAttribute("href", "/secagem/custo/o-que-entra");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("opens the bills behind a category for the period", async () => {
    serveReport(aCostReport());
    const user = userEvent.setup();
    renderPage(<CostPage />);

    await user.click(await screen.findByRole("button", { name: "Ver contas de Energia" }));
    expect(screen.getByRole("menuitem", { name: "Contas a pagar da categoria" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar?categoria=cat-energia&situacao=todas&periodo=personalizado&de=2026-02-01&ate=2026-04-30",
    );
    expect(screen.getByRole("menuitem", { name: "Lançamentos da categoria" })).toHaveAttribute(
      "href",
      "/financeiro/lancamentos?categoria=cat-energia&periodo=personalizado&de=2026-02-01&ate=2026-04-30",
    );
    expect(screen.getByText("Aqui entram só as parcelas que vencem no período; a lista mostra a conta inteira.")).toBeInTheDocument();
  });

  it("shows only the links the member may open and none for a removed category", async () => {
    serveReport(
      aCostReport({
        items: [{ category_id: "gone", category_name: null, total: 0, share: 100, counted: 0 }, ...aCostReport().items],
      }),
    );
    const user = userEvent.setup();
    renderPage(<CostPage />, { membership: restrictedTo("drying_cost:read", "transaction:read") });

    expect(await screen.findByText("Categoria removida")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: /^Ver contas de/ })).toHaveLength(4);
    expect(screen.queryByRole("link", { name: "Mudar o que entra no custo" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Ver contas de Lenha" }));
    expect(screen.queryByRole("menuitem", { name: "Contas a pagar da categoria" })).not.toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Lançamentos da categoria" })).toBeInTheDocument();
  });

  it("says when the fee does not cover the cost", async () => {
    serveReport(aCostReport({ fee_per_sack: 20, difference_per_sack: -30 }));
    renderPage(<CostPage />);
    expect(await screen.findByRole("heading", { name: nbsp("A taxa não cobre o custo: faltam R$ 0,30 por saca.") })).toBeInTheDocument();
  });

  it("says when the fee covers the cost with nothing left", async () => {
    serveReport(aCostReport({ fee_per_sack: 50, difference_per_sack: 0 }));
    renderPage(<CostPage />);
    expect(await screen.findByRole("heading", { name: "A taxa cobre o custo, sem sobra." })).toBeInTheDocument();
  });

  it("asks the owner to set the fee and a member to ask an owner", async () => {
    serveReport(aCostReport({ fee_per_sack: null, difference_per_sack: null }));
    const { unmount } = renderPage(<CostPage />);
    expect(await screen.findByRole("heading", { name: "Taxa de secagem e limpeza não definida." })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Definir a taxa" })).toHaveAttribute("href", "/financeiro/configuracoes");
    unmount();

    renderPage(<CostPage />, { membership: restrictedTo("drying_cost:read") });
    expect(await screen.findByText("Peça a um dono da companhia para definir a taxa.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Definir a taxa" })).not.toBeInTheDocument();
  });

  it("shows no cost per saca when no grain came in", async () => {
    serveReport(
      aCostReport({
        received_kg: 0,
        dried_kg: 0,
        received_sacks: 0,
        dried_sacks: 0,
        cost_per_received_sack: null,
        cost_per_dried_sack: null,
        difference_per_sack: null,
        products: [],
      }),
    );
    renderPage(<CostPage />);
    expect(await screen.findByRole("heading", { name: "Nenhum grão recebido no período." })).toBeInTheDocument();
    expect(screen.getByText("Sem grão não há custo por saca para comparar com a taxa. Escolha outro período.")).toBeInTheDocument();
    expect(screen.getAllByText("—").length).toBeGreaterThanOrEqual(2);
    expect(screen.getByRole("table", { name: "Categorias que entram no custo da secagem" })).toBeInTheDocument();
  });

  it("points to the moisture mark when no grain went through the dryer", async () => {
    serveReport(aCostReport({ dried_kg: 0, dried_sacks: 0, cost_per_dried_sack: null }));
    renderPage(<CostPage />);
    expect(
      await screen.findByText("Nenhum ticket do período tem desconto de umidade. Confira se o código da umidade está marcado em Descontos da balança."),
    ).toBeInTheDocument();
    for (const link of screen.getAllByRole("link", { name: "Marcar o desconto de umidade" })) {
      expect(link).toHaveAttribute("href", "/balanca/codigos/descontos");
    }
  });

  it("asks to choose what counts when nothing does yet", async () => {
    serveReport(aCostReport({ items: [], cost: 0 }));
    const { unmount } = renderPage(<CostPage />);
    expect(await screen.findByRole("heading", { name: "Nada entra no custo ainda" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Escolher o que entra no custo" })).toHaveAttribute("href", "/secagem/custo/o-que-entra");
    expect(screen.queryByRole("status", { name: /taxa/ })).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
    unmount();

    renderPage(<CostPage />, { membership: restrictedTo("drying_cost:read") });
    expect(await screen.findByText("Peça a um dono da companhia para escolher.")).toBeInTheDocument();
  });

  it("reads the period from the URL", async () => {
    const served = serveReport(aCostReport());
    renderPage(<CostPage />, { searchParams: "?periodo=personalizado&de=2026-02-01&ate=2026-04-30" });
    await screen.findByRole("table", { name: "Categorias que entram no custo da secagem" });
    expect(lastQuery(served).get("from")).toBe("2026-02-01");
    expect(lastQuery(served).get("to")).toBe("2026-04-30");
  });

  it("shows the API's error with a retry", async () => {
    server.use(
      http.get("/drying/reports/cost", ({ response }) =>
        response(500).json(errorJson("internal", "Não foi possível ler as contas. Tente de novo.")),
      ),
    );
    renderPage(<CostPage />);
    expect(await screen.findByText("Não foi possível ler as contas. Tente de novo.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("shows a toast, and keeps the report, when a later read fails", async () => {
    serveReport(aCostReport());
    const error = vi.spyOn(notify, "error");
    const { queryClient } = renderPage(<CostPage />);
    await screen.findByRole("heading", { level: 2, name: nbsp("A taxa cobre o custo: sobram R$ 0,70 por saca.") });

    server.use(
      http.get("/drying/reports/cost", () =>
        HttpResponse.json(errorJson("gateway_error", "Não foi possível ler as contas a pagar."), { status: 502 }),
      ),
    );
    await queryClient.refetchQueries();

    await waitFor(() => expect(error).toHaveBeenCalledWith("Não foi possível ler as contas a pagar."));
    expect(screen.queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: nbsp("A taxa cobre o custo: sobram R$ 0,70 por saca.") })).toBeInTheDocument();
  });

  it("does not toast the first load, which shows the error state", async () => {
    server.use(
      http.get("/drying/reports/cost", () =>
        HttpResponse.json(errorJson("gateway_error", "Não foi possível ler as contas a pagar."), { status: 502 }),
      ),
    );
    const error = vi.spyOn(notify, "error");
    renderPage(<CostPage />);

    expect(await screen.findByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    expect(error).not.toHaveBeenCalled();
  });

  it("is forbidden without drying_cost:read", () => {
    renderPage(<CostPage />, { membership: restrictedTo("title:read") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});
