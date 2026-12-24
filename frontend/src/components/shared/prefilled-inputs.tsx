"use client";

import { useReplaceablePrefill } from "@/lib/use-replaceable-prefill";

import { MoneyInput, type MoneyInputProps } from "./money-input";
import { QuantityInput, type StandardQuantityInputProps } from "./quantity-input";

type Prefilled = { replaceable: boolean };

export function PrefilledMoneyInput({
  ref,
  value,
  replaceable,
  onFocus,
  onMouseUp,
  onClick,
  ...props
}: MoneyInputProps & Prefilled) {
  const prefill = useReplaceablePrefill({ ref, value, replaceable, onFocus, onMouseUp, onClick });

  return <MoneyInput {...props} {...prefill} value={value} />;
}

export function PrefilledQuantityInput({
  ref,
  value,
  replaceable,
  onFocus,
  onMouseUp,
  onClick,
  ...props
}: StandardQuantityInputProps & Prefilled) {
  const prefill = useReplaceablePrefill({ ref, value, replaceable, onFocus, onMouseUp, onClick });

  return <QuantityInput {...props} {...prefill} value={value} />;
}
