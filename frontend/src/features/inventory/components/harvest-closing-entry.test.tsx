import { configure, screen, within } from "@testing-library/react";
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

  it("lets who may close and not read the reports close, without asking for the closings", async () => {
    serveHarvests(() => [open]);
    const served = serveHarvestClosings(() => []);
    renderPage(<HarvestsPage />, { membership: restrictedTo("harvest:read", "harvest_closing:create") });

    const menu = await menuOf("Soja 2025/26");
    expect(menu.getByRole("menuitem", { name: "Fechar safra" })).toHaveAttribute("href", CLOSE_HREF);
    expect(served.queries).toHaveLength(0);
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
    serveHarvestClosings(() => [aHarvestClosing({ partial: true })]);
    renderPage(<HarvestEditPage id="h1" />);

    expect(await screen.findByText("Safra fechada em 30/04/2026")).toBeInTheDocument();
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

  it("still offers Fechar safra when the closings can't be read, and the form tells if it is closed", async () => {
    serveHarvest();
    server.use(http.get("/harvest-closings", ({ response }) => response.untyped(Response.json(errorBody("internal", "Erro interno."), { status: 500 }))));
    renderPage(<HarvestEditPage id="h1" />);

    expect(await screen.findByRole("link", { name: "Fechar safra" })).toBeInTheDocument();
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
