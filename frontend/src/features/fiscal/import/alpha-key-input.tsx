"use client";

import type { ComponentProps } from "react";

import { Input } from "@/components/ui/input";
import { useForwardedInput, useMaskCaret } from "@/lib/use-mask-caret";
import { cn } from "@/lib/utils";

import { groupImportKey, normalizeImportKey } from "./access-key";

type AlphaKeyInputProps = Omit<ComponentProps<"input">, "value" | "defaultValue" | "onChange" | "type"> & {
  value: string;
  onChange: (value: string) => void;
};

export function AlphaKeyInput({ value, onChange, className, ref, ...props }: AlphaKeyInputProps) {
  const input = useForwardedInput(ref);
  const track = useMaskCaret(input);
  return (
    <Input
      autoComplete="off"
      autoCapitalize="characters"
      spellCheck={false}
      {...props}
      type="text"
      inputMode="text"
      value={groupImportKey(value)}
      ref={input}
      onChange={(event) => {
        track(event);
        onChange(normalizeImportKey(event.target.value));
      }}
      className={cn("font-mono tabular-nums max-md:h-11", className)}
    />
  );
}
