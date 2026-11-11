import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { AsyncCombobox, type ComboboxOption } from "./async-combobox";
import { SEARCH_DEBOUNCE_MS } from "./search-input";

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
});

afterEach(() => {
  vi.useRealTimers();
});

const user = () => userEvent.setup({ advanceTimers: vi.advanceTimersByTime });

const JOANA: ComboboxOption = { value: "joana", label: "Joana" };
const ANA: ComboboxOption = { value: "ana", label: "Ana" };
const BETO: ComboboxOption = { value: "beto", label: "Beto" };

/** The server's answers by search text; `answered` is the search the list on screen belongs to. */
function Host({
  answers,
  answered,
  isLoading = false,
  isError = false,
}: {
  answers: Record<string, ComboboxOption[]>;
  answered: string;
  isLoading?: boolean;
  isError?: boolean;
}) {
  const [value, setValue] = useState<string | null>(null);
  const [asked, setAsked] = useState("");
  return (
    <>
      <label htmlFor="person">Pessoa</label>
      <AsyncCombobox
        id="person"
        value={value}
        selectedLabel={null}
        onChange={(option) => setValue(option?.value ?? null)}
        options={answers[answered] ?? []}
        onSearchChange={setAsked}
        isLoading={isLoading}
        isError={isError}
        isRefreshing={asked !== answered}
        placeholder="Escolha a pessoa"
        searchLabel="Buscar pessoa"
        emptyText="Ninguém encontrado."
        countText={(count) => `${count} pessoas`}
      />
      <output aria-label="escolhida">{value ?? "nenhuma"}</output>
    </>
  );
}

const ANSWERS = { "": [JOANA, ANA, BETO], ana: [ANA] };
const chosen = () => screen.getByLabelText("escolhida");

async function openAndType(text: string) {
  const u = user();
  await u.click(screen.getByRole("combobox", { name: "Pessoa" }));
  await u.type(screen.getByRole("combobox", { name: "Buscar pessoa" }), text);
  return u;
}

describe("AsyncCombobox, Enter while the search is still in flight", () => {
  it("does not pick anything on Enter before the debounce, then picks the server's first result", async () => {
    const view = render(<Host answers={ANSWERS} answered="" />);
    const u = await openAndType("ana");

    // Locally "ana" still matches Joana first: that stale list must never decide.
    await u.keyboard("{Enter}");
    expect(chosen()).toHaveTextContent("nenhuma");
    expect(screen.getByRole("listbox")).toHaveAttribute("aria-busy", "true");
    expect(screen.getByRole("status")).toBeInTheDocument();

    act(() => {
      vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS);
    });
    expect(chosen()).toHaveTextContent("nenhuma");

    view.rerender(<Host answers={ANSWERS} answered="ana" />);

    expect(chosen()).toHaveTextContent("ana");
    expect(chosen()).not.toHaveTextContent("joana");
  });

  it("keeps holding Enter while the request is running after the debounce", async () => {
    const view = render(<Host answers={ANSWERS} answered="" />);
    const u = await openAndType("ana");
    act(() => {
      vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS);
    });

    await u.keyboard("{Enter}");
    expect(chosen()).toHaveTextContent("nenhuma");
    expect(screen.getByRole("combobox", { name: "Buscar pessoa" })).toBeInTheDocument();

    view.rerender(<Host answers={ANSWERS} answered="ana" />);
    expect(chosen()).toHaveTextContent("ana");
  });

  it("holds Enter while the first load runs and picks the first loaded option", async () => {
    const view = render(<Host answers={ANSWERS} answered="" isLoading />);
    const u = user();
    await u.click(screen.getByRole("combobox", { name: "Pessoa" }));

    await u.keyboard("{Enter}");
    expect(chosen()).toHaveTextContent("nenhuma");

    view.rerender(<Host answers={ANSWERS} answered="" />);
    expect(chosen()).toHaveTextContent("joana");
  });

  it("forgets the held Enter when the person keeps typing", async () => {
    const view = render(<Host answers={{ ...ANSWERS, anab: [BETO] }} answered="" />);
    const u = await openAndType("ana");
    await u.keyboard("{Enter}");
    await u.keyboard("b");
    act(() => {
      vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS);
    });

    view.rerender(<Host answers={{ ...ANSWERS, anab: [BETO] }} answered="anab" />);

    expect(chosen()).toHaveTextContent("nenhuma");
  });

  it("forgets the held Enter when the search fails, even if the query recovers by itself", async () => {
    const view = render(<Host answers={ANSWERS} answered="" />);
    const u = await openAndType("ana");
    act(() => {
      vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS);
    });
    await u.keyboard("{Enter}");

    view.rerender(<Host answers={ANSWERS} answered="" isError />);
    view.rerender(<Host answers={ANSWERS} answered="ana" />);

    expect(chosen()).toHaveTextContent("nenhuma");
  });

  it("picks with Enter at once when the list already is the server's answer", async () => {
    render(<Host answers={ANSWERS} answered="" />);
    const u = user();
    await u.click(screen.getByRole("combobox", { name: "Pessoa" }));

    await u.keyboard("{ArrowDown}{Enter}");

    expect(chosen()).toHaveTextContent("ana");
  });
});

/** Like Host, but the answer comes by itself `latency` ms after the picker asks, as a real search would. */
function ServerHost({ latency }: { latency: number }) {
  const [value, setValue] = useState<string | null>(null);
  const [asked, setAsked] = useState("");
  const [answered, setAnswered] = useState("");
  const answers: Record<string, ComboboxOption[]> = {
    "": [JOANA, ANA, BETO],
    ana: [ANA, { value: "ana-filial", label: "Ana Filial" }],
  };
  return (
    <>
      <label htmlFor="person">Pessoa</label>
      <AsyncCombobox
        id="person"
        value={value}
        selectedLabel={null}
        onChange={(option) => setValue(option?.value ?? null)}
        options={answers[answered] ?? []}
        onSearchChange={(search) => {
          setAsked(search);
          setTimeout(() => setAnswered(search), latency);
        }}
        isRefreshing={asked !== answered}
        placeholder="Escolha a pessoa"
        searchLabel="Buscar pessoa"
        emptyText="Ninguém encontrado."
        countText={(count) => `${count} pessoas`}
      />
      <output aria-label="escolhida">{value ?? "nenhuma"}</output>
    </>
  );
}

describe("AsyncCombobox, a person typing and pressing Enter at any pace", () => {
  const cases = [0, 400, 1500].flatMap((latency) =>
    [0, 100, 250, 600].map((gap) => ({ latency, gap })),
  );

  it.each(cases)(
    "ends up with the server's first result (search latency $latency ms, Enter after $gap ms)",
    async ({ latency, gap }) => {
      render(<ServerHost latency={latency} />);
      const u = user();
      await u.click(screen.getByRole("combobox", { name: "Pessoa" }));
      await u.type(screen.getByRole("combobox", { name: "Buscar pessoa" }), "ana");
      act(() => {
        vi.advanceTimersByTime(gap);
      });

      await u.keyboard("{Enter}");
      act(() => {
        vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS + latency + 50);
      });

      expect(chosen()).toHaveTextContent("ana");
      expect(chosen()).not.toHaveTextContent("joana");
    },
  );
});
