import { readFileSync } from "node:fs";
import { join } from "node:path";

import { render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import LicensesRoute, { metadata } from "./page";

const ROOT = process.cwd();

function read(...parts: string[]): string {
  return readFileSync(join(ROOT, ...parts), "utf8");
}

function renderRoute() {
  render(LicensesRoute());
}

describe("third-party licenses page", () => {
  it("names the page in its title and its one h1", async () => {
    renderRoute();

    expect(metadata.title).toBe("Licenças de terceiros");
    expect(screen.getAllByRole("heading", { level: 1 })).toHaveLength(1);
    expect(screen.getByRole("heading", { level: 1, name: "Licenças de terceiros" })).toBeInTheDocument();
    expect(screen.getByRole("main")).toHaveAttribute("id", "conteudo");
    expect(screen.getByRole("link", { name: "Ir para o conteúdo" })).toHaveAttribute("href", "#conteudo");
  });

  it("lists heic-to, libheif and libde265 with their versions, license and source", async () => {
    renderRoute();

    const converter = screen.getByRole("region", { name: "Conversor de fotos HEIC" });
    for (const [name, source] of [
      ["heic-to 1.6.7", "https://github.com/hoppergee/heic-to/tree/v1.6.7"],
      ["libheif 1.23.7", "https://github.com/strukturag/libheif/tree/v1.23.7"],
      ["libde265 1.0.16", "https://github.com/strukturag/libde265/tree/v1.0.16"],
    ] as const) {
      const item = within(converter).getByRole("heading", { level: 3, name }).closest("li") as HTMLElement;
      expect(within(item).getByText("Licença: LGPL-3.0-or-later")).toBeInTheDocument();
      expect(within(item).getByRole("link", { name: source })).toHaveAttribute("href", source);
    }
    expect(within(converter).getByText("Copyright (c) 2017-2026 Dirk Farin")).toBeInTheDocument();
  });

  it("explains the source offer and how the converter can be replaced", async () => {
    renderRoute();

    expect(screen.getByText(/pode ser pedido por escrito a quem opera este serviço/)).toBeInTheDocument();
    expect(screen.getByText(/servido sem modificações como um arquivo separado, sempre no mesmo endereço/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "/vendor/heic-to/1.6.7/heic-to.js" })).toHaveAttribute(
      "href",
      "/vendor/heic-to/1.6.7/heic-to.js",
    );
    expect(screen.getByText("public/vendor/heic-to/1.6.7/heic-to.js")).toBeInTheDocument();
    expect(screen.getByText(/substituição local de arquivos das ferramentas de desenvolvedor/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Aviso completo em inglês/ })).toHaveAttribute("href", "/licenses/heic-to.txt");
  });

  it("links the license of each font of the printed documents", async () => {
    renderRoute();

    const fonts = screen.getByRole("region", { name: "Fontes dos documentos" });
    for (const [name, file] of [
      [/^Licença de DejaVu Sans/, "dejavu-fonts.txt"],
      [/^Licença de Liberation Sans/, "liberation-fonts.txt"],
    ] as const) {
      expect(within(fonts).getByRole("link", { name })).toHaveAttribute("href", `/licenses/${file}`);
      expect(read("public", "licenses", file)).toMatch(/copyright/i);
    }
  });

  it("shows the full LGPL 3 and GPL 3 texts", async () => {
    renderRoute();

    const texts = screen.getByRole("region", { name: "Textos das licenças" });
    expect(within(texts).getByText("GNU Lesser General Public License, versão 3")).toBeInTheDocument();
    expect(within(texts).getByText("GNU General Public License, versão 3")).toBeInTheDocument();
    expect(texts.textContent).toContain("This version of the GNU Lesser General Public License incorporates");
    expect(texts.textContent).toContain("END OF TERMS AND CONDITIONS");
    expect(within(texts).getAllByRole("link", { name: "Abrir o texto em arquivo" }).map((link) => link.getAttribute("href"))).toEqual([
      "/licenses/lgpl-3.0.txt",
      "/licenses/gpl-3.0.txt",
    ]);
  });
});

describe("license files", () => {
  it("match the heic-to version the app installs", () => {
    const manifest = JSON.parse(read("package.json")) as { dependencies: Record<string, string> };
    const installed = JSON.parse(read("node_modules", "heic-to", "package.json")) as { version: string };

    expect(manifest.dependencies["heic-to"]).toBe("1.6.7");
    expect(installed.version).toBe("1.6.7");
  });

  it("serve the converter as the unmodified heic-to file", () => {
    const served = readFileSync(join(ROOT, "public", "vendor", "heic-to", "1.6.7", "heic-to.js"));
    const packaged = readFileSync(join(ROOT, "node_modules", "heic-to", "dist", "csp", "heic-to.js"));

    expect(served.equals(packaged)).toBe(true);
  });

  it("ship the notice with both full license texts", () => {
    const notice = read("public", "licenses", "heic-to.txt");
    const lgpl = read("public", "licenses", "lgpl-3.0.txt");
    const gpl = read("public", "licenses", "gpl-3.0.txt");

    expect(lgpl).toMatch(/^\s*GNU LESSER GENERAL PUBLIC LICENSE\s+Version 3, 29 June 2007/);
    expect(gpl).toMatch(/^\s*GNU GENERAL PUBLIC LICENSE\s+Version 3, 29 June 2007/);
    expect(notice).toContain("heic-to 1.6.7");
    expect(notice).toContain("libheif 1.23.7");
    expect(notice).toContain("libde265 1.0.16");
    expect(notice).toContain("/vendor/heic-to/1.6.7/heic-to.js");
    expect(notice).toContain("public/vendor/heic-to/1.6.7/heic-to.js");
    expect(notice).not.toContain("chunk");
    expect(notice).toContain(lgpl.trim());
    expect(notice).toContain(gpl.trim());
  });
});
