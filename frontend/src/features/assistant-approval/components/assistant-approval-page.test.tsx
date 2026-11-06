import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId, getActiveCompanyId } from "@/lib/active-company";
import { seriousAxeViolations } from "@/test/axe";
import { aUser, errorBody } from "@/test/factories";
import { HttpResponse, http as rawHttp } from "msw";

import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { APPROVAL_ID, anApproval, serveApproval } from "@/test/msw/assistant-approval";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import {
  APPROVAL_TITLE,
  APPROVED_TEXT,
  DECIDED_TEXT,
  EXPIRED_TEXT,
  NOT_FOUND_TITLE,
  PRODUCTION_WARNING,
  REFUSED_TEXT,
  REFUSE_TITLE,
  AssistantApprovalPage,
} from "./assistant-approval-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

function renderPage(id: string | null = APPROVAL_ID) {
  setLocation("/assistente/aprovar", id ? `c=${id}` : "");
  return renderWithProviders(<AssistantApprovalPage />);
}

describe("AssistantApprovalPage", { timeout: 30_000 }, () => {
  beforeEach(() => {
    resetNavigation();
    window.localStorage.clear();
    server.use(http.get("/me", ({ response }) => response(200).json({ data: aUser() })));
  });

  it("shows a skeleton, then the summary as plain text with the production warning", async () => {
    serveApproval({
      approval: anApproval({ summary: [["<b>negrito</b> <img src=x onerror=alert(1)>", "Total: R$ 10,00"], ["Segundo item"]] }),
    });
    renderPage();
    expect(screen.getByRole("status", { busy: true })).toBeInTheDocument();
    const heading = await screen.findByRole("heading", { level: 1, name: APPROVAL_TITLE });
    await waitFor(() => expect(heading).toHaveFocus());
    expect(screen.getByText("Em Cerealista Boa Safra")).toBeInTheDocument();
    expect(screen.getByText("O assistente conectado (Claude) pediu para fazer isto:")).toBeInTheDocument();
    expect(screen.getByText("<b>negrito</b> <img src=x onerror=alert(1)>")).toBeInTheDocument();
    expect(document.querySelector("img, b")).toBeNull();
    expect(screen.getAllByRole("list")).toHaveLength(2);
    expect(screen.getByText("Segundo item")).toBeInTheDocument();
    expect(screen.getByText(PRODUCTION_WARNING)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Aprovar" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Recusar" })).toBeEnabled();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("approves once, announces the result and focuses it", async () => {
    const calls = serveApproval();
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: "Aprovar" }));
    const result = await screen.findByRole("status");
    expect(result).toHaveTextContent(APPROVED_TEXT);
    await waitFor(() => expect(result).toHaveFocus());
    expect(calls.approvals).toEqual([APPROVAL_ID]);
    expect(calls.refusals).toEqual([]);
    expect(screen.queryByRole("button", { name: "Aprovar" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("asks for confirmation before refusing, and can go back", async () => {
    const calls = serveApproval();
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: "Recusar" }));
    const dialog = await screen.findByRole("alertdialog", { name: REFUSE_TITLE });
    expect(calls.refusals).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(calls.refusals).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Recusar" }));
    await screen.findByRole("alertdialog", { name: REFUSE_TITLE });
    await userEvent.click(screen.getAllByRole("button", { name: "Recusar" }).at(-1)!);
    expect(await screen.findByText(REFUSED_TEXT)).toBeInTheDocument();
    expect(calls.refusals).toEqual([APPROVAL_ID]);
    expect(calls.approvals).toEqual([]);
  });

  it.each([
    ["approved", APPROVED_TEXT],
    ["refused", REFUSED_TEXT],
    ["expired", EXPIRED_TEXT],
    ["used", DECIDED_TEXT],
  ] as const)("shows the %s state without buttons", async (state, text) => {
    serveApproval({ approval: anApproval({ state }) });
    renderPage();
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.getByText(/pediu para fazer isto/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Aprovar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Recusar" })).not.toBeInTheDocument();
  });

  it("shows not found for a 404 and for a missing parameter, without asking the API", async () => {
    serveApproval({ readStatus: 404 });
    const first = renderPage();
    expect(await screen.findByText(NOT_FOUND_TITLE)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Aprovar" })).not.toBeInTheDocument();
    first.unmount();
    const calls = serveApproval();
    renderPage(null);
    expect(await screen.findByText(NOT_FOUND_TITLE)).toBeInTheDocument();
    expect(calls.reads).toBe(0);
  });

  it("offers a retry on a server error", async () => {
    serveApproval({ readStatus: 500 });
    renderPage();
    expect(await screen.findByRole("button", { name: /Tentar de novo|Tentar novamente/ })).toBeInTheDocument();
  });

  it("reloads the real state when the confirmation is no longer awaiting", async () => {
    serveApproval({ approveStatus: 409, afterDecision: "expired" });
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: "Aprovar" }));
    expect(await screen.findByText(EXPIRED_TEXT)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Aprovar" })).not.toBeInTheDocument();
  });

  it("keeps the buttons and shows the message when approving fails", async () => {
    serveApproval({ approveStatus: 500 });
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: "Aprovar" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Erro interno. Tente novamente.");
    expect(screen.getByRole("button", { name: "Aprovar" })).toBeEnabled();
  });

  it("works while another company is active: no company header, active company untouched", async () => {
    setActiveCompanyId("01960000-0000-7000-8000-0000000000c9");
    const headers: (string | null)[] = [];
    serveApproval();
    server.events.on("request:start", ({ request }) => {
      if (request.url.includes("/assistant/confirmations/")) headers.push(request.headers.get("x-company-id"));
    });
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: "Aprovar" }));
    expect(await screen.findByText(APPROVED_TEXT)).toBeInTheDocument();
    expect(headers.length).toBe(2);
    expect(headers.every((value) => value === null)).toBe(true);
    expect(getActiveCompanyId()).toBe("01960000-0000-7000-8000-0000000000c9");
    server.events.removeAllListeners();
  });

  it("shows the error with retry and no buttons when the reload after a 409 also fails", async () => {
    let reads = 0;
    serveApproval({ approveStatus: 409 });
    server.use(
      rawHttp.get(`${API_URL}/assistant/confirmations/:id`, () => {
        reads += 1;
        return reads === 1
          ? HttpResponse.json({ data: anApproval() })
          : HttpResponse.json(errorBody("internal", "Erro interno. Tente novamente."), { status: 500 });
      }),
    );
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: "Aprovar" }));
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Tentar/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Aprovar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Recusar" })).not.toBeInTheDocument();
  });
});
