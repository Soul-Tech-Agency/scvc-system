"use client";

import { REGEXP_ONLY_DIGITS } from "input-otp";
import type { Ref } from "react";

import {
  InputOTP,
  InputOTPGroup,
  InputOTPSlot,
} from "@/components/ui/input-otp";
import { onlyDigits } from "@/lib/masks";

export const CODE_LENGTH = 6;
export const CODE_LABEL = "Código de 6 dígitos";

const SLOTS = Array.from({ length: CODE_LENGTH }, (_, index) => index);

export type CodeInputProps = {
  value: string;
  onChange: (value: string) => void;
  onComplete?: (code: string) => void;
  id?: string;
  name?: string;
  disabled?: boolean;
  autoFocus?: boolean;
  onBlur?: () => void;
  ref?: Ref<HTMLInputElement>;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
  "aria-required"?: boolean;
};

export function CodeInput({ value, onChange, onComplete, ...props }: CodeInputProps) {
  return (
    <InputOTP
      {...props}
      maxLength={CODE_LENGTH}
      pattern={REGEXP_ONLY_DIGITS}
      inputMode="numeric"
      autoComplete="one-time-code"
      pasteTransformer={onlyDigits}
      value={value}
      onChange={(next: string) => onChange(onlyDigits(next))}
      onComplete={(code: string) => onComplete?.(code)}
    >
      <InputOTPGroup>
        {SLOTS.map((index) => (
          <InputOTPSlot
            key={index}
            index={index}
            aria-invalid={props["aria-invalid"]}
            className="size-11 text-xl tabular-nums"
          />
        ))}
      </InputOTPGroup>
    </InputOTP>
  );
}
