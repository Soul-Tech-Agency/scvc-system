import { render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ACCOUNT_SECTION_LABEL, ACCOUNT_SECTION_LINKS } from "@/lib/routes";
import { resetNavigation, setLocation } from "@/test/navigation";

import { LabeledValue, LabeledValueList } from "./labeled-value";
import { SectionNav } from "./section-nav";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

describe("SectionNav", () => {
  beforeEach(() => resetNavigation());

  it("is a named nav that marks the current page", () => {
    setLocation("/perfil/sessoes");
    render(<SectionNav label={ACCOUNT_SECTION_LABEL} links={ACCOUNT_SECTION_LINKS} />);

    const nav = screen.getByRole("navigation", { name: "Minha conta" });
    expect(nav).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Sessões" })).toHaveAttribute("aria-current", "page");
    expect(screen.getByRole("link", { name: "Perfil" })).not.toHaveAttribute("aria-current");
  });
});

describe("LabeledValue", () => {
  it("pairs a term and its value, with a dash read as não informado when empty", () => {
    render(
      <LabeledValueList>
        <LabeledValue label="E-mail" value="lauro@fazenda.com.br" />
        <LabeledValue label="Telefone" value={null} />
      </LabeledValueList>,
    );

    expect(screen.getAllByRole("term").map((term) => term.textContent)).toEqual(["E-mail", "Telefone"]);
    const definitions = screen.getAllByRole("definition");
    expect(definitions[0]).toHaveTextContent("lauro@fazenda.com.br");
    expect(definitions[1]).toHaveTextContent("—não informado");
  });
});
