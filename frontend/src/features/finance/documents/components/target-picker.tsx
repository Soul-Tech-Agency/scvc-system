"use client";

import { useState } from "react";

import { AsyncCombobox, type ComboboxOption } from "@/components/shared/async-combobox";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { useTitle, useTitles, type Title } from "@/features/finance/api/titles";
import { movesNoMoney } from "@/features/finance/lib/settlement-lines";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";

import type { DocumentTarget, DocumentType, TargetKind } from "../api/types";
import { MAX_DOCUMENTS } from "../lib/labels";
import { documentInfoOf, settlementInfoOf } from "../lib/info";
import { shortText } from "../../lib/text-limits";

export type TargetChoice = DocumentTarget & { label: string };

export const PICKER_TEXTS = {
  search: "Buscar por descrição, parceiro ou valor",
  searchLabel: "Buscar conta",
  empty: "Nenhuma conta encontrada.",
  alreadyLinked: "Já ligada",
  full: "Já tem 10 documentos.",
  kindLabel: "Ligar a",
  accounts: "Contas",
  settlements: "Baixas",
  selectedHeading: (count: number) => `Ligado também a (${count})`,
  remove: "Remover",
  add: "Adicionar",
  added: "Adicionada à lista.",
  removed: "Removida da lista.",
  noSettlements: "Esta conta não tem baixas.",
  offset: "Compensação não tem comprovante",
} as const;

export function pickerKind(type: DocumentType | null): TargetKind | "either" | null {
  if (type === null) return null;
  if (type === "comprovante" || type === "recibo") return "settlement";
  if (type === "outro") return "either";
  return "title";
}

function titleText(title: Pick<Title, "description" | "partner_name" | "amount" | "kind">): string {
  const partner = title.partner_name ? ` · ${title.partner_name}` : "";
  const direction = title.kind === "receivable" ? "A receber" : "A pagar";
  return `${direction} · ${title.description}${partner} · ${formatMoney(title.amount)}`;
}

function SettlementList({
  titleId,
  companyId,
  taken,
  onAdd,
}: {
  titleId: string;
  companyId: string | undefined;
  taken: ReadonlySet<string>;
  onAdd: (choice: TargetChoice) => void;
}) {
  const title = useTitle(titleId, { companyId });
  const settlements = title.data?.settlements ?? [];
  if (title.isPending) return <p className="text-sm text-muted-foreground">Carregando…</p>;
  if (settlements.length === 0) return <p className="text-sm text-muted-foreground">{PICKER_TEXTS.noSettlements}</p>;
  return (
    <ul className="flex flex-col gap-2" aria-label="Baixas da conta">
      {settlements.map((settlement) => {
        const label = `Baixa de ${formatCalendarDate(settlement.settled_on)}`;
        const full = (settlementInfoOf(settlement).documents_count ?? 0) >= MAX_DOCUMENTS;
        const offset =
          settlement.offset !== null || movesNoMoney(settlement.offset_purpose) || Boolean(settlement.card_label);
        const isTaken = taken.has(settlement.id);
        const reason = isTaken ? PICKER_TEXTS.alreadyLinked : offset ? PICKER_TEXTS.offset : full ? PICKER_TEXTS.full : null;
        return (
          <li key={settlement.id} className="flex flex-wrap items-center justify-between gap-2 rounded-md border p-2 text-sm">
            <span className="min-w-0 wrap-anywhere">
              {`${label} · Parcela ${settlement.installment_number} · ${formatMoney(settlement.net)}`}
              {reason ? <span className="block text-muted-foreground">{reason}</span> : null}
            </span>
            <Button
              type="button"
              variant="outline"
              size="sm"
              disabled={reason !== null}
              aria-label={`${PICKER_TEXTS.add} ${label} de ${shortText(title.data?.description ?? "conta")}`}
              className="max-md:h-11 max-md:w-full"
              onClick={() =>
                onAdd({ target: "settlement", id: settlement.id, label: `${label} · ${shortText(title.data?.description ?? "")}`.trim() })
              }
            >
              {PICKER_TEXTS.add}
            </Button>
          </li>
        );
      })}
    </ul>
  );
}

export function DocumentTargetPicker({
  kind,
  selected,
  originId,
  companyId,
  disabled,
  onAdd,
  onRemove,
  onAnnounce,
}: {
  kind: TargetKind | "either";
  selected: readonly TargetChoice[];
  originId: string;
  companyId: string | undefined;
  disabled: boolean;
  onAdd: (choice: TargetChoice) => void;
  onRemove: (choice: TargetChoice) => void;
  onAnnounce: (text: string) => void;
}) {
  const [mode, setMode] = useState<TargetKind>(kind === "either" ? "title" : kind);
  const [search, setSearch] = useState("");
  const [pickedTitle, setPickedTitle] = useState<string | null>(null);
  const titles = useTitles({ page: 1, per_page: 100 }, { companyId });
  const rows = (titles.data?.data ?? []).filter((title) => !documentInfoOf(title).documents_restricted);
  const taken = new Set([originId, ...selected.map((choice) => choice.id)]);
  const needle = search.trim().toLocaleLowerCase("pt-BR");
  const matching = rows.filter((title) => needle === "" || titleText(title).toLocaleLowerCase("pt-BR").includes(needle));
  const options: ComboboxOption[] = matching.map((title) => {
    const isTaken = mode === "title" && taken.has(title.id);
    const full = mode === "title" && (documentInfoOf(title).documents_count ?? 0) >= MAX_DOCUMENTS;
    return {
      value: title.id,
      label: titleText({ ...title, description: shortText(title.description) }),
      description: isTaken ? PICKER_TEXTS.alreadyLinked : full ? PICKER_TEXTS.full : undefined,
      disabled: isTaken || full,
    };
  });

  const add = (choice: TargetChoice) => {
    onAdd(choice);
    onAnnounce(PICKER_TEXTS.added);
  };

  const choose = (option: ComboboxOption | null) => {
    if (!option) return;
    if (mode === "title") {
      add({ target: "title", id: option.value, label: option.label });
      setPickedTitle(null);
      return;
    }
    setPickedTitle(option.value);
  };

  return (
    <div className="flex flex-col gap-3">
      {kind === "either" ? (
        <RadioGroup
          value={mode}
          onValueChange={(next) => {
            setMode(next === "settlement" ? "settlement" : "title");
            setPickedTitle(null);
          }}
          className="flex flex-wrap gap-4"
          aria-label={PICKER_TEXTS.kindLabel}
        >
          <div className="flex items-center gap-2">
            <RadioGroupItem id="picker-title" value="title" />
            <Label htmlFor="picker-title">{PICKER_TEXTS.accounts}</Label>
          </div>
          <div className="flex items-center gap-2">
            <RadioGroupItem id="picker-settlement" value="settlement" />
            <Label htmlFor="picker-settlement">{PICKER_TEXTS.settlements}</Label>
          </div>
        </RadioGroup>
      ) : null}
      <AsyncCombobox
        value={null}
        selectedLabel={null}
        onChange={choose}
        options={options}
        onSearchChange={setSearch}
        isLoading={titles.isPending}
        isError={titles.isError}
        onRetry={() => void titles.refetch()}
        hasMore={(titles.data?.meta.total ?? 0) > rows.length}
        placeholder={PICKER_TEXTS.search}
        searchLabel={PICKER_TEXTS.searchLabel}
        emptyText={PICKER_TEXTS.empty}
        countText={(count) => (count === 1 ? "1 conta" : `${count} contas`)}
        disabled={disabled}
        aria-label={PICKER_TEXTS.searchLabel}
      />
      {mode === "settlement" && pickedTitle ? (
        <SettlementList
          titleId={pickedTitle}
          companyId={companyId}
          taken={taken}
          onAdd={(choice) => {
            add(choice);
          }}
        />
      ) : null}
      {selected.length > 0 ? (
        <div className="flex flex-col gap-2">
          <h4 className="text-sm font-medium">{PICKER_TEXTS.selectedHeading(selected.length)}</h4>
          <ul className="flex flex-col gap-2">
            {selected.map((choice) => (
              <li key={`${choice.target}-${choice.id}`} className="flex flex-wrap items-center justify-between gap-2 rounded-md border p-2 text-sm">
                <span className="min-w-0 wrap-anywhere">
                  {choice.label}
                  <span className="ml-2 rounded bg-muted px-1.5 py-0.5 text-xs text-muted-foreground">
                    {choice.target === "title" ? "Conta" : "Baixa"}
                  </span>
                </span>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  disabled={disabled}
                  aria-label={`${PICKER_TEXTS.remove} ${choice.label}`}
                  className="max-md:h-11 max-md:w-full"
                  onClick={() => {
                    onRemove(choice);
                    onAnnounce(PICKER_TEXTS.removed);
                  }}
                >
                  {PICKER_TEXTS.remove}
                </Button>
              </li>
            ))}
          </ul>
        </div>
      ) : null}
    </div>
  );
}
