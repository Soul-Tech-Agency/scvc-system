import { act, fireEvent, render, screen } from "@testing-library/react";
import { toast } from "sonner";
import { afterEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";

import { Toaster } from "./sonner";

function renderToaster() {
  return render(
    <Toaster
      position="bottom-right"
      mobileOffset={{ bottom: 80 }}
      duration={5000}
      hotkey={[]}
      customAriaLabel="Notificações"
    />,
  );
}

describe("Toaster", () => {
  afterEach(() => {
    toast.dismiss();
    vi.useRealTimers();
  });

  it("labels its region in pt-BR and announces politely", () => {
    renderToaster();

    const region = screen.getByRole("region", { name: "Notificações" });
    expect(region).toHaveAttribute("aria-live", "polite");
  });

  it("writes in the font of the rest of the app, not in the library's own", async () => {
    renderToaster();

    act(() => {
      toast.success("Alterações salvas.");
    });

    const text = await screen.findByText("Alterações salvas.");
    expect(text.closest<HTMLElement>("[data-sonner-toaster]")?.style.fontFamily).toBe("inherit");
  });

  it("shows a success toast and removes it after 5 seconds", async () => {
    vi.useFakeTimers();
    renderToaster();

    act(() => {
      toast.success("Alterações salvas.");
    });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(100);
    });
    expect(screen.getByText("Alterações salvas.")).toBeInTheDocument();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(6000);
    });
    expect(screen.queryByText("Alterações salvas.")).not.toBeInTheDocument();
  });

  it("keeps an error toast until it is dismissed and gives it a close button named Fechar (design-system 6.8)", async () => {
    vi.useFakeTimers();
    renderToaster();

    act(() => {
      notify.error("Sem conexão com o servidor. Confira a internet e tente de novo.");
    });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(60_000);
    });
    expect(
      screen.getByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Fechar" }));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1_000);
    });

    expect(
      screen.queryByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).not.toBeInTheDocument();
  });

  it("removes a success toast of the helper after 5 seconds", async () => {
    vi.useFakeTimers();
    renderToaster();

    act(() => {
      notify.success("Parceiro cadastrado.");
    });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(100);
    });
    expect(screen.getByText("Parceiro cadastrado.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Fechar" })).not.toBeInTheDocument();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(6_000);
    });
    expect(screen.queryByText("Parceiro cadastrado.")).not.toBeInTheDocument();
  });
});
