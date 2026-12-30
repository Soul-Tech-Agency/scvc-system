import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { anIntegrationKey } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { IntegrationKeyCreatePage, IntegrationKeyEditPage } from "./integration-key-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const CATALOG = [
  "partner:read",
  "tax_rule:create",
  "tax_rule:read",
  "tax_rule:update",
  "fiscal_profile:read",
  "product_tax:read",
  "product_tax:update",
  "withholding_tax:read",
  "withholding_tax:update",
];

function serve() {
  server.use(
    http.get("/permissions", ({ response }) => response(200).json({ data: CATALOG, implied: {}, not_configured: [] })),
  );
}

describe("The fiscal permissions a key never receives", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("offers a new key only the reading of the fiscal data", async () => {
    serve();
    renderInCompany(<IntegrationKeyCreatePage />);

    expect(await screen.findByRole("checkbox", { name: "Ver Regras fiscais" })).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: "Criar Regras fiscais" })).toBeNull();
    expect(screen.queryByRole("checkbox", { name: "Ver Perfil fiscal" })).toBeNull();
    expect(screen.getByRole("checkbox", { name: "Ver Dados fiscais dos produtos" })).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: "Editar Dados fiscais dos produtos" })).toBeNull();
    expect(screen.getByRole("checkbox", { name: "Ver Impostos retidos" })).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: "Editar Impostos retidos" })).toBeNull();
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

  it.each([
    ["who lacks it", ["integration_key:read", "integration_key:update", "partner:read"]],
    ["who holds it", ["integration_key:read", "integration_key:update", "partner:read", "tax_rule:update"]],
  ])("lets a manager %s take it away, but not tick it again", async (_, held) => {
    serve();
    const old = anIntegrationKey({ permissions: ["partner:read", "tax_rule:update"] });
    server.use(http.get("/integration-keys/{id}", ({ response }) => response(200).json({ data: old })));
    renderInCompany(<IntegrationKeyEditPage id={old.id} />, { membership: restrictedTo(...held) });

    const box = await screen.findByRole("checkbox", { name: "Editar Regras fiscais" });
    expect(box).toBeChecked();
    expect(box).toBeEnabled();
    await userEvent.click(box);
    const taken = screen.getByRole("checkbox", { name: "Editar Regras fiscais" });
    expect(taken).not.toBeChecked();
    expect(taken).toBeDisabled();
  });
});
