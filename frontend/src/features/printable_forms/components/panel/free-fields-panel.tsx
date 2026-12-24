"use client";

import { Braces, MoreHorizontal, Plus, TriangleAlert } from "lucide-react";
import { useId, useState, type Ref } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { cn } from "@/lib/utils";

import type { FreeField } from "../../api/types";
import { FREE_FIELD_DIALOG_TEXTS } from "./free-field-dialog";

export const FREE_FIELDS_TEXTS = {
  heading: "Campos livres",
  listLabel: "Campos livres do modelo",
  create: "Novo campo livre",
  limit: (max: number) => `O modelo pode ter no máximo ${max} campos livres.`,
  empty: "Nenhum campo livre.",
  emptyText: "Use campos livres para o que muda a cada documento e não está no cadastro, como o local de entrega.",
  required: "Obrigatório",
  insert: "Inserir no texto",
  insertName: (label: string) => `Inserir ${label} no texto`,
  actions: (label: string) => `Ações do campo livre ${label}`,
  edit: "Editar",
  remove: "Remover",
  inText: "Este campo está no texto. Remova-o do texto antes.",
  removeTitle: (label: string) => `Remover o campo livre ${label}?`,
  removeBody: "Ele sai do modelo.",
  removed: "Campo livre removido.",
};

export function usageText(count: number): string {
  if (count === 0) return "fora do texto";
  return count === 1 ? "no texto 1 vez" : `no texto ${count} vezes`;
}

export function FreeFieldsPanel({
  freeFields,
  usage,
  max,
  disabled,
  onCreate,
  onEdit,
  onRemove,
  onInsert,
  createRef,
}: {
  freeFields: readonly FreeField[];
  usage: Readonly<Record<string, number>>;
  max: number;
  disabled: boolean;
  onCreate: () => void;
  onEdit: (field: FreeField) => void;
  onRemove: (field: FreeField) => void;
  onInsert: (field: FreeField) => void;
  createRef?: Ref<HTMLButtonElement>;
}) {
  const id = useId();
  const [removing, setRemoving] = useState<FreeField | null>(null);
  const full = freeFields.length >= max;
  const near = freeFields.length >= max - 3;
  return (
    <section aria-labelledby={`${id}-heading`} className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 id={`${id}-heading`} className="text-base font-semibold">
          {FREE_FIELDS_TEXTS.heading}{" "}
          <span className={cn("text-sm text-muted-foreground", near && "font-semibold text-foreground")}>
            {near ? <TriangleAlert aria-hidden="true" className="mr-1 inline size-3.5" /> : null}
            {`${freeFields.length} de ${max}`}
          </span>
        </h3>
        <Button
          ref={createRef}
          type="button"
          variant="outline"
          size="sm"
          className="max-md:h-11"
          disabled={disabled || full}
          aria-describedby={full ? `${id}-full` : undefined}
          onClick={onCreate}
        >
          <Plus aria-hidden="true" data-icon="inline-start" />
          {FREE_FIELDS_TEXTS.create}
        </Button>
      </div>
      {full ? (
        <p id={`${id}-full`} className="text-sm text-muted-foreground">
          {FREE_FIELDS_TEXTS.limit(max)}
        </p>
      ) : null}
      {freeFields.length === 0 ? (
        <div className="text-sm">
          <p>{FREE_FIELDS_TEXTS.empty}</p>
          <p className="text-muted-foreground">{FREE_FIELDS_TEXTS.emptyText}</p>
        </div>
      ) : (
        <ul aria-label={FREE_FIELDS_TEXTS.listLabel} className="flex flex-col divide-y rounded-md border">
          {freeFields.map((field) => {
            const used = usage[field.id] ?? 0;
            return (
              <li key={field.id} className="flex flex-col gap-1 p-2">
                <div className="flex items-start justify-between gap-2">
                  <span className="truncate font-medium" title={field.label}>
                    {field.label}
                  </span>
                  {field.required ? <Badge variant="outline">{FREE_FIELDS_TEXTS.required}</Badge> : null}
                </div>
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="text-sm text-muted-foreground">
                    {`${FREE_FIELD_DIALOG_TEXTS.types[field.type]} · ${usageText(used)}`}
                  </span>
                  <span className="flex items-center gap-1">
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      className="max-md:h-11"
                      disabled={disabled}
                      aria-label={FREE_FIELDS_TEXTS.insertName(field.label)}
                      onClick={() => onInsert(field)}
                    >
                      <Braces aria-hidden="true" data-icon="inline-start" />
                      {FREE_FIELDS_TEXTS.insert}
                    </Button>
                    <DropdownMenu>
                      <DropdownMenuTrigger asChild>
                        <Button type="button" variant="ghost" size="icon" className="size-8 max-md:size-11" disabled={disabled} aria-label={FREE_FIELDS_TEXTS.actions(field.label)}>
                          <MoreHorizontal aria-hidden="true" />
                        </Button>
                      </DropdownMenuTrigger>
                      <DropdownMenuContent align="end">
                        <DropdownMenuItem onSelect={() => onEdit(field)}>{FREE_FIELDS_TEXTS.edit}</DropdownMenuItem>
                        <DropdownMenuItem disabled={used > 0} onSelect={() => setRemoving(field)}>
                          <span className="flex flex-col">
                            <span>{FREE_FIELDS_TEXTS.remove}</span>
                            {used > 0 ? <span className="text-xs text-muted-foreground">{FREE_FIELDS_TEXTS.inText}</span> : null}
                          </span>
                        </DropdownMenuItem>
                      </DropdownMenuContent>
                    </DropdownMenu>
                  </span>
                </div>
              </li>
            );
          })}
        </ul>
      )}
      <ConfirmDialog
        open={removing !== null}
        onOpenChange={(open) => !open && setRemoving(null)}
        variant="default"
        title={removing ? FREE_FIELDS_TEXTS.removeTitle(removing.label) : ""}
        description={FREE_FIELDS_TEXTS.removeBody}
        confirmLabel={FREE_FIELDS_TEXTS.remove}
        onConfirm={() => {
          if (removing) onRemove(removing);
        }}
      />
    </section>
  );
}
