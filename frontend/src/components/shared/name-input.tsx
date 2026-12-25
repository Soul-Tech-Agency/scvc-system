"use client";

import { useQuery, type QueryKey } from "@tanstack/react-query";
import { useId, useState, type ComponentProps, type KeyboardEvent } from "react";

import { SEARCH_DEBOUNCE_MS } from "@/components/shared/search-input";
import { Input } from "@/components/ui/input";
import { Popover, PopoverAnchor, PopoverContent } from "@/components/ui/popover";
import { Skeleton } from "@/components/ui/skeleton";
import { NAME_MAX_LENGTH } from "@/lib/form-schemas";
import { formatCount } from "@/lib/formatters";
import { useDebouncedCallback } from "@/lib/use-debounced-callback";
import { cn } from "@/lib/utils";

export const NAME_SUGGESTIONS_ERROR = "Não foi possível carregar as sugestões.";
export const NAME_SUGGESTIONS_LOADING = "Carregando…";
export const MAX_NAME_SUGGESTIONS = 20;

export function suggestionCountText(count: number): string {
  return count === 1 ? "1 sugestão" : `${formatCount(count)} sugestões`;
}

export type NameInputProps = Omit<
  ComponentProps<"input">,
  "value" | "defaultValue" | "onChange" | "type" | "role"
> & {
  value: string;
  onChange: (value: string) => void;
  suggest: (term: string, signal: AbortSignal) => Promise<readonly string[]>;
  suggestKey: (term: string) => QueryKey;
  canSuggest?: boolean;
};

export function NameInput({
  value,
  onChange,
  suggest,
  suggestKey,
  canSuggest = true,
  className,
  onKeyDown,
  onBlur,
  maxLength = NAME_MAX_LENGTH,
  ...props
}: NameInputProps) {
  const listId = useId();
  const [term, setTerm] = useState("");
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  const deliver = useDebouncedCallback((next: string) => setTerm(next), SEARCH_DEBOUNCE_MS);

  const trimmed = term.trim();
  const query = useQuery({
    queryKey: suggestKey(trimmed),
    queryFn: ({ signal }) => suggest(trimmed, signal),
    enabled: canSuggest && open && trimmed.length > 0,
  });

  const options = (query.data ?? []).slice(0, MAX_NAME_SUGGESTIONS);
  const loading = query.isPending && query.fetchStatus === "fetching";
  const showList = canSuggest && open && trimmed.length > 0 && (loading || query.isError || options.length > 0);
  const optionId = (index: number) => `${listId}-${index}`;

  const close = () => {
    setOpen(false);
    setActive(-1);
  };

  const choose = (name: string) => {
    onChange(name);
    deliver.cancel();
    close();
  };

  const moveTo = (index: number) => {
    setActive(index);
    document.getElementById(optionId(index))?.scrollIntoView({ block: "nearest" });
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    onKeyDown?.(event);
    if (event.defaultPrevented || !showList) return;
    if (event.key === "ArrowDown" && options.length > 0) {
      event.preventDefault();
      moveTo((active + 1) % options.length);
    } else if (event.key === "ArrowUp" && options.length > 0) {
      event.preventDefault();
      moveTo(active <= 0 ? options.length - 1 : active - 1);
    } else if (event.key === "Enter" && active >= 0 && options[active] !== undefined) {
      event.preventDefault();
      choose(options[active]);
    } else if (event.key === "Escape") {
      event.preventDefault();
      close();
    } else if (event.key === "Tab") {
      close();
    }
  };

  return (
    <Popover
      open={showList}
      modal={false}
      onOpenChange={(next) => {
        if (!next) close();
      }}
    >
      <PopoverAnchor asChild>
        <Input
          {...props}
          type="text"
          role={canSuggest ? "combobox" : undefined}
          autoComplete="off"
          maxLength={maxLength}
          aria-autocomplete={canSuggest ? "list" : undefined}
          aria-expanded={canSuggest ? showList : undefined}
          aria-controls={canSuggest ? listId : undefined}
          aria-activedescendant={showList && active >= 0 ? optionId(active) : undefined}
          value={value}
          onChange={(event) => {
            const next = event.target.value;
            onChange(next);
            setActive(-1);
            setOpen(next.trim().length > 0);
            if (canSuggest) deliver.run(next);
          }}
          onKeyDown={handleKeyDown}
          onBlur={(event) => {
            onBlur?.(event);
            close();
          }}
          className={cn("max-md:h-11", className)}
        />
      </PopoverAnchor>
      <PopoverContent
        role="presentation"
        align="start"
        className="max-h-(--radix-popover-content-available-height) w-(--radix-popover-trigger-width) min-w-60 overflow-y-auto p-1"
        onOpenAutoFocus={(event) => event.preventDefault()}
        onCloseAutoFocus={(event) => event.preventDefault()}
        onMouseDown={(event) => event.preventDefault()}
      >
        <ul id={listId} role="listbox" aria-busy={loading || undefined} className="flex flex-col">
          {loading ? (
            <li role="option" aria-selected={false} aria-disabled="true" className="p-1">
              <span className="sr-only">{NAME_SUGGESTIONS_LOADING}</span>
              <Skeleton className="h-8" />
            </li>
          ) : query.isError ? (
            <li
              role="option"
              aria-selected={false}
              aria-disabled="true"
              className="px-2 py-1.5 text-sm text-muted-foreground"
            >
              {NAME_SUGGESTIONS_ERROR}
            </li>
          ) : (
            options.map((name, index) => (
              <li
                key={name}
                id={optionId(index)}
                role="option"
                aria-selected={index === active}
                onClick={() => choose(name)}
                onPointerMove={() => setActive(index)}
                className={cn(
                  "cursor-default rounded-sm px-2 py-1.5 text-sm select-none max-md:min-h-11",
                  index === active && "bg-accent text-accent-foreground",
                )}
              >
                {name}
              </li>
            ))
          )}
        </ul>
      </PopoverContent>
      <p aria-live="polite" className="sr-only">
        {showList && !loading && !query.isError ? suggestionCountText(options.length) : ""}
      </p>
    </Popover>
  );
}
