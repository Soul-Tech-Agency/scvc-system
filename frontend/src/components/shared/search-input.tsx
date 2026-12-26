"use client";

import { Search, X } from "lucide-react";
import { useRef, useState } from "react";

import { useFilterOnPaper } from "@/components/shared/filter-bar";
import {
  InputGroup,
  InputGroupAddon,
  InputGroupButton,
  InputGroupInput,
} from "@/components/ui/input-group";
import { SEARCH_MAX_LENGTH, cleanSearch } from "@/lib/normalize-search";
import { useDebouncedCallback } from "@/lib/use-debounced-callback";
import { cn } from "@/lib/utils";

export const SEARCH_DEBOUNCE_MS = 300;
export const CLEAR_SEARCH_LABEL = "Limpar busca";

export type SearchInputProps = {
  value: string;
  onSearch: (value: string) => void;
  label: string;
  placeholder: string;
  searchOn?: "typing" | "enter";
  describedBy?: string;
  className?: string;
};

export function SearchInput({
  value,
  onSearch,
  label,
  placeholder,
  searchOn = "typing",
  describedBy,
  className,
}: SearchInputProps) {
  const input = useRef<HTMLInputElement>(null);
  const [text, setText] = useState(value);
  const [sent, setSent] = useState(value);
  const [synced, setSynced] = useState(value);
  useFilterOnPaper("Busca", value ? `“${value}”` : null);

  if (value !== synced) {
    setSynced(value);
    if (value !== sent) {
      setText(value);
      setSent(value);
    }
  }

  const search = (next: string) => {
    const cleaned = cleanSearch(next);
    setSent(cleaned);
    onSearch(cleaned);
  };
  const debounced = useDebouncedCallback((next: string) => {
    if (cleanSearch(next) !== sent) search(next);
  }, SEARCH_DEBOUNCE_MS);

  const clear = () => {
    debounced.cancel();
    setText("");
    search("");
    input.current?.focus();
  };

  return (
    <div role="search" aria-label={label} className={cn("w-full md:w-60 xl:w-72", className)}>
      <InputGroup>
        <InputGroupAddon>
          <Search aria-hidden="true" />
        </InputGroupAddon>
        <InputGroupInput
          ref={input}
          type="text"
          enterKeyHint="search"
          autoComplete="off"
          maxLength={SEARCH_MAX_LENGTH}
          aria-label={label}
          aria-describedby={describedBy}
          placeholder={placeholder}
          value={text}
          onChange={(event) => {
            setText(event.target.value);
            if (searchOn === "typing") debounced.run(event.target.value);
          }}
          onKeyDown={(event) => {
            if (event.key !== "Enter") return;
            event.preventDefault();
            debounced.cancel();
            search(text);
          }}
        />
        {text ? (
          <InputGroupAddon align="inline-end">
            <InputGroupButton
              size="icon-sm"
              aria-label={CLEAR_SEARCH_LABEL}
              onClick={clear}
              className="max-md:size-11"
            >
              <X aria-hidden="true" />
            </InputGroupButton>
          </InputGroupAddon>
        ) : null}
      </InputGroup>
    </div>
  );
}
