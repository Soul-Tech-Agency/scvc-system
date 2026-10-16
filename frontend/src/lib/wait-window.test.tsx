import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { act, render, screen, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import { WaitTracker, useWaitWindow } from "./wait-window";

describe("WaitTracker", () => {
  it("asks again at the window's interval while the record waits", () => {
    const tracker = new WaitTracker({ intervalMs: 3_000, maxTries: 2 });

    expect(tracker.next(true, 1)).toBe(3_000);
    expect(tracker.next(true, 1)).toBe(3_000);
    expect(tracker.next(true, 2)).toBe(3_000);
  });

  it("stops after its tries and says it timed out", async () => {
    const tracker = new WaitTracker({ intervalMs: 3_000, maxTries: 2 });
    let changes = 0;
    tracker.subscribe(() => {
      changes += 1;
    });

    tracker.next(true, 1);
    tracker.next(true, 2);
    expect(tracker.next(true, 3)).toBe(false);
    expect(tracker.isTimedOut()).toBe(true);
    await Promise.resolve();
    expect(changes).toBe(1);
  });

  it("stops asking and starts over when the record settles", () => {
    const tracker = new WaitTracker({ intervalMs: 3_000, maxTries: 1 });

    tracker.next(true, 1);
    tracker.next(true, 2);
    expect(tracker.isTimedOut()).toBe(true);

    expect(tracker.next(false, 3)).toBe(false);
    expect(tracker.isTimedOut()).toBe(false);
    expect(tracker.next(true, 4)).toBe(3_000);
  });

  it("starts a new window when the person asks to refresh", () => {
    const tracker = new WaitTracker({ intervalMs: 3_000, maxTries: 1 });
    tracker.next(true, 1);
    tracker.next(true, 2);

    tracker.restart();

    expect(tracker.isTimedOut()).toBe(false);
    expect(tracker.next(true, 2)).toBe(3_000);
  });
});

function Waiting({ answers }: { answers: string[] }) {
  const wait = useWaitWindow({ intervalMs: 10, maxTries: 3 });
  const query = useQuery({
    queryKey: ["waiting"],
    queryFn: () => answers.shift() ?? "requested",
    refetchInterval: wait.refetchWhile((status: string) => status === "requested"),
  });
  return (
    <>
      <p>{query.data}</p>
      {wait.timedOut ? <p>Ainda não respondeu</p> : null}
    </>
  );
}

function wrapper(client: QueryClient) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
  };
}

describe("useWaitWindow", () => {
  it("reads the record again until it settles", async () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(<Waiting answers={["requested", "requested", "posted"]} />, { wrapper: wrapper(client) });

    expect(await screen.findByText("posted")).toBeInTheDocument();
    expect(screen.queryByText("Ainda não respondeu")).not.toBeInTheDocument();
  });

  it("gives up after the window and says so", async () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(<Waiting answers={[]} />, { wrapper: wrapper(client) });

    expect(await screen.findByText("Ainda não respondeu")).toBeInTheDocument();
    const fetches = client.getQueryState(["waiting"])?.dataUpdateCount ?? 0;
    await act(() => new Promise((resolve) => window.setTimeout(resolve, 50)));
    await waitFor(() => expect(client.getQueryState(["waiting"])?.dataUpdateCount).toBe(fetches));
    expect(fetches).toBe(4);
  });
});
