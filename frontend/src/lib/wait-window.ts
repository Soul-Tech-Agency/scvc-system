import { useCallback, useState, useSyncExternalStore } from "react";

export type WaitWindow = {
  intervalMs: number;
  maxTries: number;
};

export const ANOTHER_MODULE_WINDOW: WaitWindow = { intervalMs: 3_000, maxTries: 40 };
export const SCHEDULED_JOB_WINDOW: WaitWindow = { intervalMs: 5_000, maxTries: 18 };
export const LONG_JOB_WINDOW: WaitWindow = { intervalMs: 15_000, maxTries: 40 };

export type WaitedQuery<TData> = {
  state: {
    data: TData | undefined;
    dataUpdatedAt: number;
    errorUpdatedAt: number;
  };
};

export class WaitTracker {
  private tries = 0;
  private stamp = 0;
  private timedOut = false;
  private readonly listeners = new Set<() => void>();

  constructor(private readonly window: WaitWindow) {}

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  isTimedOut = (): boolean => this.timedOut;

  restart = (): void => {
    this.tries = 0;
    this.stamp = 0;
    this.setTimedOut(false);
  };

  next(waiting: boolean, stamp: number): number | false {
    if (!waiting) {
      this.restart();
      return false;
    }
    if (stamp !== this.stamp) {
      this.stamp = stamp;
      this.tries += 1;
    }
    if (this.tries > this.window.maxTries) {
      this.setTimedOut(true);
      return false;
    }
    return this.window.intervalMs;
  }

  private setTimedOut(value: boolean): void {
    if (this.timedOut === value) return;
    this.timedOut = value;
    queueMicrotask(() => {
      for (const listener of this.listeners) listener();
    });
  }
}

export function useWaitWindow(window: WaitWindow = ANOTHER_MODULE_WINDOW) {
  const [tracker] = useState(() => new WaitTracker(window));
  const timedOut = useSyncExternalStore(tracker.subscribe, tracker.isTimedOut, () => false);

  const refetchWhile = useCallback(
    <TData>(isWaiting: (data: TData) => boolean) =>
      (query: WaitedQuery<TData>): number | false => {
        const { data, dataUpdatedAt, errorUpdatedAt } = query.state;
        const waiting = data !== undefined && isWaiting(data);
        return tracker.next(waiting, Math.max(dataUpdatedAt, errorUpdatedAt));
      },
    [tracker],
  );

  return { refetchWhile, timedOut, restart: tracker.restart };
}
