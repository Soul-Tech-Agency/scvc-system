import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aHarvest, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import type { Ticket } from "../api/tickets";
import { DO_NOT_POST_MESSAGES } from "../schemas/do-not-post-schema";
import { TICKET_ID, aTicket } from "../test/factories";
import { renderPage, serveTicket } from "../test/helpers";
import { pick } from "../test/manual";
import { HARVEST_REASON_LABEL, HARVEST_REASON_SHOWN, POST_ANYWAY_LABEL } from "./repost-ticket-dialog";
import { TicketPage } from "./ticket-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
const flag = vi.hoisted(() => ({ offered: true }));
vi.mock("../lib/harvest-reason", () => ({
  get HARVEST_REASON_OFFERED() {
    return flag.offered;
  },
}));

vi.setConfig({ testTimeout: 30_000 });

const HARVEST = "Safra (opcional)";
const RELAUNCH = "Relançar no estoque";
const older = { harvest_id: "h1", harvest_name: "Milho 2025" };

function anExit(overrides: Parameters<typeof aTicket>[0] = {}): Ticket {
  return aTicket({ stock_status: "reverted", direction: "outbound", ...overrides });
}

function serveRepost(refusal?: ReturnType<typeof errorBody>) {
  const bodies: unknown[] = [];
  server.use(
    http.post("/tickets/{id}/repost", async ({ request, response }) => {
      bodies.push(await request.json());
      return refusal && bodies.length === 1
        ? response(422).json(refusal)
        : response(200).json({ data: anExit({ stock_status: "requested" }) });
    }),
  );
  return bodies;
}

async function openRelaunch(ticket: Ticket) {
  serveTicket(ticket);
  server.use(
    http.get("/harvests", ({ response }) =>
      response(200).json(
        pageOf([
          aHarvest({ id: "h2", name: "Milho 2026", crop: "corn" }),
          aHarvest({ id: "h1", name: "Milho 2025", crop: "corn" }),
        ]),
      ),
    ),
  );
  renderPage(<TicketPage id={TICKET_ID} />);
  await userEvent.click(await screen.findByRole("button", { name: RELAUNCH }));
  return screen.findByRole("dialog", { name: "Relançar o ticket 48213 no estoque?" });
}

const confirm = (dialog: HTMLElement, name = RELAUNCH) =>
  userEvent.click(within(dialog).getByRole("button", { name }));
const reasonIn = (dialog: HTMLElement) => within(dialog).findByRole("textbox", { name: HARVEST_REASON_LABEL });
const noReasonIn = (dialog: HTMLElement) =>
  expect(within(dialog).queryByRole("textbox", { name: HARVEST_REASON_LABEL })).not.toBeInTheDocument();

describe("the reason for a harvest a person chooses on an exit (#99, AC-6)", () => {
  beforeEach(() => {
    resetNavigation();
    flag.offered = true;
  });

  it("asks it as soon as the harvest changes, and sends nothing without it", async () => {
    const bodies = serveRepost();
    const dialog = await openRelaunch(anExit());
    noReasonIn(dialog);
    expect(within(dialog).queryByText(HARVEST_REASON_SHOWN)).not.toBeInTheDocument();

    await pick(HARVEST, /Milho 2025/);
    const reason = await reasonIn(dialog);
    expect(within(dialog).getByText(HARVEST_REASON_SHOWN)).toBeInTheDocument();
    await confirm(dialog);
    expect(await within(dialog).findByText(DO_NOT_POST_MESSAGES.tooShort)).toBeInTheDocument();
    await waitFor(() => expect(reason).toHaveFocus());
    expect(bodies).toEqual([]);

    await userEvent.type(reason, "  Preferência do produtor ");
    await confirm(dialog);
    await waitFor(() => expect(bodies).toEqual([{ harvest_id: "h1", reason: "Preferência do produtor" }]));
  });

  it.each([
    ["an entry sent to another harvest", anExit({ direction: "inbound" }), /Milho 2025/, { harvest_id: "h1" }],
    ["an exit that keeps the harvest it has", anExit(older), /Milho 2025/, { harvest_id: "h1" }],
    ["an exit given back to the stock's choice", anExit(older), /Deixar o estoque escolher/, { harvest_id: null }],
  ])("doesn't ask it for %s", async (_case, ticket, option, body) => {
    const bodies = serveRepost();
    const dialog = await openRelaunch(ticket);

    await pick(HARVEST, option);
    noReasonIn(dialog);
    await confirm(dialog);

    await waitFor(() => expect(bodies).toEqual([body]));
  });

  it("leaves out what was typed when the person goes back to the stock's choice", async () => {
    const bodies = serveRepost();
    const dialog = await openRelaunch(anExit());

    await pick(HARVEST, /Milho 2025/);
    await userEvent.type(await reasonIn(dialog), "Preferência do produtor");
    await pick(HARVEST, /Deixar o estoque escolher/);
    noReasonIn(dialog);
    await confirm(dialog);

    await waitFor(() => expect(bodies).toEqual([{ harvest_id: null }]));
  });

  it("keeps it through the question about the possible duplicate", async () => {
    const bodies = serveRepost(errorBody("possible_duplicate", "Possível duplicado do ticket 1234."));
    const dialog = await openRelaunch(anExit());

    await pick(HARVEST, /Milho 2025/);
    await userEvent.type(await reasonIn(dialog), "Preferência do produtor");
    await confirm(dialog);
    expect(await within(dialog).findByText("Possível duplicado do ticket 1234.")).toBeInTheDocument();
    await confirm(dialog, POST_ANYWAY_LABEL);

    const sent = { harvest_id: "h1", reason: "Preferência do produtor" };
    await waitFor(() => expect(bodies).toEqual([sent, { ...sent, post_anyway: true }]));
  });

  it("starts empty when the window opens again", async () => {
    const first = await openRelaunch(anExit());
    await pick(HARVEST, /Milho 2025/);
    await userEvent.type(await reasonIn(first), "Preferência do produtor");
    await userEvent.click(within(first).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await userEvent.click(screen.getByRole("button", { name: RELAUNCH }));
    const second = await screen.findByRole("dialog");
    noReasonIn(second);
    await pick(HARVEST, /Milho 2025/);
    expect(await reasonIn(second)).toHaveValue("");
  });

  describe("while the server may not take it yet", () => {
    beforeEach(() => {
      flag.offered = false;
    });

    it("neither asks nor sends it", async () => {
      const bodies = serveRepost();
      const dialog = await openRelaunch(anExit());

      await pick(HARVEST, /Milho 2025/);
      noReasonIn(dialog);
      await confirm(dialog);

      await waitFor(() => expect(bodies).toEqual([{ harvest_id: "h1" }]));
    });

    it("shows the field when the server asks for it, and only for the harvest that it refused", async () => {
      const bodies = serveRepost(errorBody("invalid", "Informe o motivo.", "reason"));
      const dialog = await openRelaunch(anExit());

      await pick(HARVEST, /Milho 2025/);
      await confirm(dialog);
      const reason = await reasonIn(dialog);
      expect(within(dialog).getByText("Informe o motivo.")).toBeInTheDocument();
      await waitFor(() => expect(reason).toHaveFocus());
      await pick(HARVEST, /Deixar o estoque escolher/);
      noReasonIn(dialog);

      await pick(HARVEST, /Milho 2025/);
      await userEvent.type(await reasonIn(dialog), "Preferência do produtor");
      await confirm(dialog);
      await waitFor(() =>
        expect(bodies).toEqual([{ harvest_id: "h1" }, { harvest_id: "h1", reason: "Preferência do produtor" }]),
      );
    });
  });
});
