"use client";

import type { ComponentProps, Ref } from "react";

import { Input } from "@/components/ui/input";

import { useReplaceablePrefill } from "../lib/use-replaceable-prefill";

type SuggestedNumberInputProps = Omit<ComponentProps<typeof Input>, "ref" | "value"> & {
  ref?: Ref<HTMLInputElement>;
  value: string;
  suggested: boolean;
};

export function SuggestedNumberInput({ ref, value, suggested, onFocus, onMouseUp, onClick, ...props }: SuggestedNumberInputProps) {
  const prefill = useReplaceablePrefill({ ref, value, replaceable: suggested, onFocus, onMouseUp, onClick });

  return <Input {...props} {...prefill} value={value} />;
}
