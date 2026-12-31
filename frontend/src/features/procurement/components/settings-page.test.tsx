import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { resetNavigation } from "@/test/navigation";

import { BUYER, renderPage, serveSettings } from "../test/helpers";
import { ProcurementSettingsPage } from "./settings-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

describe("ProcurementSettingsPage", () => {
  beforeEach(() => resetNavigation());

  it("lets the owner require approval (AC-9)", async () => {
    const recorded = serveSettings(false);
    const user = userEvent.setup();
    renderPage(<ProcurementSettingsPage />);

    const off = await screen.findByRole("radio", { name: /Não exigir aprovação/ });
    expect(off).toBeChecked();
    expect(await seriousAxeViolations()).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Nenhuma mudança para salvar.")).toBeInTheDocument();
    expect(recorded.bodies).toHaveLength(0);

    await user.click(screen.getByRole("radio", { name: /^Exigir aprovação/ }));
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(recorded.bodies[0]).toEqual({ approval_required: true }));
  });

  it("shows the rule read-only to a member who is not an owner", async () => {
    serveSettings(true);
    renderPage(<ProcurementSettingsPage />, { membership: BUYER });
    expect(await screen.findByText("Exigida")).toBeInTheDocument();
    expect(screen.getByText("Você pode ver esta regra, mas só um dono da companhia pode alterá-la.")).toBeInTheDocument();
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
  });
});
