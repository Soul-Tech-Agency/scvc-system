import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";

import { setViewportWidth } from "@/test/match-media";

import {
  DateTime,
  Document,
  EmptyValue,
  FileSize,
  Money,
  Ncm,
  Phone,
  Quantity,
} from "./formatted-values";
import { UncomputedTotal } from "./too-large-value";

describe("EmptyValue", () => {
  it("shows a dash with the hidden text the screen gives", () => {
    const { container } = render(<EmptyValue hiddenText="não se aplica a grãos" />);

    expect(container).toHaveTextContent("—não se aplica a grãos");
    expect(screen.getByText("—")).toHaveAttribute("aria-hidden", "true");
    expect(screen.getByText("não se aplica a grãos")).toHaveClass("sr-only");
  });
});

describe("Money", () => {
  it("shows cents in reais with tabular figures", () => {
    render(<Money value={123456} />);

    expect(screen.getByText("R$ 1.234,56")).toHaveClass("tabular-nums");
  });

  it("writes a rate with its unit", () => {
    render(<Money value={12100} per="sc" />);

    expect(screen.getByText("R$ 121,00 / sc")).toBeInTheDocument();
  });

  it("shows a negative value with the minus sign and the destructive color", () => {
    render(<Money value={-123456} />);

    expect(screen.getByText("−R$ 1.234,56")).toHaveClass("text-destructive");
  });

  it("shows zero as money and an absent value as a dash read as não informado", () => {
    const { rerender, container } = render(<Money value={0} />);
    expect(container).toHaveTextContent("R$ 0,00");

    rerender(<Money value={null} />);
    expect(container).toHaveTextContent("—não informado");
  });
});

describe("Quantity", () => {
  it("shows grams in kilos", () => {
    render(<Quantity value={12_500_000} unit="kg" />);

    expect(screen.getByText("12.500 kg")).toHaveClass("tabular-nums");
  });

  it("shows the sacas under the kilos for grain", () => {
    const { container } = render(<Quantity value={12_500_000} unit="kg" also="sc" />);

    const lines = container.querySelectorAll("span > span");
    expect(lines[0]).toHaveTextContent("12.500 kg");
    expect(lines[1]).toHaveTextContent("208,33 sc");
    expect(lines[1]).toHaveClass("text-muted-foreground");
  });

  it("puts the sacas in parentheses in a single-line cell", () => {
    const { container } = render(
      <Quantity value={12_500_000} unit="kg" also="sc" layout="inline" />,
    );

    expect(container).toHaveTextContent("12.500 kg (208,33 sc)");
  });

  it("names the saca for assistive technology where the screen asks", () => {
    render(<Quantity value={12_000_000} unit="sc" abbr />);

    expect(screen.getByTitle("saca de 60 kg")).toHaveTextContent("sc");
  });

  it("signs a movement's quantity", () => {
    const { container, rerender } = render(<Quantity value={1_200_000} unit="L" signed />);
    expect(container).toHaveTextContent("+1.200 L");

    rerender(<Quantity value={-1_200_000} unit="L" signed />);
    expect(container).toHaveTextContent("−1.200 L");
  });

  it("shows a ticket's whole kilograms", () => {
    const { container } = render(
      <Quantity value={32_000} unit="kg" base="kg" also="sc" layout="inline" />,
    );

    expect(container).toHaveTextContent("32.000 kg (533,33 sc)");
  });

  it("shows units as a whole number, and an absent value as a dash", () => {
    const { container, rerender } = render(<Quantity value={40} unit="un" />);
    expect(container).toHaveTextContent("40 un");

    rerender(<Quantity value={null} unit="un" />);
    expect(container).toHaveTextContent("—não informado");
  });
});

describe("DateTime", () => {
  const instant = "2026-10-14T17:30:07Z";

  it.each([
    ["datetime", "14/10/2026 14:30"],
    ["date", "14/10/2026"],
    ["time", "14:30"],
    ["text", "14/10/2026 às 14:30"],
    ["seconds", "14/10/2026 14:30:07"],
  ] as const)("shows %s in Brasília time", (format, text) => {
    render(<DateTime value={instant} format={format} />);

    const time = screen.getByText(text);
    expect(time.tagName).toBe("TIME");
    expect(time).toHaveAttribute("datetime", instant);
  });

  it("shows a calendar date without shifting the day", () => {
    render(<DateTime value="2026-10-14" format="date" />);

    expect(screen.getByText("14/10/2026")).toHaveAttribute("datetime", "2026-10-14");
  });

  it("shows an absent date as a dash", () => {
    const { container } = render(<DateTime value={null} />);

    expect(container).toHaveTextContent("—não informado");
    expect(container.querySelector("time")).toBeNull();
  });
});

describe("Document and Phone", () => {
  it("masks a CPF, an alphanumeric CNPJ, and a phone", () => {
    render(
      <>
        <Document value="52998224725" />
        <Document value="12ABC34501DE35" />
        <Phone value="+5514999991111" />
      </>,
    );

    expect(screen.getByText("529.982.247-25")).toBeInTheDocument();
    expect(screen.getByText("12.ABC.345/01DE-35")).toBeInTheDocument();
    expect(screen.getByText("(14) 99999-1111")).toBeInTheDocument();
  });

  it("shows absent values as a dash", () => {
    const { container } = render(
      <>
        <Document value={null} />
        <Phone value="" />
      </>,
    );

    expect(container).toHaveTextContent("—não informado—não informado");
  });
});

describe("Money and Quantity beyond what the browser keeps exact", () => {
  const LARGEST_BIGINT = Number("9223372036854775807");
  const LARGEST_DIGITS = "9223372036854775808";

  it("shows a safe text with the raw value in a hidden sentence instead of crashing the page", () => {
    const { container } = render(<Money value={LARGEST_BIGINT} per="sc" />);

    const value = screen.getByText("Valor muito grande");
    expect(value).toHaveAttribute("tabindex", "0");
    expect(value).toHaveClass("text-muted-foreground");
    expect(container).not.toHaveTextContent("/ sc");
    expect(
      screen.getByText(
        `O valor passa do que a tela mostra com exatidão. Valor exato: ${LARGEST_DIGITS} centavos (valor aproximado).`,
      ),
    ).toHaveClass("sr-only");
  });

  it("opens the sentence in a tooltip on focus from 768 px", async () => {
    render(<Money value={LARGEST_BIGINT} />);

    await userEvent.tab();

    expect(screen.getByText("Valor muito grande")).toHaveFocus();
    expect(await screen.findByRole("tooltip")).toHaveTextContent(`Valor exato: ${LARGEST_DIGITS} centavos`);
  });

  it("opens the sentence in a popover on a tap below 768 px", async () => {
    setViewportWidth(360);
    render(<Money value={-LARGEST_BIGINT} />);

    await userEvent.click(screen.getByRole("button", { name: "Valor muito grande" }));

    expect(await screen.findByRole("dialog")).toHaveTextContent(
      `Valor exato: -${LARGEST_DIGITS} centavos (valor aproximado).`,
    );
  });

  it("shows the same safe text for a quantity, in every layout, with its smallest unit", () => {
    const { rerender, container } = render(<Quantity value={LARGEST_BIGINT} unit="sc" abbr signed />);
    expect(screen.getByText("Valor muito grande")).toBeInTheDocument();
    expect(container).toHaveTextContent(`Valor exato: ${LARGEST_DIGITS} gramas (valor aproximado).`);

    rerender(<Quantity value={-LARGEST_BIGINT} unit="kg" also="sc" layout="inline" />);
    expect(screen.getByText("Valor muito grande")).toBeInTheDocument();
    expect(screen.queryByText(/ kg| sc/)).not.toBeInTheDocument();

    rerender(<Quantity value={LARGEST_BIGINT} unit="L" />);
    expect(container).toHaveTextContent(`${LARGEST_DIGITS} mililitros`);

    rerender(<Quantity value={LARGEST_BIGINT} unit="un" />);
    expect(container).toHaveTextContent(`${LARGEST_DIGITS} unidades`);
  });

  it("shows the exact grams of kilograms whose grams are too many to keep exact", () => {
    const { container } = render(<Quantity value={Number.MAX_SAFE_INTEGER} unit="sc" base="kg" />);

    expect(screen.getByText("Valor muito grande")).toBeInTheDocument();
    expect(container).toHaveTextContent("Valor exato: 9007199254740991000 gramas.");
    expect(container).not.toHaveTextContent("valor aproximado");
  });

  it("says a total the system could not calculate, with no raw value", () => {
    const { container } = render(<UncomputedTotal />);

    expect(screen.getByText("Valor muito grande")).toBeInTheDocument();
    expect(container).toHaveTextContent(
      "O total passa do que o sistema consegue calcular. A margem por saca está certa.",
    );
    expect(container).not.toHaveTextContent("Valor exato");
  });
});

describe("Ncm and FileSize", () => {
  it("masks an NCM with tabular figures", () => {
    render(<Ncm value="12019000" />);

    expect(screen.getByText("1201.90.00")).toHaveClass("tabular-nums");
  });

  it.each([
    [317_440, "310 KB"],
    [1_258_291, "1,2 MB"],
    [50_646_630, "48,3 MB"],
  ])("writes %i bytes as %s", (bytes, text) => {
    render(<FileSize bytes={bytes} />);

    expect(screen.getByText(text)).toBeInTheDocument();
  });

  it("shows the dash for an absent value", () => {
    const { container } = render(
      <>
        <Ncm value={null} />
        <FileSize bytes={null} />
      </>,
    );

    expect(container).toHaveTextContent("—não informado—não informado");
  });
});
