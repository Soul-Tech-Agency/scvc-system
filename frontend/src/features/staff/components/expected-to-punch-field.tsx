"use client";

import type { Control, FieldValues, Path } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { RadioGroup } from "@/components/ui/radio-group";

import type { EmploymentKind } from "../api/employees";
import { KIND_LABELS, showsWithoutPunches } from "../lib/labels";
import { RadioChoice } from "./radio-choice";

const LABEL = "Ponto do dia";

export function ExpectedToPunchField<T extends { expected_to_punch: boolean | null } & FieldValues, O>({
  control,
  kind,
}: {
  control: Control<T, unknown, O>;
  kind: EmploymentKind;
}) {
  const byKind = showsWithoutPunches({ kind, expected_to_punch: null }) ? "aparece mesmo sem marcação" : "aparece só quando bate o ponto";
  return (
    <FormField
      control={control}
      name={"expected_to_punch" as Path<T>}
      label={LABEL}
      hideLabel
      description="Na tela Ponto, quem bate o ponto sempre aparece. Esta escolha não muda horas nem salário."
      render={({ field, controlProps }) => (
        <FieldSet className="gap-2">
          <FieldLegend variant="label">{LABEL}</FieldLegend>
          <RadioGroup
            ref={field.ref}
            name={field.name}
            value={String(field.value)}
            onValueChange={(next) => field.onChange(next === "null" ? null : next === "true")}
            aria-describedby={controlProps["aria-describedby"]}
            className="grid gap-2"
          >
            <RadioChoice value="null" label="Conforme o tipo" description={`${KIND_LABELS[kind]} ${byKind}.`} />
            <RadioChoice
              value="true"
              label="Aparece mesmo sem marcação"
              description="Para quem precisa bater o ponto. No dia em que não bater, aparece como “Sem marcação”."
            />
            <RadioChoice
              value="false"
              label="Aparece só quando bate o ponto"
              description="Para quem não precisa bater o ponto todo dia. No dia em que não bater, não aparece."
            />
          </RadioGroup>
        </FieldSet>
      )}
    />
  );
}
