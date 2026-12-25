import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { ExternalLink, LinkedText } from "./external-link";

describe("ExternalLink", () => {
  it("opens a web address in another tab, without the opener, and shows its host", () => {
    render(<ExternalLink address="https://loja.example/modelo-1" label="Link da Loja A:" />);
    const link = screen.getByRole("link", { name: "Link da Loja A: loja.example (abre em outra aba)" });
    expect(link).toHaveAttribute("href", "https://loja.example/modelo-1");
    expect(link).toHaveAttribute("target", "_blank");
    expect(link).toHaveAttribute("rel", "noopener noreferrer");
  });

  it("shows any other address as text", () => {
    render(<ExternalLink address="javascript:alert(1)" />);
    expect(screen.queryByRole("link")).not.toBeInTheDocument();
    expect(screen.getByText("javascript:alert(1)")).toBeInTheDocument();
  });
});

describe("LinkedText", () => {
  it("turns only the addresses into links and never builds markup", () => {
    const { container } = render(<LinkedText text={'Ver https://loja.example/a.\n<img src=x onerror="x"> javascript:x'} />);
    expect(screen.getAllByRole("link")).toHaveLength(1);
    expect(container.querySelector("img")).toBeNull();
    expect(container).toHaveTextContent('<img src=x onerror="x"> javascript:x');
  });
});
