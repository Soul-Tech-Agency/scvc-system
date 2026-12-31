import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeAll, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setCoarsePointer } from "@/test/match-media";
import { renderInCompany } from "@/test/render";

import type { Card, Catalog, Formula, MetricLeaf } from "../../api/types";
import type { Board } from "../../lib/references";
import { isApiError } from "@/lib/api/api-error";
import { useLiveResult } from "../../lib/use-live-result";
import type { Readable } from "../../lib/validation";
import { aCard, aCatalog, BALANCE, cardId, IDS, PAYABLE, RECEIVABLE } from "../../test/dashboard-factories";
import { fakeDashboard } from "../../test/dashboard-server";
import { CardPreview } from "../card-preview";
import { FormulaBar, type FormulaBarProps } from "./formula-bar";

const CASH: Formula = { op: "sub", args: [{ op: "add", args: [BALANCE, RECEIVABLE] }, PAYABLE] };
const ALL: Readable = { accounts: true, products: true, harvests: true };
const stock = (params: MetricLeaf["params"] = {}): MetricLeaf => ({
  metric: "inventory.stock",
  params: { product_id: IDS.soy, owner: "company", harvest: "current", unit: "sc", ...params },
});

beforeAll(() => {
  Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => new DOMRect();
});

function BarWithResult({ onChange, ...props }: FormulaBarProps) {
  const [read, setRead] = useState(props.formula);
  const live = useLiveResult(read, "auto", props.board);
  return (
    <>
      <FormulaBar
        {...props}
        refusal={isApiError(live.error) ? live.error.message : null}
        onChange={(next, text) => {
          setRead(next);
          live.ask(next);
          onChange(next, text);
        }}
      />
      <CardPreview
        card={live.formula && aCard(1, { formula: live.formula })}
        value={live.value}
        catalog={props.catalog}
        cards={props.board?.cards}
        updating={live.updating}
        problem={null}
        onRetry={live.retry}
      />
    </>
  );
}

function open(formula: Formula | null = null, props: { catalog?: Catalog; readable?: Readable; submitted?: boolean; board?: Board } = {}) {
  const fake = fakeDashboard();
  const onChange = vi.fn<(formula: Formula | null) => void>();
  const user = userEvent.setup();
  const bar = (submitted: boolean, board = props.board) => (
    <BarWithResult
      formula={formula}
      catalog={props.catalog ?? aCatalog()}
      readable={props.readable ?? ALL}
      board={board}
      submitted={submitted}
      onChange={(next) => onChange(next)}
    />
  );
  const view = renderInCompany(bar(props.submitted ?? false));
  return { fake, onChange, user, submit: () => view.rerender(bar(true)), change: ({ board }: { board: Board }) => view.rerender(bar(false, board)) };
}

const field = () => screen.getByRole("textbox", { name: "Fórmula" });
const figure = (name: string) => within(field()).getByRole("img", { name });
const optionNames = () => screen.getAllByRole("option").map((option) => option.textContent);
const press = (key: string, init = {}) => fireEvent.keyDown(field(), { key, ...init });
const paste = (text: string, html = "") =>
  fireEvent.paste(field(), {
    clipboardData: { getData: (type: string) => (type === "text/html" ? html : text), types: ["text/plain"], files: [], items: [] },
  });
const formulasAsked = (fake: ReturnType<typeof fakeDashboard>) =>
  fake.callsTo("preview").map((call) => (call.body as { card: Card }).card.formula);
const result = () => screen.getByRole("region", { name: "Prévia do card" });

describe("FormulaBar", () => {
  it("lists the names that have what was typed, and writes the one chosen with the keyboard (AC-87, AC-96)", async () => {
    const { onChange } = open();
    paste("a");
    paste(" receber");
    expect(optionNames()).toEqual(["A receber em aberto R$", "Vencidos a receber R$"]);
    expect(press("Escape")).toBe(false);
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    expect(field()).toHaveTextContent("=a receber");
    press("z", { ctrlKey: true });
    expect(field()).toHaveTextContent(/^=$/);

    paste("em aberto");
    expect(optionNames()).toEqual(["A receber em aberto R$", "A pagar em aberto R$"]);
    const [first, second] = screen.getAllByRole("option");
    expect(field()).toHaveAttribute("aria-activedescendant", first.id);
    expect(second).toHaveAttribute("aria-posinset", "2");
    expect(second).toHaveAttribute("aria-setsize", "2");
    expect(screen.getByText("Escolha o número, a função ou o card. 2 opções")).toHaveAttribute("role", "status");
    expect(await seriousAxeViolations()).toEqual([]);

    press("ArrowDown");
    expect(field()).toHaveAttribute("aria-activedescendant", second.id);
    press("Enter");
    expect(figure("A pagar em aberto")).toBeInTheDocument();
    expect(onChange).toHaveBeenLastCalledWith(PAYABLE);
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    expect(screen.getByText("A pagar em aberto", { selector: "[role=status]" })).toBeInTheDocument();
  });

  it("reads what is typed key by key", async () => {
    const { user, onChange } = open();
    await user.tab();
    expect(field()).toHaveFocus();
    await waitFor(() => expect(document.getSelection()?.anchorOffset).toBe(1));
    await user.keyboard("2+3");
    await waitFor(() => expect(onChange).toHaveBeenLastCalledWith({ op: "add", args: [{ const: "2" }, { const: "3" }] }));
  });

  it("opens the list by a button, for a touch too, and asks for the product and the harvest (AC-87)", async () => {
    setCoarsePointer(true);
    const { user, onChange } = open();
    await user.click(screen.getByRole("button", { name: "Número" }));
    expect(field()).not.toHaveFocus();
    expect(screen.getAllByRole("option")).toHaveLength(aCatalog().metrics.length + 8);
    await user.click(screen.getByRole("option", { name: "Estoque sc" }));
    expect(screen.getByRole("listbox", { name: "Escolha o produto" })).toBeInTheDocument();
    await user.click(screen.getByRole("option", { name: "Soja sc" }));
    expect(optionNames()).toEqual([
      "Todas as safras em andamento ",
      "Safra atual, 1ª safra (verão) ",
      "Safra atual, 2ª safra (safrinha) ",
      "Safra atual, 3ª safra ",
      "Safra atual, Sem tipo ",
      "Soja 2026/27 01/09/2026 a 31/08/2027 · 1ª safra",
      "Soja 2025/26 01/09/2025 a 31/08/2026 · 1ª safra",
    ]);
    await user.click(screen.getByRole("option", { name: "Safra atual, Sem tipo" }));
    expect(figure("Estoque · Soja · safra atual, sem tipo de safra")).toBeInTheDocument();
    expect(onChange).toHaveBeenLastCalledWith(stock({ season: "none" }));
  });

  it("finds a product by typing its name after the metric, and never offers all the harvests in a longer formula", async () => {
    const { onChange } = open({ const: "2" });
    paste("*estoque");
    press("Enter");
    paste("soj");
    expect(optionNames()).toEqual(["Soja sc"]);
    press("Enter");
    expect(optionNames()).not.toContain("Todas as safras em andamento ");
    press("Enter");
    expect(onChange).toHaveBeenLastCalledWith({ op: "mul", args: [{ const: "2" }, stock({ season: "first" })] });
  });

  it("shows the result half a second after the last change, once, and keeps the last one while the text can't be read (AC-88)", async () => {
    const { fake } = open();
    fake.preview = () => ({ value: "77000.00" });
    paste("[Saldo das contas]+[A receber em aberto]");
    paste("-[A pagar em aberto]");
    expect(fake.callsTo("preview")).toHaveLength(0);
    expect(await within(result()).findByText("R$ 77.000,00")).toBeInTheDocument();
    expect(formulasAsked(fake)).toEqual([CASH]);
    expect(screen.getByText("Prévia: R$ 77.000,00")).toHaveAttribute("role", "status");

    paste("+");
    expect(screen.queryByText("Prévia: R$ 77.000,00")).not.toBeInTheDocument();
    expect(await screen.findByText("Falta um número depois de +.")).toBeInTheDocument();
    expect(formulasAsked(fake)).toEqual([CASH]);
  });

  it("never lets an older answer replace a newer one (AC-88)", async () => {
    const { fake } = open({ const: "1" });
    fake.preview = (card) => ({ value: card && "const" in card.formula ? `${card.formula.const}.00` : "0.00" });
    const releaseOlder = fake.hold("preview");
    await waitFor(() => expect(fake.callsTo("preview")).toHaveLength(1));
    const releaseNewer = fake.hold("preview");
    paste("2");
    await waitFor(() => expect(fake.callsTo("preview")).toHaveLength(2));
    releaseNewer();
    expect(await within(result()).findByText("R$ 12,00")).toBeInTheDocument();
    await act(async () => {
      releaseOlder();
      await new Promise((resolve) => setTimeout(resolve, 50));
    });
    expect(within(result()).getByText("R$ 12,00")).toBeInTheDocument();
  });

  it("underlines the first problem, ties it to the field and takes the cursor there (AC-90)", async () => {
    const { user, onChange } = open();
    paste("2+*3");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    const message = await screen.findByRole("alert");
    expect(message).toHaveTextContent("Falta um número depois de +.");
    await waitFor(() => expect(field()).toHaveAttribute("aria-invalid", "true"));
    expect(field()).toHaveAttribute("aria-describedby", message.id);
    expect(field().querySelector("[data-formula-error]")).toHaveTextContent(/^\+$/);
    expect(onChange).toHaveBeenLastCalledWith(null);
    expect(await seriousAxeViolations()).toEqual([]);

    await user.click(screen.getByRole("button", { name: "Ir para o erro" }));
    expect(field()).toHaveFocus();
    paste("5");
    expect(field()).toHaveTextContent("=2+5*3");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(field()).not.toHaveAttribute("aria-invalid");
  });

  it("shows no problem in a new formula until it is submitted", () => {
    const { submit } = open();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    submit();
    expect(screen.getByRole("alert")).toHaveTextContent("Falta um número depois de =.");
  });

  it("shows the server's message when it refuses the formula", async () => {
    const { fake } = open();
    fake.fail("preview", { status: 422, code: "invalid", message: "Este produto não tem safra.", field: "card/formula" });
    paste("1");
    expect(await screen.findByRole("alert")).toHaveTextContent("Este produto não tem safra.");
    expect(screen.queryByRole("button", { name: "Ir para o erro" })).not.toBeInTheDocument();
  });

  it("shows a division by zero as a result, not as a problem (AC-91)", async () => {
    const { fake, onChange } = open();
    fake.preview = () => ({ state: "division_by_zero", value: null, unit: null });
    paste("1/0");
    expect(onChange).toHaveBeenLastCalledWith({ op: "div", args: [{ const: "1" }, { const: "0" }] });
    expect(await within(result()).findByText("Divisão por zero.")).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("warns of mixed units and still gives the formula (AC-92)", async () => {
    const { fake, onChange } = open();
    fake.preview = () => ({ unit: "none", warnings: [{ code: "mixed_units", units: ["brl", "none"] }] });
    paste("[Saldo das contas]+1");
    expect(await screen.findByText(/combina unidades diferentes/)).toBeInTheDocument();
    expect(onChange).toHaveBeenLastCalledWith({ op: "add", args: [BALANCE, { const: "1" }] });
  });

  it("names a figure without permission, never what it hides, and keeps the rest editable (AC-93)", async () => {
    const catalog = aCatalog({ products: [], harvests: [] });
    catalog.metrics = catalog.metrics.filter((metric) => metric.id !== "inventory.stock");
    const { onChange, user } = open(stock({ season: "first" }), {
      catalog,
      readable: { accounts: true, products: false, harvests: false },
    });
    const chip = figure("Estoque · nome oculto · safra atual, 1ª safra · sem permissão");
    expect(chip).toHaveAttribute("title", expect.stringContaining("Você não tem permissão para ver este nome."));
    await user.click(screen.getByRole("button", { name: "Detalhes do número" }));
    expect(screen.getByText("Você não pode ver este dado agora.")).toBeInTheDocument();
    paste("*2");
    expect(onChange).toHaveBeenLastCalledWith({ op: "mul", args: [stock({ season: "first" }), { const: "2" }] });
    paste("+estoque");
    expect(screen.queryByRole("option")).not.toBeInTheDocument();
    expect(screen.getByText("Nenhum número encontrado.")).toBeInTheDocument();
  });

  it("opens a stored formula as text and gives the same tree back when a change is undone (AC-94)", async () => {
    const nested: Formula = { op: "add", args: [{ op: "add", args: [BALANCE, { const: "1" }] }, { const: "2.50" }] };
    const { onChange, fake } = open(nested);
    expect(field()).toHaveTextContent("=(Saldo das contas+1)+2,50");
    expect(onChange).not.toHaveBeenCalled();
    await waitFor(() => expect(formulasAsked(fake)).toEqual([nested]));
    paste("0");
    expect(onChange).toHaveBeenLastCalledWith({ op: "add", args: [{ op: "add", args: [BALANCE, { const: "1" }] }, { const: "2.500" }] });
    press("z", { ctrlKey: true });
    expect(onChange.mock.lastCall?.[0]).toBe(nested);
    press("y", { ctrlKey: true });
    expect(field()).toHaveTextContent("=(Saldo das contas+1)+2,500");
  });

  it("marks a product removed since, without a problem that blocks it (AC-95)", () => {
    open(stock({ product_id: IDS.gone, season: "first" }), { submitted: true });
    expect(figure("Estoque · não encontrado · safra atual, 1ª safra")).toHaveAttribute("data-problem", "gone");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("changes a figure's filters with today's fields and rewrites the text", async () => {
    const { user, onChange } = open({ op: "mul", args: [stock({ season: "first" }), { const: "2" }] });
    expect(screen.queryByRole("button", { name: "Detalhes do número" })).not.toBeInTheDocument();
    await user.click(figure("Estoque · Soja · safra atual, 1ª safra"));
    await user.click(screen.getByRole("button", { name: "Detalhes do número" }));
    await user.click(screen.getByRole("combobox", { name: "Unidade" }));
    await user.click(await screen.findByRole("option", { name: "Quilos (kg)" }));
    expect(figure("Estoque · Soja · safra atual, 1ª safra · em quilos")).toBeInTheDocument();
    await user.click(screen.getByRole("combobox", { name: "De quem é o estoque" }));
    await user.click(await screen.findByRole("option", { name: "De terceiros" }));
    expect(figure("Estoque · Soja · safra atual, 1ª safra · de terceiros · em quilos")).toBeInTheDocument();
    expect(onChange).toHaveBeenLastCalledWith({
      op: "mul",
      args: [stock({ season: "first", unit: "kg", owner: "third_parties" }), { const: "2" }],
    });
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("asks for the harvest type when a second number comes, at the figure (AC-90)", async () => {
    const { user, onChange } = open(stock());
    paste("*2");
    expect(await screen.findByRole("alert")).toHaveTextContent("Escolha o tipo de safra para Soja.");
    await user.click(screen.getByRole("button", { name: "Ir para o erro" }));
    await user.click(screen.getByRole("button", { name: "Detalhes do número" }));
    await user.click(screen.getByRole("combobox", { name: "Tipo da safra" }));
    await user.click(await screen.findByRole("option", { name: "3ª safra" }));
    expect(onChange).toHaveBeenLastCalledWith({ op: "mul", args: [stock({ season: "third" }), { const: "2" }] });
  });

  it("pastes plain text only, on one line, with known names as figures", () => {
    const { onChange } = open();
    paste("= [Saldo das contas]\n\u200b* 2", '<b onclick="x()">[A pagar em aberto]</b>');
    expect(field()).toHaveTextContent("=Saldo das contas * 2");
    expect(figure("Saldo das contas")).toBeInTheDocument();
    expect(field().querySelector("b")).toBeNull();
    expect(onChange).toHaveBeenLastCalledWith({ op: "mul", args: [BALANCE, { const: "2" }] });
  });

  it("blocks while a due date in the filters is not valid, also after they close, and recovers", async () => {
    const { user, onChange, fake } = open({ op: "mul", args: [RECEIVABLE, { const: "2" }] });
    expect(await within(result()).findByText("R$ 182.340,55")).toBeInTheDocument();
    await user.click(figure("A receber em aberto"));
    await user.click(screen.getByRole("button", { name: "Detalhes do número" }));
    const due = screen.getByRole("textbox", { name: /Vencimento até/ });
    await user.type(due, "31022026");
    expect(due).toHaveValue("31/02/2026");
    expect(onChange).toHaveBeenLastCalledWith(null);
    expect(result()).toHaveTextContent("Preencha o que falta para ver o resultado.");
    await user.click(screen.getByRole("button", { name: "Detalhes do número" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Data inválida. Use dd/mm/aaaa.");
    expect(figure("A receber em aberto · até 31/02/2026")).toBeInTheDocument();
    expect(fake.callsTo("preview")).toHaveLength(1);

    await user.click(screen.getByRole("button", { name: "Detalhes do número" }));
    await user.clear(screen.getByRole("textbox", { name: /Vencimento até/ }));
    await user.type(screen.getByRole("textbox", { name: /Vencimento até/ }), "31122026");
    expect(onChange).toHaveBeenLastCalledWith({
      op: "mul",
      args: [{ ...RECEIVABLE, params: { due_until: "2026-12-31" } }, { const: "2" }],
    });
  });

  it("blocks when the filters go to the current harvest without a type", async () => {
    const fixed = stock({ harvest: IDS.soyPast });
    const { user, onChange } = open({ op: "mul", args: [fixed, { const: "2" }] });
    await user.click(figure("Estoque · Soja · Soja 2025/26"));
    await user.click(screen.getByRole("button", { name: "Detalhes do número" }));
    await user.click(screen.getByRole("combobox", { name: "Safra" }));
    await user.click(await screen.findByRole("option", { name: /^Safra atual/ }));
    expect(onChange).toHaveBeenLastCalledWith(null);
    await user.click(screen.getByRole("button", { name: "Detalhes do número" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Escolha o tipo de safra para Soja.");
  });

  it("closes the list on a touch by a press outside or on its button, and shows the problem when submitted", async () => {
    setCoarsePointer(true);
    const { user, submit } = open();
    const button = screen.getByRole("button", { name: "Número" });
    await user.click(button);
    expect(button).toHaveAttribute("aria-expanded", "true");
    await user.click(button);
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    await user.click(button);
    submit();
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent("Falta um número depois de =.");
    await user.click(button);
    expect(screen.getByRole("alert")).toBeInTheDocument();
    expect(screen.getByRole("listbox")).toBeInTheDocument();
    await user.click(document.body);
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
  });

  it("replaces what is selected with the figure chosen", async () => {
    const { user, onChange } = open({ op: "add", args: [BALANCE, { const: "1" }] });
    await user.click(figure("Saldo das contas"));
    await user.click(screen.getByRole("button", { name: "Número" }));
    await user.click(screen.getByRole("option", { name: "A pagar em aberto R$" }));
    expect(onChange).toHaveBeenLastCalledWith({ op: "add", args: [PAYABLE, { const: "1" }] });
  });

  it("leaves the field with Tab, closing the list and changing nothing", async () => {
    const { user } = open();
    act(() => field().focus());
    paste("saldo");
    expect(screen.getByRole("listbox")).toBeInTheDocument();
    await user.tab();
    expect(screen.getByRole("button", { name: "Número" })).toHaveFocus();
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    expect(field()).toHaveTextContent("=saldo");
  });

  it("never picks with the Enter that ends a composition", () => {
    const { onChange } = open();
    paste("pagar");
    fireEvent.compositionStart(field());
    press("Enter", { isComposing: true });
    expect(screen.getByRole("listbox")).toBeInTheDocument();
    expect(onChange).toHaveBeenLastCalledWith(null);
    fireEvent.compositionEnd(field());
  });

  it("suggests a function with its help, then shows its arguments with the current one marked", async () => {
    const { onChange, fake } = open();
    paste("med");
    expect(optionNames()).toEqual(["MÉDIA Soma os números e divide por quantos são."]);
    press("Enter");
    expect(field()).toHaveTextContent(/^=MÉDIA\($/);
    const current = () => field().closest(".relative")?.querySelector("strong")?.textContent;
    expect(current()).toBe("número 1");
    expect(screen.getByText("MÉDIA: número 1")).toHaveAttribute("role", "status");
    paste("[Saldo das contas];");
    expect(current()).toBe("número 2");
    expect(screen.getByText("MÉDIA: número 2")).toHaveAttribute("role", "status");
    paste("4");
    expect(await seriousAxeViolations()).toEqual([]);
    paste(")");
    expect(current()).toBeUndefined();
    const average: Formula = { fn: "avg", args: [BALANCE, { const: "4" }] };
    expect(onChange).toHaveBeenLastCalledWith(average);
    await waitFor(() => expect(formulasAsked(fake)).toEqual([average]));
    expect(await within(result()).findByText("=MÉDIA([Saldo das contas];4)")).toBeInTheDocument();
  });

  it("keeps the parenthesis that is already there when a function is chosen", async () => {
    const { onChange, user } = open();
    paste("ma(3;4)");
    await user.click(await screen.findByRole("button", { name: "Ir para o erro" }));
    await user.click(screen.getByRole("button", { name: "Número" }));
    expect(optionNames()[0]).toMatch(/^MÁXIMO/);
    press("Enter");
    expect(field()).toHaveTextContent("=MÁXIMO(3;4)");
    expect(onChange).toHaveBeenLastCalledWith({ fn: "max", args: [{ const: "3" }, { const: "4" }] });
  });

  it("uses another card, sends its unsaved change to the preview, and shows its title (AC-105)", async () => {
    const used = aCard(1, { title: "Caixa", formula: PAYABLE });
    const board = { cardId: cardId(9), cards: [used, aCard(2, { title: "Volta", formula: { card: cardId(9) } }), aCard(9)], unsaved: [used.id] };
    const { onChange, fake } = open(null, { board });
    paste("card");
    expect(optionNames()).toEqual(["Card: Caixa "]);
    press("Enter");
    expect(figure("Card: Caixa")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Detalhes do número" })).not.toBeInTheDocument();
    paste("/2");
    const half: Formula = { op: "div", args: [{ card: used.id }, { const: "2" }] };
    expect(onChange).toHaveBeenLastCalledWith(half);
    await waitFor(() => expect(formulasAsked(fake)).toEqual([half]));
    expect(fake.callsTo("preview")[0].body).toMatchObject({ card: { id: cardId(9) }, uses: [used] });
    expect(await within(result()).findByText("=[Card: Caixa]/2")).toBeInTheDocument();
    paste("+[Card: Volta]");
    expect(await screen.findByText("Este card já usa Volta. Um não pode depender do outro.")).toBeInTheDocument();
    expect(onChange).toHaveBeenLastCalledWith(null);
  });

  it("asks for a new result when an unsaved card that it uses changes", async () => {
    const boardWith = (formula: Formula): Board => {
      const used = aCard(1, { title: "Caixa", formula });
      return { cardId: cardId(9), cards: [used, aCard(9)], unsaved: [used.id] };
    };
    const { fake, change } = open({ card: cardId(1) }, { board: boardWith(PAYABLE) });
    await waitFor(() => expect(fake.callsTo("preview")).toHaveLength(1));
    change({ board: boardWith(RECEIVABLE) });
    await waitFor(() => expect(fake.callsTo("preview")).toHaveLength(2));
    expect(fake.callsTo("preview")[1].body).toMatchObject({ uses: [{ formula: RECEIVABLE }] });
  });

  it("keeps the card of a repeated or untitled one that is cut and pasted, and never guesses from its text", () => {
    const cards = [aCard(1, { title: "Caixa" }), aCard(2, { title: "Caixa" }), aCard(3, { title: "" }), aCard(4, { title: " " })];
    const formula: Formula = { op: "add", args: [{ card: cardId(2) }, { card: cardId(4) }] };
    const { onChange } = open(formula, { board: { cardId: cardId(9), cards } });
    const copied: Record<string, string> = {};
    const setData = (type: string, value: string) => void (copied[type] = value);
    press("a", { ctrlKey: true });
    fireEvent.cut(field(), { clipboardData: { setData, clearData: () => undefined } });
    expect(copied["text/plain"]).toBe("=[Card: Caixa (posição 2)]+[Card: sem título (posição 4)]");
    expect(field()).toHaveTextContent(/^$/);
    paste(copied["text/plain"]);
    expect(onChange).toHaveBeenLastCalledWith(formula);
    paste("+[Card: Caixa (posição 1)]");
    expect(onChange).toHaveBeenLastCalledWith(null);
    expect(within(field()).getAllByRole("img")).toHaveLength(2);
  });

  it("says that the card used was removed", async () => {
    const { fake } = open({ card: cardId(3) }, { board: { cardId: cardId(9), cards: [] } });
    expect(figure("Card: não encontrado")).toHaveAttribute("data-problem", "gone");
    paste("+1");
    expect(await within(result()).findByText("O card usado nesta fórmula foi removido.")).toBeInTheDocument();
  });

  it("copies a figure as its name, without its ids", async () => {
    const { user } = open(stock({ season: "first" }));
    await user.click(figure("Estoque · Soja · safra atual, 1ª safra"));
    const copied: Record<string, string> = {};
    const setData = (type: string, value: string) => void (copied[type] = value);
    fireEvent.copy(field(), { clipboardData: { setData, clearData: () => undefined } });
    expect(copied["text/plain"]).toBe("[Estoque · Soja · safra atual, 1ª safra]");
    expect(copied["text/html"]).toContain("Estoque");
    expect(copied["text/html"]).not.toContain(IDS.soy);
  });

  it("keeps Enter from breaking the line and leaves Escape to the page when no list is open", () => {
    open({ const: "1" });
    expect(press("Enter")).toBe(false);
    expect(field()).toHaveTextContent(/^=1$/);
    expect(press("Escape")).toBe(true);
  });
});
