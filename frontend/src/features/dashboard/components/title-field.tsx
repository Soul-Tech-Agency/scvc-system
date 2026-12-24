import type { Control, FieldPath, FieldValues } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

import { MAX_TITLE } from "../lib/limits";
import { EDITOR } from "../lib/texts";
import { titleLength } from "../lib/title";

const COUNTER_ID = "titulo-do-card-contador";
const LINE_BREAKS = /[\p{Cc}\u2028\u2029]+/gu;

export function TitleField<TFieldValues extends FieldValues, TTransformed>({
  control,
  name,
  onSuggest,
  onType,
}: {
  control: Control<TFieldValues, unknown, TTransformed>;
  name: FieldPath<TFieldValues>;
  onSuggest: (() => void) | null;
  onType: () => void;
}) {
  return (
    <FormField
      control={control}
      name={name}
      label={EDITOR.title}
      description={EDITOR.titleHelp}
      render={({ field, controlProps }) => (
        <div className="flex flex-col gap-1">
          <Input
            {...field}
            {...controlProps}
            aria-describedby={[controlProps["aria-describedby"], COUNTER_ID].filter(Boolean).join(" ")}
            autoComplete="off"
            onChange={(event) => {
              onType();
              field.onChange(event.target.value.replace(LINE_BREAKS, " "));
            }}
          />
          <div className="flex flex-wrap items-center justify-between gap-x-4">
            <p id={COUNTER_ID} className="text-sm text-muted-foreground tabular-nums">
              {`${titleLength(String(field.value).trim())}/${MAX_TITLE}`}
            </p>
            {onSuggest ? (
              <Button
                type="button"
                variant="link"
                size="sm"
                className="h-auto p-0 max-md:min-h-11"
                onClick={onSuggest}
              >
                {EDITOR.useSuggestion}
              </Button>
            ) : null}
          </div>
        </div>
      )}
    />
  );
}
