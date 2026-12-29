import { screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { anIntegrationKey } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { IntegrationKeyCreatePage, IntegrationKeyEditPage } from "./integration-key-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const CATALOG = ["partner:read", "tax_rule:create", "tax_rule:read", "tax_rule:update", "fiscal_profile:read"];

function serve() {
  server.use(
    http.get("/permissions", ({ response }) => response(200).json({ data: CATALOG, implied: {}, not_configured: [] })),
  );
}

describe("The fiscal permissions a key never receives", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("offers a new key only the reading of the tax rules", async () => {
    serve();
    renderInCompany(<IntegrationKeyCreatePage />);

    expect(await screen.findByRole("checkbox", { name: "Ver Regras fiscais" })).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: "Criar Regras fiscais" })).toBeNull();
    expect(screen.queryByRole("checkbox", { name: "Ver Perfil fiscal" })).toBeNull();
  });

  it("shows the one an old key holds, so that it can be taken away", async () => {
    serve();
    const old = anIntegrationKey({ permissions: ["partner:read", "tax_rule:update"] });
    server.use(http.get("/integration-keys/{id}", ({ response }) => response(200).json({ data: old })));
    renderInCompany(<IntegrationKeyEditPage id={old.id} />);

    const held = await screen.findByRole("checkbox", { name: "Editar Regras fiscais" });
    expect(held).toBeChecked();
    expect(held).toBeEnabled();
    expect(screen.queryByRole("checkbox", { name: "Criar Regras fiscais" })).toBeNull();
  });
});
