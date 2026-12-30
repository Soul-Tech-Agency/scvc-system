"use client";

import { Field, FieldDescription, FieldError, FieldLabel, FieldLegend, FieldSet } from "@/components/ui/field";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { InvoicePreviewVehicle } from "@/lib/records/invoices";
import { BRAZILIAN_STATES, stateLabel } from "@/lib/states";

export const VEHICLE_TEXTS = {
  legend: "Placas do caminhão",
  description: "Cada placa vai na nota com a UF do veículo. Informe a UF de cada uma.",
  uf: "UF",
  suggested: "UF da última nota com esta placa.",
  fixTicket: "Corrigir o ticket",
  askTicket: "Peça a quem corrige tickets para ajustar a placa.",
  retry: "Tentar de novo",
  loading: "Carregando as placas do ticket.",
} as const;

export function missingUfText(plate: string): string {
  return `Informe a UF da placa ${plate}.`;
}

export function missingUfsText(count: number): string {
  return count === 1 ? "Falta informar a UF de 1 placa." : `Falta informar a UF de ${count} placas.`;
}

export type VehicleRow = InvoicePreviewVehicle & { chosen: string };

export function vehicleRows(
  vehicles: readonly InvoicePreviewVehicle[],
  choices: Readonly<Record<string, string>>,
): VehicleRow[] {
  return vehicles.map((vehicle) => ({
    ...vehicle,
    chosen: choices[vehicle.plate] ?? vehicle.uf ?? vehicle.suggested_uf ?? "",
  }));
}

export function vehicleFieldId(prefix: string, index: number): string {
  return `${prefix}-uf-${index}`;
}

export type IssueVehiclesProps = {
  idPrefix: string;
  rows: readonly VehicleRow[];
  choices: Readonly<Record<string, string>>;
  showErrors: boolean;
  onChoose: (plate: string, uf: string) => void;
};

export function IssueVehicles({ idPrefix, rows, choices, showErrors, onChoose }: IssueVehiclesProps) {
  return (
    <FieldSet className="gap-4">
      <FieldLegend variant="label">{VEHICLE_TEXTS.legend}</FieldLegend>
      <FieldDescription>{VEHICLE_TEXTS.description}</FieldDescription>
      {rows.map((row, index) => {
        const id = vehicleFieldId(idPrefix, index);
        const invalid = showErrors && row.chosen === "";
        const suggested = choices[row.plate] === undefined && row.uf === null && row.suggested_uf !== null;
        return (
          <div key={index} className="flex flex-col gap-2 sm:flex-row sm:items-start sm:gap-4">
            <span className="font-mono sm:w-28 sm:pt-8">{row.plate}</span>
            <Field data-invalid={invalid || undefined} className="sm:flex-1">
              <FieldLabel htmlFor={id}>
                <span>
                  {VEHICLE_TEXTS.uf}
                  <span className="sr-only">{` da placa ${row.plate}`}</span>
                </span>
              </FieldLabel>
              <Select value={row.chosen} onValueChange={(uf) => onChoose(row.plate, uf)}>
                <SelectTrigger
                  id={id}
                  aria-invalid={invalid || undefined}
                  aria-describedby={invalid ? `${id}-error` : suggested ? `${id}-hint` : undefined}
                  className="w-full sm:max-w-32"
                >
                  <SelectValue placeholder={VEHICLE_TEXTS.uf}>{row.chosen || undefined}</SelectValue>
                </SelectTrigger>
                <SelectContent position="popper" align="start">
                  {BRAZILIAN_STATES.map((state) => (
                    <SelectItem key={state.code} value={state.code}>
                      {stateLabel(state.code)}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
              {suggested ? <FieldDescription id={`${id}-hint`}>{VEHICLE_TEXTS.suggested}</FieldDescription> : null}
              {invalid ? <FieldError id={`${id}-error`}>{missingUfText(row.plate)}</FieldError> : null}
            </Field>
          </div>
        );
      })}
    </FieldSet>
  );
}
