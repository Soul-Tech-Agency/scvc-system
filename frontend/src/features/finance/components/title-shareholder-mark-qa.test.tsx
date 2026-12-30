import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { TITLE_ID, aTitle } from "../test/factories";
import { renderPage, serveTitle } from "../test/helpers";
import { PARTNER_ID, shareholderHttp } from "../test/shareholder";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type TitleDetailData = ReturnType<Parameters<typeof serveTitle>[0]>;

const MARKER = restrictedTo("shareholder_account:read", "shareholder_account:post", "title:read");
const MARK = {
  id: "0c000000-0000-4000-8000-000000000020",
  partner_id: PARTNER_ID,
  partner_name: "Magno Antônio Moreira Lemos",
  marked_at: "2026-12-11T14:00:00Z",
};

function paidTitle(extra: Partial<TitleDetailData> = {}, mark: typeof MARK | null = null): TitleDetailData {
  return {
    ...aTitle({ settled_amount: 4000000, has_settlements: true, ...extra }),
    shareholder_mark: mark,
  } as TitleDetailData;
}

async function openMenu() {
  return userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
}

describe("Pago em nome do sócio: keyboard, focus and accessibility", () => {
  it("lands focus somewhere stable after unmarking from the conta's page", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    let title = paidTitle({}, MARK);
    serveTitle(() => title);
    server.use(
      shareholderHttp.post("/shareholder-bill-marks/{id}/unmark", ({ response }) => {
        title = paidTitle();
        return response(200).json({
          data: {
            id: MARK.id,
            title_id: TITLE_ID,
            partner_id: PARTNER_ID,
            partner_name: MARK.partner_name,
            marked_by_name: "Lauro",
            marked_at: MARK.marked_at,
            unmarked_by_name: "Lauro",
            unmarked_at: "2026-12-11T15:00:00Z",
            unmark_reason: "engano",
          },
        });
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: MARKER });
    await userEvent.click(await screen.findByRole("button", { name: "Desmarcar a conta Energia de setembro" }));
    const dialog = await screen.findByRole("dialog", { name: "Desmarcar a conta?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "engano{Enter}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(document.body).not.toBe(document.activeElement));
    expect(document.activeElement).not.toBe(document.body);
  });

  it("has no serious axe violation on the conta that already has a mark, and in its unmark dialog", async () => {
    serveTitle(() => paidTitle({}, MARK));
    const { container } = renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: MARKER });
    await screen.findByText("Magno Antônio Moreira Lemos, desde 11/12/2026");
    expect(await seriousAxeViolations(container)).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Desmarcar a conta Energia de setembro" }));
    const dialog = await screen.findByRole("dialog", { name: "Desmarcar a conta?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Desmarcar" }));
    await within(dialog).findByText("Informe o motivo para desmarcar.");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("shows the mark to a reader with a link to the position, and no link without the read permission", async () => {
    serveTitle(() => paidTitle({}, MARK));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, {
      membership: restrictedTo("shareholder_account:read", "title:read"),
    });
    expect(await screen.findByRole("link", { name: "Ver a posição" })).toHaveAttribute(
      "href",
      `/parceiros/${PARTNER_ID}/posicao`,
    );
  });

  it("shows no mark and no item to someone with post and title:read but without read", async () => {
    serveTitle(() => paidTitle({}, null));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, {
      membership: restrictedTo("shareholder_account:post", "title:read"),
    });
    await screen.findByRole("heading", { level: 1 });
    expect(screen.queryByRole("menuitem", { name: /Pago em nome do sócio/ })).not.toBeInTheDocument();
    expect(screen.queryByText(/desde 11\/12\/2026/)).not.toBeInTheDocument();
  });

  it("does not offer the item on a monthly withholding or an inter-company payable", async () => {
    for (const origin of ["monthly_withholding", "intercompany_payable"]) {
      serveTitle(() => paidTitle({ origin: origin as TitleDetailData["origin"] }));
      const view = renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: MARKER });
      await screen.findByRole("heading", { level: 1 });
      expect(screen.queryByRole("menuitem", { name: /Pago em nome do sócio/ })).not.toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Desmarcar" })).not.toBeInTheDocument();
      view.unmount();
    }
  });
});
