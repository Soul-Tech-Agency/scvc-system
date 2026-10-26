"use client";

import { Info } from "lucide-react";
import { useId, useState } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { useRefreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { errorMessage, isHandledByTheShell } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useProcurementSettings, useUpdateProcurementSettings } from "../api/purchase-requests";
import { MEMBERS_PATH, REQUESTS_PATH } from "../lib/paths";
import { TextLink } from "@/components/shared/text-link";

export const SETTINGS_TEXTS = {
  title: "Configurações dos pedidos de compra",
  description: "Como os pedidos de compra são aprovados.",
  legend: "Aprovação das compras",
  legendHelp: "Escolha como a companhia compra.",
  off: "Não exigir aprovação",
  offHelp: "O comprador escolhe a loja e marca a compra direto.",
  on: "Exigir aprovação",
  onHelp:
    "O comprador escolhe a loja e o pedido espera a aprovação de quem tem a permissão «Aprovação de compras». Só depois de aprovado a compra pode ser marcada. Quem aprova vai receber um aviso no WhatsApp (e por e-mail, para quem tem), e quem escolheu a loja também, quando o pedido for aprovado ou não.",
  rule: "A mudança vale daqui em diante. Os pedidos que já esperam aprovação, ou já foram aprovados, continuam como estão: quem aprova ainda pode decidir, ou o comprador desfaz a escolha e compra direto. A regra vale também para a compra sem cotação.",
  who: "Quem aprova? O dono e os membros com a permissão «Aprovação de compras».",
  readOnly: "Você pode ver esta regra, mas só um dono da companhia pode alterá-la.",
  saved: "Alterações salvas.",
  unchanged: "Nenhuma mudança para salvar.",
};

function ApprovalForm({ current }: { current: boolean }) {
  const update = useUpdateProcurementSettings();
  const refreshPermissions = useRefreshPermissionsOnForbidden();
  const canSeeMembers = useCan("member:read");
  const [value, setValue] = useState(current);
  const [status, setStatus] = useState("");
  const id = useId();

  const save = async () => {
    if (value === current) {
      setStatus(SETTINGS_TEXTS.unchanged);
      return;
    }
    setStatus("");
    try {
      await update.mutateAsync({ approval_required: value });
      notify.success(SETTINGS_TEXTS.saved);
    } catch (error) {
      refreshPermissions(error);
      if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
    }
  };

  const option = (checked: boolean, label: string, help: string) => {
    const optionId = `${id}-${String(checked)}`;
    return (
      <Label
        htmlFor={optionId}
        className="flex min-h-11 cursor-pointer items-start gap-3 rounded-md border p-4 font-normal has-[[data-state=checked]]:border-primary"
      >
        <RadioGroupItem id={optionId} value={String(checked)} aria-describedby={`${optionId}-help`} className="mt-0.5" />
        <span className="flex flex-col gap-1">
          <span className="font-medium">{label}</span>
          <span id={`${optionId}-help`} className="text-sm text-muted-foreground">
            {help}
          </span>
        </span>
      </Label>
    );
  };

  return (
    <form
      className="flex flex-col gap-6"
      onSubmit={(event) => {
        event.preventDefault();
        void save();
      }}
    >
      <fieldset className="flex flex-col gap-3" disabled={update.isPending} aria-describedby={`${id}-legend-help`}>
        <legend className="text-lg font-semibold">{SETTINGS_TEXTS.legend}</legend>
        <p id={`${id}-legend-help`} className="text-sm text-muted-foreground">
          {SETTINGS_TEXTS.legendHelp}
        </p>
        <RadioGroup value={String(value)} onValueChange={(next) => setValue(next === "true")} className="flex flex-col gap-3">
          {option(false, SETTINGS_TEXTS.off, SETTINGS_TEXTS.offHelp)}
          {option(true, SETTINGS_TEXTS.on, SETTINGS_TEXTS.onHelp)}
        </RadioGroup>
      </fieldset>
      <div className="flex flex-col gap-2 text-sm text-muted-foreground">
        <p>{SETTINGS_TEXTS.rule}</p>
        <p>
          {SETTINGS_TEXTS.who}{" "}
          {canSeeMembers ? <TextLink href={MEMBERS_PATH}>Ver membros</TextLink> : null}
        </p>
      </div>
      <p role="status" className="sr-only">
        {status}
      </p>
      <div className="flex md:justify-end">
        <PendingButton type="submit" pending={update.isPending} pendingLabel="Salvando…" className="max-md:h-11 max-md:w-full">
          Salvar
        </PendingButton>
      </div>
    </form>
  );
}

function ReadOnlyRule({ required }: { required: boolean }) {
  return (
    <div className="flex flex-col gap-4">
      <Alert variant="info">
        <Info aria-hidden="true" />
        <AlertDescription>{SETTINGS_TEXTS.readOnly}</AlertDescription>
      </Alert>
      <LabeledValueList>
        <LabeledValue label={SETTINGS_TEXTS.legend} value={required ? "Exigida" : "Não exigida"} />
      </LabeledValueList>
      <p className="text-sm text-muted-foreground">{SETTINGS_TEXTS.rule}</p>
    </div>
  );
}

export function ProcurementSettingsPage() {
  const isOwner = useIsOwner();
  const settings = useProcurementSettings();
  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader
        title={SETTINGS_TEXTS.title}
        description={SETTINGS_TEXTS.description}
        breadcrumb={<PageBreadcrumb trail={[{ label: "Pedidos de compra", href: REQUESTS_PATH }]} current="Configurações" />}
      />
      {settings.data ? (
        isOwner ? (
          <ApprovalForm current={settings.data.approval_required} />
        ) : (
          <ReadOnlyRule required={settings.data.approval_required} />
        )
      ) : settings.error ? (
        <ErrorAlert message={errorMessage(settings.error)} onRetry={() => void settings.refetch()} />
      ) : (
        <div className="flex flex-col gap-3" aria-busy="true">
          <Skeleton className="h-20" />
          <Skeleton className="h-28" />
        </div>
      )}
    </div>
  );
}
