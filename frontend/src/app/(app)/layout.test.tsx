import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import AppLayout from "./layout";

const NEVER = new Promise<never>(() => undefined);

vi.mock("@/components/shared/account-shell", async (importOriginal) => {
  const original = await importOriginal<typeof import("@/components/shared/account-shell")>();
  return {
    ...original,
    AccountShell: function SuspendedShell(): never {
      throw NEVER;
    },
  };
});

describe("app layout", () => {
  it("shows the shell's loading frame, without the page, while the shell waits for the URL", () => {
    render(
      <AppLayout>
        <h1>Parceiro</h1>
      </AppLayout>,
    );

    expect(screen.getByRole("main")).toHaveAttribute("id", "conteudo");
    expect(screen.getByRole("status")).toHaveTextContent("Carregando…");
    expect(screen.queryByRole("heading", { name: "Parceiro" })).not.toBeInTheDocument();
  });
});
