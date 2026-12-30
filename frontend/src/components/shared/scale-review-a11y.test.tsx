import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { SidebarProvider } from "@/components/ui/sidebar";
import { NAV_ITEMS } from "@/lib/navigation";
import type { Membership } from "@/lib/permissions";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { AppSidebar } from "./app-sidebar";
import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const CLERK: Membership = { role: "restricted", permissions: ["ticket:read", "ticket:update"] };

function serveSummary() {
  server.use(
    http.get("/scale-reviews/summary", ({ response }) =>
      response(200).json({ data: { removals: 3, changes: 1, reasons_pending: 2, months_closed: 0, awaiting_links: 0, rejected: 0, possible_duplicates: 0, can_decide: true } }),
    ),
  );
}

describe("scale review notices and menu entry accessibility", () => {
  beforeEach(() => resetNavigation());

  it("has no serious axe violations in the bell, closed and open", async () => {
    serveSummary();
    renderInCompany(<NoticeBell kind="grain_merchant" membership={CLERK} />, {
      company: aCompany({ kind: "grain_merchant" }),
    });
    const bell = await screen.findByRole("button", { name: "Avisos: 2" });
    expect(await seriousAxeViolations(document.body)).toEqual([]);

    await userEvent.click(bell);

    expect(screen.getByRole("dialog", { name: "Avisos" })).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("has no serious axe violations in the menu with the counter, and the dot has no own name", async () => {
    serveSummary();
    const { container } = renderInCompany(
      <SidebarProvider>
        <AppSidebar
          kind="grain_merchant"
          membership={CLERK}
          items={NAV_ITEMS.filter((item) => item.group === "weighing")}
        />
      </SidebarProvider>,
      { company: aCompany({ kind: "grain_merchant" }) },
    );

    const link = await screen.findByRole("link", { name: "Para revisar, 4 para revisar" });
    expect(link.querySelector('[data-testid="nav-review-dot"]')).toHaveAttribute("aria-hidden", "true");
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});
