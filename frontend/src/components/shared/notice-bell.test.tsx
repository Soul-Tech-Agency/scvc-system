import { onlineManager } from "@tanstack/react-query";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aFiscalProfile } from "@/features/fiscal/test/factories";
import type { Membership } from "@/lib/permissions";
import { SCALE_REVIEW_SUMMARY_KEY } from "@/lib/records/scale-review-summary";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { NoticeBell } from "./notice-bell";
import { NoticeList } from "./notice-list";
import type { AppNotice } from "./notice-source";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const OWNER: Membership = { role: "owner", permissions: [] };

function serveEveryNotice() {
  server.use(
    http.get("/fiscal-profile", ({ response }) =>
      response(200).json({
        data: aFiscalProfile({ certificate: { owner: "BOA SAFRA", expires_at: "2020-01-10T12:00:00Z" } }),
      }),
    ),
    http.get("/scale-reviews/summary", ({ response }) =>
      response(200).json({ data: { can_decide: true, removals: 3, changes: 1, reasons_pending: 2, months_closed: 3, awaiting_links: 12, rejected: 1, possible_duplicates: 0 } }),
    ),
  );
}

describe("NoticeBell", () => {
  beforeEach(() => resetNavigation());

  it.each([
    ["a popover on a wide screen", 1280],
    ["a sheet on a phone", 360],
  ])("lists the notices in order in %s and gives the focus back to the bell", async (_case, width) => {
    setViewportWidth(width);
    serveEveryNotice();
    renderInCompany(<NoticeBell kind="grain_merchant" membership={OWNER} />);
    const bell = await screen.findByRole("button", { name: "Avisos: 6" });
    expect(bell).toHaveTextContent("6");

    bell.focus();
    await userEvent.keyboard("{Enter}");

    const list = await screen.findByRole("dialog", { name: "Avisos" });
    expect(within(list).getAllByRole("listitem").map((item) => item.textContent)).toEqual([
      "Urgente, Notas fiscais: Certificado digital vencido. Venceu em 10/01/2020. A companhia não pode emitir notas fiscais.Urgente",
      "Balança: Exclusões e alterações para revisar, 4. 3 exclusões e 1 alteração4",
      "Balança: Excluídos sem motivo, 2. 2 tickets esperam o motivo2",
      "Tickets: Aguardando vínculo, 12. Ainda não entraram no estoqueVincular códigos12",
      "Tickets: Recusado pelo estoque, 1. Precisa de correção1",
      "Tickets: Esperando o mês reabrir, 3. 3 tickets entram sozinhos depois3",
    ]);
    expect(list.contains(document.activeElement)).toBe(true);
    expect(list.querySelector("[aria-live], [role=status], [role=alert]")).toBeNull();

    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(bell).toHaveFocus());
  });

  it("filters by category, only by those that have something, and starts again with all of them", async () => {
    serveEveryNotice();
    renderInCompany(<NoticeBell kind="grain_merchant" membership={OWNER} />);
    const bell = await screen.findByRole("button", { name: "Avisos: 6" });
    await userEvent.click(bell);
    const filter = screen.getByRole("group", { name: "Filtrar por categoria" });
    expect(within(filter).getAllByRole("button").map((button) => button.textContent)).toEqual([
      "Todos 6",
      "Balança 2",
      "Tickets 3",
      "Notas 1",
    ]);
    expect(within(filter).getByRole("button", { pressed: true })).toHaveTextContent("Todos 6");

    await userEvent.click(within(filter).getByRole("button", { name: "Tickets 3" }));

    expect(within(filter).getByRole("button", { pressed: true })).toHaveTextContent("Tickets 3");
    expect(screen.getAllByRole("listitem")).toHaveLength(3);
    expect(screen.queryByText("Certificado digital vencido")).not.toBeInTheDocument();

    await userEvent.keyboard("{Escape}");
    await userEvent.click(bell);
    expect(screen.getAllByRole("listitem")).toHaveLength(6);
  });

  it("puts what is close to its date right under the urgent ones, in bold", () => {
    const notice = (id: string, rest: Partial<AppNotice>): AppNotice => ({
      id,
      category: "scale",
      title: id,
      detail: `detail of ${id}`,
      href: "/",
      ...rest,
    });
    render(
      <NoticeList
        notices={[
          notice("review", {}),
          notice("soon", { category: "invoices", isSoon: true }),
          notice("urgent", { category: "tickets", isUrgent: true }),
        ]}
        onFollow={() => undefined}
      />,
    );

    expect(screen.getAllByRole("link").map((link) => link.textContent)).toEqual([
      expect.stringContaining("urgent"),
      expect.stringContaining("soon"),
      expect.stringContaining("review"),
    ]);
    expect(screen.getByText("detail of soon")).toHaveClass("font-semibold");
    expect(screen.getByText("detail of review")).not.toHaveClass("font-semibold");
  });

  it("goes back to all the notices when the chosen category has none left", async () => {
    serveEveryNotice();
    const { queryClient } = renderInCompany(<NoticeBell kind="grain_merchant" membership={OWNER} />);
    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 6" }));
    await userEvent.click(screen.getByRole("button", { name: "Tickets 3" }));

    act(() =>
      queryClient.setQueryData(SCALE_REVIEW_SUMMARY_KEY, {
        can_decide: true,
        removals: 1,
        changes: 0,
        reasons_pending: 0,
        months_closed: 0,
        awaiting_links: 0,
        rejected: 0,
        possible_duplicates: 0,
      }),
    );

    await waitFor(() => expect(screen.getAllByRole("listitem")).toHaveLength(2));
    expect(screen.getByRole("button", { pressed: true })).toHaveTextContent("Todos 2");
  });

  it("closes when a notice is followed", async () => {
    serveEveryNotice();
    renderInCompany(<NoticeBell kind="grain_merchant" membership={OWNER} />);
    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 6" }));

    const link = screen.getByRole("link", { name: /para revisar/ });
    link.addEventListener("click", (event) => event.preventDefault());
    await userEvent.click(link);

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("keeps the notices that arrived when another source fails", async () => {
    serveEveryNotice();
    server.use(
      http.get("/fiscal-profile", ({ response }) =>
        response(500).json({ error: { code: "internal", message: "Erro.", field: null } }),
      ),
    );
    renderInCompany(<NoticeBell kind="grain_merchant" membership={OWNER} />);

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 5" }));

    expect(screen.getAllByRole("listitem")).toHaveLength(5);
    expect(
      await screen.findByRole("button", { name: "Não foi possível carregar. Tentar de novo." }),
    ).toBeInTheDocument();
  });

  it("keeps the button to try again when it is used with no connection", async () => {
    serveEveryNotice();
    server.use(
      http.get("/fiscal-profile", ({ response }) =>
        response(500).json({ error: { code: "internal", message: "Erro.", field: null } }),
      ),
      http.get("/scale-reviews/summary", ({ response }) =>
        response(200).json({ data: { can_decide: true, removals: 0, changes: 0, reasons_pending: 0, months_closed: 0, awaiting_links: 0, rejected: 0, possible_duplicates: 0 } }),
      ),
    );
    renderInCompany(<NoticeBell kind="grain_merchant" membership={OWNER} />);
    await userEvent.click(await screen.findByRole("button", { name: "Avisos" }));
    const retry = await screen.findByRole("button", { name: "Não foi possível carregar. Tentar de novo." });
    serveEveryNotice();

    try {
      onlineManager.setOnline(false);
      await userEvent.click(retry);

      expect(
        await screen.findByRole("button", { name: "Não foi possível carregar. Tentar de novo." }),
      ).toBeInTheDocument();
      expect(screen.queryByText("Nenhum aviso.")).not.toBeInTheDocument();
    } finally {
      onlineManager.setOnline(true);
    }

    expect(await screen.findByText("Certificado digital vencido")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Não foi possível carregar. Tentar de novo." })).not.toBeInTheDocument();
  });
});
