import { configure, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import {
  APPLICATION_ID,
  PLANTING_ID,
  aComparison,
  aHarvestRecord,
  anApplication,
  disperseBalance,
  harvestedCosts,
  renderPage,
  serveApplication,
  serveApplications,
  serveBalances,
  serveComparison,
  serveFarmFilters,
  serveHarvestRecords,
  serveHarvests,
  serveMachines,
  servePartners,
  servePlantings,
  serveProducts,
  somePlantingCosts,
  withStatus,
} from "../test/helpers";
import { ApplicationFormPage } from "./application-form";
import { ApplicationPage } from "./application-page";
import { ApplicationsPage } from "./applications-page";
import { HarvestComparisonPage } from "./harvest-comparison-page";
import { HarvestRecordCreatePage, HarvestRecordPage } from "./harvest-record-form";
import { HarvestRecordsPage } from "./harvest-records-page";
import { PlantingPage } from "./planting-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => {
  serveHarvests();
  serveMachines([]);
  servePlantings();
  serveFarmFilters();
  serveProducts();
  serveBalances([disperseBalance]);
  servePartners();
  serveHarvestRecords();
});

describe("farming screens accessibility", () => {
  it("the list of applications has no serious violations", async () => {
    serveApplications(() => [anApplication(), withStatus(anApplication({ id: "x" }), "rejected")], 1);
    renderPage(<ApplicationsPage />);
    await screen.findByRole("table", { name: "Lista de aplicações" });
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("an application has no serious violations", async () => {
    serveApplication(() => withStatus(anApplication(), "rejected"));
    renderPage(<ApplicationPage id={APPLICATION_ID} />);
    await screen.findByRole("heading", { name: "Situação: Recusada pelo estoque" });
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("the form has no serious violations on either step", async () => {
    const view = renderPage(<ApplicationFormPage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "Produtos" });
    expect(await seriousAxeViolations()).toEqual([]);
    view.unmount();
    renderPage(<ApplicationFormPage />);
    await screen.findByRole("heading", { name: "O talhão e a data" });
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("a plantio has no serious violations", async () => {
    server.use(http.get("/plantings/{id}/costs", ({ response }) => response(200).json({ data: somePlantingCosts() })));
    renderPage(<PlantingPage id={PLANTING_ID} />);
    await screen.findByRole("heading", { name: "Despesas (1)" });
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("a harvested plantio has no serious violations", async () => {
    server.use(http.get("/plantings/{id}/costs", ({ response }) => response(200).json({ data: harvestedCosts() })));
    serveHarvestRecords(() => [aHarvestRecord()]);
    renderPage(<PlantingPage id={PLANTING_ID} />);
    await screen.findByRole("table", { name: "Colheitas deste talhão" });
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("the list of colheitas has no serious violations", async () => {
    serveHarvestRecords(() => [aHarvestRecord()]);
    renderPage(<HarvestRecordsPage />);
    await screen.findByRole("table", { name: "Lista de colheitas" });
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("the colheita form has no serious violations on either step", async () => {
    const view = renderPage(<HarvestRecordCreatePage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("heading", { name: "A carga" });
    expect(await seriousAxeViolations()).toEqual([]);
    view.unmount();
    renderPage(<HarvestRecordCreatePage />);
    await screen.findByRole("heading", { name: "De onde e para onde" });
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("the colheita edit page has no serious violations", async () => {
    server.use(http.get("/harvest-records/{id}", ({ response }) => response(200).json({ data: aHarvestRecord() })));
    renderPage(<HarvestRecordPage id={aHarvestRecord().id} />);
    await screen.findByText(/O talhão e a safra não podem ser trocados/);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("the comparison has no serious violations", async () => {
    serveComparison(() => aComparison());
    renderPage(<HarvestComparisonPage />);
    await screen.findByRole("table", { name: /Talhões da safra/ });
    expect(await seriousAxeViolations()).toEqual([]);
  });
});
