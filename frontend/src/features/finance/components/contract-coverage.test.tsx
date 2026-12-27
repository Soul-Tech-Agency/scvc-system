import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { sacks } from "../test/factories";
import { ContractCoverage, coveragePercent, coverageState } from "./contract-coverage";

const Q = sacks(1000);

function plain(element: Element): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

function renderIt(covered: number, kind: "sale" | "purchase", quantity = Q) {
  const { container } = render(<ContractCoverage covered={covered} quantity={quantity} kind={kind} />);
  return { container, bar: screen.getByRole("img") };
}

describe("ContractCoverage", () => {
  it.each([
    ["sale", "Nenhuma cobertura", "Nenhuma cobertura, 0,00 de 1.000,00 sacas"],
    ["purchase", "Sem destino", "Sem destino, 0,00 de 1.000,00 sacas"],
  ] as const)("empty state, %s", (kind, text, label) => {
    const { container, bar } = renderIt(0, kind);
    expect(plain(container)).toBe(text);
    expect(bar).toHaveAccessibleName(label);
    expect(screen.queryByTestId("coverage-fill")).toBeNull();
  });

  it.each([
    ["sale", "Cobertura: 250,00 de 1.000,00 sacas, 25%"],
    ["purchase", "Com destino: 250,00 de 1.000,00 sacas, 25%"],
  ] as const)("partial state, %s", (kind, label) => {
    const { container, bar } = renderIt(sacks(250), kind);
    expect(plain(container)).toBe("250,00 de 1.000,00 sc · 25%");
    expect(bar).toHaveAccessibleName(label);
    expect(screen.getByTestId("coverage-fill")).toHaveStyle({ width: "25%" });
    const title = container.querySelector("[aria-hidden='true'] [title]")?.getAttribute("title") ?? "";
    expect(title.replace(/\u00a0/g, " ")).toBe("15.000 kg de 60.000 kg");
  });

  it.each([
    ["sale", "Coberto"],
    ["purchase", "Com destino"],
  ] as const)("full state, %s, in the done color and without a percentage", (kind, word) => {
    const { container, bar } = renderIt(Q, kind);
    expect(plain(container)).toBe(`${word} · 1.000,00 sc`);
    expect(bar).toHaveAccessibleName(`${word}: 1.000,00 de 1.000,00 sacas, 100%`);
    expect(screen.getByTestId("coverage-fill")).toHaveClass("bg-success");
    expect(screen.getByTestId("coverage-fill")).toHaveStyle({ width: "100%" });
  });

  it.each(["sale", "purchase"] as const)("above the contract, %s, warns with text and icon", (kind) => {
    const { container, bar } = renderIt(sacks(1200), kind);
    const parts = Array.from(container.querySelectorAll("[aria-hidden='true'] > span")).map(plain);
    expect(parts).toEqual(["Ligado acima do contrato", "1.200,00 de 1.000,00 sc"]);
    expect(bar).toHaveAccessibleName("Ligado acima do contrato: 1.200,00 de 1.000,00 sacas");
    expect(screen.getByTestId("coverage-fill")).toHaveClass("bg-warning");
    expect(container.querySelector("svg")).not.toBeNull();
  });

  it.each(["sale", "purchase"] as const)("shows a dash and no bar without a quantity, %s", (kind) => {
    const { container } = render(<ContractCoverage covered={0} quantity={0} kind={kind} />);
    expect(plain(container)).toBe("—");
    expect(screen.queryByRole("img")).toBeNull();
  });

  it("shows a dash instead of a too-large figure", () => {
    const { container } = render(<ContractCoverage covered={sacks(5)} quantity={2 ** 60} kind="sale" />);
    expect(plain(container)).toBe("—");
    expect(screen.queryByRole("img")).toBeNull();
  });

  it("reads 99,6% as 99% with a bar short of full", () => {
    const { container, bar } = renderIt(sacks(996), "sale");
    expect(plain(container)).toBe("996,00 de 1.000,00 sc · 99%");
    expect(bar).toHaveAccessibleName("Cobertura: 996,00 de 1.000,00 sacas, 99%");
    expect(screen.getByTestId("coverage-fill")).toHaveStyle({ width: "99%" });
    expect(screen.getByTestId("coverage-fill")).not.toHaveClass("bg-success");
  });

  it("says under 1% and keeps a minimum visible fill", () => {
    const { container, bar } = renderIt(sacks(5), "sale");
    expect(plain(container)).toBe("5,00 de 1.000,00 sc · menos de 1%");
    expect(bar).toHaveAccessibleName("Cobertura: 5,00 de 1.000,00 sacas, menos de 1%");
    expect(screen.getByTestId("coverage-fill")).toHaveStyle({ width: "0%", minWidth: "4px" });
  });

  it("hides the visible line from screen readers so figures are read once", () => {
    const { container } = renderIt(sacks(250), "sale");
    expect(container.querySelector("[aria-hidden='true']")).toHaveTextContent("250,00 de 1.000,00 sc · 25%");
  });

  it("draws no bar for a contract without a quantity (#149 AC-10)", () => {
    const { container } = render(<ContractCoverage covered={0} quantity={null} kind="sale" />);
    expect(screen.queryByRole("img")).not.toBeInTheDocument();
    expect(plain(container)).toBe("—não se aplica a contrato por valor");
  });

  it("derives state and percent from the figures", () => {
    expect(coverageState(0, 10)).toBe("empty");
    expect(coverageState(5, 10)).toBe("partial");
    expect(coverageState(10, 10)).toBe("full");
    expect(coverageState(11, 10)).toBe("above");
    expect(coverageState(1, 0)).toBe("none");
    expect(coveragePercent(996, 1000)).toBe(99);
    expect(coveragePercent(1, 1000)).toBe(0);
  });
});
