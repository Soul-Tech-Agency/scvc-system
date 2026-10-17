import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { SearchInput } from "./search-input";

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
});

afterEach(() => {
  vi.useRealTimers();
});

const user = () => userEvent.setup({ advanceTimers: vi.advanceTimersByTime });

function Controlled({ onSearch, initial = "" }: { onSearch: (value: string) => void; initial?: string }) {
  const [value, setValue] = useState(initial);
  return (
    <>
      <SearchInput
        value={value}
        onSearch={(next) => {
          setValue(next);
          onSearch(next);
        }}
        label="Buscar parceiros"
        placeholder="Buscar por nome ou documento"
      />
      <button type="button" onClick={() => setValue("")}>
        Limpar filtros
      </button>
    </>
  );
}

describe("SearchInput", () => {
  it("is a labelled search region with a hint as placeholder", () => {
    render(<Controlled onSearch={vi.fn()} />);

    expect(screen.getByRole("search", { name: "Buscar parceiros" })).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Buscar parceiros" })).toHaveAttribute(
      "placeholder",
      "Buscar por nome ou documento",
    );
  });

  it("searches 300 ms after typing stops", async () => {
    const onSearch = vi.fn();
    render(<Controlled onSearch={onSearch} />);

    await user().type(screen.getByRole("textbox"), "joao");
    expect(onSearch).not.toHaveBeenCalled();

    act(() => {
      vi.advanceTimersByTime(300);
    });
    expect(onSearch).toHaveBeenCalledTimes(1);
    expect(onSearch).toHaveBeenCalledWith("joao");
  });

  it("searches at once on Enter", async () => {
    const onSearch = vi.fn();
    render(<Controlled onSearch={onSearch} />);

    await user().type(screen.getByRole("textbox"), "joao{Enter}");

    expect(onSearch).toHaveBeenCalledWith("joao");
    act(() => {
      vi.advanceTimersByTime(300);
    });
    expect(onSearch).toHaveBeenCalledTimes(1);
  });

  it("clears with its button and returns focus to the field", async () => {
    const onSearch = vi.fn();
    render(<Controlled onSearch={onSearch} initial="joao" />);

    await user().click(screen.getByRole("button", { name: "Limpar busca" }));

    expect(onSearch).toHaveBeenCalledWith("");
    expect(screen.getByRole("textbox")).toHaveValue("");
    expect(screen.getByRole("textbox")).toHaveFocus();
    expect(screen.queryByRole("button", { name: "Limpar busca" })).not.toBeInTheDocument();
  });

  it("follows the URL when the filters are cleared elsewhere", async () => {
    render(<Controlled onSearch={vi.fn()} initial="joao" />);

    await user().click(screen.getByRole("button", { name: "Limpar filtros" }));

    expect(screen.getByRole("textbox")).toHaveValue("");
  });
});

describe("SearchInput, edge cases", () => {
  it("sends one search for a burst of typing, with the whole text", async () => {
    const onSearch = vi.fn();
    render(<Controlled onSearch={onSearch} />);

    await user().type(screen.getByRole("textbox"), "joao silva");
    act(() => {
      vi.advanceTimersByTime(150);
    });
    expect(onSearch).not.toHaveBeenCalled();
    act(() => {
      vi.advanceTimersByTime(200);
    });

    expect(onSearch).toHaveBeenCalledTimes(1);
    expect(onSearch).toHaveBeenCalledWith("joao silva");
  });

  it("restarts the wait on every key", async () => {
    const onSearch = vi.fn();
    render(<Controlled onSearch={onSearch} />);
    const box = screen.getByRole("textbox");

    await user().type(box, "jo");
    act(() => {
      vi.advanceTimersByTime(200);
    });
    await user().type(box, "ao");
    act(() => {
      vi.advanceTimersByTime(200);
    });
    expect(onSearch).not.toHaveBeenCalled();
    act(() => {
      vi.advanceTimersByTime(100);
    });

    expect(onSearch).toHaveBeenCalledExactlyOnceWith("joao");
  });

  it("does not search after the screen is left", async () => {
    const onSearch = vi.fn();
    const { unmount } = render(<Controlled onSearch={onSearch} />);
    await user().type(screen.getByRole("textbox"), "joao");

    unmount();
    act(() => {
      vi.advanceTimersByTime(1000);
    });

    expect(onSearch).not.toHaveBeenCalled();
  });

  it("cancels the pending search when the clear button is pressed", async () => {
    const onSearch = vi.fn();
    render(<Controlled onSearch={onSearch} />);
    await user().type(screen.getByRole("textbox"), "joao");

    await user().click(screen.getByRole("button", { name: "Limpar busca" }));
    act(() => {
      vi.advanceTimersByTime(1000);
    });

    expect(onSearch).toHaveBeenCalledExactlyOnceWith("");
  });

  it("does not take Enter as a form submit", async () => {
    const onSubmit = vi.fn((event: { preventDefault: () => void }) => event.preventDefault());
    render(
      <form onSubmit={onSubmit}>
        <Controlled onSearch={vi.fn()} />
      </form>,
    );

    await user().type(screen.getByRole("textbox"), "joao{Enter}");

    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("shows the clear button only when there is text and names the box and the button apart", async () => {
    render(<Controlled onSearch={vi.fn()} />);
    expect(screen.queryByRole("button", { name: "Limpar busca" })).not.toBeInTheDocument();

    await user().type(screen.getByRole("textbox"), "j");

    expect(screen.getByRole("button", { name: "Limpar busca" })).toBeInTheDocument();
  });

  it("sends the search trimmed, with control characters as single spaces", async () => {
    const onSearch = vi.fn();
    render(<Controlled onSearch={onSearch} />);
    const box = screen.getByRole("textbox");

    await user().click(box);
    await user().paste("  João\tSilva\u0000 da  Costa  ");
    await user().keyboard("{Enter}");

    expect(onSearch).toHaveBeenCalledExactlyOnceWith("João Silva da Costa");
  });

  it("takes at most 200 characters", async () => {
    const onSearch = vi.fn();
    render(<Controlled onSearch={onSearch} />);
    const box = screen.getByRole("textbox");

    expect(box).toHaveAttribute("maxLength", "200");
    await user().click(box);
    await user().paste("a".repeat(250));
    await user().keyboard("{Enter}");

    expect(onSearch).toHaveBeenCalledExactlyOnceWith("a".repeat(200));
  });

  it("sends a blank search as no search", async () => {
    const onSearch = vi.fn();
    render(<Controlled onSearch={onSearch} initial="joao" />);
    const box = screen.getByRole("textbox");

    await user().clear(box);
    await user().type(box, "   ");
    act(() => {
      vi.advanceTimersByTime(300);
    });

    expect(onSearch).toHaveBeenCalledExactlyOnceWith("");
  });

  it("does not search again when only spaces were added", async () => {
    const onSearch = vi.fn();
    render(<Controlled onSearch={onSearch} initial="joao" />);

    await user().type(screen.getByRole("textbox"), "  ");
    act(() => {
      vi.advanceTimersByTime(300);
    });

    expect(onSearch).not.toHaveBeenCalled();
  });

  it("searches only on Enter in the Enter mode, with no wait while typing", async () => {
    const onSearch = vi.fn();
    render(
      <SearchInput
        value=""
        onSearch={onSearch}
        searchOn="enter"
        label="Buscar contratos"
        placeholder="Número do contrato"
      />,
    );
    const field = screen.getByRole("textbox", { name: "Buscar contratos" });

    await user().type(field, "004/2026");
    await act(async () => {
      vi.advanceTimersByTime(1_000);
    });
    expect(onSearch).not.toHaveBeenCalled();

    await user().keyboard("{Enter}");
    expect(onSearch).toHaveBeenCalledTimes(1);
    expect(onSearch).toHaveBeenCalledWith("004/2026");
  });

  it("clears at once in the Enter mode", async () => {
    const onSearch = vi.fn();
    render(
      <SearchInput
        value="004/2026"
        onSearch={onSearch}
        searchOn="enter"
        label="Buscar contratos"
        placeholder="Número do contrato"
      />,
    );

    await user().click(screen.getByRole("button", { name: "Limpar busca" }));

    expect(onSearch).toHaveBeenCalledWith("");
    expect(screen.getByRole("textbox", { name: "Buscar contratos" })).toHaveFocus();
  });
});
