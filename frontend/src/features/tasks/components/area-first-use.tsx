"use client";

import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert, MapPinned } from "lucide-react";
import { useId, useState } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { formatCount } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { registerArea } from "../api/areas";
import { tasksKeys } from "../api/keys";
import { RETRY_LABEL, TEXT_MAX } from "../lib/labels";

export const FARM_AREAS = ["Barracão", "Animais", "Sede", "Campo", "Frota", "Silo"];
export const GRAIN_MERCHANT_AREAS = [
  "Silos e Armazenagem",
  "Balança e Recepção",
  "Pátio e Limpeza",
  "Escritório",
  "Manutenção",
  "Geral",
];
export const FIRST_USE_TEXTS = {
  title: "Nenhuma área cadastrada",
  intro: "As áreas organizam as tarefas e a vistoria.",
  more: "Marque as que fazem sentido para a sua companhia. Você pode mudar os nomes depois.",
  askOwner: "Peça a um dono para cadastrar as áreas.",
  nameInUse: "Já existe uma área com este nome.",
};

type Suggestion = { name: string; checked: boolean; error: string | null; created: boolean };

export function createAreasLabel(count: number): string {
  return count === 1 ? "Criar 1 área" : `Criar ${formatCount(count)} áreas`;
}

function createdText(count: number): string {
  return count === 1 ? "1 área criada." : `${formatCount(count)} áreas criadas.`;
}

export function AreaFirstUse() {
  const canCreate = useCan("sector:create");
  const kind = useActiveCompany()?.company.kind;
  const queryClient = useQueryClient();
  const otherId = useId();
  const [suggestions, setSuggestions] = useState<Suggestion[]>(() =>
    (kind === "farm" ? FARM_AREAS : GRAIN_MERCHANT_AREAS).map((name) => ({
      name,
      checked: true,
      error: null,
      created: false,
    })),
  );
  const [other, setOther] = useState("");
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const [failure, setFailure] = useState<{ done: number; total: number; message: string } | null>(null);
  const [status, setStatus] = useState("");

  if (!canCreate) {
    return <EmptyState icon={MapPinned} title={FIRST_USE_TEXTS.title} description={`${FIRST_USE_TEXTS.intro} ${FIRST_USE_TEXTS.askOwner}`} />;
  }

  const pending = progress !== null;
  const chosen = suggestions.filter((each) => each.checked && !each.created);

  const add = () => {
    const name = other.trim();
    if (name === "" || suggestions.some((each) => each.name.toLowerCase() === name.toLowerCase())) return;
    setSuggestions((current) => [...current, { name, checked: true, error: null, created: false }]);
    setOther("");
  };

  const patch = (name: string, change: Partial<Suggestion>) =>
    setSuggestions((current) => current.map((each) => (each.name === name ? { ...each, ...change } : each)));

  const create = async () => {
    const total = chosen.length;
    setFailure(null);
    let done = 0;
    for (const [index, suggestion] of chosen.entries()) {
      setProgress({ done: index, total });
      setStatus(`Criando… ${index + 1} de ${total}`);
      try {
        await registerArea(suggestion.name);
        patch(suggestion.name, { created: true, error: null });
        done += 1;
      } catch (error) {
        if (isApiError(error) && error.code === "area_name_in_use") {
          patch(suggestion.name, { error: FIRST_USE_TEXTS.nameInUse });
          continue;
        }
        setFailure({ done, total, message: errorMessage(error) });
        setProgress(null);
        setStatus("");
        return;
      }
    }
    setProgress(null);
    setStatus(createdText(done));
    if (done > 0) {
      notify.success(createdText(done));
      void queryClient.invalidateQueries({ queryKey: tasksKeys.all });
    }
  };

  return (
    <section aria-labelledby={`${otherId}-title`} className="flex flex-col gap-6 rounded-lg border p-6">
      <div className="flex items-start gap-3">
        <MapPinned aria-hidden="true" className="mt-0.5 size-5 shrink-0 text-muted-foreground" />
        <div className="flex flex-col gap-1">
          <h2 id={`${otherId}-title`} className="font-semibold">
            {FIRST_USE_TEXTS.title}
          </h2>
          <p className="max-w-prose text-muted-foreground">{`${FIRST_USE_TEXTS.intro} ${FIRST_USE_TEXTS.more}`}</p>
        </div>
      </div>
      <fieldset disabled={pending} className="flex flex-col gap-3">
        <legend className="sr-only">Áreas para criar</legend>
        <div className="flex flex-wrap gap-x-6 gap-y-3">
          {suggestions.map((suggestion, index) => {
            const id = `${otherId}-${index}`;
            return (
              <div key={suggestion.name} className="flex flex-col gap-1">
                <div className="flex min-h-11 items-center gap-2 md:min-h-0">
                  <Checkbox
                    id={id}
                    checked={suggestion.checked}
                    disabled={suggestion.created}
                    aria-invalid={suggestion.error ? true : undefined}
                    aria-describedby={suggestion.error ? `${id}-error` : undefined}
                    onCheckedChange={(checked) => patch(suggestion.name, { checked: checked === true, error: null })}
                  />
                  <Label htmlFor={id}>{suggestion.name}</Label>
                </div>
                {suggestion.error ? (
                  <p id={`${id}-error`} className="text-sm text-destructive">
                    {suggestion.error}
                  </p>
                ) : null}
              </div>
            );
          })}
        </div>
      </fieldset>
      <div className="flex flex-col gap-2">
        <Label htmlFor={`${otherId}-other`}>Outra área</Label>
        <div className="flex gap-2">
          <Input
            id={`${otherId}-other`}
            value={other}
            maxLength={TEXT_MAX}
            autoComplete="off"
            disabled={pending}
            className="max-w-sm max-md:h-11"
            onChange={(event) => setOther(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                add();
              }
            }}
          />
          <Button type="button" variant="outline" disabled={pending} onClick={add} className="max-md:h-11">
            Adicionar
          </Button>
        </div>
      </div>
      {failure ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{`Criamos ${formatCount(failure.done)} de ${formatCount(failure.total)} áreas. ${failure.message}`}</p>
            <Button type="button" variant="outline" className="text-foreground" onClick={() => void create()}>
              {RETRY_LABEL}
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
      <p role="status" className="sr-only">
        {status}
      </p>
      <div className="flex md:justify-end">
        <PendingButton
          type="button"
          pending={pending}
          pendingLabel={progress ? `Criando… ${progress.done + 1} de ${progress.total}` : "Criando…"}
          disabled={chosen.length === 0}
          className="max-md:h-11 max-md:w-full"
          onClick={() => void create()}
        >
          {createAreasLabel(chosen.length)}
        </PendingButton>
      </div>
    </section>
  );
}
