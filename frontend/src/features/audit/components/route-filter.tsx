"use client";

import { useEffect, useId, useState } from "react";

import { useInsideFilterSheet } from "@/components/shared/filter-bar";
import { SEARCH_DEBOUNCE_MS } from "@/components/shared/search-input";
import { InputGroup, InputGroupAddon, InputGroupInput } from "@/components/ui/input-group";
import { useDebouncedCallback } from "@/lib/use-debounced-callback";

import { ROUTE_MAX_LENGTH } from "../lib/audit-params";

export const ROUTE_LABEL = "Rota";
export const ROUTE_PLACEHOLDER = "Ex.: /partners/{id}";
export const ROUTE_HELPER = "Use o caminho como aparece na lista.";

function routeValue(text: string): string | null {
  const trimmed = text.trim();
  return trimmed === "" ? null : trimmed;
}

export function RouteFilter({
  value,
  onChange,
}: {
  value: string | null;
  onChange: (value: string | null) => void;
}) {
  const id = useId();
  const helperId = `${id}-helper`;
  const insideSheet = useInsideFilterSheet();
  const [text, setText] = useState(value ?? "");
  const [synced, setSynced] = useState(value);
  const [sent, setSent] = useState(value);
  const [outsideChanges, setOutsideChanges] = useState(0);
  const send = (next: string) => {
    const route = routeValue(next);
    setSent(route);
    onChange(route);
  };
  const debounced = useDebouncedCallback(send, SEARCH_DEBOUNCE_MS);
  const cancelPending = debounced.cancel;

  if (value !== synced) {
    setSynced(value);
    if (value !== sent) {
      setSent(value);
      setText(value ?? "");
      setOutsideChanges((count) => count + 1);
    }
  }

  useEffect(() => {
    if (outsideChanges > 0) cancelPending();
  }, [outsideChanges, cancelPending]);

  return (
    <div className="flex w-full flex-col gap-1 md:w-72">
      <InputGroup>
        <InputGroupAddon>
          <label htmlFor={id} className="text-foreground">
            {ROUTE_LABEL}
          </label>
        </InputGroupAddon>
        <InputGroupInput
          id={id}
          type="text"
          autoComplete="off"
          spellCheck={false}
          maxLength={ROUTE_MAX_LENGTH}
          placeholder={ROUTE_PLACEHOLDER}
          aria-describedby={helperId}
          value={text}
          onChange={(event) => {
            setText(event.target.value);
            if (insideSheet) send(event.target.value);
            else debounced.run(event.target.value);
          }}
          onKeyDown={(event) => {
            if (event.key !== "Enter") return;
            event.preventDefault();
            debounced.cancel();
            send(text);
          }}
        />
      </InputGroup>
      <p id={helperId} className="text-sm text-muted-foreground">
        {ROUTE_HELPER}
      </p>
    </div>
  );
}
