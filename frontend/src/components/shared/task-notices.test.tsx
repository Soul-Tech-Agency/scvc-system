import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { Toaster } from "@/components/ui/sonner";
import type { CompanyKind } from "@/lib/navigation";
import { forgetNoticeSounds } from "@/lib/notice-sound";
import type { Membership } from "@/lib/permissions";
import { TASK_NOTICE_KEY } from "@/lib/records/task-notice";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const NO_PERMISSION: Membership = { role: "restricted", permissions: [] };

function serveNew(read: () => number) {
  const seen: string[] = [];
  server.use(
    http.get("/tasks/mine/notice", ({ response }) =>
      response(200).json({ data: { new: read(), due_today: 1, overdue: 2, total: 5 } }),
    ),
    http.post("/tasks/{id}/seen", ({ params, response }) => {
      seen.push(params.id);
      return response(204).empty();
    }),
  );
  return seen;
}

function renderBell(kind: CompanyKind = "farm") {
  return renderInCompany(
    <>
      <NoticeBell kind={kind} membership={NO_PERMISSION} />
      <Toaster customAriaLabel="Notificações" />
    </>,
    { company: aCompany({ kind }) },
  );
}

describe("the new tasks in the bell", () => {
  beforeEach(() => resetNavigation());

  afterEach(() => {
    act(() => void toast.dismiss());
    forgetNoticeSounds();
  });

  it.each(["farm", "grain_merchant"] as const)("shows one card, with the count and the way to them, to any member of a %s", async (kind) => {
    serveNew(() => 3);
    renderBell(kind);

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));

    expect(
      screen.getByRole("link", { name: /^Tarefas: ?Tarefas novas para você, 3\. ?Abra cada uma para ver o que fazer$/ }),
    ).toHaveAttribute("href", "/tarefas/minhas");
  });

  it("writes one task in the singular", async () => {
    serveNew(() => 1);
    renderBell();

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));

    expect(screen.getByText("Tarefa nova para você")).toBeInTheDocument();
    expect(screen.getByText("Abra a tarefa para ver o que fazer")).toBeInTheDocument();
  });

  it("marks no task as seen when the bell is opened, and stays until the task is", async () => {
    let count = 1;
    const seen = serveNew(() => count);
    const { queryClient } = renderBell();

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));
    await screen.findByText("Tarefa nova para você");
    await userEvent.keyboard("{Escape}");
    await act(() => queryClient.invalidateQueries({ queryKey: TASK_NOTICE_KEY }));
    expect(screen.getByRole("button", { name: "Avisos: 1" })).toBeInTheDocument();
    expect(seen).toEqual([]);

    count = 0;
    await act(() => queryClient.invalidateQueries({ queryKey: TASK_NOTICE_KEY }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Avisos" })).toBeInTheDocument());
  });

  it("leaves what is due today or late to the page of the tasks", async () => {
    serveNew(() => 0);
    renderBell();

    await userEvent.click(screen.getByRole("button", { name: "Avisos" }));

    expect(await screen.findByText("Nenhum aviso.")).toBeInTheDocument();
  });

  it.each([
    ["the first", 0, 1, "Tarefa nova para você."],
    ["another", 1, 2, "Tarefas novas para você."],
  ])("shows a toast when %s one arrives", async (_which, before, after, text) => {
    let count = before;
    serveNew(() => count);
    const { queryClient } = renderBell();
    await waitFor(() => expect(queryClient.getQueryData(TASK_NOTICE_KEY)).toBeDefined());
    expect(screen.queryByText(text)).not.toBeInTheDocument();

    count = after;
    await act(() => queryClient.invalidateQueries({ queryKey: TASK_NOTICE_KEY }));

    expect(await screen.findByText(text)).toBeInTheDocument();
  });
});
