import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Membership } from "@/lib/permissions";
import { SCALE_REVIEW_SUMMARY_KEY } from "@/lib/records/scale-review-summary";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { NoticeBell } from "./notice-bell";
import { reviewWords } from "./weighing-notices";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const OWNER: Membership = { role: "owner", permissions: [] };
const CLERK: Membership = { role: "restricted", permissions: ["ticket:read", "ticket:update"] };
const READER: Membership = { role: "restricted", permissions: ["ticket:read"] };
const NO_TICKETS: Membership = { role: "restricted", permissions: ["scale:read"] };

type Summary = {
  removals?: number;
  changes?: number;
  reasons_pending?: number;
  months_closed?: number;
  awaiting_links?: number;
  rejected?: number;
  possible_duplicates?: number;
  awaiting_approval?: number;
  can_decide?: boolean;
};

const NOTHING = {
  can_decide: true,
  removals: 0,
  changes: 0,
  reasons_pending: 0,
  months_closed: 0,
  awaiting_links: 0,
  rejected: 0,
  possible_duplicates: 0,
};

function serveSummary(summary: Summary) {
  let calls = 0;
  server.use(
    http.get("/scale-reviews/summary", ({ response }) => {
      calls += 1;
      return response(200).json({ data: { ...NOTHING, ...summary } });
    }),
  );
  return () => calls;
}

function openBell(name: string) {
  return screen.findByRole("button", { name }).then((bell) => userEvent.click(bell));
}

function renderBell(membership: Membership = OWNER, kind: "farm" | "grain_merchant" = "grain_merchant") {
  return renderInCompany(<NoticeBell kind={kind} membership={membership} />, {
    company: aCompany({ kind }),
  });
}

describe("the words of the reviews", () => {
  it.each([
    [1, 0, "Exclusão para revisar", "1 exclusão"],
    [3, 0, "Exclusões para revisar", "3 exclusões"],
    [0, 1, "Alteração para revisar", "1 alteração"],
    [0, 2, "Alterações para revisar", "2 alterações"],
    [3, 1, "Exclusões e alterações para revisar", "3 exclusões e 1 alteração"],
    [1, 1200, "Exclusões e alterações para revisar", "1 exclusão e 1.200 alterações"],
  ])("for %i removed and %i changed", (removals, changes, title, detail) => {
    expect(reviewWords(removals, changes)).toEqual({ title, detail });
  });
});

describe("the scale notices in the bell", () => {
  beforeEach(() => resetNavigation());

  it("lists both notices, without live regions, with one action each", async () => {
    serveSummary({ removals: 3, changes: 1, reasons_pending: 2 });
    renderBell(CLERK);

    await openBell("Avisos: 2");
    const group = screen.getByRole("dialog", { name: "Avisos" });
    expect(within(group).getAllByRole("listitem")).toHaveLength(2);
    expect(within(group).queryByRole("group")).not.toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: /^Balança: ?Exclusões e alterações para revisar, 4\. ?3 exclusões e 1 alteração$/ }),
    ).toHaveAttribute("href", "/balanca/revisao?aba=exclusoes");
    expect(screen.getByRole("link", { name: /Excluídos sem motivo.*2 tickets esperam o motivo$/ })).toHaveAttribute(
      "href",
      "/balanca/revisao?aba=exclusoes&mostrar=sem-motivo",
    );
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("leads to the Alterações tab when only changes wait", async () => {
    serveSummary({ removals: 0, changes: 2, reasons_pending: 0 });
    renderBell();

    await openBell("Avisos: 1");
    expect(screen.getByRole("link", { name: /Alterações para revisar.*2 alterações$/ })).toHaveAttribute(
      "href",
      "/balanca/revisao?aba=alteracoes",
    );
    expect(screen.queryByText(/exclus/i)).not.toBeInTheDocument();
    expect(screen.queryByText(/sem motivo/)).not.toBeInTheDocument();
  });

  it("has no notice when every count is zero", async () => {
    const calls = serveSummary({ removals: 0, changes: 0, reasons_pending: 0 });
    renderBell();

    await vi.waitFor(() => expect(calls()).toBe(1));
    await openBell("Avisos");
    expect(await screen.findByText("Nenhum aviso.")).toBeInTheDocument();
  });

  it("stays on the review page, where the cause is still open", async () => {
    setLocation("/balanca/revisao");
    serveSummary({ removals: 1, changes: 0, reasons_pending: 1 });
    renderBell();

    await openBell("Avisos: 2");
    expect(screen.getByText("Exclusão para revisar")).toBeInTheDocument();
    expect(screen.getByText("1 ticket espera o motivo")).toBeInTheDocument();
  });

  it.each([
    ["the owner", OWNER],
    ["who has the permission", { role: "restricted", permissions: ["ticket:read", "manual_ticket:manage"] }],
  ] satisfies [string, Membership][])("tells %s that manual tickets wait for approval", async (_who, membership) => {
    serveSummary({ awaiting_approval: 2 });
    renderBell(membership);

    await openBell("Avisos: 1");
    expect(screen.getByRole("link", { name: /Esperando aprovação, 2\. ?Tickets manuais/ })).toHaveAttribute(
      "href",
      "/balanca/tickets?situacao=esperando_aprovacao&periodo=todos",
    );
  });

  it("does not ask for an approval from who cannot give it", async () => {
    const calls = serveSummary({ awaiting_approval: 2 });
    renderBell(CLERK);

    await vi.waitFor(() => expect(calls()).toBe(1));
    await openBell("Avisos");
    expect(await screen.findByText("Nenhum aviso.")).toBeInTheDocument();
  });

  it("makes no call for a member who cannot read tickets or a farm", async () => {
    const calls = serveSummary({ removals: 1, changes: 1, reasons_pending: 1 });
    const reader = renderBell(NO_TICKETS);
    expect(reader.queryClient.getQueryState(SCALE_REVIEW_SUMMARY_KEY)?.fetchStatus ?? "idle").toBe("idle");
    reader.unmount();
    const farm = renderBell(OWNER, "farm");
    expect(farm.queryClient.getQueryState(SCALE_REVIEW_SUMMARY_KEY)?.fetchStatus ?? "idle").toBe("idle");

    expect(calls()).toBe(0);
    expect(screen.queryByRole("link", { name: /para revisar/ })).not.toBeInTheDocument();
  });

  it("has no notice when the summary says the caller cannot decide", async () => {
    const calls = serveSummary({ removals: 1, changes: 0, reasons_pending: 0, can_decide: false });
    renderBell(CLERK);

    await vi.waitFor(() => expect(calls()).toBe(1));
    await openBell("Avisos");
    expect(await screen.findByText("Nenhum aviso.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /para revisar/ })).not.toBeInTheDocument();
  });

  it("says that the summary failed instead of having no notice, and tries again", async () => {
    let calls = 0;
    server.use(
      http.get("/scale-reviews/summary", ({ response }) => {
        calls += 1;
        return calls === 1
          ? response(500).json({ error: { code: "internal", message: "Erro.", field: null } })
          : response(200).json({ data: { ...NOTHING, removals: 1 } });
      }),
    );
    renderBell(CLERK);

    await openBell("Avisos");
    const retry = await screen.findByRole("button", { name: "Não foi possível carregar. Tentar de novo." });
    expect(screen.queryByText("Nenhum aviso.")).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    await userEvent.click(retry);

    expect(await screen.findByText("Exclusão para revisar")).toBeInTheDocument();
  });
});

describe("the ticket notices in the bell", () => {
  beforeEach(() => resetNavigation());

  it("leads to the tickets of each situation in every period, and to the codes in a link of its own", async () => {
    serveSummary({ awaiting_links: 12, rejected: 3, possible_duplicates: 0 });
    renderBell();

    await openBell("Avisos: 2");
    const awaiting = screen.getByRole("link", { name: /^Tickets: ?Aguardando vínculo, 12\. ?Ainda não entraram no estoque$/ });
    expect(awaiting).toHaveAttribute("href", "/balanca/tickets?situacao=awaiting_links&periodo=todos");
    const codes = screen.getByRole("link", { name: "Vincular códigos" });
    expect(codes).toHaveAttribute("href", "/balanca/codigos/participantes");
    expect(document.querySelector("a a")).toBeNull();
    expect(screen.getByRole("link", { name: /Recusados pelo estoque.*3.*Precisam de correção$/ })).toHaveAttribute(
      "href",
      "/balanca/tickets?situacao=rejected&periodo=todos",
    );
  });

  it.each([
    [1, "1 ticket entra sozinho depois"],
    [3, "3 tickets entram sozinhos depois"],
  ])("tells the %i waiting for their month apart from the refused ones", async (months_closed, detail) => {
    serveSummary({ months_closed });
    renderBell(READER);

    await openBell("Avisos: 1");
    expect(screen.getByText(detail)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Esperando o mês reabrir/ })).toHaveAttribute(
      "href",
      "/balanca/revisao?aba=mes-fechado",
    );
    expect(screen.queryByText(/Recusado/)).not.toBeInTheDocument();
  });

  it("says one ticket in the singular", async () => {
    serveSummary({ awaiting_links: 1, rejected: 1, possible_duplicates: 0 });
    renderBell();

    await openBell("Avisos: 2");
    expect(screen.getByText("Ainda não entrou no estoque")).toBeInTheDocument();
    expect(screen.getByText("Recusado pelo estoque")).toBeInTheDocument();
    expect(screen.getByText("Precisa de correção")).toBeInTheDocument();
  });

  it("works with an API of the version before, that does not count the tickets", async () => {
    server.use(
      http.get("/scale-reviews/summary", ({ response }) =>
        response.untyped(
          Response.json({ data: { removals: 1, changes: 0, reasons_pending: 0, can_decide: true } }),
        ),
      ),
    );
    renderBell();
    await openBell("Avisos: 1");

    expect(screen.getAllByRole("listitem")).toHaveLength(1);
    expect(screen.getByRole("link", { name: /Exclusão para revisar/ })).toBeInTheDocument();
    expect(screen.queryByText(/NaN|undefined|Não foi possível/)).not.toBeInTheDocument();
  });

  it("shows a reader of tickets the ticket notices, without the reviews and without the codes", async () => {
    serveSummary({ removals: 2, reasons_pending: 1, awaiting_links: 2, can_decide: false });
    renderBell(READER);

    await openBell("Avisos: 1");
    expect(screen.getByText("Aguardando vínculo")).toBeInTheDocument();
    expect(screen.queryByText(/para revisar/)).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Vincular códigos" })).not.toBeInTheDocument();
  });

  it("counts the tickets that wait as a possible duplicate and leads to them", async () => {
    serveSummary({ possible_duplicates: 2 });
    renderBell(READER);

    await openBell("Avisos: 1");
    expect(screen.getByRole("link", { name: /Conferir duplicado/ })).toHaveAttribute(
      "href",
      "/balanca/tickets?situacao=conferir_duplicado&periodo=todos",
    );
  });

  it("leads to the product codes when only those are readable", async () => {
    serveSummary({ awaiting_links: 2 });
    renderBell({ role: "restricted", permissions: ["ticket:read", "product_alias:read"] });

    await openBell("Avisos: 1");
    expect(screen.getByRole("link", { name: "Vincular códigos" })).toHaveAttribute("href", "/balanca/codigos/produtos");
  });
});
