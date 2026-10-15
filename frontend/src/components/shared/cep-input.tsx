"use client";

import type { ComponentProps } from "react";

import { Input } from "@/components/ui/input";
import { maskCep, normalizeCep } from "@/lib/masks";
import { useForwardedInput, useMaskCaret } from "@/lib/use-mask-caret";
import { cn } from "@/lib/utils";

export type CepInputProps = Omit<
  ComponentProps<"input">,
  "value" | "defaultValue" | "onChange" | "type"
> & {
  value: string;
  onChange: (value: string) => void;
};

export function CepInput({ value, onChange, className, ref, ...props }: CepInputProps) {
  const input = useForwardedInput(ref);
  const track = useMaskCaret(input);
  return (
    <Input
      {...props}
      type="text"
      inputMode="numeric"
      autoComplete="postal-code"
      value={maskCep(value)}
      ref={input}
      onChange={(event) => {
        track(event);
        onChange(normalizeCep(event.target.value));
      }}
      className={cn("max-w-32 tabular-nums", className)}
    />
  );
}
