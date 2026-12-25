type Settle = () => Promise<unknown>;

const settled: Settle = () => Promise.resolve();

let settle = settled;

export function watchAddress(pending: Settle): () => void {
  settle = pending;
  return () => {
    settle = settled;
  };
}

export function whenAddressSettles(leave: () => void): void {
  void settle().then(leave, leave);
}

export function addressSettled(limitMs: number): Promise<void> {
  return new Promise((resolve) => {
    const limit = setTimeout(resolve, limitMs);
    whenAddressSettles(() => {
      clearTimeout(limit);
      resolve();
    });
  });
}
