import { screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { SidebarProvider } from "@/components/ui/sidebar";
import { NAV_ITEMS } from "@/lib/navigation";
import type { Membership } from "@/lib/permissions";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { AppSidebar } from "./app-sidebar";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const WEIGHING_ITEMS = NAV_ITEMS.filter((item) => item.group === "weighing");
const READER: Membership = { role: "restricted", permissions: ["ticket:read"] };

function serveSummary(removals: number, changes: number) {
  let calls = 0;
  server.use(
    http.get("/scale-reviews/summary", ({ response }) => {
      calls += 1;
      return response(200).json({ data: { removals, changes, reasons_pending: 4, months_closed: 0, awaiting_links: 0, rejected: 0, possible_duplicates: 0, can_decide: false } });
    }),
  );
  return () => calls;
}

function renderSidebar(membership: Membership) {
  return renderInCompany(
    <SidebarProvider>
      <AppSidebar kind="grain_merchant" membership={membership} items={WEIGHING_ITEMS} />
    </SidebarProvider>,
    { company: aCompany({ kind: "grain_merchant" }) },
  );
}

describe("AppSidebar and the scale review counter", () => {
  beforeEach(() => resetNavigation());

  it("places Para revisar right after Tickets", () => {
    expect(WEIGHING_ITEMS.map((item) => item.label).slice(0, 2)).toEqual(["Tickets", "Para revisar"]);
  });

  it("shows the count of exclusões and alterações for a read-only member", async () => {
    serveSummary(3, 2);
    renderSidebar(READER);

    const link = await screen.findByRole("link", { name: "Para revisar, 5 para revisar" });
    expect(link).toHaveAttribute("href", "/balanca/revisao");
    expect(screen.getByText("5")).toBeInTheDocument();
  });

  it("caps the badge at 99+", async () => {
    serveSummary(120, 0);
    renderSidebar(READER);

    expect(await screen.findByText("99+")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Para revisar, 120 para revisar" })).toBeInTheDocument();
  });

  it("shows no badge at zero", async () => {
    const calls = serveSummary(0, 0);
    renderSidebar(READER);

    await vi.waitFor(() => expect(calls()).toBe(1));
    expect(screen.getByRole("link", { name: "Para revisar" })).toBeInTheDocument();
  });

  it("hides the entry and makes no call without ticket:read", async () => {
    const calls = serveSummary(1, 1);
    renderSidebar({ role: "restricted", permissions: ["scale:read"] });

    expect(await screen.findByRole("link", { name: "Balanças" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Para revisar/ })).not.toBeInTheDocument();
    expect(calls()).toBe(0);
  });
});
