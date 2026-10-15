"use client";

import type { ComponentProps } from "react";

import { Input } from "@/components/ui/input";
import { maskDocument, normalizeDocument } from "@/lib/masks";
import { useForwardedInput, useMaskCaret } from "@/lib/use-mask-caret";
import { cn } from "@/lib/utils";

export type DocumentInputProps = Omit<
  ComponentProps<"input">,
  "value" | "defaultValue" | "onChange" | "type"
> & {
  value: string;
  onChange: (value: string) => void;
};

export function DocumentInput({ value, onChange, className, ref, ...props }: DocumentInputProps) {
  const input = useForwardedInput(ref);
  const track = useMaskCaret(input);
  return (
    <Input
      {...props}
      type="text"
      inputMode="text"
      autoCapitalize="characters"
      autoComplete="off"
      spellCheck={false}
      value={maskDocument(value)}
      ref={input}
      onChange={(event) => {
        track(event);
        onChange(normalizeDocument(event.target.value));
      }}
      className={cn("tabular-nums", className)}
    />
  );
}
