"use client";

import { ArrowDownToLine, PackageCheck, TriangleAlert } from "lucide-react";
import type { Control, FieldPath, FieldValues } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { QuantityInput } from "@/components/shared/quantity-input";
import { Button } from "@/components/ui/button";
import type { DecimalFieldValue } from "@/lib/form-schemas";

import { gramsOfValue, scText, type ExcessTarget, type LineRoom } from "../lib/split-lines";
import { SPLIT_TEXTS, moveExcessLabel, moveExcessName, overContractLine } from "../lib/texts";

export function QuantityField<TValues extends FieldValues>({
  control,
  name,
  line,
  value,
  readOnly,
}: {
  control: Control<TValues>;
  name: FieldPath<TValues>;
  line: number;
  value: DecimalFieldValue | undefined;
  readOnly?: boolean;
}) {
  return (
    <FormField
      control={control}
      name={name}
      label={`Quantidade da linha ${line}, em kg`}
      hideLabel
      description={scText(gramsOfValue(value))}
      render={({ field, controlProps }) => (
        <QuantityInput
          {...controlProps}
          ref={field.ref}
          name={field.name}
          value={field.value as DecimalFieldValue}
          onChange={field.onChange}
          onBlur={field.onBlur}
          unit="kg"
          base="kg"
          decimals={3}
          readOnly={readOnly}
          className="tabular-nums max-md:h-11 max-md:text-base"
        />
      )}
    />
  );
}

export function LineFlags({
  room,
  number,
  line,
  target,
  completesLabel,
  onMove,
}: {
  room: LineRoom;
  number: string;
  line: number;
  target: ExcessTarget | null;
  completesLabel: string;
  onMove: () => void;
}) {
  if (room.excess > 0) {
    return (
      <div className="flex flex-col items-start gap-1">
        <p className="flex items-start gap-1 text-sm text-warning">
          <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
          <span>{overContractLine(number, room.excess)}</span>
        </p>
        {target ? (
          <Button
            type="button"
            variant="link"
            className="h-auto p-0 text-left whitespace-normal max-md:min-h-11 max-md:w-full max-md:justify-start"
            aria-label={moveExcessName(room.excess, line, target.number ?? "")}
            onClick={onMove}
          >
            <ArrowDownToLine aria-hidden="true" />
            {moveExcessLabel(room.excess, target.number ?? "")}
          </Button>
        ) : (
          <p className="text-sm text-muted-foreground">{SPLIT_TEXTS.noRoomTarget}</p>
        )}
      </div>
    );
  }
  if (room.completes) {
    return (
      <p className="flex items-center gap-1 text-sm text-info">
        <PackageCheck aria-hidden="true" className="size-4 shrink-0" />
        {completesLabel}
      </p>
    );
  }
  return null;
}
