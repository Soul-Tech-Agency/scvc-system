import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { aContract, sacks } from "../test/factories";
import { MarginCell, PerSackMoney, ProgressBar, SackAbbr, leftOfText, marginCase, partOfText } from "./contract-parts";

function plain(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/ /g, " ");
}

describe("contract parts", () => {
  it("decides the margin cell from the figures", () => {
    expect(marginCase(aContract({ covered: 0 }))).toBe("none");
    expect(marginCase(aContract({ covered: sacks(1), margin_per_sack: null }))).toBe("unpriced");
    expect(marginCase(aContract({ covered: sacks(1), margin_per_sack: 500 }))).toBe("priced");

    const { container, unmount } = render(
      <MarginCell contract={aContract({ covered: sacks(500), margin_per_sack: 500, margin_total: null, margin_partial: true })} />,
    );
    expect(plain(container)).toContain("R$ 5,00 / sc");
    expect(screen.getByText("Parcial")).toHaveAttribute("title", "A margem usa só a parte que já tem preço.");
    expect(screen.getAllByText("Valor muito grande")[0]).toBeInTheDocument();
    unmount();

    render(<MarginCell contract={aContract({ covered: sacks(500), margin_per_sack: null })} />);
    expect(screen.getByText("Preço a fixar")).toBeInTheDocument();
  });

  it("leaves the total out of a contract without a quantity", () => {
    expect(partOfText(sacks(300), null)).toBe("300,00\u00a0sc");
    expect(leftOfText(0, null)).toBe("—");
    expect(leftOfText(sacks(300), sacks(500))).toBe("300,00\u00a0sc de 500,00\u00a0sc");
  });

  it("marks the saca abbreviation and hides the progress bar", () => {
    const { container } = render(
      <>
        <SackAbbr text={"Falta fixar 9.000,00 sc de 10.000,00 sc."} />
        <PerSackMoney value={12_150} abbr />
        <ProgressBar value={1} max={2} />
      </>,
    );
    const abbrs = container.querySelectorAll("abbr");
    expect(abbrs).toHaveLength(2);
    expect(abbrs[0]).toHaveAttribute("title", "saca de 60 kg");
    expect(plain(container)).toContain("Falta fixar 9.000,00 sc de 10.000,00 sc.");
    expect(plain(container)).toContain("R$ 121,50 / sc");
    expect(container.querySelector("[aria-hidden='true']")).not.toBeNull();
  });
});
