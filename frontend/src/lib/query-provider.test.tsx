import { useQuery } from "@tanstack/react-query";
import { render, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/lib/api/api-error";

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
