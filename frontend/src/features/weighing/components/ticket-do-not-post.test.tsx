import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { giveUpAndPress, neverFinishLeaving } from "@/test/leaving-layers";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { CoveringExit, CoveringExits } from "../api/do-not-post";
import type { Ticket } from "../api/tickets";
import {
  EXIT_ID,
  TICKET_ID,
  aCoveringExit,
  aDoNotPost,
  aScaleRemoval,
  aTicketParticipant,
  aTicketProduct,
  anOwnExitTicket,
} from "../test/factories";
import { renderPage, serveTicket } from "../test/helpers";
import { MANUAL_TICKET_ID, aManualTicket } from "../test/manual";
import { TicketCorrectionPage } from "./ticket-correction-page";
import { TicketPage } from "./ticket-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 8_000 });

const OTHER_ID = "01960000-0000-7000-8000-000000000e02";
const waiting = () =>
  anOwnExitTicket({
    stock_status: "rejected",
    stock_rejection: "possible_duplicate",
    possible_duplicates: [{ ticket_id: OTHER_ID, scale_code: "1234", do_not_post: true, removed_at_scale: false }],
  });
const marked = (overrides: Parameters<typeof aDoNotPost>[0] = {}) =>
  anOwnExitTicket({ stock_status: "skipped", do_not_post: aDoNotPost(overrides) });

async function findStatus(word: string) {
  const heading = await screen.findByRole("heading", { level: 2, name: `Situação no estoque: ${word}` });
  const block = heading.closest("[data-slot='alert']");
  if (!(block instanceof HTMLElement)) throw new Error("No status block");
  return block;
}

function serveExits(answer: CoveringExit[] | (() => CoveringExits)) {
  const served = { reads: 0 };
  server.use(
    http.get("/tickets/{id}/covering-exits", ({ response }) => {
      served.reads += 1;
      return response(200).json(typeof answer === "function" ? answer() : { data: answer, has_more: false });
    }),
  );
  return served;
}

function captureMark(answer: () => Ticket) {
  const bodies: unknown[] = [];
  server.use(
    http.post("/tickets/{id}/do-not-post", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(200).json({ data: answer() });
    }),
  );
  return bodies;
}

async function openMark(word = "Lançamento desfeito") {
  await userEvent.click(within(await findStatus(word)).getByRole("button", { name: "Não lançar" }));
  return screen.findByRole("dialog", { name: "Não lançar o ticket 48213?" });
}

const otherDifference = (kg: string, message: string) => ({
  error: {
    ...errorBody("covering_exit_difference", message).error,
    details: [{ path: "confirmed_difference_kg", message: kg }],
  },
});

const reasonOf = (dialog: HTMLElement) => within(dialog).getByRole("textbox", { name: "Motivo" });
const saveOf = (dialog: HTMLElement) => within(dialog).getByRole("button", { name: "Não lançar" });
const confirmOf = (dialog: HTMLElement) => within(dialog).getByRole("checkbox", { name: "Entendi e quero continuar" });

beforeEach(() => {
  resetNavigation();
  vi.restoreAllMocks();
});

describe("where «Não lançar» appears (AC-1, AC-2)", () => {
  it.each([
    ["an entry", { direction: "inbound" as const }],
    ["a producer's grain", { participants: [aTicketParticipant()] }],
    ["a product without a link", { product: aTicketProduct({ product_id: null }) }],
    ["an avulsa ticket", { third_party: true }],
  ])("not for %s", async (_name, overrides) => {
    serveTicket(anOwnExitTicket(overrides));
    renderPage(<TicketPage id={TICKET_ID} />);

    await findStatus("Lançamento desfeito");
    expect(screen.queryByRole("button", { name: "Não lançar" })).not.toBeInTheDocument();
  });

  it("not while the stock is answering, nor without ticket:update", async () => {
    serveTicket(anOwnExitTicket({ stock_status: "requested" }));
    const first = renderPage(<TicketPage id={TICKET_ID} />);
    await findStatus("Aguardando o estoque");
    expect(screen.queryByRole("button", { name: "Não lançar" })).not.toBeInTheDocument();
    first.unmount();

    serveTicket(anOwnExitTicket());
    renderPage(<TicketPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read") });
    await findStatus("Lançamento desfeito");
    expect(screen.queryByRole("button", { name: "Não lançar" })).not.toBeInTheDocument();
  });

  it("for a waiting and for a refused ticket too", async () => {
    serveTicket(anOwnExitTicket({ stock_status: "awaiting_links" }));
    const first = renderPage(<TicketPage id={TICKET_ID} />);
    expect(within(await findStatus("Aguardando vínculo")).getByRole("button", { name: "Não lançar" })).toBeInTheDocument();
    first.unmount();

    serveTicket(anOwnExitTicket({ stock_status: "rejected", stock_rejection: "insufficient_stock" }));
    renderPage(<TicketPage id={TICKET_ID} />);
    expect(within(await findStatus("Recusado pelo estoque")).getByRole("button", { name: "Não lançar" })).toBeInTheDocument();
  });
});

describe("the dialog «Não lançar»", () => {
  it("lists the exits, chooses none, and marks (AC-3, AC-4, AC-6, AC-7)", async () => {
    const success = vi.spyOn(notify, "success");
    let ticket: Ticket = anOwnExitTicket();
    serveTicket(() => ticket);
    serveExits([
      aCoveringExit(),
      aCoveringExit({
        covered_by: "manual_ticket",
        covered_by_id: "m1",
        code: "M-12",
        partner_id: null,
        partner_name: null,
        quantity_kg: "60000",
        covers: [{ ticket_id: "t9", scale_code: "1201", weight_kg: "42540", removed_at_scale: false }],
      }),
    ]);
    const bodies = captureMark(() => {
      ticket = marked({
        exit: {
          occurred_at: "2026-10-14T13:00:00Z",
          code: null,
          partner_id: "p9",
          partner_name: "Cooperativa Sul",
          quantity_kg: "17460",
        },
      });
      return marked();
    });
    renderPage(<TicketPage id={TICKET_ID} />);

    const dialog = await openMark();
    expect(dialog).toHaveTextContent("Ticket: 17.460 kg de Milho, 14/10/2026 09:12");
    const first = await within(dialog).findByRole("radio", {
      name: /^14\/10\/2026 · Cooperativa Sul\s*Saída digitada · 17\.460\skg$/,
    });
    await waitFor(() => expect(first).toHaveFocus());
    expect(first).not.toBeChecked();
    expect(
      within(dialog).getByRole("radio", { name: /^14\/10\/2026 · Sem comprador\s*Ticket manual M-12 · 60\.000\skg$/ }),
    ).toHaveAccessibleDescription(/^Sobram 17\.460\skg \(ticket 1201\)$/);
    expect(within(dialog).getAllByRole("link", { name: /^Ver/ })[0]).toHaveAttribute(
      "href",
      `/estoque/movimentos/${EXIT_ID}`,
    );
    expect(within(dialog).queryByRole("checkbox")).not.toBeInTheDocument();

    await userEvent.click(saveOf(dialog));
    expect(await within(dialog).findByText("Escolha a saída já lançada desta carga.")).toBeInTheDocument();
    expect(within(dialog).getByText("Escreva o motivo (pelo menos 3 letras).")).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await userEvent.click(first);
    await userEvent.type(reasonOf(dialog), "  Venda digitada antes  ");
    await userEvent.click(saveOf(dialog));

    await waitFor(() =>
      expect(bodies).toEqual([
        {
          covered_by: "movement",
          covered_by_id: EXIT_ID,
          reason: "Venda digitada antes",
          moved_from_ticket_id: null,
        },
      ]),
    );
    expect(success).toHaveBeenCalledWith("Ticket marcado: não lançar.");
    await waitFor(async () =>
      expect(await findStatus("Não lançado")).toHaveTextContent(
        "14/10/2026 · Cooperativa Sul · Saída digitada · 17.460 kg",
      ),
    );
  });

  it("asks to confirm a difference, again for another exit, and sends the one seen (AC-5)", async () => {
    serveTicket(anOwnExitTicket());
    serveExits([
      aCoveringExit({ difference_kg: "500", free_kg: "16960", quantity_kg: "16960" }),
      aCoveringExit({ covered_by_id: "x2", partner_name: "Moinho", difference_kg: "-40" }),
      aCoveringExit({
        covered_by_id: "x3",
        partner_name: "Silo",
        difference_kg: "-40.5",
        covers: [{ ticket_id: "t9", scale_code: "1201", weight_kg: "10", removed_at_scale: false }],
      }),
    ]);
    const bodies = captureMark(() => marked());
    renderPage(<TicketPage id={TICKET_ID} />);

    const dialog = await openMark();
    await userEvent.type(reasonOf(dialog), "Mesma carga");
    await userEvent.click(await within(dialog).findByRole("radio", { name: /Cooperativa Sul/ }));
    expect(dialog).toHaveTextContent(
      "O ticket tem 500 kg a mais que a saída digitada. O estoque fica com o que foi digitado.",
    );
    await userEvent.click(saveOf(dialog));
    expect(await within(dialog).findByText("Marque para continuar.")).toBeInTheDocument();
    expect(confirmOf(dialog)).toHaveFocus();
    await userEvent.click(confirmOf(dialog));
    expect(confirmOf(dialog)).toBeChecked();

    await userEvent.click(within(dialog).getByRole("radio", { name: /Moinho/ }));
    expect(confirmOf(dialog)).not.toBeChecked();
    expect(dialog).toHaveTextContent("O ticket tem 40 kg a menos que a saída digitada.");
    await userEvent.click(within(dialog).getByRole("radio", { name: /Silo/ }));
    expect(dialog).toHaveTextContent("O ticket tem 40,5 kg a menos que o que sobra da saída.");
    expect(bodies).toEqual([]);

    await userEvent.click(confirmOf(dialog));
    await userEvent.click(saveOf(dialog));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ covered_by_id: "x3", confirmed_difference_kg: "-40.5" });
  });

  it("shows the new difference, unticked and with the reason kept, when it changed meanwhile", async () => {
    serveTicket(anOwnExitTicket());
    let difference = "500";
    serveExits(() => ({ data: [aCoveringExit({ difference_kg: difference })], has_more: false }));
    const bodies: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/do-not-post", async ({ request, response }) => {
        bodies.push(await request.json());
        if (bodies.length > 1) return response(200).json({ data: marked() });
        difference = "800";
        return response(422).json(otherDifference("800", "O ticket tem 800 kg a mais que a saída digitada."));
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    const dialog = await openMark();
    await userEvent.click(await within(dialog).findByRole("radio"));
    await userEvent.type(reasonOf(dialog), "Mesma carga");
    await userEvent.click(confirmOf(dialog));
    await userEvent.click(saveOf(dialog));

    await waitFor(() => expect(dialog).toHaveTextContent("O ticket tem 800 kg a mais que a saída digitada."));
    expect(dialog).not.toHaveTextContent("500 kg a mais");
    expect(confirmOf(dialog)).not.toBeChecked();
    expect(within(dialog).getByRole("radio")).toBeChecked();
    expect(reasonOf(dialog)).toHaveValue("Mesma carga");

    await userEvent.click(saveOf(dialog));
    expect(bodies).toHaveLength(1);
    await userEvent.click(confirmOf(dialog));
    await userEvent.click(saveOf(dialog));
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies).toEqual([
      expect.objectContaining({ confirmed_difference_kg: "500" }),
      expect.objectContaining({ confirmed_difference_kg: "800" }),
    ]);
  });

  it("asks who can't see the quantities to confirm the difference that the refusal brings", async () => {
    serveTicket(anOwnExitTicket());
    serveExits([
      aCoveringExit({ partner_id: null, partner_name: null, quantity_kg: null, free_kg: null, difference_kg: null }),
    ]);
    const bodies: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/do-not-post", async ({ request, response }) => {
        bodies.push(await request.json());
        return bodies.length === 1
          ? response(422).json(otherDifference("500.25", "O ticket tem 500,25 kg a mais que a saída digitada."))
          : response(200).json({ data: marked() });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read", "ticket:update") });

    const dialog = await openMark();
    await userEvent.click(await within(dialog).findByRole("radio", { name: /^14\/10\/2026\s*Saída digitada$/ }));
    expect(within(dialog).queryByRole("link", { name: /^Ver/ })).not.toBeInTheDocument();
    expect(within(dialog).queryByRole("checkbox")).not.toBeInTheDocument();
    await userEvent.type(reasonOf(dialog), "Mesma carga");
    await userEvent.click(saveOf(dialog));

    expect(await within(dialog).findByRole("checkbox")).not.toBeChecked();
    expect(dialog).toHaveTextContent(
      "O ticket tem 500,25 kg a mais que a saída digitada. O estoque fica com o que foi digitado.",
    );
    expect(reasonOf(dialog)).toHaveValue("Mesma carga");
    expect(bodies[0]).not.toHaveProperty("confirmed_difference_kg");

    await waitFor(() => expect(saveOf(dialog)).toBeEnabled());
    await userEvent.click(saveOf(dialog));
    expect(bodies).toHaveLength(1);
    await userEvent.click(confirmOf(dialog));
    await userEvent.click(saveOf(dialog));
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).toMatchObject({ confirmed_difference_kg: "500.25" });
  });

  it("shows the API's message when the weights became the same", async () => {
    const same = "O ticket e a saída digitada têm agora o mesmo peso. Confira e marque de novo.";
    serveTicket(anOwnExitTicket());
    let difference = "500";
    serveExits(() => ({ data: [aCoveringExit({ difference_kg: difference })], has_more: false }));
    const bodies: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/do-not-post", async ({ request, response }) => {
        bodies.push(await request.json());
        if (bodies.length > 1) return response(200).json({ data: marked() });
        difference = "0";
        return response(422).json(otherDifference("0", same));
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    const dialog = await openMark();
    await userEvent.click(await within(dialog).findByRole("radio"));
    await userEvent.type(reasonOf(dialog), "Mesma carga");
    await userEvent.click(confirmOf(dialog));
    await userEvent.click(saveOf(dialog));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(same);
    await waitFor(() => expect(within(dialog).queryByRole("checkbox")).not.toBeInTheDocument());
    await waitFor(() => expect(saveOf(dialog)).toBeEnabled());
    await userEvent.click(saveOf(dialog));
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).not.toHaveProperty("confirmed_difference_kg");
  });

  it("moves the exit of a ticket deleted at the scale (AC-19)", async () => {
    serveTicket(waiting());
    serveExits([
      aCoveringExit({
        moved_from_ticket_id: OTHER_ID,
        covers: [{ ticket_id: OTHER_ID, scale_code: "1234", weight_kg: "17460", removed_at_scale: true }],
      }),
    ]);
    const bodies = captureMark(() => marked());
    renderPage(<TicketPage id={TICKET_ID} />);

    const dialog = await openMark("Conferir duplicado");
    const option = await within(dialog).findByRole("radio");
    expect(option).toHaveAccessibleDescription(
      "Cobre o ticket 1234, excluído na balança. Se escolher, a saída passa para este ticket.",
    );
    await userEvent.click(option);
    await userEvent.type(reasonOf(dialog), "Digitado de novo");
    await userEvent.click(saveOf(dialog));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ moved_from_ticket_id: OTHER_ID });
  });

  it("only closes when there is no exit", async () => {
    serveTicket(anOwnExitTicket());
    serveExits([]);
    renderPage(<TicketPage id={TICKET_ID} />);

    const dialog = await openMark();
    expect(
      await within(dialog).findByText("Não há saída lançada à mão para esta carga. Lance o ticket no estoque."),
    ).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Não lançar" })).not.toBeInTheDocument();
    expect(within(dialog).queryByRole("textbox")).not.toBeInTheDocument();
  });

  it("doesn't say there is no exit when only the nearest ones were read", async () => {
    serveTicket(anOwnExitTicket());
    serveExits(() => ({ data: [], has_more: true }));
    renderPage(<TicketPage id={TICKET_ID} />);

    const dialog = await openMark();
    expect(
      await within(dialog).findByText(
        "As saídas lançadas à mão mais próximas desta carga já cobrem outros tickets. Lance o ticket no estoque ou confira a saída nos movimentos.",
      ),
    ).toBeInTheDocument();
    expect(dialog).not.toHaveTextContent("Não há saída");
    expect(within(dialog).getByRole("link", { name: /^Ver os movimentos/ })).toHaveAttribute(
      "href",
      "/estoque/movimentos",
    );
  });

  it("only closes on a 403", async () => {
    serveTicket(anOwnExitTicket());
    server.use(
      http.get("/tickets/{id}/covering-exits", ({ response }) =>
        response(403).json(errorBody("forbidden", "Proibido.")),
      ),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    const dialog = await openMark();
    expect(await within(dialog).findByText("Você não tem permissão para marcar este ticket.")).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Não lançar" })).not.toBeInTheDocument();
  });

  it("keeps the choice and the reason on a 409, and saves again after Atualizar", async () => {
    serveTicket(anOwnExitTicket());
    const exits = serveExits([aCoveringExit()]);
    let calls = 0;
    server.use(
      http.post("/tickets/{id}/do-not-post", ({ response }) => {
        calls += 1;
        return calls === 1
          ? response(409).json(errorBody("conflict", "O registro foi alterado ao mesmo tempo."))
          : response(200).json({ data: marked() });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    const dialog = await openMark();
    await userEvent.click(await within(dialog).findByRole("radio"));
    await userEvent.type(reasonOf(dialog), "Mesma carga");
    await userEvent.click(saveOf(dialog));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Este ticket mudou enquanto você olhava. Atualize e confira de novo.",
    );
    expect(saveOf(dialog)).toBeDisabled();
    const before = exits.reads;
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));

    await waitFor(() => expect(exits.reads).toBeGreaterThan(before));
    await waitFor(() => expect(saveOf(dialog)).toBeEnabled());
    expect(reasonOf(dialog)).toHaveValue("Mesma carga");
    expect(within(dialog).getByRole("radio")).toBeChecked();
    await userEvent.click(saveOf(dialog));
    await waitFor(() => expect(calls).toBe(2));
  });

  it("shows the API's message and reads the exits again when the exit was used up", async () => {
    const used = "Esta saída já cobre outros tickets e não tem mais quantidade. Escolha outra saída.";
    serveTicket(anOwnExitTicket());
    let options = [aCoveringExit(), aCoveringExit({ covered_by_id: "x2", partner_name: "Moinho" })];
    serveExits(() => ({ data: options, has_more: false }));
    server.use(
      http.post("/tickets/{id}/do-not-post", ({ response }) => {
        options = options.slice(1);
        return response(422).json(errorBody("covering_exit_used", used));
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    const dialog = await openMark();
    await userEvent.click(await within(dialog).findByRole("radio", { name: /Cooperativa Sul/ }));
    await userEvent.type(reasonOf(dialog), "Mesma carga");
    await userEvent.click(saveOf(dialog));

    expect(await within(dialog).findByText(used)).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getAllByRole("radio")).toHaveLength(1));
    expect(within(dialog).getByRole("radio", { name: /Moinho/ })).not.toBeChecked();
  });

  it("never saves with Escape, nor with a key pressed while it leaves", async () => {
    neverFinishLeaving();
    serveTicket(anOwnExitTicket());
    serveExits([aCoveringExit()]);
    const bodies = captureMark(() => marked());
    renderPage(<TicketPage id={TICKET_ID} />);

    const dialog = await openMark();
    await userEvent.click(await within(dialog).findByRole("radio"));
    await userEvent.type(reasonOf(dialog), "Mesma carga");
    const save = saveOf(dialog);
    save.focus();
    await giveUpAndPress(save, "{Enter}");
    expect(bodies).toEqual([]);
  });
});

describe("a ticket in the stock (AC-2)", () => {
  const posted = () => anOwnExitTicket({ stock_status: "posted" });

  function serveUndo(answer: () => Ticket) {
    let ticket: Ticket = posted();
    let reads = 0;
    server.use(
      http.get("/tickets/{id}", ({ response }) => {
        if (ticket.stock_status === "reversal_requested") {
          reads += 1;
          if (reads > 1) ticket = answer();
        }
        return response(200).json({ data: ticket });
      }),
      http.post("/tickets/{id}/revert", ({ response }) => {
        ticket = { ...ticket, stock_status: "reversal_requested" };
        return response(200).json({ data: ticket });
      }),
    );
  }

  async function undo() {
    await userEvent.click(within(await findStatus("No estoque")).getByRole("button", { name: "Não lançar" }));
    const dialog = await screen.findByRole("dialog", { name: "Desfazer o lançamento para não lançar?" });
    expect(await within(dialog).findByText("14/10/2026 · Cooperativa Sul")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Desfazer lançamento" }));
  }

  it("shows the exits, undoes the launch, waits, and then opens the marking", async () => {
    serveUndo(() => anOwnExitTicket());
    serveExits([aCoveringExit()]);
    renderPage(<TicketPage id={TICKET_ID} />);

    await undo();
    expect(await screen.findByRole("dialog", { name: "Não lançar o ticket 48213?" })).toBeInTheDocument();
  });

  it("doesn't open the marking when the stock refuses to undo", async () => {
    serveUndo(() => ({ ...posted(), stock_rejection: "insufficient_stock" }));
    serveExits([aCoveringExit()]);
    renderPage(<TicketPage id={TICKET_ID} />);

    await undo();
    expect(await screen.findByText("Não foi possível desfazer o lançamento.")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it.each([
    [false, "Não há saída lançada à mão para esta carga. O ticket continua no estoque."],
    [true, "As saídas lançadas à mão mais próximas desta carga já cobrem outros tickets."],
  ])("doesn't offer the undo without an exit (more exits: %s)", async (hasMore, text) => {
    serveTicket(posted());
    serveExits(() => ({ data: [], has_more: hasMore }));
    renderPage(<TicketPage id={TICKET_ID} />);

    await userEvent.click(within(await findStatus("No estoque")).getByRole("button", { name: "Não lançar" }));
    const dialog = await screen.findByRole("dialog");
    await waitFor(() => expect(dialog).toHaveTextContent(text));
    expect(within(dialog).queryByRole("button", { name: "Desfazer lançamento" })).not.toBeInTheDocument();
  });
});

describe("«Conferir duplicado» (AC-17, AC-18, AC-20, AC-21)", () => {
  it("names each marked ticket, is never shown as refused, and offers no plain relaunch", async () => {
    serveTicket({
      ...waiting(),
      possible_duplicates: [
        { ticket_id: OTHER_ID, scale_code: "1234", do_not_post: true, removed_at_scale: false },
        { ticket_id: "t8", scale_code: "1235", do_not_post: true, removed_at_scale: true },
      ],
    });
    renderPage(<TicketPage id={TICKET_ID} />);

    const block = await findStatus("Conferir duplicado");
    expect(block).toHaveTextContent("Possível duplicado do ticket 1234, marcado «Não lançar». Confira antes de lançar.");
    expect(block).toHaveTextContent(
      "Possível duplicado do ticket 1235, marcado «Não lançar» e excluído na balança. Confira antes de lançar.",
    );
    expect(within(block).getByRole("link", { name: "Ver ticket 1234" })).toHaveAttribute(
      "href",
      `/balanca/tickets/${OTHER_ID}`,
    );
    expect(within(block).getAllByRole("button").map((button) => button.textContent)).toEqual([
      "Não lançar",
      "Lançar mesmo assim",
    ]);
    expect(block).not.toHaveTextContent("Recusado");
  });

  it("posts it anyway only after the warning, with the focus on Cancelar", async () => {
    let ticket: Ticket = waiting();
    serveTicket(() => ticket);
    const bodies: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/repost", async ({ request, response }) => {
        bodies.push(await request.json());
        ticket = anOwnExitTicket({ stock_status: "requested" });
        return response(200).json({ data: ticket });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read", "ticket:update") });

    const block = await findStatus("Conferir duplicado");
    await userEvent.click(within(block).getByRole("button", { name: "Lançar mesmo assim" }));
    const dialog = await screen.findByRole("dialog", { name: "Lançar o ticket 48213 mesmo assim?" });
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Cancelar" })).toHaveFocus());
    expect(dialog).toHaveTextContent(
      "O grão desta carga já saiu pela venda digitada. Se for a mesma carga, ele sai duas vezes. Lance só se for outra carga.",
    );
    expect(bodies).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar mesmo assim" }));

    await waitFor(() => expect(bodies).toEqual([{ post_anyway: true }]));
    await findStatus("Aguardando o estoque");
  });

  it("names a ticket of the same truck that is in the stock and warns before posting it anyway", async () => {
    serveTicket({
      ...waiting(),
      possible_duplicates: [{ ticket_id: OTHER_ID, scale_code: "M-1", do_not_post: false, removed_at_scale: false }],
    });
    renderPage(<TicketPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read", "ticket:update") });

    const block = await findStatus("Conferir duplicado");
    expect(block).toHaveTextContent(
      "Possível duplicado do ticket M-1, do mesmo caminhão e dia, já no estoque. Confira antes de lançar.",
    );
    await userEvent.click(within(block).getByRole("button", { name: "Lançar mesmo assim" }));
    expect(await screen.findByRole("dialog", { name: "Lançar o ticket 48213 mesmo assim?" })).toHaveTextContent(
      "O outro ticket deste caminhão já está no estoque. Se for a mesma carga, ela conta duas vezes. Lance só se for outra carga.",
    );
  });

  it("turns a relaunch the API stops as a possible duplicate into the same question", async () => {
    const message = "Possível duplicado do ticket 1234, marcado «Não lançar». Confira antes de lançar.";
    serveTicket(anOwnExitTicket());
    const bodies: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/repost", async ({ request, response }) => {
        bodies.push(await request.json());
        return bodies.length === 1
          ? response(422).json(errorBody("possible_duplicate", message))
          : response(200).json({ data: anOwnExitTicket({ stock_status: "requested" }) });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read", "ticket:update") });

    const block = await findStatus("Lançamento desfeito");
    await userEvent.click(within(block).getByRole("button", { name: "Relançar no estoque" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Relançar no estoque" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Cancelar" })).toHaveFocus());
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar mesmo assim" }));
    await waitFor(() => expect(bodies).toEqual([{}, { post_anyway: true }]));
  });

  it("warns on both tickets when the other was already posted", async () => {
    serveTicket({ ...waiting(), stock_status: "posted", stock_rejection: null });
    const first = renderPage(<TicketPage id={TICKET_ID} />);
    expect(await findStatus("No estoque")).toHaveTextContent(
      "Possível duplicado do ticket 1234, marcado «Não lançar». Se for a mesma carga, desfaça o lançamento.",
    );
    first.unmount();

    serveTicket({
      ...marked(),
      possible_duplicates: [{ ticket_id: OTHER_ID, scale_code: "1240", do_not_post: false, removed_at_scale: false }],
    });
    renderPage(<TicketPage id={TICKET_ID} />);
    expect(await findStatus("Não lançado")).toHaveTextContent(
      "O ticket 1240, da mesma carga, está indo ou já foi ao estoque. Se for a mesma carga, desfaça o lançamento dele.",
    );
  });
});

describe("the marked ticket (AC-8, AC-11, AC-12)", () => {
  it("shows the exit, who, when, why, and the difference, without the stock actions", async () => {
    serveTicket(
      marked({
        difference_kg: "500",
        exit: {
          occurred_at: "2026-10-14T13:00:00Z",
          code: null,
          partner_id: "p9",
          partner_name: "Cooperativa Sul",
          quantity_kg: "16960",
        },
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    const block = await findStatus("Não lançado");
    expect(block).toHaveTextContent("Carga já lançada à mão.");
    expect(block).toHaveTextContent("14/10/2026 · Cooperativa Sul · Saída digitada · 16.960 kg");
    expect(block).toHaveTextContent("Ana Souza, 27/12/2026 10:40");
    expect(block).toHaveTextContent("Venda digitada antes da balança voltar");
    expect(block).toHaveTextContent("500 kg a mais que o digitado");
    expect(within(block).getByRole("link", { name: "Ver a saída digitada" })).toHaveAttribute(
      "href",
      `/estoque/movimentos/${EXIT_ID}`,
    );
    expect(within(block).getAllByRole("button").map((button) => button.textContent)).toEqual(["Desfazer o não lançar"]);
  });

  it("shows what is left in the exit, and never says there is none when it isn't sent", async () => {
    serveTicket(marked({ exit_free_kg: "30000", user_name: null }));
    renderPage(<TicketPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read") });

    const block = await findStatus("Não lançado");
    expect(block).toHaveTextContent(/Ainda sobra na saída\s*30\.000 kg/);
    expect(block).toHaveTextContent("Ex-membro, 27/12/2026 10:40");
    expect(block).not.toHaveTextContent("Diferença");
    expect(block).not.toHaveTextContent(/sem saída|não há saída/i);
    expect(within(block).queryByRole("link")).not.toBeInTheDocument();
    expect(within(block).queryByRole("button")).not.toBeInTheDocument();
  });

  it("undoes the mark with a reason, after the warning", async () => {
    const success = vi.spyOn(notify, "success");
    let ticket: Ticket = marked();
    serveTicket(() => ticket);
    const bodies: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/do-not-post/undo", async ({ request, response }) => {
        bodies.push(await request.json());
        ticket = anOwnExitTicket({ stock_status: "requested" });
        return response(200).json({ data: ticket });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    const block = await findStatus("Não lançado");
    await userEvent.click(within(block).getByRole("button", { name: "Desfazer o não lançar" }));
    const dialog = await screen.findByRole("dialog", { name: "Desfazer o não lançar do ticket 48213?" });
    expect(dialog).toHaveTextContent(
      "O ticket vai tirar o grão do estoque. Se a saída digitada continuar, o grão sai duas vezes.",
    );
    const confirm = within(dialog).getByRole("button", { name: "Desfazer o não lançar" });
    await userEvent.click(confirm);
    expect(await within(dialog).findByText("Escreva o motivo (pelo menos 3 letras).")).toBeInTheDocument();
    await userEvent.type(reasonOf(dialog), "Era outra carga");
    await userEvent.click(confirm);

    await waitFor(() => expect(bodies).toEqual([{ reason: "Era outra carga" }]));
    expect(success).toHaveBeenCalledWith("Ticket enviado ao estoque.");
    await findStatus("Aguardando o estoque");
  });

  it("keeps the reason of the undo on a 409", async () => {
    serveTicket(marked());
    server.use(
      http.post("/tickets/{id}/do-not-post/undo", ({ response }) =>
        response(409).json(errorBody("conflict", "O registro foi alterado ao mesmo tempo.")),
      ),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    const block = await findStatus("Não lançado");
    await userEvent.click(within(block).getByRole("button", { name: "Desfazer o não lançar" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(reasonOf(dialog), "Era outra carga");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desfazer o não lançar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("Este ticket mudou enquanto você olhava.");
    expect(reasonOf(dialog)).toHaveValue("Era outra carga");
  });
});

describe("the undo of a ticket deleted at the scale", () => {
  const DELETED = "O ticket foi excluído na balança e não vai ao estoque.";
  const TWICE = "Se a saída digitada continuar, o grão sai duas vezes.";
  const removed = (status: "excluded" | "returned") =>
    anOwnExitTicket({
      stock_status: "skipped",
      do_not_post: aDoNotPost(),
      scale_removal: aScaleRemoval({ status, outcome: status === "excluded" ? "not_in_stock" : status }),
    });

  async function openUndo() {
    const block = await findStatus("Não lançado");
    await userEvent.click(within(block).getByRole("button", { name: "Desfazer o não lançar" }));
    return screen.findByRole("dialog", { name: "Desfazer o não lançar do ticket 48213?" });
  }

  it("warns that the grain leaves twice, and asks again, once the ticket came back", async () => {
    let ticket: Ticket = removed("excluded");
    serveTicket(() => ticket);
    const bodies: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/do-not-post/undo", async ({ request, response }) => {
        bodies.push(await request.json());
        if (bodies.length === 1) {
          ticket = removed("returned");
          return response(409).json(errorBody("conflict", "O registro foi alterado ao mesmo tempo."));
        }
        ticket = anOwnExitTicket({ stock_status: "requested" });
        return response(200).json({ data: ticket });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    const dialog = await openUndo();
    expect(dialog).toHaveTextContent(DELETED);
    expect(within(dialog).queryByRole("link")).not.toBeInTheDocument();
    expect(within(dialog).queryByRole("checkbox")).not.toBeInTheDocument();
    await userEvent.type(reasonOf(dialog), "Era outra carga");
    const confirm = within(dialog).getByRole("button", { name: "Desfazer o não lançar" });
    await userEvent.click(confirm);
    await userEvent.click(await within(dialog).findByRole("button", { name: "Atualizar" }));

    await waitFor(() => expect(dialog).toHaveTextContent(TWICE));
    expect(dialog).not.toHaveTextContent(DELETED);
    expect(within(dialog).getByRole("link", { name: /^Ver a saída digitada/ })).toHaveAttribute(
      "href",
      `/estoque/movimentos/${EXIT_ID}`,
    );
    expect(reasonOf(dialog)).toHaveValue("Era outra carga");
    await waitFor(() => expect(confirm).toBeEnabled());
    await userEvent.click(confirm);
    expect(await within(dialog).findByText("Marque para continuar.")).toBeInTheDocument();
    expect(confirmOf(dialog)).toHaveFocus();
    expect(bodies).toHaveLength(1);

    await userEvent.click(confirmOf(dialog));
    await userEvent.click(confirm);
    await waitFor(() => expect(bodies).toHaveLength(2));
  });

  function serveUndo() {
    const served = { undone: 0, reads: 0 };
    let read: () => Promise<Ticket | null> = () => Promise.resolve(removed("excluded"));
    server.use(
      http.get("/tickets/{id}", async ({ response }) => {
        served.reads += 1;
        const ticket = await read();
        return ticket
          ? response(200).json({ data: ticket })
          : response(500).json(errorBody("internal", "Erro interno. Tente novamente."));
      }),
      http.post("/tickets/{id}/do-not-post/undo", ({ response }) => {
        served.undone += 1;
        return response(200).json({ data: anOwnExitTicket({ stock_status: "awaiting_links" }) });
      }),
    );
    return { served, readWith: (next: typeof read) => (read = next) };
  }

  async function openAndType() {
    const dialog = await openUndo();
    await userEvent.type(reasonOf(dialog), "Era outra carga");
    return { dialog, confirm: within(dialog).getByRole("button", { name: "Desfazer o não lançar" }) };
  }

  it("sends nothing when the ticket can't be read again", async () => {
    const { served, readWith } = serveUndo();
    renderPage(<TicketPage id={TICKET_ID} />);
    const { dialog, confirm } = await openAndType();

    readWith(() => Promise.resolve(null));
    await userEvent.click(confirm);
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("Erro interno. Tente novamente.");
    expect(served.undone).toBe(0);
    expect(reasonOf(dialog)).toHaveValue("Era outra carga");

    readWith(() => Promise.resolve(removed("excluded")));
    await waitFor(() => expect(confirm).toBeEnabled());
    await userEvent.click(confirm);
    await waitFor(() => expect(served.undone).toBe(1));
  });

  it("sends nothing when the ticket came back unseen, until the new warning is confirmed", async () => {
    const { served, readWith } = serveUndo();
    renderPage(<TicketPage id={TICKET_ID} />);
    const { dialog, confirm } = await openAndType();
    expect(dialog).toHaveTextContent(DELETED);

    readWith(() => Promise.resolve(removed("returned")));
    await userEvent.click(confirm);
    await waitFor(() => expect(dialog).toHaveTextContent(TWICE));
    expect(await within(dialog).findByRole("checkbox")).not.toBeChecked();
    await waitFor(() => expect(confirm).toBeEnabled());
    expect(served.undone).toBe(0);

    await userEvent.click(confirmOf(dialog));
    await userEvent.click(confirm);
    await waitFor(() => expect(served.undone).toBe(1));
  });

  it("reads once and sends once when the warning is the same, even with two presses", async () => {
    const { served } = serveUndo();
    renderPage(<TicketPage id={TICKET_ID} />);
    const { confirm } = await openAndType();
    const before = served.reads;

    await userEvent.dblClick(confirm);
    await waitFor(() => expect(served.undone).toBe(1));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(served.reads).toBeGreaterThan(before);
    expect(served.undone).toBe(1);
  });

  it("sends nothing when the dialog is closed during the read, even while it leaves", async () => {
    neverFinishLeaving();
    const { served, readWith } = serveUndo();
    renderPage(<TicketPage id={TICKET_ID} />);
    const { dialog, confirm } = await openAndType();

    let answer = () => {};
    readWith(
      () =>
        new Promise((resolve) => {
          answer = () => resolve(removed("excluded"));
        }),
    );
    const before = served.reads;
    await userEvent.click(confirm);
    await waitFor(() => expect(served.reads).toBe(before + 1));
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    answer();
    await waitFor(() => expect(within(dialog).queryByText("Desfazendo…")).not.toBeInTheDocument());
    expect(served.undone).toBe(0);
  });
});

describe("a refused value", () => {
  const MESSAGE = "O motivo tem caracteres inválidos.";

  it.each([
    ["under Motivo when the field is the reason", "reason"],
    ["in the alert for any other field", "covered_by_id"],
  ])("shows %s, in the marking and in the undo", async (_name, field) => {
    const refused = errorBody("invalid", MESSAGE, field);
    server.use(
      http.post("/tickets/{id}/do-not-post", ({ response }) => response(422).json(refused)),
      http.post("/tickets/{id}/do-not-post/undo", ({ response }) => response(422).json(refused)),
    );
    const check = async (dialog: HTMLElement) => {
      expect(await within(dialog).findByText(MESSAGE)).toBeInTheDocument();
      if (field === "reason") expect(reasonOf(dialog)).toHaveAccessibleDescription(MESSAGE);
      else expect(reasonOf(dialog)).not.toHaveAttribute("aria-invalid");
    };

    serveTicket(anOwnExitTicket());
    serveExits([aCoveringExit()]);
    const first = renderPage(<TicketPage id={TICKET_ID} />);
    const marking = await openMark();
    await userEvent.click(await within(marking).findByRole("radio"));
    await userEvent.type(reasonOf(marking), "Mesma carga");
    await userEvent.click(saveOf(marking));
    await check(marking);
    first.unmount();

    serveTicket(marked());
    renderPage(<TicketPage id={TICKET_ID} />);
    const block = await findStatus("Não lançado");
    await userEvent.click(within(block).getByRole("button", { name: "Desfazer o não lançar" }));
    const undoing = await screen.findByRole("dialog");
    await userEvent.type(reasonOf(undoing), "Era outra carga");
    await userEvent.click(within(undoing).getByRole("button", { name: "Desfazer o não lançar" }));
    await check(undoing);
  });
});

describe("a manual ticket that covers another (AC-10)", () => {
  const message = "Esta saída cobre o ticket 1234. Desfaça o «Não lançar» do ticket antes.";
  const covers = {
    error: {
      ...errorBody("exit_covers_ticket", message).error,
      details: [
        { path: "ticket_id", message: OTHER_ID },
        { path: "scale_code", message: "1234" },
      ],
    },
  };

  it("links to the ticket when its launch can't be undone", async () => {
    serveTicket(aManualTicket({ stock_status: "posted" }));
    server.use(http.post("/tickets/{id}/revert", ({ response }) => response(422).json(covers)));
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

    const block = await findStatus("No estoque");
    await userEvent.click(within(block).getByRole("button", { name: "Desfazer lançamento" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desfazer lançamento" }));
    expect(await within(dialog).findByRole("link", { name: "Ver o ticket 1234" })).toHaveAttribute(
      "href",
      `/balanca/tickets/${OTHER_ID}`,
    );
    expect(dialog).toHaveTextContent(message);
  });

  it("links to the ticket when it can't be corrected, and keeps what was typed", async () => {
    serveTicket(aManualTicket({ stock_status: "reverted" }));
    server.use(http.patch("/tickets/{id}", ({ response }) => response(422).json(covers)));
    renderPage(<TicketCorrectionPage id={MANUAL_TICKET_ID} />);

    const reason = await screen.findByRole("textbox", { name: "Motivo da correção" });
    const document = screen.getByRole("textbox", { name: /Nº do documento de origem/ });
    await userEvent.clear(document);
    await userEvent.type(document, "9001");
    await userEvent.type(reason, "Documento errado");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));

    expect(await screen.findByRole("link", { name: "Ver o ticket 1234" })).toHaveAttribute(
      "href",
      `/balanca/tickets/${OTHER_ID}`,
    );
    expect(screen.getByText(message)).toBeInTheDocument();
    expect(document).toHaveValue("9001");
    expect(reason).toHaveValue("Documento errado");
    expect(screen.getByRole("button", { name: "Salvar correção" })).toBeDisabled();
  });
});
