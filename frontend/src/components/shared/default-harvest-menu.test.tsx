import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";

import { getDefaultHarvestId, setDefaultHarvestId } from "@/lib/default-harvest";
import { aCompany, aHarvest } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";

import { DefaultHarvestMenu } from "./default-harvest-menu";

const USER = "01960000-0000-7000-8000-0000000000b1";
const company = aCompany();
const scope = { userId: USER, companyId: company.id };
const soy = aHarvest();
const corn = aHarvest({ id: "01960000-0000-7000-8000-0000000000f2", name: "Milho 2025", starts_on: "2025-02-01" });

function serveHarvests() {
  server.use(
    http.get("/harvests", ({ response }) =>
      response(200).json({ data: [soy, corn], meta: { page: 1, per_page: 100, total: 2 } }),
    ),
  );
}

describe("DefaultHarvestMenu", () => {
  it("lets the member choose the default harvest and shows it on the button", async () => {
    serveHarvests();
    const user = userEvent.setup();
    renderInCompany(<DefaultHarvestMenu />, { company, userId: USER });

    await user.click(screen.getByRole("button", { name: "Safra padrão" }));
    const all = await screen.findByRole("menuitemradio", { name: "Todas as safras" });
    expect(all).toHaveAttribute("aria-checked", "true");
    expect(screen.getByRole("group", { name: "Safra padrão" })).toBeInTheDocument();
    await user.click(await screen.findByRole("menuitemradio", { name: /Milho 2025/ }));

    expect(getDefaultHarvestId(scope)).toBe(corn.id);
    expect(await screen.findByRole("button", { name: "Safra padrão: Milho 2025" })).toBeInTheDocument();
    expect(screen.getByText("Safra padrão: Milho 2025", { selector: "[aria-live]" })).toBeInTheDocument();
  });

  it("goes back to all harvests", async () => {
    serveHarvests();
    setDefaultHarvestId(scope, soy.id);
    const user = userEvent.setup();
    renderInCompany(<DefaultHarvestMenu />, { company, userId: USER });

    await user.click(await screen.findByRole("button", { name: "Safra padrão: Soja 2025/26" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Todas as safras" }));

    await waitFor(() => expect(getDefaultHarvestId(scope)).toBeNull());
    expect(screen.getByRole("button", { name: "Safra padrão" })).toBeInTheDocument();
  });

  it("marks the button with a dot while a default is set, and ties the help text to the group", async () => {
    serveHarvests();
    setDefaultHarvestId(scope, soy.id);
    const user = userEvent.setup();
    renderInCompany(<DefaultHarvestMenu />, { company, userId: USER });

    expect(await screen.findByTestId("default-harvest-dot")).toBeInTheDocument();
    await user.click(await screen.findByRole("button", { name: "Safra padrão: Soja 2025/26" }));
    const group = await screen.findByRole("group", { name: "Safra padrão" });
    const help = document.getElementById(group.getAttribute("aria-describedby") ?? "");
    expect(help).toHaveTextContent("A safra que as telas mostram ao abrir");
  });

  it("shows no dot for all harvests and keeps the retry item outside the radio group", async () => {
    server.use(http.get("/harvests", ({ response }) => response(500).json({ error: { code: "internal_error", message: "Erro" } })));
    const user = userEvent.setup();
    renderInCompany(<DefaultHarvestMenu />, { company, userId: USER });

    expect(screen.queryByTestId("default-harvest-dot")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Safra padrão" }));
    const retry = await screen.findByRole("menuitem", { name: /Tentar de novo/ });
    expect(screen.getByRole("group", { name: "Safra padrão" })).not.toContainElement(retry);
  });

  it("is hidden from a member who cannot read harvests", () => {
    renderInCompany(<DefaultHarvestMenu />, { company, userId: USER, membership: restrictedTo("contract:read") });

    expect(screen.queryByRole("button", { name: /Safra padrão/ })).not.toBeInTheDocument();
  });
});
