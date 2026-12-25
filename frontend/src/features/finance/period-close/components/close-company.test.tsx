import { QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactElement } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { renderPage } from "@/features/finance/test/helpers";
import { setActiveCompanyId } from "@/lib/active-company";
import { createTestQueryClient } from "@/test/render";
import { server } from "@/test/msw/server";

import { periodCloseKeys } from "../api/keys";
import { useCloseMonthAction } from "../api/period-close";
import { ACCOUNT_ID, MONTH, aMonthDetail } from "../test/factories";
import { closeHttp } from "../test/serve";
import { CloseAccountDialog } from "./close-account-dialog";
import { CloseMonthDialog } from "./close-month-dialog";
import { ReopenAccountDialog, ReopenMonthDialog } from "./reopen-dialogs";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const common = {
  open: true,
  onOpenChange: () => undefined,
  month: MONTH,
  withFunrural: false,
  stockLocked: false,
  onRefresh: () => undefined,
};

beforeEach(() => {
  act(() => setActiveCompanyId("company-1"));
});

describe("the company of a closing or a reopening", () => {
  it("closes the account in the company of the dialog after another one becomes active", async () => {
    const companies: (string | null)[] = [];
    server.use(
      closeHttp.post("/accounts/{id}/period-closes", ({ request, response }) => {
        companies.push(request.headers.get("X-Company-Id"));
        return response(201).json({
          data: {
            id: "c1",
            account_id: ACCOUNT_ID,
            month: MONTH,
            closed_at: "2026-08-04T12:00:00Z",
            closed_by_name: "Marco",
            system_balance_cents: 39500,
            compared_balance_cents: 39500,
            compared_source: "ledger",
            month_closed: false,
          },
        });
      }),
    );
    renderPage(
      <CloseAccountDialog
        {...common}
        accountId={ACCOUNT_ID}
        accountName="Conta Exemplo"
        mode="without_statement"
        balanceCents={39500}
        isLastAccount={false}
        onClosed={() => undefined}
      />,
    );
    const button = await screen.findByRole("button", { name: "Fechar conta" });
    act(() => setActiveCompanyId("company-2"));
    await userEvent.click(button);
    await waitFor(() => expect(companies).toEqual(["company-1"]));
  });

  it("closes the month in the company of the dialog after another one becomes active", async () => {
    const companies: (string | null)[] = [];
    server.use(
      closeHttp.post("/period-closes/months/{month}/close", ({ request, response }) => {
        companies.push(request.headers.get("X-Company-Id"));
        return response(200).json({ data: aMonthDetail({ state: "closed" }) });
      }),
    );
    renderPage(<CloseMonthDialog {...common} onClosed={() => undefined} />);
    const button = await screen.findByRole("button", { name: "Fechar mês" });
    act(() => setActiveCompanyId("company-2"));
    await userEvent.click(button);
    await waitFor(() => expect(companies).toEqual(["company-1"]));
  });

  it("reopens the account and the month in the company of the dialog after another one becomes active", async () => {
    const companies: (string | null)[] = [];
    server.use(
      closeHttp.post("/accounts/{id}/period-closes/{month}/reopen", ({ request, response }) => {
        companies.push(request.headers.get("X-Company-Id"));
        return response(200).json({ data: { account_months: [MONTH], company_months: [] } });
      }),
      closeHttp.post("/period-closes/months/{month}/reopen", ({ request, response }) => {
        companies.push(request.headers.get("X-Company-Id"));
        return response(200).json({ data: aMonthDetail() });
      }),
    );
    const reopening = { ...common, closedAt: null, closedByName: null, preview: null, ownerCount: 1, onReopened: () => undefined };
    const reopen = async (dialog: ReactElement, button: string) => {
      act(() => setActiveCompanyId("company-1"));
      const { unmount } = renderPage(dialog);
      await userEvent.type(await screen.findByRole("textbox"), "Nota atrasada de julho.");
      act(() => setActiveCompanyId("company-2"));
      await userEvent.click(screen.getByRole("button", { name: button }));
      await waitFor(() => expect(companies.at(-1)).toBe("company-1"));
      unmount();
    };
    await reopen(<ReopenAccountDialog {...reopening} accountId={ACCOUNT_ID} accountName="Conta Exemplo" />, "Reabrir conta");
    await reopen(<ReopenMonthDialog {...reopening} />, "Reabrir mês");
    expect(companies).toEqual(["company-1", "company-1"]);
  });

  it("keeps the month on the screen when the closed one is of another company", async () => {
    server.use(
      closeHttp.post("/period-closes/months/{month}/close", ({ response }) =>
        response(200).json({ data: aMonthDetail({ state: "closed" }) }),
      ),
    );
    const queryClient = createTestQueryClient();
    const shown = aMonthDetail({ state: "open" });
    queryClient.setQueryData(periodCloseKeys.month(MONTH), shown);
    act(() => setActiveCompanyId("company-2"));
    const { result } = renderHook(() => useCloseMonthAction("company-1"), {
      wrapper: ({ children }) => <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>,
    });
    await act(() => result.current.mutateAsync(MONTH));
    expect(queryClient.getQueryData(periodCloseKeys.month(MONTH))).toEqual(shown);
  });
});
