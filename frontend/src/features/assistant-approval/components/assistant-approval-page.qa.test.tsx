import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aUser } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { APPROVAL_ID, serveApproval } from "@/test/msw/assistant-approval";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { APPROVED_TEXT, REFUSED_TEXT, REFUSE_TITLE, AssistantApprovalPage } from "./assistant-approval-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

function renderPage() {
  setLocation("/assistente/aprovar", `c=${APPROVAL_ID}`);
  return renderWithProviders(<AssistantApprovalPage />);
}

describe("AssistantApprovalPage (QA gaps)", { timeout: 30_000 }, () => {
  beforeEach(() => {
    resetNavigation();
    window.localStorage.clear();
    server.use(http.get("/me", ({ response }) => response(200).json({ data: aUser() })));
  });

  it("never shows success when approving answers 404", async () => {
    serveApproval({ approveStatus: 404 });
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: "Aprovar" }));
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    expect(screen.queryByText(APPROVED_TEXT)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Aprovar" })).toBeEnabled();
  });

  it("never shows refused when refusing fails, and keeps the decision open", async () => {
    const calls = serveApproval({ refuseStatus: 500 });
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: "Recusar" }));
    const dialog = await screen.findByRole("alertdialog", { name: REFUSE_TITLE });
    await userEvent.click(within(dialog).getByRole("button", { name: "Recusar" }));
    await waitFor(() => expect(calls.refusals).toHaveLength(1));
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Recusar" })).toBeEnabled());
    expect(screen.getByRole("alertdialog", { name: REFUSE_TITLE })).toBeInTheDocument();
    expect(screen.queryByText(REFUSED_TEXT)).not.toBeInTheDocument();
  });

  it("reloads the real state when refusing answers 409", async () => {
    serveApproval({ refuseStatus: 409, afterDecision: "approved" });
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: "Recusar" }));
    const dialog = await screen.findByRole("alertdialog", { name: REFUSE_TITLE });
    await userEvent.click(within(dialog).getByRole("button", { name: "Recusar" }));
    expect(await screen.findByText(APPROVED_TEXT)).toBeInTheDocument();
    expect(screen.queryByText(REFUSED_TEXT)).not.toBeInTheDocument();
  });

  it("sends a single approve for a double click", async () => {
    const calls = serveApproval();
    renderPage();
    const button = await screen.findByRole("button", { name: "Aprovar" });
    await userEvent.dblClick(button);
    await screen.findByText(APPROVED_TEXT);
    expect(calls.approvals).toHaveLength(1);
  });

  it("shows the system domain near the title (look-alike link check)", async () => {
    serveApproval();
    renderPage();
    await screen.findByRole("heading", { level: 1 });
    expect(screen.getByText(`Endereço: ${window.location.host}`)).toBeInTheDocument();
  });
});
