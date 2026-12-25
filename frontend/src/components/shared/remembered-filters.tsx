"use client";

import { useQueryClient } from "@tanstack/react-query";
import { usePathname, useSearchParams } from "next/navigation";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";

import { useActiveCompany, type ActiveCompany } from "@/lib/account/active-company-context";
import { missingChoices } from "@/lib/missing-choices";
import { hasPermission } from "@/lib/permissions";
import {
  RememberedFiltersContext,
  readRememberedFilters,
  writeRememberedFilters,
  type RememberedScope,
} from "@/lib/remembered-filters";
import {
  carriesChoices,
  dependentsOf,
  hasFilters,
  pageSizeOnly,
  permittedValues,
  rememberedParamsOf,
  rememberedValuesIn,
  withoutAllHarvests,
  type RememberedParams,
  type RememberedValues,
} from "@/lib/remembered-screens";
import { clearTraversal, isTraversal } from "@/lib/traversal";

function sameValues(left: RememberedValues, right: RememberedValues): boolean {
  const names = Object.keys(left);
  return names.length === Object.keys(right).length && names.every((name) => left[name] === right[name]);
}

function replaceSearch(change: (search: URLSearchParams) => void): boolean {
  const url = new URL(window.location.href);
  change(url.searchParams);
  try {
    window.history.replaceState(null, "", url);
    return true;
  } catch {
    return false;
  }
}

function RememberingScreen({
  screen,
  params,
  userId,
  active,
  children,
}: {
  screen: string;
  params: RememberedParams;
  userId: string;
  active: ActiveCompany;
  children: ReactNode;
}) {
  const queryClient = useQueryClient();
  const search = useSearchParams();
  const address = search.toString();
  const companyId = active.company.id;
  const scope = useMemo<RememberedScope>(() => ({ userId, companyId, screen }), [userId, companyId, screen]);
  const values = useMemo(() => rememberedValuesIn(params, new URLSearchParams(address)), [params, address]);

  const [opening] = useState(() => {
    const saved = permittedValues(screen, params, readRememberedFilters(scope, params), (permission) =>
      hasPermission(active.membership, permission),
    );
    const kept = Object.keys(saved).length > 0;
    const restores = kept && !carriesChoices(search) && !isTraversal(screen, address);
    return { saved, restores, owned: restores || (kept && sameValues(saved, values)) };
  });
  const [ready, setReady] = useState(!opening.restores);
  const [restored, setRestored] = useState(opening.restores && hasFilters(opening.saved));
  const settled = useRef<{ scope: RememberedScope; values: RememberedValues } | null>(null);
  const cleared = useRef(false);
  const dropping = useRef(false);
  const owned = useRef(opening.owned);

  if (!ready && sameValues(values, opening.saved)) setReady(true);

  useLayoutEffect(() => {
    if (ready || window.location.pathname !== screen) return;
    const replaced = replaceSearch((next) => {
      for (const [name, value] of Object.entries(opening.saved)) next.set(name, value);
    });
    if (!replaced) {
      owned.current = false;
      queueMicrotask(() => {
        setRestored(false);
        setReady(true);
      });
    }
  }, [ready, screen, opening]);

  useEffect(() => {
    if (!ready || window.location.pathname !== screen) return;
    const before = settled.current;
    settled.current = { scope, values };
    if (before === null || before.scope !== scope) return;
    const wasCleared = cleared.current;
    cleared.current = false;
    if (sameValues(before.values, values)) return;
    writeRememberedFilters(scope, wasCleared ? withoutAllHarvests(values) : values);
    if (dropping.current) {
      dropping.current = false;
      if (hasFilters(values)) return;
    }
    owned.current = false;
    setRestored(false);
  }, [ready, screen, scope, values, address]);

  useEffect(() => {
    if (!ready || !owned.current) return;
    const cache = queryClient.getQueryCache();
    const drop = () => {
      if (!owned.current || dropping.current || window.location.pathname !== screen) return;
      const missing = missingChoices(values, cache.getAll());
      if (missing.length === 0) return;
      dropping.current = replaceSearch((next) => {
        for (const name of [...missing, ...dependentsOf(screen, missing)]) next.delete(name);
      });
    };
    drop();
    return cache.subscribe((event) => {
      if (event.type === "updated") queueMicrotask(drop);
    });
  }, [ready, screen, values, queryClient]);

  const forget = useCallback(() => {
    cleared.current = true;
    writeRememberedFilters(scope, pageSizeOnly(values));
    setRestored(false);
  }, [scope, values]);
  const context = useMemo(() => ({ restored, forget }), [restored, forget]);

  return (
    <RememberedFiltersContext.Provider value={context}>{ready ? children : null}</RememberedFiltersContext.Provider>
  );
}

export function RememberedFilters({ children }: { children: ReactNode }) {
  const pathname = usePathname();
  const active = useActiveCompany();
  const [screen] = useState(pathname);
  const params = useMemo(() => rememberedParamsOf(screen), [screen]);

  useEffect(clearTraversal, []);

  if (!params || !active?.userId) return children;
  return (
    <RememberingScreen screen={screen} params={params} userId={active.userId} active={active}>
      {children}
    </RememberingScreen>
  );
}
