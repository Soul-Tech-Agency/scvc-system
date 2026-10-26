"use client";

import { useQueryClient } from "@tanstack/react-query";
import { TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { formatContact } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { hasContact, type ContactChannel } from "../api/contact-changes";

export const POLL_INTERVAL_MS = 1_500;
export const POLL_TRIES = 10;

const NOUN: Readonly<Record<ContactChannel, string>> = { email: "e-mail", phone: "celular" };

export const CONTACT_CHANGED_TOAST: Readonly<Record<ContactChannel, string>> = {
  email: "E-mail alterado.",
  phone: "Celular alterado.",
};

const UPDATED_TO: Readonly<Record<ContactChannel, string>> = {
  email: "E-mail atualizado para",
  phone: "Celular atualizado para",
};

export const EMAIL_ADDED_TOAST = "E-mail adicionado.";

export type ApplyingChange = { destination: string; stalled: boolean; adding: boolean };

type ApplyingChanges = Readonly<Record<ContactChannel, ApplyingChange | null>>;

const NONE: ApplyingChanges = { email: null, phone: null };

function wait(milliseconds: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, milliseconds));
}

export function useContactChangeProgress() {
  const queryClient = useQueryClient();
  const [applying, setApplying] = useState<ApplyingChanges>(NONE);
  const [announcement, setAnnouncement] = useState("");
  const alive = useRef(true);

  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  const settle = (channel: ContactChannel, destination: string, stalled: boolean | null) => {
    setApplying((previous) =>
      previous[channel]?.destination === destination
        ? { ...previous, [channel]: stalled === null ? null : { destination, stalled, adding: previous[channel]?.adding ?? false } }
        : previous,
    );
  };

  const check = async (channel: ContactChannel, destination: string, adding: boolean): Promise<boolean> => {
    const changed = await hasContact(queryClient, channel, destination);
    if (!changed || !alive.current) return changed;
    settle(channel, destination, null);
    setAnnouncement(adding ? `E-mail adicionado: ${destination}` : `${UPDATED_TO[channel]} ${formatContact(destination)}`);
    notify.success(adding ? EMAIL_ADDED_TOAST : CONTACT_CHANGED_TOAST[channel]);
    return true;
  };

  const watch = async (channel: ContactChannel, destination: string, adding: boolean) => {
    for (let attempt = 0; attempt < POLL_TRIES; attempt += 1) {
      await wait(POLL_INTERVAL_MS);
      if (!alive.current) return;
      if (await check(channel, destination, adding)) return;
    }
    if (alive.current) settle(channel, destination, true);
  };

  const start = (channel: ContactChannel, destination: string, adding = false) => {
    setAnnouncement("");
    setApplying((previous) => ({ ...previous, [channel]: { destination, stalled: false, adding } }));
    void watch(channel, destination, adding);
  };

  const retry = (channel: ContactChannel) => {
    const change = applying[channel];
    if (change) void check(channel, change.destination, change.adding);
  };

  return { applying, announcement, start, retry };
}

export function ContactChangeStatus({
  channel,
  change,
  current,
  onRetry,
  onRestart,
}: {
  channel: ContactChannel;
  change: ApplyingChange | null;
  current: string | null;
  onRetry: () => void;
  onRestart: () => void;
}) {
  if (!change) return null;
  const noun = NOUN[channel];

  if (!change.stalled) {
    return (
      <Alert variant="info" role="status">
        <Spinner aria-hidden="true" role={undefined} aria-label={undefined} />
        <AlertDescription>{`Código confirmado. Estamos ${change.adding ? "adicionando" : "atualizando"} seu ${noun}.`}</AlertDescription>
      </Alert>
    );
  }

  if (change.adding || current === null) {
    return (
      <Alert variant="warning" role="status">
        <TriangleAlert aria-hidden="true" />
        <AlertTitle>Seu e-mail ainda não foi adicionado</AlertTitle>
        <AlertDescription className="flex flex-col items-start gap-3">
          <p>
            Confirmamos o código, mas a conta continua sem e-mail. Pode ser só uma demora. Se não mudar, outra conta pode ter ficado com o e-mail no meio do caminho, ou você pediu outra troca depois desta: peça de novo.
          </p>
          <span className="flex flex-wrap gap-2">
            <Button type="button" variant="outline" className="text-foreground max-sm:h-11" onClick={onRetry}>
              Atualizar
            </Button>
            <Button type="button" variant="outline" className="text-foreground max-sm:h-11" onClick={onRestart}>
              Adicionar e-mail
            </Button>
          </span>
        </AlertDescription>
      </Alert>
    );
  }

  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertTitle>{`Seu ${noun} ainda não mudou`}</AlertTitle>
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>
          {`Confirmamos o código, mas o ${noun} continua ${formatContact(current)}. Pode ser só uma demora. Se não mudar, outra conta pode ter ficado com o novo ${noun} no meio do caminho, ou você pediu outra troca depois desta: peça a troca de novo.`}
        </p>
        <span className="flex flex-wrap gap-2">
          <Button
            type="button"
            variant="outline"
            className="text-foreground max-sm:h-11"
            onClick={onRetry}
          >
            Atualizar
          </Button>
          <Button
            type="button"
            variant="outline"
            className="text-foreground max-sm:h-11"
            onClick={onRestart}
          >
            {`Alterar ${noun}`}
          </Button>
        </span>
      </AlertDescription>
    </Alert>
  );
}
