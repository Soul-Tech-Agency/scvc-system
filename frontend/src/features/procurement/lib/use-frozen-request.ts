import { useState } from "react";

import type { PurchaseRequest, Quote } from "../api/purchase-requests";
import { changesBetween, type RequestChange } from "./request-changes";

type Frozen<R> = { request: R; quote: Quote | null };

function currentQuote(request: PurchaseRequest | null, quote: Quote | null): Quote | null {
  return request?.quotes?.find((item) => item.id === quote?.id) ?? quote;
}

export function useFrozenRequest<R extends PurchaseRequest | null>(live: R, liveQuote: Quote | null, open: boolean) {
  const [frozen, setFrozen] = useState<Frozen<R>>(() => ({ request: live, quote: currentQuote(live, liveQuote) }));
  const [wasOpen, setWasOpen] = useState(open);
  const [waiting, setWaiting] = useState(false);
  const [changes, setChanges] = useState<readonly RequestChange[]>([]);

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setFrozen({ request: live, quote: currentQuote(live, liveQuote) });
      setWaiting(false);
      setChanges([]);
    }
  } else if (waiting && live && frozen.request && live.version > frozen.request.version) {
    setWaiting(false);
    setChanges(changesBetween(frozen.request, live, frozen.quote?.id ?? null));
    setFrozen({ request: live, quote: currentQuote(live, frozen.quote) });
  }

  return {
    ...frozen,
    changes,
    keepWithNext: () => setWaiting(true),
    adopt: (request: R) => {
      setChanges([]);
      setFrozen((current) => ({ request, quote: current.quote }));
    },
  };
}
