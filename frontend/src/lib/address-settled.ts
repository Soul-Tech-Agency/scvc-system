export const ADDRESS_WAIT_LIMIT_MS = 1_500;

type Settle = () => Promise<unknown>;

const settled: Settle = () => Promise.resolve();

let settle = settled;

export function watchAddress(pending: Settle): () => void {
  settle = pending;
  return () => {
    settle = settled;
  };
}

export function whenAddressSettles(proceed: () => void): void {
  let done = false;
  const once = () => {
    if (done) return;
    done = true;
    clearTimeout(limit);
    proceed();
  };
  const limit = setTimeout(once, ADDRESS_WAIT_LIMIT_MS);
  void settle().then(once, once);
}
