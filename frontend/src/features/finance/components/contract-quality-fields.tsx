"use client";

import { useEffect, useRef, useState } from "react";
import { useWatch, type UseFormReturn } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";

import { useProductStandard } from "../api/quality-standards";
import { rowsOf } from "../schemas/quality-items-schema";
import type { ContractFormInput, ContractFormValues } from "../schemas/contract-schema";
import { QualityItemsField } from "./quality-items-field";

export const CONTRACT_QUALITY_TEXTS = {
  legend: "Padrão de classificação",
  applied: "Padrão da companhia aplicado. Você pode mudar só neste contrato.",
  none: "Este produto não tem padrão da companhia. Você pode digitar os itens deste contrato.",
  noPermission:
    "Você não tem permissão para ver o padrão da companhia. Se o produto tiver um, o contrato começa com ele.",
  kept: "Os itens que você mudou foram mantidos.",
  editHelp: "Mudar os itens vale só para este contrato. O padrão da companhia não muda.",
  reset: "Voltar ao padrão da companhia",
  resetTitle: "Voltar ao padrão da companhia?",
  resetText: "Os itens que você mudou neste contrato serão trocados pelos do padrão.",
  resetConfirm: "Voltar ao padrão",
  shown: "Campos do padrão de classificação mostrados",
  hidden: "Campos do padrão de classificação ocultos",
};

type ContractForm = UseFormReturn<ContractFormInput, unknown, ContractFormValues>;

export function ContractQualityFields({
  form,
  editing,
  onAnnounce,
}: {
  form: ContractForm;
  editing: boolean;
  onAnnounce: (text: string) => void;
}) {
  const canReadStandards = useCan("quality_standard:read");
  const product = useWatch({ control: form.control, name: "product" });
  const touched = useWatch({ control: form.control, name: "qualityTouched" });
  const standard = useProductStandard(product, { enabled: canReadStandards });
  const [confirming, setConfirming] = useState(false);
  const appliedFor = useRef<string | null>(null);
  const keptFor = useRef<string | null>(product);

  useEffect(() => {
    if (editing || !canReadStandards || product === null || standard.isPending || standard.isError) return;
    if (appliedFor.current === product) return;
    appliedFor.current = product;
    if (form.getValues("qualityTouched")) {
      if (keptFor.current !== product) onAnnounce(CONTRACT_QUALITY_TEXTS.kept);
      keptFor.current = product;
      return;
    }
    keptFor.current = product;
    form.setValue("qualityItems", rowsOf(standard.data?.items ?? []));
  }, [editing, canReadStandards, product, standard.isPending, standard.isError, standard.data, form, onAnnounce]);

  const reset = async () => {
    const fresh = await standard.refetch();
    form.setValue("qualityItems", rowsOf(fresh.data?.items ?? []), { shouldDirty: true });
    form.setValue("qualityTouched", false, { shouldDirty: true });
    form.clearErrors("qualityItems");
  };

  const hasStandard = standard.data != null;
  const notice = editing ? (
    <p className="text-sm text-muted-foreground">{CONTRACT_QUALITY_TEXTS.editHelp}</p>
  ) : !canReadStandards ? (
    <p className="text-sm text-muted-foreground">{CONTRACT_QUALITY_TEXTS.noPermission}</p>
  ) : product !== null && standard.data !== undefined ? (
    <p className="text-sm text-muted-foreground">
      {standard.data ? CONTRACT_QUALITY_TEXTS.applied : CONTRACT_QUALITY_TEXTS.none}
    </p>
  ) : null;

  if (!editing && canReadStandards && product !== null && standard.isPending) {
    return (
      <div role="status" aria-busy="true" className="flex flex-col gap-3">
        <span className="sr-only">Carregando…</span>
        <p className="text-base font-semibold">{CONTRACT_QUALITY_TEXTS.legend}</p>
        <Skeleton className="h-10" />
        <Skeleton className="h-10" />
      </div>
    );
  }

  return (
    <>
      <QualityItemsField
        form={form}
        name="qualityItems"
        legend={CONTRACT_QUALITY_TEXTS.legend}
        notice={notice}
        action={
          touched && canReadStandards && hasStandard ? (
            <Button type="button" variant="link" className="h-auto px-0" onClick={() => setConfirming(true)}>
              {CONTRACT_QUALITY_TEXTS.reset}
            </Button>
          ) : null
        }
        onListChange={() => {
          if (!form.getValues("qualityTouched")) form.setValue("qualityTouched", true, { shouldDirty: true });
        }}
      />
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title={CONTRACT_QUALITY_TEXTS.resetTitle}
        description={CONTRACT_QUALITY_TEXTS.resetText}
        confirmLabel={CONTRACT_QUALITY_TEXTS.resetConfirm}
        variant="default"
        onConfirm={reset}
      />
    </>
  );
}
