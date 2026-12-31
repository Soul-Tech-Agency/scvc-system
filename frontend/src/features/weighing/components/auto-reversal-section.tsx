"use client";

import { TriangleAlert } from "lucide-react";
import { useId, useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { Spinner } from "@/components/ui/spinner";
import { Switch } from "@/components/ui/switch";
import { useIsOwner } from "@/lib/account/active-company-context";
import { NETWORK_ERROR_CODE, errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatDateTime } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { autoReversalOf, useSetScaleAutoReversal, type AutoReversal } from "../api/auto-reversal";
import type { Scale } from "../api/scales";
import { NETWORK_TEXT, REFRESH_LABEL } from "../lib/labels";
import { BY_EX_MEMBER } from "../lib/scale-removal";

export const AUTO_REVERSAL_LABEL = "Estornar automaticamente os tickets excluídos ou com peso alterado na balança";
export const AUTO_REVERSAL_HELP =
  "Vale para o que for detectado a partir de agora. O que já foi detectado vai para revisão.";
export const CAP_REACHED =
  "O limite das últimas 24 horas foi atingido. Os próximos tickets excluídos ou alterados vão para revisão.";

function capText(cap: number): string {
  return cap === 1 ? "1 estorno automático" : `${cap} estornos automáticos`;
}

function sinceText(auto: AutoReversal): string {
  const by = auto.enabled_by_name === null ? BY_EX_MEMBER : `por ${auto.enabled_by_name}`;
  return `Ligado desde ${formatDateTime(auto.since)}, ${by}.`;
}

function HowItWorks() {
  return (
    <div className="flex flex-col gap-2">
      <h3 className="text-sm font-semibold">Como funciona</h3>
      <ul className="ml-5 list-disc text-sm">
        <li>
          Só estorna sozinho quando nada está ligado ao ticket, por exemplo NF-e, venda com contrato, fixação ou
          título, título da taxa, frete, contrato de serviço, fechamento de safra, safra fechada ou grão já consumido
          (saldo negativo).
        </li>
        <li>Peso ou desconto alterado: o sistema estorna, aplica o valor da balança e relança no estoque.</li>
        <li>Produtor, produto, cliente e entrada ou saída trocados vão sempre para revisão.</li>
        <li>Nenhum ticket é apagado. Tudo fica no histórico do ticket.</li>
        <li>O responsável da balança, quando há um, recebe todo dia um resumo do que foi estornado sozinho.</li>
      </ul>
    </div>
  );
}

function sendError(error: unknown) {
  if (isHandledByTheShell(error)) return;
  if (isApiError(error) && error.code === NETWORK_ERROR_CODE) {
    notify.error(NETWORK_TEXT);
    return;
  }
  notify.error(errorMessage(error));
}

export function AutoReversalSection({ scale, onRefresh }: { scale: Scale; onRefresh: () => void }) {
  const id = useId();
  const owner = useIsOwner();
  const auto = autoReversalOf(scale);
  const setAuto = useSetScaleAutoReversal(scale.id);
  const switchRef = useRef<HTMLButtonElement>(null);
  const [confirming, setConfirming] = useState(false);
  const [status, setStatus] = useState("");
  if (!auto) return null;

  const turnOff = async () => {
    try {
      await setAuto.mutateAsync(false);
      notify.success("Estorno automático desligado. O que for detectado agora vai para revisão.");
      setStatus("Estorno automático desligado.");
    } catch (error) {
      sendError(error);
    }
  };

  const capReached = auto.enabled && auto.used_last_24h >= auto.daily_cap;
  const helpId = `${id}-help`;

  return (
    <section aria-labelledby={`${id}-title`} className="flex flex-col gap-4">
      <Separator />
      <h2 id={`${id}-title`} className="text-lg font-semibold">
        Estorno automático
      </h2>
      <p role="status" className="sr-only">
        {status}
      </p>
      {owner ? (
        <div className="flex items-start gap-3">
          <Switch
            id={`${id}-switch`}
            ref={switchRef}
            checked={auto.enabled}
            disabled={setAuto.isPending}
            aria-busy={setAuto.isPending || undefined}
            aria-describedby={helpId}
            className="mt-0.5"
            onCheckedChange={(next) => {
              if (next) setConfirming(true);
              else void turnOff();
            }}
          />
          <div className="flex flex-col gap-1">
            <label htmlFor={`${id}-switch`} className="text-sm font-medium">
              {AUTO_REVERSAL_LABEL}
            </label>
            <p id={helpId} className="text-sm text-muted-foreground">
              {AUTO_REVERSAL_HELP}
            </p>
          </div>
          {setAuto.isPending ? <Spinner aria-hidden="true" /> : null}
        </div>
      ) : (
        <div className="flex flex-col gap-1">
          <LabeledValueList>
            <LabeledValue
              label="Estorno automático"
              value={auto.enabled ? `Ligado desde ${formatDateTime(auto.since)}` : "Desligado"}
            />
          </LabeledValueList>
          <p className="text-sm text-muted-foreground">Só um dono da companhia liga ou desliga.</p>
        </div>
      )}
      {owner && auto.enabled ? <p className="text-sm">{sinceText(auto)}</p> : null}
      <LabeledValueList>
        <LabeledValue
          label={auto.enabled ? "Limite por dia" : "Limite por dia (quando ligado)"}
          value={capText(auto.daily_cap)}
        />
        {auto.enabled ? (
          <LabeledValue label="Usados nas últimas 24 h" value={`${auto.used_last_24h} de ${auto.daily_cap}`} />
        ) : null}
      </LabeledValueList>
      <p className="text-sm text-muted-foreground">
        O limite é 10% da média de tickets por dia com pesagem desta balança nos últimos 30 dias, com no mínimo 3 e no
        máximo 20. Passou do limite, o ticket vai para revisão e os donos recebem um aviso.
      </p>
      {capReached ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>{CAP_REACHED}</AlertDescription>
        </Alert>
      ) : null}
      <HowItWorks />
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title="Ligar o estorno automático nesta balança?"
        description={`A partir de agora, o sistema estorna sozinho o estoque dos tickets da balança ${scale.name} que forem excluídos ou tiverem o peso alterado, quando nada estiver ligado a eles. O que já foi detectado antes continua indo para revisão. Você pode desligar quando quiser.`}
        confirmLabel="Ligar estorno automático"
        pendingLabel="Ligando…"
        variant="default"
        codes={["conflict"]}
        codeHints={{
          conflict: (
            <RefreshHint
              onClick={() => {
                setConfirming(false);
                onRefresh();
              }}
            />
          ),
        }}
        onConfirm={async () => {
          await setAuto.mutateAsync(true);
          notify.success("Estorno automático ligado nesta balança.");
          setStatus("Estorno automático ligado.");
        }}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          switchRef.current?.focus();
        }}
      />
    </section>
  );
}

function RefreshHint({ onClick }: { onClick: () => void }) {
  return (
    <Button type="button" variant="outline" className="mt-2 text-foreground" onClick={onClick}>
      {REFRESH_LABEL}
    </Button>
  );
}
