"use client";

import type { ComponentProps } from "react";

import { Input } from "@/components/ui/input";
import { InputGroupInput } from "@/components/ui/input-group";
import { decimalOverZero, isZero, useFilledInput } from "@/lib/filled-input";

export type NumberTextInputProps = Omit<ComponentProps<"input">, "value" | "defaultValue" | "onChange" | "type"> & {
  value: string;
  onChange: (value: string) => void;
  sanitize: (text: string) => string;
  grouped?: boolean;
};

export function NumberTextInput({ value, onChange, sanitize, grouped = false, ...props }: NumberTextInputProps) {
  const filled = useFilledInput(value, props);
  const Control = grouped ? InputGroupInput : Input;

  return (
    <Control
      autoComplete="off"
      {...props}
      {...filled.handlers}
      type="text"
      value={value}
      onChange={({ target }) => {
        const next = sanitize(isZero(value.replace(",", ".")) ? decimalOverZero(target, value) : target.value);
        onChange(next);
      }}
    />
  );
}
