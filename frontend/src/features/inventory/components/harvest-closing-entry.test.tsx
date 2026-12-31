import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aHarvest, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aHarvestClosing, lastQuery, renderPage, serveHarvestClosings, serveHarvests } from "../test/helpers";
import { HarvestEditPage } from "./harvest-form";
import { HarvestsPage } from "./harvests-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const open = aHarvest({ id: "h1" });
const closed = aHarvest({ id: "h2", name: "Milho 2025", crop: "corn" });
const CLOSE_HREF = "/comercial/fechamentos-de-safra/novo?safra=h1";

async function menuOf(name: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Ações de ${name}` }));
  return within(screen.getByRole("menu"));
}

function serveHarvest() {
  server.use(http.get("/harvests/{id}", ({ response }) => response(200).json({ data: open })));
}

beforeEach(() => resetNavigation());

describe("the closing in the harvest list", () => {
  it("offers Fechar safra on an open harvest and the closing on a closed one", async () => {
    serveHarvests(() => [open, closed]);
    const served = serveHarvestClosings(() => [aHarvestClosing({ id: "c2", harvest_id: "h2" })]);
    renderPage(<HarvestsPage />);

    let menu = await menuOf("Soja 2025/26");
    expect(await menu.findByRole("menuitem", { name: "Fechar safra" })).toHaveAttribute("href", CLOSE_HREF);
    expect(menu.queryByRole("menuitem", { name: "Ver o fechamento" })).toBeNull();
    expect(lastQuery(served).get("status")).toBe("closed");
    await userEvent.keyboard("{Escape}");

    menu = await menuOf("Milho 2025");
    expect(menu.getByRole("menuitem", { name: "Ver o fechamento" })).toHaveAttribute(
      "href",
      "/comercial/fechamentos-de-safra/c2",
    );
    expect(menu.queryByRole("menuitem", { name: "Fechar safra" })).toBeNull();
  });

  it("marks only the harvest whose closing is outdated", async () => {
    serveHarvests(() => [open, closed]);
    serveHarvestClosings(() => [aHarvestClosing({ id: "c2", harvest_id: "h2", outdated: true })]);
    renderPage(<HarvestsPage />);

    const badge = await screen.findByText("Desatualizado");
    expect(badge.closest("tr")).toHaveTextContent("Milho 2025");
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("offers only the closing to who may read the reports and not close", async () => {
    serveHarvests(() => [open, closed]);
    serveHarvestClosings(() => [aHarvestClosing({ id: "c2", harvest_id: "h2" })]);
    renderPage(<HarvestsPage />, { membership: restrictedTo("harvest:read", "finance_report:read") });

    let menu = await menuOf("Milho 2025");
    expect(await menu.findByRole("menuitem", { name: "Ver o fechamento" })).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    menu = await menuOf("Soja 2025/26");
    expect(menu.queryByRole("menuitem", { name: "Fechar safra" })).toBeNull();
  });

  it("does not offer Fechar safra to who may not read the reports, as the closing form needs them", async () => {
    serveHarvests(() => [open]);
    const served = serveHarvestClosings(() => []);
    renderPage(<HarvestsPage />, { membership: restrictedTo("harvest:read", "harvest_closing:create") });

    const menu = await menuOf("Soja 2025/26");
    expect(menu.queryByRole("menuitem", { name: "Fechar safra" })).toBeNull();
    expect(served.queries).toHaveLength(0);
  });

  it("finds the closing of a harvest beyond the first hundred", async () => {
    serveHarvests(() => [closed]);
    const rows = [
      ...Array.from({ length: 100 }, (_, index) => aHarvestClosing({ id: `x${index}`, harvest_id: `other${index}` })),
      aHarvestClosing({ id: "c2", harvest_id: "h2" }),
    ];
    const pages: string[] = [];
    server.use(
      http.get("/harvest-closings", ({ request, response }) => {
        const page = Number(new URL(request.url).searchParams.get("page"));
        pages.push(String(page));
        return response(200).json({
          data: rows.slice((page - 1) * 100, page * 100),
          meta: { page, per_page: 100, total: rows.length },
        });
      }),
    );
    renderPage(<HarvestsPage />);

    const menu = await menuOf("Milho 2025");
    expect(await menu.findByRole("menuitem", { name: "Ver o fechamento" })).toHaveAttribute(
      "href",
      "/comercial/fechamentos-de-safra/c2",
    );
    expect(menu.queryByRole("menuitem", { name: "Fechar safra" })).toBeNull();
    expect(pages).toEqual(["1", "2"]);
  });

  it("has no closing on a farm", async () => {
    serveHarvests(() => [open]);
    const served = serveHarvestClosings(() => []);
    renderPage(<HarvestsPage />, { company: aCompany({ kind: "farm" }) });

    const menu = await menuOf("Soja 2025/26");
    expect(menu.queryByRole("menuitem", { name: "Fechar safra" })).toBeNull();
    expect(served.queries).toHaveLength(0);
  });
});

describe("the closings of who reads the reports and not the harvests", () => {
  it("lists every closing on Safras, without asking for the harvests", async () => {
    const harvests = serveHarvests(() => [open]);
    const served = serveHarvestClosings(() => [
      aHarvestClosing({ id: "c1", partial: true, outdated: true }),
      aHarvestClosing({ id: "c2", harvest_name: "Milho 2025", status: "reopened" }),
    ]);
    renderPage(<HarvestsPage />, { membership: restrictedTo("finance_report:read") });

    expect(await screen.findByRole("link", { name: "Soja 2025/26" })).toHaveAttribute(
      "href",
      "/comercial/fechamentos-de-safra/c1",
    );
    expect(screen.getByRole("link", { name: "Milho 2025" })).toHaveAttribute("href", "/comercial/fechamentos-de-safra/c2");
    expect(screen.getByText("Em vigor")).toBeInTheDocument();
    expect(screen.getByText("Parcial")).toBeInTheDocument();
    expect(screen.getByText("Reaberto")).toBeInTheDocument();
    expect(screen.getAllByText("Desatualizado")).toHaveLength(1);
    expect(lastQuery(served).get("status")).toBeNull();
    expect(harvests.queries).toHaveLength(0);
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("says when no harvest was closed", async () => {
    serveHarvestClosings(() => []);
    renderPage(<HarvestsPage />, { membership: restrictedTo("finance_report:read") });

    expect(await screen.findByText("Nenhuma safra fechada")).toBeInTheDocument();
  });

  it("stays forbidden on a farm and to who reads neither", async () => {
    const served = serveHarvestClosings(() => [aHarvestClosing()]);
    const { unmount } = renderPage(<HarvestsPage />, {
      company: aCompany({ kind: "farm" }),
      membership: restrictedTo("finance_report:read"),
    });
    expect(screen.queryByRole("heading", { level: 1, name: "Safras" })).toBeNull();
    unmount();
    renderPage(<HarvestsPage />, { membership: restrictedTo("contract:read") });
    expect(screen.queryByRole("heading", { level: 1, name: "Safras" })).toBeNull();
    expect(served.queries).toHaveLength(0);
  });
});

describe("the closing in a harvest", () => {
  it("offers Fechar safra on an open harvest", async () => {
    serveHarvest();
    const served = serveHarvestClosings(() => []);
    renderPage(<HarvestEditPage id="h1" />);

    expect(await screen.findByRole("link", { name: "Fechar safra" })).toHaveAttribute("href", CLOSE_HREF);
    expect(lastQuery(served).get("harvest_id")).toBe("h1");
  });

  it("marks a closed harvest and links its closing", async () => {
    serveHarvest();
    serveHarvestClosings(() => [aHarvestClosing({ partial: true, outdated: true })]);
    renderPage(<HarvestEditPage id="h1" />);

    expect(await screen.findByText("Safra fechada em 30/04/2026")).toBeInTheDocument();
    expect(screen.getByText("Desatualizado")).toBeInTheDocument();
    expect(screen.getByText("Parcial")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o fechamento" })).toHaveAttribute(
      "href",
      "/comercial/fechamentos-de-safra/c1",
    );
    expect(screen.queryByRole("link", { name: "Fechar safra" })).toBeNull();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("links the history of a harvest closed and reopened, and closes it again", async () => {
    serveHarvest();
    serveHarvestClosings(() => [aHarvestClosing({ status: "reopened" })]);
    renderPage(<HarvestEditPage id="h1" />);

    expect(await screen.findByText("Esta safra já foi fechada e reaberta antes.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o histórico de fechamentos" })).toHaveAttribute(
      "href",
      "/comercial/fechamentos-de-safra/c1",
    );
    expect(screen.getByRole("link", { name: "Fechar safra" })).toBeInTheDocument();
  });

  it("does not offer Fechar safra while it is unknown whether the harvest is closed", async () => {
    serveHarvest();
    const answered = vi.fn();
    server.use(
      http.get("/harvest-closings", ({ response }) => {
        answered();
        return response.untyped(Response.json(errorBody("internal", "Erro interno."), { status: 500 }));
      }),
    );
    renderPage(<HarvestEditPage id="h1" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Soja 2025/26" })).toBeInTheDocument();
    await waitFor(() => expect(answered).toHaveBeenCalled());
    expect(screen.queryByRole("link", { name: "Fechar safra" })).toBeNull();
  });

  it("shows nothing of the closing to who may neither close nor read the reports", async () => {
    serveHarvest();
    const served = serveHarvestClosings(() => [aHarvestClosing()]);
    renderPage(<HarvestEditPage id="h1" />, { membership: restrictedTo("harvest:read") });

    expect(await screen.findByRole("heading", { level: 1, name: "Soja 2025/26" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Fechar safra" })).toBeNull();
    expect(screen.queryByText(/Safra fechada em/)).toBeNull();
    expect(served.queries).toHaveLength(0);
  });
});
