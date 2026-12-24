"use client";

import { MoneyInput, type MoneyInputProps } from "@/components/shared/money-input";
import { QuantityInput, type StandardQuantityInputProps } from "@/components/shared/quantity-input";

import { useReplaceablePrefill } from "../lib/use-replaceable-prefill";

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
