import { focusManager, type QueryClient } from "@tanstack/react-query";
import { act, cleanup, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aMovement, aMovementLine, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  TITLE_ID,
  aPurchase,
  aSale,
  aSaleItem,
  aTitle,
  aTitleSummary,
  anInputPurchase,
} from "../test/finance-factories";
import { renderPage } from "../test/helpers";
import { MovementPage } from "./movement-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const purchase = aMovement({ id: "m1", origin_id: "pu1" });
const sale = aMovement({
  id: "m4",
  origin: "manual",
  origin_id: null,
  transfer_purpose: "sale",
  lines: [
    aMovementLine({ line: 1, quantity: -3_000_000 }),
    aMovementLine({ line: 2, owner_id: "pj", owner_name: "João da Silva", quantity: 3_000_000 }),
  ],
});
const inputEntry = aMovement({
  id: "m5",
  kind: "entry",
  origin: "input_purchase",
  origin_id: "ip1",
  transfer_purpose: null,
  lines: [
    aMovementLine({
      product_id: "u1",
      product_name: "Ureia 46%",
      category: "fertilizer",
      subcategory: "urea",
      unit: "kilogram",
      harvest_id: null,
      harvest_name: null,
      quantity: 5_000_000,
      cost: 1_100_000,
    }),
  ],
});

const SETTLED = aTitleSummary({ title_has_settlements: true, title_status: "partial" });
const NOT_SETTLED = aTitleSummary({ title_has_settlements: false });
const ADVICE = "Estorne a baixa antes, para a conta sair junto.";
const SALE_ADVICE = "Estorne a baixa antes, para a conta ser estornada junto.";
const WITH_AMOUNT = "tem baixa de R$ 109.800,00.";

type Finance = { calls: string[] };

let endOfTest = new AbortController();
const handlersInFlight = new Set<Promise<unknown>>();
const requestProblems: string[] = [];

function onUnhandled({ request }: { request: Request }) {
  requestProblems.push(`no handler for ${request.method} ${request.url}`);
}

function onException({ request, error }: { request: Request; error: Error }) {
  requestProblems.push(`handler threw on ${request.method} ${request.url}: ${String(error)}`);
}

beforeEach(() => {
  endOfTest = new AbortController();
  requestProblems.length = 0;
  server.events.on("request:unhandled", onUnhandled);
  server.events.on("unhandledException", onException);
});

afterEach(async () => {
  cleanup();
  endOfTest.abort();
  await Promise.allSettled([...handlersInFlight]);
  server.events.removeListener("request:unhandled", onUnhandled);
  server.events.removeListener("unhandledException", onException);
  expect(requestProblems, "requests MSW could not answer in this test").toEqual([]);
});

function held(ms: number): Promise<void> {
  const signal = endOfTest.signal;
  return new Promise((resolve) => {
    const release = () => {
      clearTimeout(timer);
      signal.removeEventListener("abort", release);
      resolve();
    };
    const timer = setTimeout(release, ms);
    signal.addEventListener("abort", release, { once: true });
  });
}

function tracked<T>(reply: () => Promise<T>): Promise<T> {
  const running = reply();
  handlersInFlight.add(running);
  void running.finally(() => handlersInFlight.delete(running)).catch(() => undefined);
  return running;
}

function hasAmount(text: string | null | undefined): boolean {
  return (text ?? "").replace(/\s+/g, " ").includes(WITH_AMOUNT);
}

function describeFinanceReads(queryClient: QueryClient): string {
  const reads = queryClient.getQueryCache().findAll({ queryKey: ["inventory-finance"] });
  if (reads.length === 0) return "none started";
  return reads
    .map(({ queryKey, state }) => {
      const error = state.error ? ` (${String(state.error)})` : "";
      return `${JSON.stringify(queryKey)} ${state.status}/${state.fetchStatus}${error}`;
    })
    .join("; ");
}

async function findNoteWithAmount(dialog: HTMLElement, queryClient: QueryClient): Promise<HTMLElement> {
  await waitFor(() => {
    const note = within(dialog).queryByRole("note");
    if (!hasAmount(note?.textContent)) {
      throw new Error(
        `No warning with the amount yet. Warning: ${note?.textContent ?? "none"}. Finance reads: ${describeFinanceReads(queryClient)}`,
      );
    }
  });
  return within(dialog).getByRole("note");
}

function watchNotes(dialog: HTMLElement): string[] {
  const seen: string[] = [];
  const record = () => {
    const text = within(dialog).queryByRole("note")?.textContent;
    if (text && seen.at(-1) !== text) seen.push(text);
  };
  const observer = new MutationObserver(record);
  observer.observe(dialog, { childList: true, subtree: true, characterData: true });
  endOfTest.signal.addEventListener("abort", () => observer.disconnect(), { once: true });
  return seen;
}
type Reply = "ok" | 403 | 404 | 500 | "network";

function failure(reply: Exclude<Reply, "ok">) {
  if (reply === "network") return HttpResponse.error();
  const code = reply === 403 ? "forbidden" : reply === 404 ? "not_found" : "internal";
  return HttpResponse.json(errorBody(code, "Falha."), { status: reply });
}

function serve(
  movement: ReturnType<typeof aMovement>,
  {
    summary = SETTLED,
    sales,
    operation = "ok",
    title = "ok",
    titleDelay = 0,
    operationDelay = 0,
  }: {
    summary?: ReturnType<typeof aTitleSummary>;
    sales?: ReturnType<typeof aSale>[];
    operation?: Reply;
    title?: Reply;
    titleDelay?: number;
    operationDelay?: number;
  } = {},
): Finance {
  const finance: Finance = { calls: [] };
  const operationReply = (record: () => Response) =>
    tracked(async () => {
      if (operationDelay) await held(operationDelay);
      return operation === "ok" ? record() : failure(operation);
    });
  server.use(
    http.get("/movements/{id}", ({ response }) => response(200).json({ data: movement })),
    http.get("/companies", ({ response }) => response(200).json(pageOf([]))),
    http.get("/purchases/{id}", ({ request }) => {
      finance.calls.push(new URL(request.url).pathname);
      return operationReply(() => HttpResponse.json({ data: aPurchase(summary) }));
    }),
    http.get("/input-purchases/{id}", ({ request }) => {
      finance.calls.push(new URL(request.url).pathname);
      return operationReply(() => HttpResponse.json({ data: anInputPurchase(summary) }));
    }),
    http.get("/sales", ({ request }) => {
      const url = new URL(request.url);
      finance.calls.push(`${url.pathname}?${url.searchParams.toString()}`);
      return operationReply(() =>
        HttpResponse.json(pageOf(sales ?? [aSale(summary)], 1)),
      );
    }),
    http.get("/titles/{id}", ({ request }) => {
      finance.calls.push(new URL(request.url).pathname);
      return tracked(async () => {
        if (titleDelay) await held(titleDelay);
        return title === "ok"
          ? HttpResponse.json({ data: aTitle({ settled_amount: 10_980_000 }) })
          : failure(title);
      });
    }),
  );
  return finance;
}

async function openDialog(name: string) {
  await userEvent.click(await screen.findByRole("button", { name: "Estornar" }));
  return screen.getByRole("alertdialog", { name });
}

function reverseWorks(movement: ReturnType<typeof aMovement>) {
  server.use(
    http.post("/movements/{id}/reverse", ({ response }) =>
      response(200).json({ negative_balances: [], data: { ...movement, reversed_by_id: "m9" } }),
    ),
  );
}

const memberWith = (...permissions: string[]) =>
  restrictedTo("movement:read", "movement:create", ...permissions);

function returnToTheTab() {
  act(() => {
    focusManager.setFocused(false);
    focusManager.setFocused(true);
  });
}

describe("MovementPage estorno, the warning about a baixa, by operation", () => {
  beforeEach(() => resetNavigation());

  it("finds a purchase of supplies by the movement's origin and speaks of the conta a pagar", async () => {
    const finance = serve(inputEntry);
    renderPage(<MovementPage id="m5" />);

    const dialog = await openDialog("Estornar a compra de insumos?");

    const warning = await within(dialog).findByRole("note");
    expect(warning).toHaveTextContent(`A conta a pagar desta compra ${WITH_AMOUNT} ${ADVICE}`);
    expect(within(warning).getByRole("link", { name: "Ver a conta a pagar" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
    expect(finance.calls).toEqual(["/input-purchases/ip1", `/titles/${TITLE_ID}`]);
  });

  it("shows no warning for a purchase of supplies whose conta has no baixa", async () => {
    const finance = serve(inputEntry, { summary: NOT_SETTLED });
    renderPage(<MovementPage id="m5" />);

    const dialog = await openDialog("Estornar a compra de insumos?");

    await waitFor(() => expect(finance.calls).toEqual(["/input-purchases/ip1"]));
    expect(within(dialog).queryByRole("note")).toBeNull();
  });

  it("asks the sales list for exactly one sale of the movement", async () => {
    const finance = serve(sale);
    renderPage(<MovementPage id="m4" />);

    const dialog = await openDialog("Estornar a venda de Soja?");
    await within(dialog).findByRole("note");

    expect(finance.calls[0]).toBe("/sales?movement_id=m4&per_page=1");
  });
});

describe("MovementPage estorno, the warning about a baixa, by permission", () => {
  beforeEach(() => resetNavigation());

  const cases = [
    {
      name: "a purchase",
      movement: purchase,
      id: "m1",
      dialog: "Estornar a compra de Soja?",
      operationPermission: "purchase:read",
      operationCall: "/purchases/pu1",
      sentence: "A conta a pagar desta compra",
      advice: ADVICE,
      link: "Ver a conta a pagar",
      href: `/financeiro/contas-a-pagar/${TITLE_ID}`,
    },
    {
      name: "a purchase of supplies",
      movement: inputEntry,
      id: "m5",
      dialog: "Estornar a compra de insumos?",
      operationPermission: "input_purchase:read",
      operationCall: "/input-purchases/ip1",
      sentence: "A conta a pagar desta compra",
      advice: ADVICE,
      link: "Ver a conta a pagar",
      href: `/financeiro/contas-a-pagar/${TITLE_ID}`,
    },
    {
      name: "a sale",
      movement: sale,
      id: "m4",
      dialog: "Estornar a venda de Soja?",
      operationPermission: "sale:read",
      operationCall: "/sales?movement_id=m4&per_page=1",
      sentence: "A conta a receber desta venda",
      advice: SALE_ADVICE,
      link: "Ver a conta a receber",
      href: `/financeiro/contas-a-receber/${TITLE_ID}`,
    },
  ] as const;

  describe.each(cases)("$name", (each) => {
    it("shows the amount and the link with the operation's read permission and title:read", async () => {
      const finance = serve(each.movement);
      renderPage(<MovementPage id={each.id} />, {
        membership: memberWith(each.operationPermission, "title:read"),
      });

      const dialog = await openDialog(each.dialog);

      const warning = await within(dialog).findByRole("note");
      expect(warning).toHaveTextContent(`${each.sentence} ${WITH_AMOUNT} ${each.advice}`);
      expect(within(warning).getByRole("link", { name: each.link })).toHaveAttribute("href", each.href);
      expect(finance.calls).toEqual([each.operationCall, `/titles/${TITLE_ID}`]);
    });

    it("says there is a baixa, with no amount, no link, and no title read, without title:read", async () => {
      const finance = serve(each.movement);
      renderPage(<MovementPage id={each.id} />, { membership: memberWith(each.operationPermission) });

      const dialog = await openDialog(each.dialog);

      const warning = await within(dialog).findByRole("note");
      expect(warning).toHaveTextContent(`${each.sentence} tem baixa. ${each.advice}`);
      expect(warning).not.toHaveTextContent("R$");
      expect(within(warning).queryByRole("link")).toBeNull();
      await new Promise((resolve) => setTimeout(resolve, 50));
      expect(finance.calls).toEqual([each.operationCall]);
    });

    it("draws nothing and calls nothing with title:read alone", async () => {
      const finance = serve(each.movement);
      renderPage(<MovementPage id={each.id} />, { membership: memberWith("title:read") });

      const dialog = await openDialog(each.dialog);

      await new Promise((resolve) => setTimeout(resolve, 100));
      expect(within(dialog).queryByRole("note")).toBeNull();
      expect(within(dialog).queryByRole("link")).toBeNull();
      expect(finance.calls).toEqual([]);
    });

    it("draws nothing and calls nothing without any finance permission", async () => {
      const finance = serve(each.movement);
      reverseWorks(each.movement);
      renderPage(<MovementPage id={each.id} />, { membership: memberWith() });

      const dialog = await openDialog(each.dialog);

      await new Promise((resolve) => setTimeout(resolve, 100));
      expect(within(dialog).queryByRole("note")).toBeNull();
      expect(within(dialog).getByRole("button", { name: "Estornar" })).toBeEnabled();
      expect(finance.calls).toEqual([]);
    });
  });
});

describe("MovementPage estorno, the warning about a baixa, for a sale priced by fixations", () => {
  beforeEach(() => resetNavigation());

  const byFixations = (...statuses: (string | null)[]) =>
    aSale({
      ...aTitleSummary({ title_id: null, title_has_settlements: null, title_amount: null }),
      status: "priced",
      items: statuses.map((status, index) =>
        aSaleItem({
          fixation_id: `f${index}`,
          fixation_receivable_id: status === null ? null : `r${index}`,
          fixation_receivable_status: status,
        }),
      ),
    });

  it.each([["partial"], ["settled"]])(
    "warns without an amount and without a link when an item's receivable is %s",
    async (status) => {
      const finance = serve(sale, { sales: [byFixations("open", status)] });
      renderPage(<MovementPage id="m4" />);

      const dialog = await openDialog("Estornar a venda de Soja?");

      const warning = await within(dialog).findByRole("note");
      expect(warning).toHaveTextContent(`A conta a receber desta venda tem baixa. ${SALE_ADVICE}`);
      expect(within(warning).queryByRole("link")).toBeNull();
      expect(finance.calls.some((call) => call.startsWith("/titles/"))).toBe(false);
    },
  );

  it("keeps the same words, with no link, for a member who may read titles", async () => {
    serve(sale, { sales: [byFixations("settled")] });
    renderPage(<MovementPage id="m4" />, { membership: memberWith("sale:read", "title:read") });

    const dialog = await openDialog("Estornar a venda de Soja?");

    const warning = await within(dialog).findByRole("note");
    expect(warning).toHaveTextContent("A conta a receber desta venda tem baixa.");
    expect(within(warning).queryByRole("link")).toBeNull();
  });

  it.each([
    ["every receivable is open", ["open", "open"]],
    ["no item has a receivable", [null, null]],
  ])("shows no warning when %s", async (_name, statuses) => {
    const finance = serve(sale, { sales: [byFixations(...statuses)] });
    renderPage(<MovementPage id="m4" />);

    const dialog = await openDialog("Estornar a venda de Soja?");

    await waitFor(() => expect(finance.calls).toHaveLength(1));
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(within(dialog).queryByRole("note")).toBeNull();
  });

  it("shows no warning when no sale follows the movement", async () => {
    const finance = serve(sale, { sales: [] });
    renderPage(<MovementPage id="m4" />);

    const dialog = await openDialog("Estornar a venda de Soja?");

    await waitFor(() => expect(finance.calls).toHaveLength(1));
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(within(dialog).queryByRole("note")).toBeNull();
    expect(within(dialog).getByRole("button", { name: "Estornar" })).toBeEnabled();
  });
});

describe("MovementPage estorno, the warning about a baixa, when a read fails", () => {
  beforeEach(() => resetNavigation());

  it.each<Exclude<Reply, "ok">>([403, 404, 500, "network"])(
    "keeps the link and drops the amount when the title read answers %s",
    async (reply) => {
      serve(purchase, { title: reply });
      renderPage(<MovementPage id="m1" />);

      const dialog = await openDialog("Estornar a compra de Soja?");

      const warning = await within(dialog).findByRole("note");
      expect(warning).toHaveTextContent(`A conta a pagar desta compra tem baixa. ${ADVICE}`);
      expect(warning).not.toHaveTextContent("R$");
      expect(within(warning).getByRole("link", { name: "Ver a conta a pagar" })).toHaveAttribute(
        "href",
        `/financeiro/contas-a-pagar/${TITLE_ID}`,
      );
    },
  );

  it.each<Exclude<Reply, "ok">>([403, 404, 500, "network"])(
    "draws no warning, no toast, and keeps the estorno working when the operation read answers %s",
    async (reply) => {
      const finance = serve(purchase, { operation: reply });
      reverseWorks(purchase);
      const failureToast = vi.spyOn(notify, "error");
      const success = vi.spyOn(notify, "success");
      renderPage(<MovementPage id="m1" />);

      const dialog = await openDialog("Estornar a compra de Soja?");

      await waitFor(() => expect(finance.calls).toEqual(["/purchases/pu1"]));
      await new Promise((resolve) => setTimeout(resolve, 80));
      expect(within(dialog).queryByRole("note")).toBeNull();
      expect(within(dialog).queryByRole("alert")).toBeNull();
      expect(failureToast).not.toHaveBeenCalled();
      await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançada por engano");
      await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
      await waitFor(() => expect(success).toHaveBeenCalledWith("Compra estornada."));
      failureToast.mockRestore();
      success.mockRestore();
    },
  );

  it("draws no warning when the sales read fails", async () => {
    const finance = serve(sale, { operation: 500 });
    renderPage(<MovementPage id="m4" />);

    const dialog = await openDialog("Estornar a venda de Soja?");

    await waitFor(() => expect(finance.calls).toHaveLength(1));
    await new Promise((resolve) => setTimeout(resolve, 80));
    expect(within(dialog).queryByRole("note")).toBeNull();
    expect(within(dialog).getByRole("button", { name: "Estornar" })).toBeEnabled();
  });
});

describe("MovementPage estorno, the warning about a baixa, while it loads", () => {
  beforeEach(() => resetNavigation());

  it("waits for the amount instead of showing a sentence that changes", async () => {
    const finance = serve(purchase, { titleDelay: 400 });
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a compra de Soja?");

    await waitFor(() => expect(finance.calls).toContain(`/titles/${TITLE_ID}`));
    expect(within(dialog).queryByRole("note")).toBeNull();
    expect(dialog).not.toHaveTextContent("tem baixa.");
    expect(within(dialog).getByRole("button", { name: "Estornar" })).toBeEnabled();

    const warning = await within(dialog).findByRole("note");
    expect(warning).toHaveTextContent(`A conta a pagar desta compra ${WITH_AMOUNT}`);
  });

  it("lets the person estornar while the warning is still loading", async () => {
    serve(purchase, { operationDelay: 600 });
    reverseWorks(purchase);
    const success = vi.spyOn(notify, "success");
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a compra de Soja?");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançada por engano");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Compra estornada."));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    success.mockRestore();
  });

  it("keeps the warning beside the API's refusal when the estorno is refused", async () => {
    serve(purchase);
    server.use(
      http.post("/movements/{id}/reverse", ({ response }) =>
        response(422).json(errorBody("insufficient_stock", "Saldo insuficiente.")),
      ),
    );
    const { queryClient } = renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a compra de Soja?");
    await findNoteWithAmount(dialog, queryClient);
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançada por engano");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent("Saldo insuficiente.");
    expect(within(dialog).getByRole("note")).toHaveTextContent(WITH_AMOUNT);
    expect(within(dialog).getByRole("button", { name: "Estornar" })).toBeEnabled();
  });

  it("keeps the focus on Cancelar when the warning arrives late", async () => {
    serve(purchase, { operationDelay: 300 });
    const { queryClient } = renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a compra de Soja?");
    const cancel = within(dialog).getByRole("button", { name: "Cancelar" });
    expect(cancel).toHaveFocus();

    await findNoteWithAmount(dialog, queryClient);

    expect(cancel).toHaveFocus();
  });
});

describe("MovementPage estorno, the warning about a baixa, when the person comes back to the tab", () => {
  beforeEach(() => resetNavigation());
  afterEach(() => focusManager.setFocused(undefined));

  it("keeps the amount and the link when the reads made on coming back fail", async () => {
    serve(purchase);
    const { queryClient } = renderPage(<MovementPage id="m1" />);
    const dialog = await openDialog("Estornar a compra de Soja?");
    await findNoteWithAmount(dialog, queryClient);

    const again = serve(purchase, { operation: "network", title: "network" });
    returnToTheTab();
    await waitFor(() => expect([...again.calls].sort()).toEqual(["/purchases/pu1", `/titles/${TITLE_ID}`]));
    await waitFor(() => {
      for (const queryKey of [["inventory-finance", "operation-title", "m1"], ["inventory-finance", "title", TITLE_ID]]) {
        expect(queryClient.getQueryState(queryKey)).toMatchObject({ status: "error", fetchStatus: "idle" });
      }
    });

    const warning = within(dialog).getByRole("note");
    expect(warning).toHaveTextContent(`A conta a pagar desta compra ${WITH_AMOUNT}`);
    expect(within(warning).getByRole("link", { name: "Ver a conta a pagar" })).toBeInTheDocument();
  });

  it("never shows the sentence without the amount when the person comes back while the reads are on their way", async () => {
    const finance = serve(purchase, { operationDelay: 200, titleDelay: 200 });
    const { queryClient } = renderPage(<MovementPage id="m1" />);
    const dialog = await openDialog("Estornar a compra de Soja?");
    const seen = watchNotes(dialog);

    returnToTheTab();
    await waitFor(() => expect(finance.calls).toContain(`/titles/${TITLE_ID}`));
    returnToTheTab();

    await findNoteWithAmount(dialog, queryClient);
    expect(seen.length).toBeGreaterThan(0);
    expect(seen.filter((text) => !hasAmount(text))).toEqual([]);
  });
});

describe("MovementPage estorno, the warning about a baixa, with the keyboard", () => {
  beforeEach(() => resetNavigation());

  it("puts the link in the dialog's tab cycle and keeps the focus inside", async () => {
    serve(purchase);
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a compra de Soja?");
    const link = await within(dialog).findByRole("link", { name: "Ver a conta a pagar" });
    const cancel = within(dialog).getByRole("button", { name: "Cancelar" });
    const reverse = within(dialog).getByRole("button", { name: "Estornar" });
    const reason = within(dialog).getByRole("textbox", { name: "Motivo do estorno" });
    expect(cancel).toHaveFocus();

    await userEvent.tab();
    expect(reverse).toHaveFocus();
    await userEvent.tab();
    expect(link).toHaveFocus();
    await userEvent.tab();
    expect(reason).toHaveFocus();
    await userEvent.tab();
    expect(cancel).toHaveFocus();
    await userEvent.tab({ shift: true });
    expect(reason).toHaveFocus();
  });

  it("closes with Escape after the warning shows and returns the focus to Estornar", async () => {
    serve(purchase);
    renderPage(<MovementPage id="m1" />);
    const trigger = await screen.findByRole("button", { name: "Estornar" });

    const dialog = await openDialog("Estornar a compra de Soja?");
    await within(dialog).findByRole("note");
    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    await waitFor(() => expect(trigger).toHaveFocus());
  });

  it("estorna with the keyboard past the warning and lands on the page heading", async () => {
    serve(purchase);
    reverseWorks(purchase);
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a compra de Soja?");
    await within(dialog).findByRole("note");
    await userEvent.tab({ shift: true });
    expect(within(dialog).getByRole("textbox", { name: "Motivo do estorno" })).toHaveFocus();
    await userEvent.keyboard("Compra lançada em dobro");
    await userEvent.tab();
    await userEvent.tab();
    expect(within(dialog).getByRole("button", { name: "Estornar" })).toHaveFocus();
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(await screen.findByRole("link", { name: "Ver o estorno" })).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1 })).toHaveFocus(),
    );
  });

  it("shows the warning again when the dialog is closed and opened once more", async () => {
    const finance = serve(purchase);
    renderPage(<MovementPage id="m1" />);

    const first = await openDialog("Estornar a compra de Soja?");
    await within(first).findByRole("note");
    await userEvent.click(within(first).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());

    const second = await openDialog("Estornar a compra de Soja?");

    expect(await within(second).findByRole("note")).toHaveTextContent(WITH_AMOUNT);
    expect(finance.calls.filter((call) => call === "/purchases/pu1").length).toBeGreaterThanOrEqual(1);
  });
});

describe("MovementPage, no finance call before the dialog opens", () => {
  beforeEach(() => resetNavigation());

  it("makes no finance call when the movement is already reversed", async () => {
    const finance = serve(aMovement({ ...purchase, reversed_by_id: "m9" }));
    renderPage(<MovementPage id="m1" />);

    expect(await screen.findByRole("link", { name: "Ver o estorno" })).toBeInTheDocument();
    await new Promise((resolve) => setTimeout(resolve, 80));

    expect(screen.queryByRole("button", { name: "Estornar" })).toBeNull();
    expect(finance.calls).toEqual([]);
  });

  it("makes no finance call for a movement that cannot be estornada", async () => {
    const finance = serve(aMovement({ id: "m8", origin: "manual", origin_id: null, kind: "entry", transfer_purpose: null }));
    renderPage(<MovementPage id="m8" />);

    expect(await screen.findByRole("heading", { level: 1 })).toBeInTheDocument();
    await new Promise((resolve) => setTimeout(resolve, 80));

    expect(screen.queryByRole("button", { name: "Estornar" })).toBeNull();
    expect(finance.calls).toEqual([]);
  });
});
