import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";

import GlobalError from "./global-error";

vi.mock("@/lib/fonts", () => ({
  plexSans: { variable: "font-plex-sans" },
  plexMono: { variable: "font-plex-mono" },
}));

vi.mock("./globals.css", () => ({}));

describe("global error page", () => {
  it("renders its own document in pt-BR with the server error state", () => {
    const markup = renderToStaticMarkup(
      <GlobalError error={new Error("boom")} retry={() => undefined} />,
    );

    expect(markup).toContain('<html lang="pt-BR"');
    expect(markup).toContain("<title>Não foi possível carregar · SCVC Sistemas</title>");
    expect(markup).toContain('<main id="conteudo"');
    expect(markup).toMatch(/<h1[^>]*>Não foi possível carregar<\/h1>/);
    expect(markup).toContain("Tentar de novo");
  });
});
