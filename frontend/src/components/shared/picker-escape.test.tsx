import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { getDefaultHarvestId } from "@/lib/default-harvest";
import { aCompany, aHarvest } from "@/test/factories";
import { giveUpAndPress, neverFinishLeaving } from "@/test/leaving-layers";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, renderWithProviders } from "@/test/render";

import { AsyncCombobox } from "./async-combobox";
import { CompanyPickerDialog } from "./company-picker-dialog";
import { CompanySwitcher } from "./company-switcher";
import { DateInput } from "./date-input";
import { DefaultHarvestMenu } from "./default-harvest-menu";
import { MonthInput } from "./month-input";
import { MonthRangeFilter } from "./month-range-filter";
import { PeriodFilter } from "./period-filter";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const DESKTOP = 1280;
const PHONE = 390;

beforeEach(() => {
  resetNavigation();
  neverFinishLeaving();
});

describe("a key pressed while a picker is still leaving after Esc", () => {
  it.each(["{Enter}", " "])("keeps the date (%j)", async (key) => {
    const onChange = vi.fn();
    render(<DateInput aria-label="Vencimento" value="2026-10-08" onChange={onChange} />);
    await userEvent.click(screen.getByRole("button", { name: "Abrir calendário" }));
    await userEvent.keyboard("{ArrowRight}");

    await giveUpAndPress(() => screen.getByRole("button", { name: /, 9 de outubro/ }), key);

    expect(onChange).not.toHaveBeenCalled();
  });

  it.each([DESKTOP, PHONE])("keeps the month at %i px", async (width) => {
    setViewportWidth(width);
    const onChange = vi.fn();
    render(<MonthInput aria-label="Mês" value="2026-10" onChange={onChange} />);
    await userEvent.click(screen.getByRole("button", { name: "Abrir os meses" }));
    const november = screen.getByRole("button", { name: "novembro de 2026" });
    act(() => november.focus());

    await giveUpAndPress(november, "{Enter}");

    expect(onChange).not.toHaveBeenCalled();
  });

  it.each([DESKTOP, PHONE])("keeps the period at %i px", async (width) => {
    setViewportWidth(width);
    const onChange = vi.fn();
    render(<PeriodFilter value={{ preset: "7d", from: null, to: null }} onChange={onChange} />);
    await userEvent.click(screen.getByRole("button", { name: /^Período/ }));
    await userEvent.keyboard("{ArrowDown}");

    await giveUpAndPress(screen.getByRole("radio", { name: "Últimos 30 dias" }), "{Enter}");

    expect(onChange).not.toHaveBeenCalled();
  });

  it("does not apply the dates typed in the period", async () => {
    const onChange = vi.fn();
    render(
      <PeriodFilter value={{ preset: "personalizado", from: "2026-10-01", to: "2026-10-14" }} onChange={onChange} />,
    );
    await userEvent.click(screen.getByRole("button", { name: /^Período/ }));
    const from = screen.getByRole("textbox", { name: "De" });
    await userEvent.click(from);

    await giveUpAndPress(from, "{Enter}");

    expect(onChange).not.toHaveBeenCalled();
  });

  it("does not apply the period with Enter in its calendar", async () => {
    const onChange = vi.fn();
    render(
      <PeriodFilter value={{ preset: "personalizado", from: "2026-10-01", to: "2026-10-14" }} onChange={onChange} />,
    );
    await userEvent.click(screen.getByRole("button", { name: /^Período/ }));
    await userEvent.click(screen.getAllByRole("button", { name: "Abrir calendário" })[0]);

    await giveUpAndPress(() => screen.getByRole("button", { name: /, 1 de outubro/ }), "{Enter}");

    expect(onChange).not.toHaveBeenCalled();
    expect(screen.getByRole("textbox", { name: "De" })).toHaveValue("01/10/2026");
  });

  it("keeps the period of months", async () => {
    const onChange = vi.fn();
    render(<MonthRangeFilter value={{ preset: "mes", from: null, to: null }} onChange={onChange} />);
    await userEvent.click(screen.getByRole("button", { name: /^Meses/ }));
    await userEvent.keyboard("{ArrowDown}");

    await giveUpAndPress(screen.getByRole("radio", { name: "Mês passado" }), "{Enter}");

    expect(onChange).not.toHaveBeenCalled();
  });

  it("does not apply the months typed in the period", async () => {
    const onChange = vi.fn();
    render(
      <MonthRangeFilter value={{ preset: "personalizado", from: "2026-08", to: "2026-10" }} onChange={onChange} />,
    );
    await userEvent.click(screen.getByRole("button", { name: /^Meses/ }));
    const from = screen.getByRole("textbox", { name: "De" });
    await userEvent.click(from);

    await giveUpAndPress(from, "{Enter}");

    expect(onChange).not.toHaveBeenCalled();
  });

  it("keeps the active company", async () => {
    const active = aCompany();
    const farm = aCompany({ id: "c2", name: "Fazenda Santa Luzia", kind: "farm" });
    const onChoose = vi.fn();
    renderWithProviders(<CompanySwitcher companies={[active, farm]} active={active} onChoose={onChoose} />);
    await userEvent.click(screen.getByRole("button", { name: /Cerealista Boa Safra/ }));
    await userEvent.tab();

    await giveUpAndPress(screen.getByRole("button", { name: /^Fazenda Santa Luzia/ }), "{Enter}");

    expect(onChoose).not.toHaveBeenCalled();
  });

  it.each(["Criar companhia", "Companhias removidas"])("does not leave the page through %s", async (name) => {
    const active = aCompany();
    renderWithProviders(<CompanySwitcher companies={[active]} active={active} onChoose={vi.fn()} showRemoved />);
    await userEvent.click(screen.getByRole("button", { name: /Cerealista Boa Safra/ }));
    const button = screen.getByRole("button", { name });
    act(() => button.focus());

    await giveUpAndPress(button, "{Enter}");

    expect(router.push).not.toHaveBeenCalled();
  });

  it("does not open a company from the dialog", async () => {
    const onChoose = vi.fn();
    function Picker() {
      const [open, setOpen] = useState(true);
      return (
        <CompanyPickerDialog
          open={open}
          onOpenChange={setOpen}
          companies={[aCompany()]}
          isPending={false}
          error={null}
          onRetry={vi.fn()}
          onChoose={onChoose}
        />
      );
    }
    render(<Picker />);
    const company = screen.getByRole("button", { name: /^Abrir Cerealista Boa Safra/ });
    act(() => company.focus());

    await giveUpAndPress(company, "{Enter}");

    expect(onChoose).not.toHaveBeenCalled();
  });

  it.each([DESKTOP, PHONE])("keeps the option of a list, and loads no more, at %i px", async (width) => {
    setViewportWidth(width);
    const onChange = vi.fn();
    const onLoadMore = vi.fn();
    const list = (
      <AsyncCombobox
        value={null}
        selectedLabel={null}
        onChange={onChange}
        options={[
          { value: "ana", label: "Ana" },
          { value: "beto", label: "Beto" },
        ]}
        onSearchChange={vi.fn()}
        hasMore
        onLoadMore={onLoadMore}
        loadMoreLabel="Ver mais"
        placeholder="Escolha"
        searchLabel="Buscar parceiro"
        emptyText="Nenhum."
        countText={(count) => `${count} parceiros`}
        aria-label="Parceiro"
      />
    );
    const { unmount } = render(list);
    await userEvent.click(screen.getByRole("combobox", { name: "Parceiro" }));
    await userEvent.keyboard("{ArrowDown}{Escape}{Enter}");
    unmount();

    render(list);
    await userEvent.click(screen.getByRole("combobox", { name: "Parceiro" }));
    const more = screen.getByRole("button", { name: "Ver mais" });
    act(() => more.focus());
    await userEvent.keyboard("{Escape}{Enter}");

    expect(onChange).not.toHaveBeenCalled();
    expect(onLoadMore).not.toHaveBeenCalled();
  });

  it("keeps the default harvest", async () => {
    const company = aCompany();
    const userId = "01960000-0000-7000-8000-0000000000b1";
    server.use(
      http.get("/harvests", ({ response }) =>
        response(200).json({ data: [aHarvest()], meta: { page: 1, per_page: 100, total: 1 } }),
      ),
    );
    renderInCompany(<DefaultHarvestMenu />, { company, userId });
    await userEvent.click(screen.getByRole("button", { name: "Safra padrão" }));
    const soy = await screen.findByRole("menuitemradio", { name: /Soja 2025\/26/ });
    await userEvent.keyboard("{End}");

    await giveUpAndPress(soy, "{Enter}");

    expect(getDefaultHarvestId({ userId, companyId: company.id })).toBeNull();
  });
});
