"use client";

import type { ReactNode } from "react";

import { narrowedTo, useFilterOnPaper } from "@/components/shared/filter-bar";
import { FilterSelect } from "@/components/shared/filter-select";
import { SectionNav } from "@/components/shared/section-nav";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { useCan } from "@/lib/account/active-company-context";
import { cn } from "@/lib/utils";

import { useScales } from "../api/scales";
import {
  DISCOUNT_CODES_PATH,
  PARTICIPANT_CODES_PATH,
  PRODUCT_CODES_PATH,
  codeName,
} from "../lib/labels";
import { isLinked, type LinkCode } from "./link-alias-dialog";

export const LINK_FILTER_VALUES = ["false", "true", "todos"] as const;
export type LinkFilter = (typeof LINK_FILTER_VALUES)[number];

export const LINK_OPTIONS = [
  { value: "false", label: "Sem vínculo" },
  { value: "true", label: "Só vinculados" },
  { value: "todos", label: "Todos" },
];

export function linkedParam(value: LinkFilter): { linked?: boolean } {
  return value === "todos" ? {} : { linked: value === "true" };
}

export function LinkFilterSelect({ value, onChange }: { value: LinkFilter; onChange: (value: LinkFilter) => void }) {
  const name = LINK_OPTIONS.find((option) => option.value === value)?.label ?? "";
  const text = `Vínculo: ${name}`;
  useFilterOnPaper("Vínculo", narrowedTo(null, name));
  return (
    <Select
      value={value}
      onValueChange={(next) => onChange(LINK_FILTER_VALUES.find((option) => option === next) ?? "false")}
    >
      <SelectTrigger aria-label={text} className="w-full md:w-auto">
        <SelectValue>{text}</SelectValue>
      </SelectTrigger>
      <SelectContent position="popper" align="start">
        {LINK_OPTIONS.map((option) => (
          <SelectItem key={option.value} value={option.value}>
            {option.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}

export function CodesNav() {
  const canParticipants = useCan("participant_alias:read");
  const canProducts = useCan("product_alias:read");
  const canDiscounts = useCan("discount_alias:read");
  const links = [
    ...(canParticipants ? [{ href: PARTICIPANT_CODES_PATH, label: "Participantes" }] : []),
    ...(canProducts ? [{ href: PRODUCT_CODES_PATH, label: "Produtos" }] : []),
    ...(canDiscounts ? [{ href: DISCOUNT_CODES_PATH, label: "Descontos" }] : []),
  ];
  return <SectionNav label="Códigos da balança" links={links} />;
}

export function useScaleOptions() {
  const canRead = useCan("scale:read");
  const scales = useScales(1, { enabled: canRead });
  const list = scales.data?.data ?? [];
  return {
    pending: canRead && scales.isPending,
    show: canRead && (scales.data?.meta.total ?? 0) >= 2,
    options: list.map((scale) => ({ value: scale.id, label: scale.name })),
  };
}

export function ScaleFilter({
  value,
  onChange,
  options,
}: {
  value: string | null;
  onChange: (value: string | null) => void;
  options: readonly { value: string; label: string }[];
}) {
  return (
    <FilterSelect
      label="Balança"
      allLabel="Todas"
      allOptionLabel="Todas as balanças"
      options={options}
      value={value}
      onChange={onChange}
    />
  );
}

export function codeMenuLabel(code: Pick<LinkCode, "name" | "external_id">): string {
  return code.name === null
    ? `Ações do código ${code.external_id ?? ""}`.trim()
    : `Ações de ${code.name} (código ${code.external_id ?? ""})`;
}

function codeReference(code: Pick<LinkCode, "name" | "external_id">): string {
  const base = `o código ${code.external_id ?? ""}`.trim();
  return code.name === null ? base : `${base}, ${code.name}`;
}

export function InlineLinkButton({
  code,
  onLink,
  full,
}: {
  code: LinkCode;
  onLink: () => void;
  full?: boolean;
}) {
  const linked = isLinked(code);
  return (
    <Button
      type="button"
      variant={linked ? "ghost" : "outline"}
      size="sm"
      aria-label={
        linked
          ? `Trocar vínculo do ${codeReference(code).replace(/^o /, "")}`
          : `Vincular ${codeReference(code)}`
      }
      className={cn("max-md:h-11", full && "max-md:w-full")}
      onClick={onLink}
    >
      {linked ? "Trocar vínculo" : "Vincular"}
    </Button>
  );
}

export function NameOnScale({ name, code, extra }: { name: string | null; code: string; extra?: ReactNode }) {
  return (
    <span className="flex flex-col">
      <span className={name === null ? "text-muted-foreground" : undefined}>{codeName(name, code)}</span>
      {name !== null ? <span className="text-sm text-muted-foreground">{`código ${code}`}</span> : null}
      {extra}
    </span>
  );
}

export const PRODUCT_LINK_FILTER_VALUES = ["false", "true", "sem-estoque", "todos"] as const;
export type ProductLinkFilter = (typeof PRODUCT_LINK_FILTER_VALUES)[number];

export const PRODUCT_LINK_OPTIONS = [
  { value: "false", label: "Sem vínculo" },
  { value: "true", label: "Vinculados a produto" },
  { value: "sem-estoque", label: "Não vão ao estoque" },
  { value: "todos", label: "Todos" },
];

export function productLinkParams(value: ProductLinkFilter): { linked?: boolean; no_stock?: boolean } {
  if (value === "todos") return {};
  if (value === "sem-estoque") return { no_stock: true };
  return value === "true" ? { linked: true, no_stock: false } : { linked: false };
}

export function ProductLinkFilterSelect({
  value,
  onChange,
}: {
  value: ProductLinkFilter;
  onChange: (value: ProductLinkFilter) => void;
}) {
  const name = PRODUCT_LINK_OPTIONS.find((option) => option.value === value)?.label ?? "";
  const text = `Vínculo: ${name}`;
  useFilterOnPaper("Vínculo", narrowedTo(null, name));
  return (
    <Select
      value={value}
      onValueChange={(next) => onChange(PRODUCT_LINK_FILTER_VALUES.find((option) => option === next) ?? "false")}
    >
      <SelectTrigger aria-label={text} className="w-full md:w-auto">
        <SelectValue>{text}</SelectValue>
      </SelectTrigger>
      <SelectContent position="popper" align="start">
        {PRODUCT_LINK_OPTIONS.map((option) => (
          <SelectItem key={option.value} value={option.value}>
            {option.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
