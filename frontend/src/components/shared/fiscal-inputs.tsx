"use client";

import type { ComponentProps } from "react";

import { Input } from "@/components/ui/input";
import {
  groupAccessKey,
  maskNcm,
  normalizeAccessKey,
  normalizeNcm,
} from "@/lib/fiscal-formats";
import { useForwardedInput, useMaskCaret } from "@/lib/use-mask-caret";
import { cn } from "@/lib/utils";

type MaskedInputProps = Omit<
  ComponentProps<"input">,
  "value" | "defaultValue" | "onChange" | "type"
> & {
  value: string;
  onChange: (value: string) => void;
};

export function NcmInput({ value, onChange, className, ref, ...props }: MaskedInputProps) {
  const input = useForwardedInput(ref);
  const track = useMaskCaret(input);
  return (
    <Input
      autoComplete="off"
      {...props}
      type="text"
      inputMode="numeric"
      value={maskNcm(value)}
      ref={input}
      onChange={(event) => {
        track(event);
        onChange(normalizeNcm(event.target.value));
      }}
      className={cn("max-w-40 tabular-nums", className)}
    />
  );
}

export function AccessKeyInput({ value, onChange, className, ref, ...props }: MaskedInputProps) {
  const input = useForwardedInput(ref);
  const track = useMaskCaret(input);
  return (
    <Input
      autoComplete="off"
      {...props}
      type="text"
      inputMode="numeric"
      spellCheck={false}
      value={groupAccessKey(value)}
      ref={input}
      onChange={(event) => {
        track(event);
        onChange(normalizeAccessKey(event.target.value));
      }}
      className={cn("font-mono tabular-nums", className)}
    />
  );
}
