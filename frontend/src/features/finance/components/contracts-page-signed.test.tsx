import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { resetNavigation } from "@/test/navigation";

import { aContract } from "../test/factories";
import { lastQuery, renderPage, serveContracts } from "../test/helpers";
import { anAttachment, withCopies } from "../test/signed-copies";
import { ContractsPage } from "./contracts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });

beforeEach(() => resetNavigation());

describe("Contracts list, the signed copy mark and filter", () => {
  it("shows Assinado and Sem via assinada on each contract", async () => {
    serveContracts(() => [withCopies([anAttachment()], { id: "c1", number: "004/2026" }), aContract({ id: "c2", number: "005/2026" })]);
    renderPage(<ContractsPage />);

    expect((await screen.findAllByText("Assinado")).length).toBeGreaterThan(0);
    expect(screen.getAllByText("Sem via assinada").length).toBeGreaterThan(0);
  });

  it("sends signed=false when the filter is Sem via assinada, from the URL", async () => {
    const served = serveContracts(() => []);
    renderPage(<ContractsPage />, { searchParams: "assinado=nao" });

    await waitFor(() => expect(served.queries.length).toBeGreaterThan(0));
    expect(lastQuery(served).get("signed")).toBe("false");
    expect(await screen.findByText("Todos os contratos desta lista têm via assinada.")).toBeInTheDocument();
  });

  it("drops an unknown value without a message and sends no signed param", async () => {
    const served = serveContracts(() => [aContract()]);
    renderPage(<ContractsPage />, { searchParams: "assinado=talvez" });

    await screen.findByRole("heading", { level: 1, name: "Contratos" });
    await waitFor(() => expect(served.queries.length).toBeGreaterThan(0));
    expect(lastQuery(served).has("signed")).toBe(false);
  });

  it("changes the filter to Assinado and asks for signed=true", async () => {
    const served = serveContracts(() => [aContract()]);
    renderPage(<ContractsPage />);

    await userEvent.click(await screen.findByRole("combobox", { name: /Via assinada/ }));
    await userEvent.click(await screen.findByRole("option", { name: "Assinado" }));

    await waitFor(() => expect(lastQuery(served).get("signed")).toBe("true"));
    expect(within(document.body).queryByText("assinado=sim")).not.toBeInTheDocument();
  });
});
