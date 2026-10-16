"use client";

import type { ComponentProps } from "react";

import { Input } from "@/components/ui/input";
import { maskTime } from "@/lib/masks";
import { useForwardedInput, useMaskCaret } from "@/lib/use-mask-caret";
import { cn } from "@/lib/utils";

export const TIME_PLACEHOLDER = "00:00";

export type TimeInputProps = Omit<
  ComponentProps<"input">,
  "value" | "defaultValue" | "onChange" | "type"
> & {
  value: string;
  onChange: (value: string) => void;
};

export function TimeInput({ value, onChange, className, ref, ...props }: TimeInputProps) {
  const input = useForwardedInput(ref);
  const track = useMaskCaret(input);

  return (
    <Input
      placeholder={TIME_PLACEHOLDER}
      {...props}
      ref={input}
      type="text"
      inputMode="numeric"
      autoComplete="off"
      value={value}
      onChange={(event) => {
        track(event);
        onChange(maskTime(event.target.value));
      }}
      className={cn("tabular-nums", className)}
    />
  );
}
