import { waitFor } from "@testing-library/react";
import { http as mswHttp, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Membership } from "@/lib/permissions";
import { http, API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderWithProviders } from "@/test/render";

import { HomeRedirect } from "./home-redirect";

const { replace } = vi.hoisted(() => ({ replace: vi.fn() }));

vi.mock("next/navigation", () => ({
  useRouter: () => ({ replace }),
}));

const ONLY_WATCHES: Membership = {
  role: "restricted",
  permissions: ["camera:watch"],
  effective_permissions: ["camera:read", "camera:watch"],
};

function serveNoEmployee() {
  server.use(
    mswHttp.get(`${API_URL}/employees/me`, () =>
      HttpResponse.json(
        { error: { code: "not_found", message: "Registro não encontrado.", field: null } },
        { status: 404 },
      ),
    ),
  );
}

function serveCatalogLater(data: string[]) {
  let release: () => void = () => undefined;
  const gate = new Promise<void>((resolve) => {
    release = resolve;
  });
  server.use(
    http.get("/permissions", async ({ response }) => {
      await gate;
      return response(200).json({ data, implied: { "camera:watch": ["camera:read"] }, not_configured: [] });
    }),
  );
  return release;
}

describe("HomeRedirect and the cameras", () => {
  beforeEach(() => {
    replace.mockClear();
    serveNoEmployee();
  });

  it("waits for the catalog and lands a member who only watches the cameras on them", async () => {
    const release = serveCatalogLater(["camera:read", "camera:watch"]);
    renderWithProviders(<HomeRedirect kind="farm" membership={ONLY_WATCHES} />);

    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(replace).not.toHaveBeenCalled();

    release();
    await waitFor(() => expect(replace).toHaveBeenCalledWith("/cameras"));
    expect(replace).toHaveBeenCalledTimes(1);
  });

  it("does not send to the cameras while the catalog has no camera code", async () => {
    const release = serveCatalogLater(["partner:read"]);
    release();
    renderWithProviders(<HomeRedirect kind="grain_merchant" membership={ONLY_WATCHES} />);

    await waitFor(() => expect(replace).toHaveBeenCalled());
    expect(replace).not.toHaveBeenCalledWith("/cameras");
  });

  it("still redirects when the catalog fails, without the cameras", async () => {
    server.use(
      mswHttp.get(`${API_URL}/permissions`, () =>
        HttpResponse.json(
          { error: { code: "internal", message: "Erro interno.", field: null } },
          { status: 500 },
        ),
      ),
    );
    renderWithProviders(<HomeRedirect kind="farm" membership={ONLY_WATCHES} />);

    await waitFor(() => expect(replace).toHaveBeenCalled(), { timeout: 10000 });
    expect(replace).not.toHaveBeenCalledWith("/cameras");
  });
});
