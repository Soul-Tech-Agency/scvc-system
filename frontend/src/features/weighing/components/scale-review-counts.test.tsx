import { configure, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { AppSidebar } from "@/components/shared/app-sidebar";
import { NoticeBell } from "@/components/shared/notice-bell";
import { SidebarProvider } from "@/components/ui/sidebar";
import { NAV_ITEMS } from "@/lib/navigation";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aScale } from "../test/factories";
import { renderPage, serveScales, serveTickets } from "../test/helpers";
import { ScaleReviewPage } from "./scale-review-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

const CLERK = restrictedTo("ticket:read", "ticket:update");

describe("the counts of what waits for a review", () => {
  beforeEach(() => resetNavigation());

  it("agree in the menu, in the bell, and in the tabs, with one removal and two changes", async () => {
    server.use(
      http.get("/scale-reviews/summary", ({ response }) =>
        response(200).json({
          data: { removals: 1, changes: 2, reasons_pending: 0, months_closed: 0, awaiting_links: 0, rejected: 0, possible_duplicates: 0, can_decide: true },
        }),
      ),
    );
    serveScales([aScale()]);
    serveTickets(() => []);
    renderPage(
      <SidebarProvider>
        <AppSidebar
          kind="grain_merchant"
          membership={CLERK}
          items={NAV_ITEMS.filter((item) => item.group === "weighing")}
        />
        <NoticeBell kind="grain_merchant" membership={CLERK} />
        <ScaleReviewPage />
      </SidebarProvider>,
      { membership: CLERK },
    );

    expect(await screen.findByRole("link", { name: "Para revisar, 3 para revisar" })).toBeInTheDocument();
    expect(await screen.findByRole("tab", { name: "Exclusões, 1 para revisar" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Alterações, 2 para revisar" })).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Avisos: 1" }));

    const card = await screen.findByRole("link", { name: /Exclusões e alterações para revisar/ });
    expect(card).toHaveTextContent("3. 1 exclusão e 2 alterações");
  });
});
