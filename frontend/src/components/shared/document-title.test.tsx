import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { DocumentTitle } from "./document-title";

describe("DocumentTitle", () => {
  it("names the page while it is shown, even when another title is added later", async () => {
    const other = document.createElement("title");
    other.textContent = "Digite o código · SCVC Sistemas";
    document.head.append(other);

    const { unmount, rerender } = render(<DocumentTitle title="Confirme seu cadastro" />);
    expect(document.title).toBe("Confirme seu cadastro · SCVC Sistemas");

    const later = document.createElement("title");
    later.textContent = "Outro · SCVC Sistemas";
    document.head.prepend(later);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(document.title).toBe("Confirme seu cadastro · SCVC Sistemas");

    rerender(<DocumentTitle title="Digite o código" />);
    expect(document.title).toBe("Digite o código · SCVC Sistemas");

    unmount();
    expect(document.title).toBe("Outro · SCVC Sistemas");
    later.remove();
    other.remove();
  });
});
