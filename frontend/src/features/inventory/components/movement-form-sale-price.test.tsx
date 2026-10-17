import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { financeSettings } from "../test/finance-factories";
import { renderPage } from "../test/helpers";
import {
  chooseProduct,
  continueStep,
  quantityBox,
  serveMovementForm,
  type FormHarness,
} from "../test/movement-form-harness";
import { MovementFormPage } from "./movement-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const PRICE_LINE =
  "O financeiro cobra a lousa em vigor mais R$ 15,00 por saca. Se não houver lousa em vigor, a venda espera até a lousa ser lançada.";

const SETTINGS_LINK = "Ver as configurações (abre em outra aba)";

let harness: FormHarness;
let settingsReads: number;

function serveSettings(reply: "ok" | "forbidden" = "ok", hold?: Promise<void>) {
  settingsReads = 0;
  server.use(
    http.get("/finance/settings", async ({ response }) => {
      settingsReads += 1;
      if (hold) await hold;
      if (reply === "forbidden") {
        return response(403).json(errorBody("forbidden", "Você não tem permissão."));
      }
      return response(200).json({ data: financeSettings({ withdrawal_markup_per_sack: 1_500 }) });
    }),
  );
}

function buyerBox() {
  return within(screen.getByRole("group", { name: "Para" })).getByRole("combobox", { name: "Dono" });
}

async function reachDestination() {
  await continueStep("Produto e quantidade");
  await chooseProduct(/^Diesel S10/);
  await userEvent.type(quantityBox(), "50");
  await continueStep("Para onde");
}

describe("MovementFormPage, the price line of a Venda", () => {
  beforeEach(() => {
    resetNavigation();
    harness = serveMovementForm();
  });

  it("reads the finance settings only when Venda is chosen and ties the line to the buyer", async () => {
    serveSettings();
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    await userEvent.click(await screen.findByRole("radio", { name: "Correção de dono ou safra" }));
    expect(settingsReads).toBe(0);
    expect(screen.queryByText(/O financeiro cobra/)).toBeNull();

    await userEvent.click(screen.getByRole("radio", { name: "Venda" }));
    await waitFor(() => expect(settingsReads).toBe(1));
    await reachDestination();

    const para = screen.getByRole("group", { name: "Para" });
    expect(await within(para).findByText(/O financeiro cobra/)).toHaveTextContent(PRICE_LINE);
    const link = within(para).getByRole("link", { name: SETTINGS_LINK });
    expect(link).toHaveAttribute("href", "/financeiro/configuracoes");
    expect(link).toHaveAttribute("target", "_blank");
    expect(link).toHaveAttribute("rel", "noopener");
    expect(buyerBox()).toHaveAccessibleDescription(
      /^O financeiro cobra a lousa em vigor mais R\$\s15,00 por saca\. .* Ver as configurações \(abre em outra aba\)$/,
    );
    expect(settingsReads).toBe(1);
  });

  it("shows a short skeleton while the settings load", async () => {
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    serveSettings("ok", hold);
    const { container } = renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    await userEvent.click(await screen.findByRole("radio", { name: "Venda" }));
    await reachDestination();

    expect(container.querySelector('[data-slot="field"] [data-slot="skeleton"]')).not.toBeNull();
    release();
    expect(await screen.findByText(/O financeiro cobra/)).toHaveTextContent(PRICE_LINE);
  });

  it("draws no line when the settings can not be read, and the sale still registers", async () => {
    serveSettings("forbidden");
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    await userEvent.click(await screen.findByRole("radio", { name: "Venda" }));
    await waitFor(() => expect(settingsReads).toBe(1));
    await reachDestination();
    await userEvent.click(buyerBox());
    await userEvent.click(await screen.findByRole("option", { name: /João da Silva/ }));

    expect(screen.queryByText(/O financeiro cobra/)).toBeNull();
    expect(screen.queryByRole("link", { name: SETTINGS_LINK })).toBeNull();
    expect(buyerBox()).not.toHaveAttribute("aria-describedby");

    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));
    await waitFor(() => expect(harness.sent).toHaveLength(1));
  });
});
