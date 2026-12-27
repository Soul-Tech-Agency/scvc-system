"use client";

import { useQueries } from "@tanstack/react-query";
import { Info } from "lucide-react";
import { useRef, useState } from "react";

import { Document } from "@/components/shared/formatted-values";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { partnerQueryOptions } from "@/lib/records/partners";
import { cn } from "@/lib/utils";

import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import { partnerPath } from "../lib/paths";

export const MAX_ADDITIONAL_BUYERS = 9;

export const BUYERS_TEXTS = {
  title: "Outros compradores",
  addLabel: "Adicionar comprador",
  helper: (principal: string) => `Quem mais pode receber as notas deste contrato, além de ${principal}.`,
  none: "Nenhum outro comprador.",
  limit: "Limite de 9 compradores além do principal.",
  buyerFirst: "Escolha o comprador primeiro.",
  rootDiffers: "Raiz do CNPJ diferente do comprador principal.",
  alreadyIn: (name: string) => `${name} já está no contrato.`,
  noPermission: "Você não tem permissão para ver os parceiros.",
  count: (count: number) => `${count} de ${MAX_ADDITIONAL_BUYERS} outros compradores.`,
  added: (name: string, count: number) => `${name} adicionado. ${count} de ${MAX_ADDITIONAL_BUYERS}.`,
  removed: (name: string, count: number) => `${name} removido. ${count} de ${MAX_ADDITIONAL_BUYERS}.`,
  principalOut: (name: string) => `${name} saiu da lista de outros compradores.`,
  needsFixedPrice: "Contrato a fixar ainda não aceita mais de um comprador.",
  needsFixedLoadPrice: "Contrato pela lousa do dia ainda não aceita mais de um comprador.",
  barterBlocks: "A troca ainda não aceita mais de um comprador. Tire a troca para incluir outros compradores.",
  reload: "Recarregar compradores",
  loading: "Carregando…",
  removeLoading: "comprador",
};

export type BuyerInfo = { id: string; name: string | null; document: string | null };

export function cnpjRoot(document: string | null | undefined): string | null {
  const value = (document ?? "").replace(/[^0-9A-Za-z]/g, "").toUpperCase();
  return value.length === 14 ? value.slice(0, 8) : null;
}

export function rootDiffers(principal: string | null | undefined, other: string | null | undefined): boolean {
  const left = cnpjRoot(principal);
  const right = cnpjRoot(other);
  return left !== null && right !== null && left !== right;
}

export function ContractBuyersEditor({
  value,
  principal,
  known = [],
  onChange,
  invalid = false,
  describedBy,
  pickerRef,
  canAdd = true,
  listClassName = "surface",
}: {
  value: string[];
  principal: BuyerInfo;
  known?: BuyerInfo[];
  onChange: (next: string[]) => void;
  invalid?: boolean;
  describedBy?: string;
  pickerRef?: (element: HTMLButtonElement | null) => void;
  canAdd?: boolean;
  listClassName?: string;
}) {
  const canReadPartners = useCan("partner:read");
  const [picked, setPicked] = useState<Record<string, BuyerInfo>>({});
  const [status, setStatus] = useState("");
  const picker = useRef<HTMLButtonElement | null>(null);
  const removers = useRef<Record<string, HTMLButtonElement | null>>({});

  const infoOf = (id: string): BuyerInfo | undefined =>
    picked[id] ?? known.find((buyer) => buyer.id === id);
  const missing = value.filter((id) => infoOf(id) === undefined);
  const fetched = useQueries({
    queries: missing.map((id) => ({ ...partnerQueryOptions(id), enabled: canReadPartners })),
  });
  const fetchedInfo = (id: string): BuyerInfo | undefined => {
    const data = fetched[missing.indexOf(id)]?.data;
    return data ? { id, name: data.name, document: data.document } : undefined;
  };
  const loading = (id: string) =>
    infoOf(id) === undefined && fetched[missing.indexOf(id)]?.isPending === true && canReadPartners;
  const rows = value.map((id) => infoOf(id) ?? fetchedInfo(id) ?? { id, name: null, document: null });
  const atLimit = value.length >= MAX_ADDITIONAL_BUYERS;
  const principalName = principal.name ?? REMOVED_PARTNER_LABEL;

  const add = (id: string | null, record: { name: string; document: string | null } | null) => {
    if (id === null) return;
    const name = record?.name ?? REMOVED_PARTNER_LABEL;
    if (id === principal.id || value.includes(id)) {
      setStatus(BUYERS_TEXTS.alreadyIn(name));
      return;
    }
    setPicked((current) => ({ ...current, [id]: { id, name: record?.name ?? null, document: record?.document ?? null } }));
    onChange([...value, id]);
    setStatus(BUYERS_TEXTS.added(name, value.length + 1));
    window.requestAnimationFrame(() => picker.current?.focus());
  };

  const remove = (index: number) => {
    const row = rows[index];
    if (!row) return;
    onChange(value.filter((id) => id !== row.id));
    setStatus(BUYERS_TEXTS.removed(row.name ?? REMOVED_PARTNER_LABEL, value.length - 1));
    const before = rows[index - 1];
    window.requestAnimationFrame(() => (before ? removers.current[before.id] : picker.current)?.focus());
  };

  return (
    <div className="flex flex-col gap-3">
      <p className="text-sm text-muted-foreground">{BUYERS_TEXTS.helper(principalName)}</p>
      {!canAdd ? null : canReadPartners ? (
        <div className="flex flex-col gap-1.5">
          <label className="text-sm font-medium" htmlFor="contract-buyer-picker">
            {BUYERS_TEXTS.addLabel}
          </label>
          <PartnerCombobox
            id="contract-buyer-picker"
            ref={(element) => {
              picker.current = element;
              pickerRef?.(element);
            }}
            value={null}
            placeholder="Buscar parceiro"
            disabled={atLimit}
            aria-invalid={invalid || undefined}
            aria-describedby={describedBy}
            onChange={(next, record) => add(next, record)}
          />
        </div>
      ) : (
        <p className="text-sm text-muted-foreground">{BUYERS_TEXTS.noPermission}</p>
      )}
      {rows.length > 0 ? (
        <ul className={cn("flex flex-col divide-y", listClassName)}>
          {rows.map((row, index) => (
            <li key={row.id} className="flex flex-col gap-1 p-3 md:flex-row md:items-center md:justify-between md:gap-4">
              <div className="flex min-w-0 flex-col gap-1">
                <span className="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm">
                  <span className="font-medium wrap-anywhere">
                    {loading(row.id) ? (
                      BUYERS_TEXTS.loading
                    ) : row.name === null ? (
                      REMOVED_PARTNER_LABEL
                    ) : canReadPartners ? (
                      <TextLink href={partnerPath(row.id)}>{row.name}</TextLink>
                    ) : (
                      row.name
                    )}
                  </span>
                  <Document value={row.document} />
                </span>
                {rootDiffers(principal.document, row.document) ? (
                  <span className="flex items-start gap-1.5 text-sm text-muted-foreground">
                    <Info aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
                    {BUYERS_TEXTS.rootDiffers}
                  </span>
                ) : null}
              </div>
              <Button
                type="button"
                variant="ghost"
                className="self-end md:self-center"
                ref={(element) => {
                  removers.current[row.id] = element;
                  if (index === 0 && !canAdd) pickerRef?.(element);
                }}
                aria-label={`Remover ${loading(row.id) ? BUYERS_TEXTS.removeLoading : (row.name ?? REMOVED_PARTNER_LABEL)}`}
                onClick={() => remove(index)}
              >
                Remover
              </Button>
            </li>
          ))}
        </ul>
      ) : (
        <p className="text-sm text-muted-foreground">{BUYERS_TEXTS.none}</p>
      )}
      <p className="text-sm text-muted-foreground">{atLimit ? BUYERS_TEXTS.limit : BUYERS_TEXTS.count(value.length)}</p>
      <p role="status" className="sr-only">
        {status}
      </p>
    </div>
  );
}
