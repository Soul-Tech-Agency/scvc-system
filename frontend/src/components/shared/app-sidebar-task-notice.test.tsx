import { screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { SidebarProvider } from "@/components/ui/sidebar";
import { NAV_ITEMS } from "@/lib/navigation";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { AppSidebar } from "./app-sidebar";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const TASK_ITEMS = NAV_ITEMS.filter((item) => item.group === "tasks");

function renderSidebar() {
  return renderInCompany(
    <SidebarProvider>
      <AppSidebar kind="farm" membership={{ role: "restricted", permissions: [] }} items={TASK_ITEMS} />
    </SidebarProvider>,
  );
}

describe("AppSidebar and the count of the person's tasks", () => {
  beforeEach(() => resetNavigation());

  it("shows it beside Minhas tarefas, also to a member without any permission", async () => {
    server.use(
      http.get("/tasks/mine/notice", ({ response }) =>
        response(200).json({ data: { new: 2, due_today: 1, overdue: 1, total: 3 } }),
      ),
    );
    renderSidebar();

    expect(await screen.findByRole("link", { name: "Minhas tarefas, 3 precisam de você" })).toHaveAttribute(
      "href",
      "/tarefas/minhas",
    );
    expect(screen.getByText("3")).toBeInTheDocument();
  });

  it("keeps the menu, with no count, when the count can't be read", async () => {
    let calls = 0;
    server.use(
      http.get("/tasks/mine/notice", ({ response }) => {
        calls += 1;
        return response.untyped(Response.error());
      }),
    );
    renderSidebar();

    await waitFor(() => expect(calls).toBe(1));
    expect(screen.getByRole("link", { name: "Minhas tarefas" })).toBeInTheDocument();
  });
});
