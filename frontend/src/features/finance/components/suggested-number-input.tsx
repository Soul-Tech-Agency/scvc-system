"use client";

import type { ComponentProps, Ref } from "react";

import { Input } from "@/components/ui/input";
import { useFilledInput } from "@/lib/filled-input";

type SuggestedNumberInputProps = Omit<ComponentProps<typeof Input>, "ref" | "value"> & {
  ref?: Ref<HTMLInputElement>;
  value: string;
  suggested: boolean;
};

export function SuggestedNumberInput({ value, suggested, ...props }: SuggestedNumberInputProps) {
  const { handlers } = useFilledInput(value, props);

  return <Input {...props} {...handlers} onFocus={suggested ? handlers.onFocus : props.onFocus} value={value} />;
}
