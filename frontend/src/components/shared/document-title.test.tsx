import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { DocumentTitle } from "./document-title";

describe("DocumentTitle", () => {
  it("names the page while it is shown, even when another title is added later", async () => {
    const other = document.createElement("title");
    other.textContent = "Digite o código · Management";
    document.head.append(other);

    const { unmount, rerender } = render(<DocumentTitle title="Confirme seu cadastro" />);
    expect(document.title).toBe("Confirme seu cadastro · Management");

    const later = document.createElement("title");
    later.textContent = "Outro · Management";
    document.head.prepend(later);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(document.title).toBe("Confirme seu cadastro · Management");

    rerender(<DocumentTitle title="Digite o código" />);
    expect(document.title).toBe("Digite o código · Management");

    unmount();
    expect(document.title).toBe("Outro · Management");
    later.remove();
    other.remove();
  });
});
