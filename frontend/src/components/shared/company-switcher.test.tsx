import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aCompany } from "@/test/factories";
import { resetNavigation, router } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { CompanySwitcher } from "./company-switcher";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const active = aCompany();
const farm = aCompany({ id: "c2", name: "Fazenda Santa Luzia", kind: "farm", document: "52998224725" });

function many(count: number) {
  return Array.from({ length: count }, (_, index) =>
    aCompany({ id: `c${index + 10}`, name: `Companhia ${index + 1}` }),
  );
}

describe("CompanySwitcher", () => {
  beforeEach(() => resetNavigation());

  it("shows the active company with its kind and lists the others", async () => {
    renderWithProviders(<CompanySwitcher companies={[active, farm]} active={active} onChoose={vi.fn()} />);
    const trigger = screen.getByRole("button", { name: "Cerealista Boa Safra Cerealista" });
    expect(trigger).toHaveAttribute("title", "Cerealista Boa Safra");

    await userEvent.click(trigger);

    const current = screen.getByRole("button", { name: /^Cerealista Boa Safra Cerealista · 11.222.333\/0001-81/ });
    expect(current).toHaveAttribute("aria-current", "true");
    expect(current).toHaveFocus();
    const other = screen.getByRole("button", { name: /^Fazenda Santa Luzia/ });
    expect(within(other).getByText(/Fazenda ·/)).toBeInTheDocument();
    expect(other).not.toHaveAttribute("aria-current");
    expect(screen.getByRole("button", { name: "Criar companhia" })).toBeInTheDocument();
    expect(screen.queryByRole("combobox")).not.toBeInTheDocument();
  });

  it("names its popover Companhias, with no serious axe violation while open", async () => {
    renderWithProviders(<CompanySwitcher companies={[active, farm]} active={active} onChoose={vi.fn()} />);

    await userEvent.click(screen.getByRole("button", { name: "Cerealista Boa Safra Cerealista" }));

    expect(screen.getByRole("dialog", { name: "Companhias" })).toBeInTheDocument();
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it("chooses another company and announces it", async () => {
    const onChoose = vi.fn();
    renderWithProviders(<CompanySwitcher companies={[active, farm]} active={active} onChoose={onChoose} />);

    await userEvent.click(screen.getByRole("button", { name: /Cerealista Boa Safra/ }));
    await userEvent.click(screen.getByRole("button", { name: /^Fazenda Santa Luzia/ }));

    expect(onChoose).toHaveBeenCalledWith(farm);
    expect(screen.getByText("Companhia ativa: Fazenda Santa Luzia")).toBeInTheDocument();
  });

  it("only closes when the active company is chosen", async () => {
    const onChoose = vi.fn();
    renderWithProviders(<CompanySwitcher companies={[active, farm]} active={active} onChoose={onChoose} />);

    await userEvent.click(screen.getByRole("button", { name: /Cerealista Boa Safra/ }));
    await userEvent.click(screen.getByRole("button", { name: /^Cerealista Boa Safra Cerealista ·/ }));

    expect(onChoose).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Criar companhia" })).not.toBeInTheDocument();
  });

  it("offers Criar companhia even with a single company", async () => {
    renderWithProviders(<CompanySwitcher companies={[active]} active={active} onChoose={vi.fn()} />);

    await userEvent.click(screen.getByRole("button", { name: /Cerealista Boa Safra/ }));
    await userEvent.click(screen.getByRole("button", { name: "Criar companhia" }));

    expect(router.push).toHaveBeenCalledWith("/companhias/nova");
  });

  it("searches by name or document with more than five companies", async () => {
    const companies = [active, ...many(5), farm];
    renderWithProviders(<CompanySwitcher companies={companies} active={active} onChoose={vi.fn()} />);

    await userEvent.click(screen.getByRole("button", { name: /Cerealista Boa Safra/ }));
    await userEvent.type(screen.getByRole("combobox"), "529.982");

    expect(screen.getByRole("combobox")).toHaveFocus();
    const names = screen.getAllByRole("option").map((option) => option.textContent ?? "");
    expect(names.some((name) => name.includes("Fazenda Santa Luzia"))).toBe(true);
    expect(names.some((name) => name.includes("Companhia 1"))).toBe(false);
  });
});
