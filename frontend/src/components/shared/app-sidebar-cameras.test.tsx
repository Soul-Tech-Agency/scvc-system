import { screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { SidebarProvider } from "@/components/ui/sidebar";
import { NAV_ITEMS } from "@/lib/navigation";
import type { Membership } from "@/lib/permissions";
import { resetNavigation } from "@/test/navigation";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import { AppSidebar } from "./app-sidebar";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const CAMERA_ITEMS = NAV_ITEMS.filter((item) => item.href === "/cameras" || item.href === "/parceiros");
const WATCHER: Membership = {
  role: "restricted",
  permissions: ["camera:watch", "partner:read"],
  effective_permissions: ["camera:read", "camera:watch", "partner:read"],
};

function serveCatalog(data: string[]) {
  let calls = 0;
  server.use(
    http.get("/permissions", ({ response }) => {
      calls += 1;
      return response(200).json({ data, implied: {}, not_configured: [] });
    }),
  );
  return () => calls;
}

function renderSidebar(membership: Membership) {
  return renderInCompany(
    <SidebarProvider>
      <AppSidebar kind="farm" membership={membership} items={CAMERA_ITEMS} />
    </SidebarProvider>,
    { company: aCompany({ kind: "farm" }) },
  );
}

describe("AppSidebar and the cameras", () => {
  beforeEach(() => resetNavigation());

  it("draws Monitoramento for a member who holds Assistir once the catalog lists the cameras", async () => {
    serveCatalog(["partner:read", "camera:read", "camera:watch"]);
    renderSidebar(WATCHER);

    expect(await screen.findByRole("link", { name: "Câmeras" })).toHaveAttribute("href", "/cameras");
    expect(screen.getByText("Monitoramento")).toBeInTheDocument();
  });

  it("draws nothing for the cameras while the catalog has no camera code, even with camera:read effective", async () => {
    const calls = serveCatalog(["partner:read"]);
    renderSidebar(WATCHER);

    await waitFor(() => expect(calls()).toBe(1));
    expect(screen.getByRole("link", { name: "Parceiros" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Câmeras" })).not.toBeInTheDocument();
    expect(screen.queryByText("Monitoramento")).not.toBeInTheDocument();
  });

  it("does not read the catalog for a member who holds no camera permission", async () => {
    const calls = serveCatalog(["partner:read", "camera:read"]);
    renderSidebar({ role: "restricted", permissions: ["partner:read"], effective_permissions: ["partner:read"] });

    expect(await screen.findByRole("link", { name: "Parceiros" })).toBeInTheDocument();
    expect(calls()).toBe(0);
  });
});
