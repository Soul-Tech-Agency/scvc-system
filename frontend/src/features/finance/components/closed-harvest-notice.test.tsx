import { configure, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { restrictedTo } from "@/test/render";

import { POSITION_HARVEST_ID } from "../test/employee-payments";
import { aClosing, serveClosings } from "../test/harvest-closings";
import { lastQuery, renderPage } from "../test/helpers";
import { ClosedHarvestNotice } from "./closed-harvest-notice";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

configure({ asyncUtilTimeout: 5_000 });

const CLOSED = "A safra Soja 2025/26 está fechada. Esta compra só será aceita depois que a safra for reaberta.";
const OWNER_REOPENS = "Só o dono da companhia pode reabrir o fechamento.";

describe("ClosedHarvestNotice", () => {
  it("says that the harvest is closed and leads the owner to it", async () => {
    const closings = serveClosings(() => [aClosing()]);
    renderPage(<ClosedHarvestNotice harvestId={POSITION_HARVEST_ID} />);

    const notice = await screen.findByRole("status");
    expect(within(notice).getByText(CLOSED)).toBeInTheDocument();
    expect(within(notice).getByRole("link", { name: "Ver a safra" })).toHaveAttribute(
      "href",
      `/estoque/safras/${POSITION_HARVEST_ID}`,
    );
    expect(within(notice).queryByText(OWNER_REOPENS)).not.toBeInTheDocument();
    expect(lastQuery(closings).get("harvest_id")).toBe(POSITION_HARVEST_ID);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("tells who isn't the owner who can reopen it, with a link only to what they can open", async () => {
    serveClosings(() => [aClosing()]);
    const reader = renderPage(<ClosedHarvestNotice harvestId={POSITION_HARVEST_ID} />, {
      membership: restrictedTo("finance_report:read", "harvest:read"),
    });
    expect(await screen.findByText(OWNER_REOPENS)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a safra" })).toBeInTheDocument();
    reader.unmount();

    renderPage(<ClosedHarvestNotice harvestId={POSITION_HARVEST_ID} />, {
      membership: restrictedTo("finance_report:read"),
    });
    expect(await screen.findByText(OWNER_REOPENS)).toBeInTheDocument();
    expect(screen.queryByRole("link")).not.toBeInTheDocument();
  });

  it("still says it when the harvest has no name", async () => {
    serveClosings(() => [aClosing({ harvest_name: null })]);
    renderPage(<ClosedHarvestNotice harvestId={POSITION_HARVEST_ID} />);
    expect(
      await screen.findByText("Esta safra está fechada. Esta compra só será aceita depois que a safra for reaberta."),
    ).toBeInTheDocument();
  });

  it("says nothing about a harvest that was reopened or never closed", async () => {
    let rows = [aClosing({ status: "reopened" })];
    const closings = serveClosings(() => rows);
    const reopened = renderPage(<ClosedHarvestNotice harvestId={POSITION_HARVEST_ID} />);
    await waitFor(() => expect(closings.queries).toHaveLength(1));
    await waitFor(() => expect(reopened.queryClient.isFetching()).toBe(0));
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    reopened.unmount();

    rows = [];
    const open = renderPage(<ClosedHarvestNotice harvestId={POSITION_HARVEST_ID} />);
    await waitFor(() => expect(closings.queries).toHaveLength(2));
    await waitFor(() => expect(open.queryClient.isFetching()).toBe(0));
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("asks nothing without a harvest nor for who can't read the closings", () => {
    const closings = serveClosings(() => [aClosing()]);
    const { queryClient } = renderPage(<ClosedHarvestNotice harvestId={null} />);
    expect(queryClient.isFetching()).toBe(0);
    const restricted = renderPage(<ClosedHarvestNotice harvestId={POSITION_HARVEST_ID} />, {
      membership: restrictedTo("purchase:create", "harvest:read"),
    });
    expect(restricted.queryClient.isFetching()).toBe(0);
    expect(closings.queries).toEqual([]);
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });
});
