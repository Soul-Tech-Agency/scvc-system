"use client";

import { useState, type ComponentProps } from "react";

import { Input } from "@/components/ui/input";
import { displayContact, editContact } from "@/lib/masks";
import { useForwardedInput, useMaskCaret } from "@/lib/use-mask-caret";
import { cn } from "@/lib/utils";

export const CONTACT_PLACEHOLDER = "nome@empresa.com.br ou (14) 99999-9999";

export type ContactInputProps = Omit<
  ComponentProps<"input">,
  "value" | "defaultValue" | "onChange" | "type"
> & {
  value: string;
  onChange: (value: string) => void;
};

export function ContactInput({ value, onChange, className, ref, ...props }: ContactInputProps) {
  const input = useForwardedInput(ref);
  const track = useMaskCaret(input);
  const [typed, setTyped] = useState(value);
  const [sent, setSent] = useState(value);

  if (value !== sent) {
    setTyped(value);
    setSent(value);
  }

  const shown = displayContact(typed);
  return (
    <Input
      placeholder={CONTACT_PLACEHOLDER}
      autoComplete="username"
      {...props}
      type="text"
      inputMode="email"
      autoCapitalize="none"
      spellCheck={false}
      value={shown}
      ref={input}
      onChange={(event) => {
        const nextTyped = editContact(typed, event.target.value);
        if (nextTyped === typed) {
          const caret = event.target.selectionStart;
          queueMicrotask(() => {
            const element = input.current;
            if (caret === null || !element || element !== document.activeElement) return;
            element.setSelectionRange(caret, caret);
          });
          return;
        }
        const nextShown = displayContact(nextTyped);
        if (nextShown !== nextTyped) track(event);
        setTyped(nextTyped);
        setSent(nextShown);
        onChange(nextShown);
      }}
      className={cn(shown !== typed && "tabular-nums", className)}
    />
  );
}
