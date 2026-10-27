import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { closeSessionGate, isSessionGateClosed } from "@/lib/session-gate";

import { PublicShell } from "./public-shell";

describe("PublicShell", () => {
  it("shows the brand above the content in main", () => {
    render(
      <PublicShell>
        <h1>Entrar</h1>
      </PublicShell>,
    );

    expect(screen.getByRole("banner")).toHaveTextContent("SCVC Sistemas");
    expect(screen.getByRole("main")).toHaveAttribute("id", "conteudo");
    expect(screen.getByRole("heading", { level: 1, name: "Entrar" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ir para o conteúdo" })).toBeInTheDocument();
  });

  it("opens the session gate when a public page is shown", () => {
    closeSessionGate("/parceiros");

    render(
      <PublicShell>
        <h1>Entrar</h1>
      </PublicShell>,
    );

    expect(isSessionGateClosed()).toBe(false);
  });
});
