import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { someSettings } from "../test/factories";
import { renderPage, serveSettings } from "../test/helpers";
import { FinanceSettingsPage } from "./settings-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const MARCO = { partner_id: "01960000-0000-7000-8000-0000000004a1", partner_name: "Marco Antonio Martins Ramos" };
const SWITCH = "Retiradas de sócios sem taxa";
const HELP =
  "Quando ligado, as retiradas dos sócios não pagam a taxa de secagem e limpeza. Vale só para as retiradas registradas depois.";
const NO_SHAREHOLDER = "Nenhum sócio informado: por enquanto nenhuma retirada sai sem taxa.";

function capturePatch(reply: () => Response | ReturnType<typeof someSettings>) {
  const bodies: unknown[] = [];
  server.use(
    http.patch("/finance/settings", async ({ request, response }) => {
      bodies.push(await request.json());
      const answer = reply();
      return answer instanceof Response ? answer : response(200).json({ data: answer });
    }),
  );
  return bodies;
}

describe("FinanceSettingsPage: Retiradas de sócios sem taxa", () => {
  it("turns the switch on at once, sending only its field", async () => {
    serveSettings(someSettings({ shareholders: [MARCO] }));
    const bodies = capturePatch(() => someSettings({ shareholders: [MARCO], shareholder_withdrawals_fee_free: true }));
    const success = vi.spyOn(notify, "success");
    renderPage(<FinanceSettingsPage />);
    const toggle = await screen.findByRole("switch", { name: SWITCH });
    expect(toggle).not.toBeChecked();
    expect(toggle).toHaveAccessibleDescription(HELP);
    await userEvent.click(toggle);
    await waitFor(() => expect(success).toHaveBeenCalledWith("Retiradas de sócios sem taxa: ligado."));
    expect(bodies).toEqual([{ shareholder_withdrawals_fee_free: true }]);
    expect(screen.getByRole("switch", { name: SWITCH })).toBeChecked();
    expect(screen.queryByText(NO_SHAREHOLDER)).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("turns it off with its own toast", async () => {
    serveSettings(someSettings({ shareholders: [MARCO], shareholder_withdrawals_fee_free: true }));
    capturePatch(() => someSettings({ shareholders: [MARCO], shareholder_withdrawals_fee_free: false }));
    const success = vi.spyOn(notify, "success");
    renderPage(<FinanceSettingsPage />);
    await userEvent.click(await screen.findByRole("switch", { name: SWITCH }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Retiradas de sócios sem taxa: desligado."));
    expect(screen.getByRole("switch", { name: SWITCH })).not.toBeChecked();
  });

  it("goes back to the stored value and shows the API's message on an error", async () => {
    serveSettings(someSettings({ shareholders: [MARCO] }));
    capturePatch(() => new Response(JSON.stringify(errorBody("forbidden", "Você não tem permissão para esta ação.")), {
      status: 403,
      headers: { "Content-Type": "application/json" },
    }));
    const failure = vi.spyOn(notify, "error");
    renderPage(<FinanceSettingsPage />);
    await userEvent.click(await screen.findByRole("switch", { name: SWITCH }));
    await waitFor(() => expect(failure).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
    expect(screen.getByRole("switch", { name: SWITCH })).not.toBeChecked();
  });

  it("shows the pending state and ignores a second click while the PATCH is in flight", async () => {
    serveSettings(someSettings({ shareholders: [MARCO] }));
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const bodies: unknown[] = [];
    server.use(
      http.patch("/finance/settings", async ({ request, response }) => {
        bodies.push(await request.json());
        await gate;
        return response(200).json({
          data: someSettings({ shareholders: [MARCO], shareholder_withdrawals_fee_free: true }),
        });
      }),
    );
    renderPage(<FinanceSettingsPage />);
    const toggle = await screen.findByRole("switch", { name: SWITCH });
    await userEvent.click(toggle);
    await waitFor(() => expect(toggle).toHaveAttribute("aria-disabled", "true"));
    expect(toggle).toBeChecked();
    await userEvent.click(toggle);
    expect(bodies).toHaveLength(1);
    expect(toggle).toBeChecked();
    release();
    await waitFor(() => expect(toggle).not.toHaveAttribute("aria-disabled"));
    expect(bodies).toHaveLength(1);
  });

  it("warns when it is on and no sócio is stored", async () => {
    serveSettings(someSettings({ shareholders: [], shareholder_withdrawals_fee_free: true }));
    renderPage(<FinanceSettingsPage />);
    expect(await screen.findByRole("switch", { name: SWITCH })).toBeChecked();
    expect(screen.getByText(NO_SHAREHOLDER)).toBeInTheDocument();
  });

  it("is read-only for who is not an owner", async () => {
    serveSettings(someSettings({ shareholders: [MARCO], shareholder_withdrawals_fee_free: true }));
    renderPage(<FinanceSettingsPage />, { membership: restrictedTo("partner:read") });
    expect(await screen.findByText("Ligado")).toBeInTheDocument();
    expect(screen.getByText(SWITCH)).toBeInTheDocument();
    expect(screen.getByText(HELP)).toBeInTheDocument();
    expect(screen.queryByRole("switch")).not.toBeInTheDocument();
  });

  it("is not shown to a company that is not a grain merchant", async () => {
    serveSettings(someSettings({ shareholders: [MARCO] }));
    renderPage(<FinanceSettingsPage />, { company: aCompany({ kind: "farm" }) });
    expect(await screen.findByRole("heading", { level: 2, name: "Sócios" })).toBeInTheDocument();
    expect(screen.queryByRole("switch", { name: SWITCH })).not.toBeInTheDocument();
  });
});
