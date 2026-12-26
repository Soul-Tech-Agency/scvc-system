import { useIsMutating, useMutation, useQuery } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { shareSessionUser } from "@/lib/active-company";
import { ApiError } from "@/lib/api/api-error";
import { otherTabSignsInAs } from "@/test/other-tab";

import { QueryProvider } from "./query-provider";

const { replace } = vi.hoisted(() => ({ replace: vi.fn() }));

vi.mock("next/navigation", () => ({
  useRouter: () => ({ replace }),
}));

function FailingQuery({ status }: { status: number }) {
  useQuery({
    queryKey: ["failing", status],
    queryFn: () =>
      Promise.reject(new ApiError({ status, code: "x", message: "Mensagem." })),
  });
  return null;
}

function PendingWrite() {
  const { mutate } = useMutation({ mutationFn: () => new Promise<void>(() => undefined) });
  return <button onClick={() => mutate()}>{useIsMutating() > 0 ? "Salvando" : "Salvar"}</button>;
}

describe("QueryProvider", () => {
  afterEach(() => {
    replace.mockReset();
    window.history.pushState({}, "", "/");
  });

  it("sends a 401 to /entrar keeping the relative path", async () => {
    window.history.pushState({}, "", "/parceiros?busca=joao");

    render(
      <QueryProvider>
        <FailingQuery status={401} />
      </QueryProvider>,
    );

    await waitFor(() =>
      expect(replace).toHaveBeenCalledWith(
        "/entrar?retorno=%2Fparceiros%3Fbusca%3Djoao&motivo=sessao",
      ),
    );
  });

  it("stays on the public pages after a 401", async () => {
    window.history.pushState({}, "", "/entrar");

    render(
      <QueryProvider>
        <FailingQuery status={401} />
      </QueryProvider>,
    );

    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(replace).not.toHaveBeenCalled();
  });

  it("forgets the writes under way when another tab signs in a different person", async () => {
    shareSessionUser("user-a");
    render(
      <QueryProvider>
        <PendingWrite />
      </QueryProvider>,
    );
    fireEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByRole("button", { name: "Salvando" })).toBeInTheDocument();

    otherTabSignsInAs("user-b");

    expect(await screen.findByRole("button", { name: "Salvar" })).toBeInTheDocument();
  });

  it("does not redirect on a 403", async () => {
    window.history.pushState({}, "", "/membros");

    render(
      <QueryProvider>
        <FailingQuery status={403} />
      </QueryProvider>,
    );

    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(replace).not.toHaveBeenCalled();
  });
});
