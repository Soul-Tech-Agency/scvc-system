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
    expect(screen.getByText(/aparece no sininho do sistema para quem aprova, menos para quem escolheu a loja\./)).toBeInTheDocument();

    await user.click(screen.getByRole("radio", { name: /^Exigir aprovação/ }));
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(recorded.bodies[0]).toEqual({ approval_required: true, approval_from: null }));
  });

  it("lets the owner require approval only from an amount, and clears it", async () => {
    const recorded = serveSettings(true);
    const user = userEvent.setup();
    renderPage(<ProcurementSettingsPage />);

    const from = await screen.findByRole("textbox", { name: "Exigir a partir de" });
    await user.type(from, "0");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Informe um valor maior que zero, ou deixe vazio.")).toBeInTheDocument();
    expect(from).toBeInvalid();
    expect(from).toHaveFocus();
    expect(recorded.bodies).toHaveLength(0);

    await user.clear(from);
    await user.type(from, "50000");
    expect(from).toHaveValue("500,00");
    expect(await seriousAxeViolations()).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(recorded.bodies[0]).toEqual({ approval_required: true, approval_from: 50000 }));
    expect(screen.queryByText("Informe um valor maior que zero, ou deixe vazio.")).not.toBeInTheDocument();

    await waitFor(() => expect(from).toBeEnabled());
    await user.clear(from);
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(recorded.bodies[1]).toEqual({ approval_required: true, approval_from: null }));
  });

  it("keeps the amount when approval is turned off", async () => {
    const recorded = serveSettings(true, 50000);
    const user = userEvent.setup();
    renderPage(<ProcurementSettingsPage />);

    await user.click(await screen.findByRole("radio", { name: /Não exigir aprovação/ }));
    expect(screen.queryByRole("textbox", { name: "Exigir a partir de" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(recorded.bodies[0]).toEqual({ approval_required: false, approval_from: 50000 }));
  });

  it("shows the amount read-only to a member who is not an owner", async () => {
    serveSettings(true, 50000);
    renderPage(<ProcurementSettingsPage />, { membership: BUYER });
    expect(await screen.findByText("Exigida a partir de R$ 500,00")).toBeInTheDocument();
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
