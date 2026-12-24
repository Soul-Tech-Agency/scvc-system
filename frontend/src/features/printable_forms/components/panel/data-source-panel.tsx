"use client";

import { TriangleAlert } from "lucide-react";
import { useId } from "react";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";

import type { DataSource, PartnerRole } from "../../api/types";

export const DATA_SOURCE_TEXTS = {
  heading: "Dados do documento",
  label: "Dados do documento",
  options: {
    none: "Nenhum registro",
    partner: "Um parceiro",
    purchase_contract: "Contrato de compra",
    sale_contract: "Contrato de venda",
  } as Record<DataSource, string>,
  helpers: {
    none: "O documento não usa um cadastro. Use campos livres para o que muda.",
    partner: "Quem emite escolhe um parceiro.",
    purchase_contract: "Quem emite escolhe um contrato.",
    sale_contract: "Quem emite escolhe um contrato.",
  } as Record<DataSource, string>,
  roleLabel: "Como o parceiro é chamado no documento",
  roles: { seller: "Vendedor", buyer: "Comprador", producer: "Produtor", partner: "Parceiro" } as Record<PartnerRole, string>,
  purchaseLine: "Nos contratos de compra, o parceiro é o vendedor.",
  saleLine: "Nos contratos de venda, o parceiro é o comprador principal.",
  farmUnavailable: "Contratos de compra não existem em uma fazenda.",
  goToFirst: "Ir à primeira",
};

export function notOfferedText(count: number): string {
  return count === 1
    ? "1 variável não existe para os dados escolhidos."
    : `${count} variáveis não existem para os dados escolhidos.`;
}

export function DataSourcePanel({
  dataSource,
  partnerRole,
  grainMerchant,
  notOffered,
  onChange,
  onGoToFirst,
  disabled,
}: {
  dataSource: DataSource;
  partnerRole: PartnerRole | null;
  grainMerchant: boolean;
  notOffered: number;
  onChange: (source: DataSource, role: PartnerRole | null) => void;
  onGoToFirst: () => void;
  disabled: boolean;
}) {
  const id = useId();
  const sources: DataSource[] = grainMerchant
    ? ["none", "partner", "purchase_contract", "sale_contract"]
    : ["none", "partner", "sale_contract"];
  const unavailable = !grainMerchant && dataSource === "purchase_contract";
  return (
    <section aria-labelledby={`${id}-heading`} className="flex flex-col gap-3">
      <h3 id={`${id}-heading`} className="text-base font-semibold">
        {DATA_SOURCE_TEXTS.heading}
      </h3>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor={`${id}-source`}>{DATA_SOURCE_TEXTS.label}</Label>
        <Select
          value={dataSource}
          disabled={disabled}
          onValueChange={(value) => {
            const source = value as DataSource;
            onChange(source, source === "partner" ? (partnerRole ?? "partner") : null);
          }}
        >
          <SelectTrigger id={`${id}-source`} aria-describedby={`${id}-helper`} className="w-full max-md:h-11">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {sources.map((source) => (
              <SelectItem key={source} value={source}>
                {DATA_SOURCE_TEXTS.options[source]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <p id={`${id}-helper`} className="text-sm text-muted-foreground">
          {unavailable ? DATA_SOURCE_TEXTS.farmUnavailable : DATA_SOURCE_TEXTS.helpers[dataSource]}
        </p>
      </div>
      {dataSource === "partner" ? (
        <div className="flex flex-col gap-1.5">
          <Label htmlFor={`${id}-role`}>{DATA_SOURCE_TEXTS.roleLabel}</Label>
          <Select value={partnerRole ?? "partner"} disabled={disabled} onValueChange={(value) => onChange("partner", value as PartnerRole)}>
            <SelectTrigger id={`${id}-role`} className="w-full max-md:h-11">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {(["seller", "buyer", "producer", "partner"] as const).map((role) => (
                <SelectItem key={role} value={role}>
                  {DATA_SOURCE_TEXTS.roles[role]}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      ) : null}
      {dataSource === "purchase_contract" && !unavailable ? <p className="text-sm">{DATA_SOURCE_TEXTS.purchaseLine}</p> : null}
      {dataSource === "sale_contract" ? <p className="text-sm">{DATA_SOURCE_TEXTS.saleLine}</p> : null}
      {notOffered > 0 ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            {notOfferedText(notOffered)}
            <Button type="button" variant="outline" size="sm" onClick={onGoToFirst} className="max-md:h-11">
              {DATA_SOURCE_TEXTS.goToFirst}
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
    </section>
  );
}
