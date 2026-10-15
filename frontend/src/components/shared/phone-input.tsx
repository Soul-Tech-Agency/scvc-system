"use client";

import type { ComponentProps } from "react";

import { Input } from "@/components/ui/input";
import { maskPhone, toApiPhone } from "@/lib/masks";
import { useForwardedInput, useMaskCaret } from "@/lib/use-mask-caret";
import { cn } from "@/lib/utils";

export type PhoneInputProps = Omit<
  ComponentProps<"input">,
  "value" | "defaultValue" | "onChange" | "type"
> & {
  value: string;
  onChange: (value: string) => void;
};

export function PhoneInput({ value, onChange, className, ref, ...props }: PhoneInputProps) {
  const input = useForwardedInput(ref);
  const track = useMaskCaret(input);
  return (
    <Input
      placeholder="(14) 99999-9999"
      {...props}
      type="tel"
      inputMode="tel"
      autoComplete="tel-national"
      value={maskPhone(value)}
      ref={input}
      onChange={(event) => {
        track(event);
        onChange(toApiPhone(event.target.value));
      }}
      className={cn("tabular-nums", className)}
    />
  );
}
