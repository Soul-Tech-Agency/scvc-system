"use client";

import type { UseFormReturn } from "react-hook-form";

import type { ContractFormInput, ContractFormValues } from "../schemas/contract-schema";
import { QualityItemsField } from "./quality-items-field";

export const CONTRACT_QUALITY_TEXTS = {
  legend: "Padrão de classificação",
  help: "Os itens valem só para este contrato.",
  shown: "Campos do padrão de classificação mostrados",
  hidden: "Campos do padrão de classificação ocultos",
};

type ContractForm = UseFormReturn<ContractFormInput, unknown, ContractFormValues>;

export function ContractQualityFields({ form }: { form: ContractForm }) {
  return (
    <QualityItemsField
      form={form}
      name="qualityItems"
      legend={CONTRACT_QUALITY_TEXTS.legend}
      notice={<p className="text-sm text-muted-foreground">{CONTRACT_QUALITY_TEXTS.help}</p>}
      onListChange={() => {
        if (!form.getValues("qualityTouched")) form.setValue("qualityTouched", true, { shouldDirty: true });
      }}
    />
  );
}
