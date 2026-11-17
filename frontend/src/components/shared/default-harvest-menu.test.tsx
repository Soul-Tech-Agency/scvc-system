import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";

import { getDefaultHarvestId, setDefaultHarvestId } from "@/lib/default-harvest";
import { aCompany, aHarvest } from "@/test/factories";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";

import { DefaultHarvestMenu } from "./default-harvest-menu";

const USER = "01960000-0000-7000-8000-0000000000b1";
const company = aCompany();
const scope = { userId: USER, companyId: company.id };
const soy = aHarvest();
const corn = aHarvest({ id: "01960000-0000-7000-8000-0000000000f2", name: "Milho 2025", starts_on: "2025-02-01" });

function serveHarvests() {
  server.use(
    http.get("/harvests", ({ response }) =>
      response(200).json({ data: [soy, corn], meta: { page: 1, per_page: 100, total: 2 } }),
    ),
  );
}

describe("DefaultHarvestMenu", () => {
  it("lets the member choose the default harvest and shows it on the button", async () => {
    serveHarvests();
    const user = userEvent.setup();
    renderInCompany(<DefaultHarvestMenu />, { company, userId: USER });

    await user.click(screen.getByRole("button", { name: "Safra padrão" }));
    const all = await screen.findByRole("menuitemradio", { name: "Todas as safras" });
    expect(all).toHaveAttribute("aria-checked", "true");
    expect(screen.getByRole("group", { name: "Safra padrão" })).toBeInTheDocument();
    await user.click(await screen.findByRole("menuitemradio", { name: /Milho 2025/ }));

    expect(getDefaultHarvestId(scope)).toBe(corn.id);
    expect(await screen.findByRole("button", { name: "Safra padrão: Milho 2025" })).toBeInTheDocument();
    expect(screen.getByText("Safra padrão: Milho 2025", { selector: "[aria-live]" })).toBeInTheDocument();
  });

  it("goes back to all harvests", async () => {
    serveHarvests();
    setDefaultHarvestId(scope, soy.id);
    const user = userEvent.setup();
    renderInCompany(<DefaultHarvestMenu />, { company, userId: USER });

    await user.click(await screen.findByRole("button", { name: "Safra padrão: Soja 2025/26" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Todas as safras" }));

    await waitFor(() => expect(getDefaultHarvestId(scope)).toBeNull());
    expect(screen.getByRole("button", { name: "Safra padrão" })).toBeInTheDocument();
  });

  it("marks the button with a dot while a default is set, and ties the help text to the group", async () => {
    serveHarvests();
    setDefaultHarvestId(scope, soy.id);
    const user = userEvent.setup();
    renderInCompany(<DefaultHarvestMenu />, { company, userId: USER });

    expect(await screen.findByTestId("default-harvest-dot")).toBeInTheDocument();
    await user.click(await screen.findByRole("button", { name: "Safra padrão: Soja 2025/26" }));
    const group = await screen.findByRole("group", { name: "Safra padrão" });
    const help = document.getElementById(group.getAttribute("aria-describedby") ?? "");
    expect(help).toHaveTextContent("A safra que as telas mostram ao abrir");
  });

  it("shows no dot for all harvests and keeps the retry item outside the radio group", async () => {
    server.use(http.get("/harvests", ({ response }) => response(500).json({ error: { code: "internal_error", message: "Erro" } })));
    const user = userEvent.setup();
    renderInCompany(<DefaultHarvestMenu />, { company, userId: USER });

    expect(screen.queryByTestId("default-harvest-dot")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Safra padrão" }));
    const retry = await screen.findByRole("menuitem", { name: /Tentar de novo/ });
    expect(screen.getByRole("group", { name: "Safra padrão" })).not.toContainElement(retry);
  });

  it("is hidden from a member who cannot read harvests", () => {
    renderInCompany(<DefaultHarvestMenu />, { company, userId: USER, membership: restrictedTo("contract:read") });

    expect(screen.queryByRole("button", { name: /Safra padrão/ })).not.toBeInTheDocument();
  });
});

type Outcome = "ok" | "fail" | "empty";

const pendingAnswers: ((outcome: Outcome) => void)[] = [];

function later() {
  let settle: (outcome: Outcome) => void = () => undefined;
  const promise = new Promise<Outcome>((resolve) => {
    settle = resolve;
  });
  pendingAnswers.push(settle);
  return { promise, settle };
}

// Answers each GET /harvests with the next outcome in turn; the last one repeats.
function serveInTurn(...answers: (Outcome | Promise<Outcome>)[]) {
  let call = 0;
  server.use(
    http.get("/harvests", async ({ response }) => {
      const outcome = await answers[Math.min(call, answers.length - 1)];
      call += 1;
      if (outcome === "fail") return response(500).json({ error: { code: "internal_error", message: "Erro" } });
      const data = outcome === "ok" ? [soy, corn] : [];
      return response(200).json({ data, meta: { page: 1, per_page: 100, total: data.length } });
    }),
  );
}

const announced = () => document.querySelector("p[aria-live]")?.textContent ?? "";

async function openWithKeyboard(user: ReturnType<typeof userEvent.setup>, name: string | RegExp = "Safra padrão") {
  screen.getByRole("button", { name }).focus();
  await user.keyboard("{Enter}");
  return screen.findByRole("menu");
}

describe("DefaultHarvestMenu while the list is not loaded (app-shell.md 3.3)", () => {
  afterEach(() => {
    for (const settle of pendingAnswers.splice(0)) settle("ok");
  });

  it("keeps a stored safra when Enter, Space or a click on Todas comes while the list loads, then offers the list in place", async () => {
    const answer = later();
    serveInTurn(answer.promise);
    setDefaultHarvestId(scope, soy.id);
    const user = userEvent.setup();
    renderInCompany(<DefaultHarvestMenu />, { company, userId: USER });

    expect(screen.getByTestId("default-harvest-dot")).toBeInTheDocument();
    const menu = await openWithKeyboard(user);
    const all = screen.getByRole("menuitemradio", { name: "Todas as safras" });
    expect(all).toHaveAttribute("aria-disabled", "true");
    expect(all).toHaveAttribute("aria-checked", "false");
    expect(menu).toHaveFocus();
    expect(screen.getByRole("status")).toHaveTextContent("Carregando…");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);

    await user.keyboard("{Enter}");
    await user.keyboard(" ");
    await user.click(all);

    expect(getDefaultHarvestId(scope)).toBe(soy.id);
    expect(screen.getByRole("menu")).toBeInTheDocument();
    expect(announced()).toBe("");

    answer.settle("ok");
    expect(await screen.findByRole("menuitemradio", { name: /Soja 2025\/26/ })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByRole("menuitemradio", { name: "Todas as safras" })).not.toHaveAttribute("aria-disabled");
    expect(screen.getByRole("menu")).toHaveFocus();
    await user.keyboard("{ArrowDown}");
    expect(screen.getByRole("menuitemradio", { name: "Todas as safras" })).toHaveFocus();
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
    await user.keyboard("{Escape}");
    expect(screen.getByRole("button", { name: "Safra padrão: Soja 2025/26" })).toHaveFocus();
    expect(getDefaultHarvestId(scope)).toBe(soy.id);
  });

  it("in error offers only the retry, focused; Todas cannot be chosen; retrying shows loading with focus on the menu", async () => {
    const second = later();
    serveInTurn("fail", second.promise, "ok");
    setDefaultHarvestId(scope, soy.id);
    const user = userEvent.setup();
    renderInCompany(<DefaultHarvestMenu />, { company, userId: USER });

    await user.click(screen.getByRole("button", { name: "Safra padrão" }));
    const retry = await screen.findByRole("menuitem", { name: "Não foi possível carregar. Tentar de novo." });
    await waitFor(() => expect(retry).toHaveFocus());
    const all = screen.getByRole("menuitemradio", { name: "Todas as safras" });
    expect(all).toHaveAttribute("aria-disabled", "true");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);

    await user.keyboard("{ArrowUp}");
    expect(retry).toHaveFocus();
    await user.click(all);
    expect(getDefaultHarvestId(scope)).toBe(soy.id);
    expect(screen.getByRole("menu")).toBeInTheDocument();

    retry.focus();
    await user.keyboard("{Enter}");
    expect(screen.getByRole("status")).toHaveTextContent("Carregando…");
    expect(screen.queryByRole("menuitem", { name: /Tentar de novo/ })).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("menu")).toHaveFocus());

    second.settle("fail");
    const again = await screen.findByRole("menuitem", { name: /Tentar de novo/ });
    await waitFor(() => expect(again).toHaveFocus());

    await user.keyboard("{Enter}");
    expect(await screen.findByRole("menuitemradio", { name: /Soja 2025\/26/ })).toHaveAttribute("aria-checked", "true");
    expect(getDefaultHarvestId(scope)).toBe(soy.id);
    expect(announced()).toBe("");
  });

  it("moves focus to the retry when the failure arrives with the menu open", async () => {
    const answer = later();
    serveInTurn(answer.promise);
    const user = userEvent.setup();
    renderInCompany(<DefaultHarvestMenu />, { company, userId: USER });

    const menu = await openWithKeyboard(user);
    expect(menu).toHaveFocus();
    answer.settle("fail");

    const retry = await screen.findByRole("menuitem", { name: /Tentar de novo/ });
    await waitFor(() => expect(retry).toHaveFocus());
  });

  it("when empty, keeps Todas checked and enabled, says there is no safra, and choosing Todas changes nothing", async () => {
    serveInTurn("empty");
    const user = userEvent.setup();
    renderInCompany(<DefaultHarvestMenu />, { company, userId: USER });

    await user.click(screen.getByRole("button", { name: "Safra padrão" }));
    expect(await screen.findByText("Nenhuma safra cadastrada.")).toBeInTheDocument();
    const all = screen.getByRole("menuitemradio", { name: "Todas as safras" });
    expect(all).toHaveAttribute("aria-checked", "true");
    expect(all).not.toHaveAttribute("aria-disabled");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);

    await user.click(all);
    await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
    expect(getDefaultHarvestId(scope)).toBeNull();
  });
});
