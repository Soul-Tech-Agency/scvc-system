"use client";

import { useImperativeHandle, useLayoutEffect, useRef, type ComponentProps, type Ref } from "react";

import { Input } from "@/components/ui/input";

type SuggestedNumberInputProps = Omit<ComponentProps<typeof Input>, "ref" | "value"> & {
  ref?: Ref<HTMLInputElement>;
  value: string;
  suggested: boolean;
};

export function SuggestedNumberInput({ ref, value, suggested, onFocus, ...props }: SuggestedNumberInputProps) {
  const input = useRef<HTMLInputElement>(null);
  useImperativeHandle(ref, () => input.current as HTMLInputElement);

  useLayoutEffect(() => {
    if (suggested && value !== "" && document.activeElement === input.current) input.current?.select();
  }, [suggested, value]);

  return (
    <Input
      {...props}
      ref={input}
      value={value}
      onFocus={(event) => {
        if (suggested) event.currentTarget.select();
        onFocus?.(event);
      }}
    />
  );
}
