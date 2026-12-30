"use client";

import { CircleAlert, Info } from "lucide-react";
import type { Control } from "react-hook-form";

import { COMBOBOX_LOAD_ERROR } from "@/components/shared/async-combobox";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { OptionCombobox } from "@/components/shared/option-combobox";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { formatCount } from "@/lib/formatters";

import type { CompanyMember } from "../api/responsibles";
import { EX_MEMBER } from "../lib/labels";
import type { ScaleFormInput, ScaleFormValues } from "../schemas/scale-schema";

export const RESPONSIBLE_HELP =
  "Os avisos de tickets esperando vínculo com o estoque aparecem no sininho do sistema. Para ver, a pessoa precisa poder ver os tickets.";
export const RESPONSIBLE_NO_MEMBERS = "Só quem pode ver os membros escolhe outro responsável.";
export const RESPONSIBLE_NOT_ALLOWED = "Você não pode escolher o responsável. Peça a um dono da companhia.";
export const RESPONSIBLE_NOT_ELIGIBLE = "Escolha outro responsável: esta pessoa não vê mais os avisos.";
export const NOT_SEEING_TICKETS = "(não vê mais os tickets)";
export const COMBOBOX_FROM = 8;

const ROLE_LABELS: Readonly<Record<CompanyMember["role"], string>> = {
  owner: "Dono",
  restricted: "Restringido",
};

export type CurrentResponsible = { id: string; name: string | null };

export function memberText(member: CompanyMember, meId: string | null): string {
  return member.user_id === meId ? `${member.name} (Você)` : member.name;
}

function currentText(current: CurrentResponsible): string {
  return current.name === null ? EX_MEMBER : `${current.name} ${NOT_SEEING_TICKETS}`;
}

function personCountText(count: number): string {
  return count === 1 ? "1 pessoa" : `${formatCount(count)} pessoas`;
}

export function ResponsibleNotAllowed() {
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription>{RESPONSIBLE_NOT_ALLOWED}</AlertDescription>
    </Alert>
  );
}

export function FixedResponsible({ name }: { name: string | null }) {
  return (
    <div className="flex flex-col gap-1">
      <LabeledValueList>
        <LabeledValue label="Responsável" value={name ?? EX_MEMBER} />
      </LabeledValueList>
      <p className="text-sm text-muted-foreground">{RESPONSIBLE_NO_MEMBERS}</p>
    </div>
  );
}

export function ResponsibleField({
  control,
  members,
  isLoading,
  isError,
  onRetry,
  meId,
  current,
}: {
  control: Control<ScaleFormInput, unknown, ScaleFormValues>;
  members: readonly CompanyMember[];
  isLoading: boolean;
  isError: boolean;
  onRetry: () => void;
  meId: string | null;
  current: CurrentResponsible | null;
}) {
  const outsider =
    current !== null && !members.some((member) => member.user_id === current.id) ? current : null;
  const description = outsider ? (
    <span className="flex items-start gap-1.5 text-destructive">
      <CircleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
      <span>{RESPONSIBLE_NOT_ELIGIBLE}</span>
    </span>
  ) : (
    RESPONSIBLE_HELP
  );

  return (
    <FormField
      control={control}
      name="responsible_user_id"
      label="Responsável"
      description={description}
      render={({ field, controlProps }) => {
        if (isLoading) {
          return (
            <>
              <Skeleton data-testid="responsible-skeleton" className="h-9 max-md:h-11" />
              <span id={controlProps.id} className="sr-only">
                Carregando…
              </span>
            </>
          );
        }
        if (isError) {
          return (
            <Button
              id={controlProps.id}
              type="button"
              variant="outline"
              className="justify-start text-foreground"
              onClick={onRetry}
            >
              {COMBOBOX_LOAD_ERROR}
            </Button>
          );
        }
        const selected = members.find((member) => member.user_id === field.value);
        const selectedText = selected
          ? memberText(selected, meId)
          : outsider && field.value === outsider.id
            ? currentText(outsider)
            : null;
        if (members.length >= COMBOBOX_FROM) {
          return (
            <OptionCombobox
              {...controlProps}
              ref={field.ref}
              value={field.value}
              onChange={field.onChange}
              onBlur={field.onBlur}
              selectedLabel={selectedText}
              options={members.map((member) => ({
                value: member.user_id,
                label: memberText(member, meId),
                description: ROLE_LABELS[member.role],
              }))}
              placeholder="Escolha o responsável"
              searchLabel="Buscar responsável"
              emptyText="Nenhuma pessoa encontrada."
              countText={personCountText}
            />
          );
        }
        return (
          <Select
            name={field.name}
            value={field.value ?? ""}
            onValueChange={(next) => field.onChange(next)}
            onOpenChange={(open) => {
              if (!open) field.onBlur();
            }}
          >
            <SelectTrigger ref={field.ref} {...controlProps} className="w-full max-md:h-11">
              <SelectValue placeholder="Escolha o responsável">{selectedText}</SelectValue>
            </SelectTrigger>
            <SelectContent position="popper" align="start">
              {outsider ? (
                <SelectItem value={outsider.id} textValue={currentText(outsider)} disabled>
                  {currentText(outsider)}
                </SelectItem>
              ) : null}
              {members.map((member) => (
                <SelectItem key={member.user_id} value={member.user_id} textValue={member.name}>
                  <span className="flex flex-col items-start">
                    <span>{memberText(member, meId)}</span>
                    <span className="text-muted-foreground">{ROLE_LABELS[member.role]}</span>
                  </span>
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        );
      }}
    />
  );
}
