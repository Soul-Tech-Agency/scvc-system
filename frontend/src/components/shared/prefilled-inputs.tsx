"use client";

import { useReplaceablePrefill } from "@/lib/use-replaceable-prefill";

import { MoneyInput, type MoneyInputProps } from "./money-input";

export function PrefilledMoneyInput({
  ref,
  value,
  replaceable,
  onFocus,
  onMouseUp,
  onClick,
  ...props
}: MoneyInputProps & { replaceable: boolean }) {
  const prefill = useReplaceablePrefill({ ref, value, replaceable, onFocus, onMouseUp, onClick });

  return <MoneyInput {...props} {...prefill} value={value} />;
}
