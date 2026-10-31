"use client";

import { useId } from "react";

import { Badge } from "@/components/ui/badge";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";

import { ASSISTANT_SCOPES, FULL_SCOPE, OWNER_MARK, SCOPE_GROUP_LABEL } from "./assistant-scopes";

export type ScopeOption = (typeof ASSISTANT_SCOPES)[number];

export function OwnerBadge() {
  return <Badge variant="outline">{OWNER_MARK}</Badge>;
}

export function ScopeChoice({
  companyName,
  options,
  value,
  onChange,
  disabled,
  controls,
}: {
  companyName: string;
  options: readonly ScopeOption[];
  value: string;
  onChange: (scope: string) => void;
  disabled: boolean;
  controls: string | undefined;
}) {
  const id = useId();
  const labelId = `${id}-label`;
  const fixed = options.length <= 1 ? options[0] : undefined;
  return (
    <div className="flex flex-col gap-2 pl-7">
      <p id={labelId} className="text-sm font-medium">
        {SCOPE_GROUP_LABEL} em {companyName}
      </p>
      {fixed ? (
        <div className="flex flex-col items-start gap-2 rounded-md border p-3">
          <Badge variant="outline">{fixed.label}</Badge>
          <p className="text-sm">{fixed.description}</p>
        </div>
      ) : (
        <RadioGroup
          value={value}
          onValueChange={onChange}
          disabled={disabled}
          aria-labelledby={labelId}
          className="gap-1"
        >
          {options.map((option) => (
            <div key={option.value} className="flex min-h-11 items-start gap-3 rounded-md py-2">
              <RadioGroupItem
                id={`${id}-${option.value}`}
                value={option.value}
                aria-describedby={`${id}-${option.value}-text`}
                aria-controls={option.value === FULL_SCOPE && value === FULL_SCOPE ? controls : undefined}
                className="mt-0.5"
              />
              <div className="flex min-w-0 flex-col gap-1">
                <Label htmlFor={`${id}-${option.value}`}>{option.label}</Label>
                <p id={`${id}-${option.value}-text`} className="text-sm text-muted-foreground">
                  {option.description}
                </p>
              </div>
            </div>
          ))}
        </RadioGroup>
      )}
    </div>
  );
}
