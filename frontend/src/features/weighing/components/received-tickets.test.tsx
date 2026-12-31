import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, delay, http as raw } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { DiscountAlias, ReceivedTickets } from "../api/aliases";
import { aDiscountAlias, aScale } from "../test/factories";
import { renderPage, serveScales } from "../test/helpers";
import { DiscountAliasesPage } from "./discount-aliases-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const MARKED = "01960000-0000-7000-8000-000000000c01 true";
const UNMARKED = "01960000-0000-7000-8000-000000000c01 false";
const NONE: ReceivedTickets = { tickets: 0, with_two_moistures: 0 };
const LATE_MARK: ReceivedTickets = { tickets: 200, with_two_moistures: 3 };
const TITLE = "Marcar «Umidade» como umidade também nos tickets já recebidos?";
const SWITCH = "É umidade: Umidade (código 1)";
const ROW_BUTTON = "Valer para os já recebidos: Umidade (código 1)";
const CONFIRM = { name: "Valer para os já recebidos" };
const NEXT_ONLY = { name: "Só os próximos" };
const CHANGED =
  "Os tickets mudaram enquanto você conferia: agora isto muda a secagem e a taxa de 201 tickets já lançados. 4 deles ficam com duas umidades e deixam de ser cobrados. Confirme de novo.";

function serveCodes(
  rows: DiscountAlias[],
  received: Record<string, ReceivedTickets> = {},
  held?: Map<string, () => void>,
) {
  const counts: string[] = [];
  const bodies: unknown[] = [];
  server.use(
    http.get("/discount-aliases", ({ request, response }) => {
      const moisture = new URL(request.url).searchParams.get("moisture");
      const shown = rows.filter((row) => moisture === null || String(row.moisture) === moisture);
      return response(200).json({ data: shown, meta: { page: 1, per_page: 20, total: shown.length } });
    }),
    http.get("/discount-aliases/{id}/received-tickets", async ({ request, params, response }) => {
      const key = `${params.id} ${new URL(request.url).searchParams.get("moisture")}`;
      counts.push(key);
      if (held) await new Promise<void>((resolve) => held.set(key, resolve));
      return response(200).json({ data: received[key] ?? NONE });
    }),
    http.patch("/discount-aliases/{id}", async ({ request, params, response }) => {
      const body = await request.json();
      bodies.push(body);
      const row = rows.find((each) => each.id === params.id) ?? rows[0];
      const key = `${row.id} ${body.moisture}`;
      if (body.received_tickets != null) {
        const now = received[key] ?? NONE;
        if (body.received_tickets !== now.tickets || body.received_with_two_moistures !== now.with_two_moistures) {
          return response(409).json(errorBody("received_tickets_changed", CHANGED));
        }
        received[key] = NONE;
      }
      row.moisture = body.moisture ?? row.moisture;
      row.impurity = body.impurity ?? row.impurity;
      return response(200).json({ data: row });
    }),
  );
  return { counts, bodies };
}

describe("DiscountAliasesPage, the tickets already received", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/balanca/codigos/descontos");
    serveScales([aScale()]);
  });

  it("asks about them after a late mark, and sends the mark with the two numbers shown", async () => {
    const { counts, bodies } = serveCodes([aDiscountAlias({ moisture: false })], { [MARKED]: LATE_MARK });
    const success = vi.spyOn(notify, "success");
    renderPage(<DiscountAliasesPage />);

    const toggle = await screen.findByRole("switch", { name: SWITCH });
    expect(counts).toEqual([]);
    await userEvent.click(toggle);

    const dialog = await screen.findByRole("alertdialog", { name: TITLE });
    expect(dialog).toHaveAccessibleDescription(
      "Isto muda a secagem e a taxa de 200 tickets já lançados. 3 deles ficam com duas umidades e deixam de ser cobrados. Medição já emitida não muda.",
    );
    await waitFor(() => expect(within(dialog).getByRole("button", NEXT_ONLY)).toHaveFocus());
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    expect(bodies).toEqual([{ moisture: true }]);

    await userEvent.click(within(dialog).getByRole("button", CONFIRM));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(bodies).toEqual([
      { moisture: true },
      { moisture: true, received_tickets: 200, received_with_two_moistures: 3 },
    ]);
    expect(success).toHaveBeenLastCalledWith("A mudança vale também para os tickets já recebidos.");
    expect(screen.queryByRole("button", { name: ROW_BUTTON })).not.toBeInTheDocument();
    await waitFor(() => expect(toggle).toHaveFocus());
  });

  it("keeps the mark for the next tickets alone, and leaves the button for later", async () => {
    const { bodies } = serveCodes([aDiscountAlias({ moisture: false })], { [MARKED]: LATE_MARK });
    renderPage(<DiscountAliasesPage />);

    const toggle = await screen.findByRole("switch", { name: SWITCH });
    await userEvent.click(toggle);
    const dialog = await screen.findByRole("alertdialog", { name: TITLE });
    await userEvent.click(within(dialog).getByRole("button", NEXT_ONLY));

    await waitFor(() => expect(toggle).toHaveFocus());
    expect(toggle).toBeChecked();
    expect(bodies).toEqual([{ moisture: true }]);
    await userEvent.click(screen.getByRole("button", { name: ROW_BUTTON }));
    expect(await screen.findByRole("alertdialog", { name: TITLE })).toBeInTheDocument();
  });

  it.each([1280, 360])("offers it on opening for a code marked late, %i px wide, with one count per marked code", async (width) => {
    setViewportWidth(width);
    const rows = [aDiscountAlias(), aDiscountAlias({ id: "d2", external_id: "2", name: "Impureza", moisture: false })];
    const { counts, bodies } = serveCodes(rows, { [MARKED]: { tickets: 200, with_two_moistures: 0 } });
    renderPage(<DiscountAliasesPage />);

    const button = await screen.findByRole("button", { name: ROW_BUTTON });
    expect(counts).toEqual([MARKED]);
    await userEvent.click(button);
    const dialog = await screen.findByRole("alertdialog", { name: TITLE });
    expect(dialog).toHaveAccessibleDescription(
      "Isto muda a secagem e a taxa de 200 tickets já lançados. Medição já emitida não muda.",
    );
    await userEvent.click(within(dialog).getByRole("button", CONFIRM));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(bodies).toEqual([{ moisture: true, received_tickets: 200, received_with_two_moistures: 0 }]);
    expect(button).not.toBeInTheDocument();
  });

  it("shows the server's answer when the tickets changed, reads the count again and asks again", async () => {
    const received: Record<string, ReceivedTickets> = { [MARKED]: LATE_MARK };
    const { bodies } = serveCodes([aDiscountAlias()], received);
    renderPage(<DiscountAliasesPage />);
    await userEvent.click(await screen.findByRole("button", { name: ROW_BUTTON }));
    const dialog = await screen.findByRole("alertdialog", { name: TITLE });
    received[MARKED] = { tickets: 201, with_two_moistures: 4 };

    await userEvent.click(within(dialog).getByRole("button", CONFIRM));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(CHANGED);
    await waitFor(() =>
      expect(dialog).toHaveAccessibleDescription(
        "Isto muda a secagem e a taxa de 201 tickets já lançados. 4 deles ficam com duas umidades e deixam de ser cobrados. Medição já emitida não muda.",
      ),
    );

    await userEvent.click(within(dialog).getByRole("button", CONFIRM));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(bodies).toEqual([
      { moisture: true, received_tickets: 200, received_with_two_moistures: 3 },
      { moisture: true, received_tickets: 201, received_with_two_moistures: 4 },
    ]);
  });

  it("reads the count again when the answer is lost, and sends nothing twice", async () => {
    const received: Record<string, ReceivedTickets> = { [MARKED]: LATE_MARK };
    serveCodes([aDiscountAlias()], received);
    let sent = 0;
    server.use(
      raw.patch(`${API_URL}/discount-aliases/:id`, () => {
        sent += 1;
        received[MARKED] = NONE;
        return HttpResponse.error();
      }),
    );
    const error = vi.spyOn(notify, "error");
    renderPage(<DiscountAliasesPage />);
    await userEvent.click(await screen.findByRole("button", { name: ROW_BUTTON }));
    const dialog = await screen.findByRole("alertdialog", { name: TITLE });

    await userEvent.click(within(dialog).getByRole("button", CONFIRM));
    await waitFor(() => expect(dialog).toHaveAccessibleDescription("Não há mais ticket já lançado para mudar."));
    expect(error).toHaveBeenCalledWith("Sem conexão com o servidor. Confira a internet e tente de novo.");

    await userEvent.click(within(dialog).getByRole("button", CONFIRM));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(sent).toBe(1);
  });

  it("asks nothing when no ticket already received would change", async () => {
    const { counts, bodies } = serveCodes([aDiscountAlias({ moisture: false })]);
    renderPage(<DiscountAliasesPage />);

    await userEvent.click(await screen.findByRole("switch", { name: SWITCH }));
    await waitFor(() => expect(counts).toEqual([MARKED]));
    await delay(50);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: ROW_BUTTON })).not.toBeInTheDocument();
    expect(bodies).toEqual([{ moisture: true }]);
  });

  it("keeps the mark and says nothing when the count fails", async () => {
    serveCodes([aDiscountAlias({ moisture: false })]);
    let reads = 0;
    server.use(
      http.get("/discount-aliases/{id}/received-tickets", ({ response }) => {
        reads += 1;
        return response(500).json(errorBody("internal", "Erro interno."));
      }),
    );
    const error = vi.spyOn(notify, "error");
    renderPage(<DiscountAliasesPage />);

    const toggle = await screen.findByRole("switch", { name: SWITCH });
    await userEvent.click(toggle);
    await waitFor(() => expect(reads).toBeGreaterThan(0));
    await delay(50);
    expect(toggle).toBeChecked();
    expect(error).not.toHaveBeenCalled();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("asks about them after the mark is taken off too, even when the row leaves the filtered list", async () => {
    const { bodies } = serveCodes([aDiscountAlias()], { [UNMARKED]: { tickets: 1, with_two_moistures: 0 } });
    renderPage(<DiscountAliasesPage />, { searchParams: "?umidade=true" });

    await userEvent.click(await screen.findByRole("switch", { name: SWITCH }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desmarcar «Umidade» também nos tickets já recebidos?" });
    expect(dialog).toHaveAccessibleDescription(
      "Isto muda a secagem e a taxa de 1 ticket já lançado. Medição já emitida não muda.",
    );
    await userEvent.click(within(dialog).getByRole("button", CONFIRM));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(bodies).toEqual([
      { moisture: false },
      { moisture: false, received_tickets: 1, received_with_two_moistures: 0 },
    ]);
    expect(await screen.findByText("Nada encontrado")).toBeInTheDocument();
  });

  it("forgets the count of a mark taken back before the count arrived", async () => {
    const held = new Map<string, () => void>();
    const { counts, bodies } = serveCodes([aDiscountAlias({ moisture: false })], { [MARKED]: LATE_MARK }, held);
    renderPage(<DiscountAliasesPage />);

    const toggle = await screen.findByRole("switch", { name: SWITCH });
    await userEvent.click(toggle);
    await waitFor(() => expect(counts).toEqual([MARKED]));
    await waitFor(() => expect(toggle).not.toHaveAttribute("aria-disabled"));
    await userEvent.click(toggle);
    await waitFor(() => expect(counts).toEqual([MARKED, UNMARKED]));
    held.get(MARKED)?.();
    held.get(UNMARKED)?.();
    await delay(50);
    expect(bodies).toEqual([{ moisture: true }, { moisture: false }]);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("never swaps an open question for the one of another code", async () => {
    const held = new Map<string, () => void>();
    const rows = [
      aDiscountAlias({ moisture: false }),
      aDiscountAlias({ id: "d2", external_id: "2", name: "Umidade extra", moisture: false }),
    ];
    serveCodes(rows, { [MARKED]: LATE_MARK, "d2 true": { tickets: 7, with_two_moistures: 7 } }, held);
    renderPage(<DiscountAliasesPage />);

    await userEvent.click(await screen.findByRole("switch", { name: SWITCH }));
    await userEvent.click(screen.getByRole("switch", { name: "É umidade: Umidade extra (código 2)" }));
    await waitFor(() => expect(held.size).toBe(2));
    held.get(MARKED)?.();
    const dialog = await screen.findByRole("alertdialog", { name: TITLE });
    held.get("d2 true")?.();
    await delay(50);
    expect(dialog).toHaveAccessibleName(TITLE);

    await userEvent.click(within(dialog).getByRole("button", NEXT_ONLY));
    expect(
      await screen.findByRole("button", { name: "Valer para os já recebidos: Umidade extra (código 2)" }),
    ).toBeInTheDocument();
  });

  it("never counts for the impurity mark", async () => {
    const { counts } = serveCodes([aDiscountAlias({ external_id: "2", name: "Impureza", moisture: false })]);
    const success = vi.spyOn(notify, "success");
    renderPage(<DiscountAliasesPage />);

    await userEvent.click(await screen.findByRole("switch", { name: "É impureza: Impureza (código 2)" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Desconto marcado como impureza."));
    await delay(50);
    expect(counts).toEqual([]);
  });

  it("neither counts nor offers it to who can't mark", async () => {
    const { counts } = serveCodes([aDiscountAlias()], { [MARKED]: LATE_MARK });
    renderPage(<DiscountAliasesPage />, { membership: restrictedTo("discount_alias:read") });

    expect(within(await screen.findByRole("table")).getByText("Sim")).toBeInTheDocument();
    await delay(50);
    expect(counts).toEqual([]);
    expect(screen.queryByRole("button", { name: ROW_BUTTON })).not.toBeInTheDocument();
  });
});
