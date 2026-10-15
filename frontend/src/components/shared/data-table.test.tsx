import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { describe, expect, it, vi } from "vitest";

import { ApiError } from "@/lib/api/api-error";
import { usePaginationParams } from "@/lib/list-params";
import { setViewportWidth } from "@/test/match-media";

import {
  DataTable,
  createDataTableColumnHelper,
  type DataTableProps,
} from "./data-table";
import { pageWindow } from "./data-table-pagination";

type Partner = { id: string; name: string; balance: number };

const helper = createDataTableColumnHelper<Partner>();
const columns = helper.columns([
  helper.accessor("name", {
    header: "Nome",
    cell: (info) => <a href={`/parceiros/${info.row.original.id}`}>{info.getValue()}</a>,
  }),
  helper.accessor("balance", { header: "Saldo", meta: { align: "right" } }),
  helper.display({
    id: "actions",
    header: "Ações",
    meta: { hiddenHeader: true },
    cell: (info) => <button type="button">Ações de {info.row.original.name}</button>,
  }),
]);

function partners(count: number, offset = 0): Partner[] {
  return Array.from({ length: count }, (_, index) => ({
    id: String(offset + index + 1),
    name: `Parceiro ${offset + index + 1}`,
    balance: (offset + index + 1) * 10,
  }));
}

function renderTable(props: Partial<DataTableProps<Partner>> = {}) {
  const onPageChange = vi.fn();
  const onPerPageChange = vi.fn();
  render(
    <DataTable<Partner>
      caption="Lista de parceiros"
      columns={columns}
      data={partners(2)}
      total={2}
      getRowId={(row) => row.id}
      isPending={false}
      empty={<p>Nenhum parceiro cadastrado</p>}
      mobileRow={(row) => <a href={`/parceiros/${row.id}`}>{row.name} (linha)</a>}
      pagination={{ page: 1, perPage: 20, onPageChange, onPerPageChange }}
      {...props}
    />,
  );
  return { onPageChange, onPerPageChange };
}

describe("DataTable", () => {
  it("renders a real table with a hidden caption, column headers, and aligned numbers", () => {
    renderTable();

    const table = screen.getByRole("table", { name: "Lista de parceiros" });
    const headers = within(table).getAllByRole("columnheader");
    expect(headers.map((header) => header.textContent)).toEqual(["Nome", "Saldo", "Ações"]);
    expect(headers[0]).toHaveAttribute("scope", "col");
    expect(within(headers[2]).getByText("Ações")).toHaveClass("sr-only");
    expect(within(table).getByRole("cell", { name: "10" })).toHaveClass("text-right", "tabular-nums");
    expect(within(table).getByRole("link", { name: "Parceiro 1" })).toBeInTheDocument();
  });

  it("shows skeleton rows on the first load", () => {
    renderTable({ data: undefined, isPending: true });

    expect(screen.getByRole("status")).toHaveTextContent("Carregando…");
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });

  it("keeps the old rows, dimmed and busy, while it loads again", () => {
    renderTable({ isFetching: true });

    const table = screen.getByRole("table");
    expect(table).toHaveAttribute("aria-busy", "true");
    expect(table.parentElement).toHaveClass("opacity-60");
  });

  it("shows the API's message and retries on error", async () => {
    const onRetry = vi.fn();
    renderTable({
      data: undefined,
      error: new ApiError({ status: 500, code: "internal", message: "Erro interno. Tente novamente." }),
      onRetry,
    });

    expect(screen.getByRole("status")).toHaveTextContent("Erro interno. Tente novamente.");
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(onRetry).toHaveBeenCalledTimes(1);
  });

  it("shows the screen's empty state", () => {
    renderTable({ data: [], total: 0 });

    expect(screen.getByText("Nenhum parceiro cadastrado")).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });

  it("hides the pager when everything fits in 20 rows", () => {
    renderTable({ data: partners(20), total: 20 });

    expect(screen.queryByRole("navigation", { name: "Paginação" })).not.toBeInTheDocument();
  });

  it("shows the range, the page size, and the pages", async () => {
    const { onPageChange, onPerPageChange } = renderTable({
      data: partners(20, 20),
      total: 134,
      pagination: { page: 2, perPage: 20, onPageChange: vi.fn(), onPerPageChange: vi.fn() },
    });

    expect(screen.queryByText("21–40 de 134")).toBeInTheDocument();
    const pager = screen.getByRole("navigation", { name: "Paginação" });
    expect(within(pager).getByRole("button", { name: "Página 2" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(within(pager).getByRole("button", { name: "Página 7" })).toBeInTheDocument();
    expect(onPageChange).not.toHaveBeenCalled();
    expect(onPerPageChange).not.toHaveBeenCalled();
  });

  it("changes the page and the page size", async () => {
    const onPageChange = vi.fn();
    const onPerPageChange = vi.fn();
    renderTable({
      data: partners(20, 20),
      total: 134,
      pagination: { page: 2, perPage: 20, onPageChange, onPerPageChange },
    });

    await userEvent.click(screen.getByRole("button", { name: "Ir para a próxima página" }));
    expect(onPageChange).toHaveBeenLastCalledWith(3);
    await userEvent.click(screen.getByRole("button", { name: "Ir para a página anterior" }));
    expect(onPageChange).toHaveBeenLastCalledWith(1);
    await userEvent.click(screen.getByRole("button", { name: "Página 7" }));
    expect(onPageChange).toHaveBeenLastCalledWith(7);

    await userEvent.click(screen.getByRole("combobox", { name: "Linhas por página" }));
    await userEvent.click(screen.getByRole("option", { name: "50" }));
    expect(onPerPageChange).toHaveBeenCalledWith(50);
  });

  it("shows list rows and a short pager on a phone", () => {
    setViewportWidth(360);
    renderTable({
      data: partners(20, 20),
      total: 134,
      pagination: { page: 2, perPage: 20, onPageChange: vi.fn(), onPerPageChange: vi.fn() },
    });

    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    const list = screen.getByRole("list", { name: "Lista de parceiros" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(20);
    expect(within(list).getByRole("link", { name: "Parceiro 21 (linha)" })).toBeInTheDocument();
    expect(screen.getByText("Página 2 de 7")).toBeInTheDocument();
    expect(screen.queryByText("21–40 de 134")).not.toBeInTheDocument();
  });
});

describe("pageWindow", () => {
  it("shows up to 5 page numbers with ellipses", () => {
    expect(pageWindow(1, 4)).toEqual([1, 2, 3, 4]);
    expect(pageWindow(1, 10)).toEqual([1, 2, 3, 4, "ellipsis-end", 10]);
    expect(pageWindow(5, 10)).toEqual([1, "ellipsis-start", 4, 5, 6, "ellipsis-end", 10]);
    expect(pageWindow(10, 10)).toEqual([1, "ellipsis-start", 7, 8, 9, 10]);
  });
});

function UrlTable() {
  const { page, perPage, setPage, setPerPage } = usePaginationParams();
  return (
    <DataTable<Partner>
      caption="Lista de parceiros"
      columns={columns}
      data={partners(20)}
      total={134}
      getRowId={(row) => row.id}
      isPending={false}
      empty={null}
      pagination={{
        page,
        perPage,
        onPageChange: setPage,
        onPerPageChange: setPerPage,
      }}
    />
  );
}

describe("DataTable with the page in the URL", () => {
  it("writes pagina to the URL", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    render(
      <NuqsTestingAdapter searchParams="?pagina=2" onUrlUpdate={onUrlUpdate}>
        <UrlTable />
      </NuqsTestingAdapter>,
    );

    expect(screen.getByText("21–40 de 134")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ir para a próxima página" }));

    await waitFor(() =>
      expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?pagina=3"),
    );
  });
});

describe("DataTable, a page that has no rows", () => {
  const past = {
    data: [] as Partner[],
    total: 134,
    pagination: { page: 99, perPage: 20, onPageChange: vi.fn(), onPerPageChange: vi.fn() },
  };

  it("does not call a page past the last one an empty list", () => {
    renderTable(past);

    expect(screen.queryByText("Nenhum parceiro cadastrado")).not.toBeInTheDocument();
  });

  it("still offers the pager so the person can leave a page past the last one", () => {
    renderTable(past);

    expect(screen.getByRole("navigation", { name: "Paginação" })).toBeInTheDocument();
  });

  it("shows the screen's empty state when the list has no rows at all", () => {
    renderTable({ data: [], total: 0 });

    expect(screen.getByText("Nenhum parceiro cadastrado")).toBeInTheDocument();
  });
});

describe("DataTable, the pager", () => {
  it("shows the last range with the real end and disables Próxima on the last page", () => {
    renderTable({
      data: partners(14, 120),
      total: 134,
      pagination: { page: 7, perPage: 20, onPageChange: vi.fn(), onPerPageChange: vi.fn() },
    });

    expect(screen.getByText("121–134 de 134")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ir para a próxima página" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Ir para a página anterior" })).toBeEnabled();
  });

  it("disables Anterior on the first page and names every page number", () => {
    renderTable({
      data: partners(20),
      total: 134,
      pagination: { page: 1, perPage: 20, onPageChange: vi.fn(), onPerPageChange: vi.fn() },
    });

    expect(screen.getByRole("button", { name: "Ir para a página anterior" })).toBeDisabled();
    for (const page of [1, 2, 3, 4, 7]) {
      expect(screen.getByRole("button", { name: `Página ${page}` })).toBeInTheDocument();
    }
    expect(screen.getByRole("button", { name: "Página 1" })).toHaveAttribute("aria-current", "page");
  });

  it("shows the pager for a total above 20 even when a page of 100 holds them all", () => {
    renderTable({
      data: partners(30),
      total: 30,
      pagination: { page: 1, perPage: 100, onPageChange: vi.fn(), onPerPageChange: vi.fn() },
    });
    expect(screen.getByText("1–30 de 30")).toBeInTheDocument();
  });

  it("uses a separator and the thousands dot in the range of a long list", () => {
    renderTable({
      data: partners(20),
      total: 12_345,
      pagination: { page: 3, perPage: 20, onPageChange: vi.fn(), onPerPageChange: vi.fn() },
    });

    expect(screen.getByText("41–60 de 12.345")).toBeInTheDocument();
  });

  it("describes the phone pager with the page and the count of pages", () => {
    setViewportWidth(360);
    renderTable({
      data: partners(20),
      total: 134,
      pagination: { page: 7, perPage: 20, onPageChange: vi.fn(), onPerPageChange: vi.fn() },
    });

    expect(screen.getByText("Página 7 de 7")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ir para a próxima página" })).toBeDisabled();
  });

  it("offers only the page sizes the screen gives", () => {
    renderTable({
      data: partners(20),
      total: 134,
      pagination: {
        page: 1,
        perPage: 100,
        pageSizes: [100],
        onPageChange: vi.fn(),
        onPerPageChange: vi.fn(),
      },
    });

    expect(screen.queryByRole("combobox", { name: "Linhas por página" })).not.toBeInTheDocument();
  });
});

describe("DataTable, loading and errors", () => {
  it("keeps the phone list dimmed and busy while it loads again", () => {
    setViewportWidth(360);
    renderTable({ isFetching: true });

    const list = screen.getByRole("list", { name: "Lista de parceiros" });
    expect(list).toHaveAttribute("aria-busy", "true");
    expect(list).toHaveClass("opacity-60");
  });

  it("does not show a skeleton when it loads again with rows already on screen", () => {
    renderTable({ isFetching: true, isPending: false });

    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("replaces the rows with the error and offers to try again, even with old rows in memory", async () => {
    const onRetry = vi.fn();
    renderTable({
      error: new ApiError({ status: 0, code: "network", message: "Sem conexão com o servidor. Confira a internet e tente de novo." }),
      onRetry,
    });

    expect(screen.getByRole("status")).toHaveTextContent("Sem conexão com o servidor. Confira a internet e tente de novo.");
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(onRetry).toHaveBeenCalledTimes(1);
  });

  it("shows the internal error text for a failure that is not from the API", () => {
    renderTable({ data: undefined, error: new TypeError("boom") });

    expect(screen.getByRole("status")).toHaveTextContent("Erro interno. Tente novamente.");
  });

  it("makes each row's first cell a link and does not make the whole row clickable", () => {
    renderTable();

    const row = screen.getByRole("row", { name: /Parceiro 1/ });
    expect(row).not.toHaveAttribute("onclick");
    expect(screen.getAllByRole("link", { name: /Parceiro/ })).toHaveLength(2);
  });
});

describe("DataTable, leaving a page past the last one", () => {
  it("goes back to the last page once the list has loaded", () => {
    const onPageChange = vi.fn();
    renderTable({
      data: [],
      total: 134,
      pagination: { page: 99, perPage: 20, onPageChange, onPerPageChange: vi.fn() },
    });

    expect(onPageChange).toHaveBeenCalledWith(7);
  });

  it("waits while the page still loads", () => {
    const onPageChange = vi.fn();
    renderTable({
      data: [],
      total: 134,
      isFetching: true,
      pagination: { page: 99, perPage: 20, onPageChange, onPerPageChange: vi.fn() },
    });

    expect(onPageChange).not.toHaveBeenCalled();
  });
});

describe("DataTable without list rows on a phone", () => {
  it("scrolls the table inside its own labelled region", () => {
    setViewportWidth(360);
    renderTable({ mobileRow: undefined });

    const region = screen.getByRole("region", { name: "Lista de parceiros" });
    expect(region).toHaveClass("overflow-x-auto");
    expect(region).toHaveAttribute("tabindex", "0");
    expect(within(region).getByRole("table")).toBeInTheDocument();
  });
});

describe("DataTable, columns made again on every render", () => {
  function Notes({ version }: { version: number }) {
    const notes = createDataTableColumnHelper<Partner>();
    const remade = notes.columns([
      notes.accessor("name", { header: "Nome" }),
      notes.display({
        id: "note",
        header: "Nota",
        cell: (info) => <input aria-label={`Nota de ${info.row.original.name}`} />,
      }),
    ]);
    return (
      <DataTable<Partner>
        caption={`Lista de parceiros ${version}`}
        columns={remade}
        data={partners(1)}
        total={1}
        getRowId={(row) => row.id}
        isPending={false}
        empty={null}
      />
    );
  }

  it("keeps what the cells hold, so the focus and typed text survive", async () => {
    const { rerender } = render(<Notes version={0} />);
    const note = screen.getByRole("textbox", { name: "Nota de Parceiro 1" });
    await userEvent.type(note, "ligar amanhã");

    rerender(<Notes version={1} />);

    expect(screen.getByRole("textbox", { name: "Nota de Parceiro 1" })).toBe(note);
    expect(note).toHaveValue("ligar amanhã");
    expect(note).toHaveFocus();
  });
});
