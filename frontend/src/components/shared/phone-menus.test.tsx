import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { useLeaveGuard } from "@/lib/use-leave-guard";
import { setViewportWidth } from "@/test/match-media";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { AppShell } from "./app-shell";
import { ConfirmDialog } from "./confirm-dialog";
import { DISCARD_CHANGES } from "./form-actions";
import { UserMenu } from "./user-menu";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

function ChangedPage() {
  const guard = useLeaveGuard(true);
  return (
    <ConfirmDialog
      open={guard.asking}
      onOpenChange={(open) => {
        if (!open) guard.stay();
      }}
      title={DISCARD_CHANGES.title}
      description={DISCARD_CHANGES.description}
      confirmLabel={DISCARD_CHANGES.confirm}
      cancelLabel={DISCARD_CHANGES.cancel}
      onConfirm={guard.leave}
    />
  );
}

function shell(page: ReactNode) {
  return (
    <AppShell
      kind="grain_merchant"
      membership={{ role: "restricted", permissions: ["member:read"] }}
      userMenu={<UserMenu name="Ana Souza" email="ana@exemplo.com.br" onSignOut={vi.fn()} />}
    >
      {page}
    </AppShell>
  );
}

describe("the menus of a phone", () => {
  beforeEach(resetNavigation);

  it.each([
    ["the menu", "Abrir ou fechar o menu", "dialog", "link", "Membros", "/membros"],
    ["the user menu", "Ana", "menu", "menuitem", "Meu perfil", "/perfil"],
  ])("closes %s before the question about changes not saved", async (_which, opener, layer, role, item, path) => {
    setViewportWidth(360);
    renderWithProviders(shell(<ChangedPage />));
    const user = userEvent.setup();

    await user.click(screen.getByRole("button", { name: opener }));
    await user.click(within(await screen.findByRole(layer)).getByRole(role, { name: item }));

    const question = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(screen.queryByRole(layer, { hidden: true })).not.toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
    await user.click(within(question).getByRole("button", { name: "Descartar" }));

    expect(router.push).toHaveBeenCalledExactlyOnceWith(path);
    expect(screen.queryByRole(layer, { hidden: true })).not.toBeInTheDocument();
  });

  it("closes the menu when the page behind it changes, as with the browser's Back", async () => {
    setViewportWidth(360);
    const { rerender } = renderWithProviders(shell(<h1>Parceiros</h1>));
    await userEvent.click(screen.getByRole("button", { name: "Abrir ou fechar o menu" }));
    expect(await screen.findByRole("dialog", { name: "Menu" })).toBeInTheDocument();

    setLocation("/membros");
    rerender(shell(<h1>Membros</h1>));

    expect(screen.queryByRole("dialog", { hidden: true })).not.toBeInTheDocument();
  });
});
