"use client";

import { useEffect, useRef, useState } from "react";
import type { Control, FieldPath, FieldValues } from "react-hook-form";

import { CODE_LABEL, CodeInput } from "@/components/shared/code-input";
import { FormField } from "@/components/shared/form-field";
import { Button } from "@/components/ui/button";
import {
  NETWORK_ERROR_CODE,
  TOO_MANY_ATTEMPTS_CODE,
  TOO_MANY_REQUESTS_CODE,
} from "@/lib/api/api-error";

export const RESEND_WAIT_SECONDS = 60;
export const CODE_MESSAGES = {
  incomplete: "Digite os 6 números do código.",
  wrong: "Código incorreto ou vencido. Confira os números ou peça um novo código.",
  manyWrong: "Depois de 5 erros o código deixa de valer. Peça um novo código.",
  checking: "Conferindo o código. Isso pode levar até 30 segundos.",
  slowRefusal:
    "A resposta demora quando há muitas tentativas com código errado. Se o seu código está certo, espere 1 hora ou tente por outra internet, como a do celular.",
  hourlyLimit:
    "Por segurança, enviamos no máximo 5 códigos por hora para o mesmo contato e 20 por dia no mesmo aparelho ou na mesma internet.",
  resent: "Pedimos um novo código. Ele pode levar alguns instantes para chegar.",
  canResend: "Você já pode pedir um novo código.",
  resend: "Pedir novo código",
};
export const CODE_STEP_ALERTS = {
  [TOO_MANY_REQUESTS_CODE]: "alert",
  [TOO_MANY_ATTEMPTS_CODE]: "alert",
  [NETWORK_ERROR_CODE]: "alert",
} as const;
const WRONG_ATTEMPTS_BEFORE_WARNING = 3;
const ACCESSIBLE_STEP_SECONDS = 10;
const SLOW_ANSWER_MS = 3_000;
const LONG_ANSWER_MS = 10_000;
const INVALID_CODE = "invalid_code";

export function formatWait(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  return `${minutes}:${String(seconds % 60).padStart(2, "0")}`;
}

export function resendAvailableAt(requestedAt: number): number {
  return requestedAt + RESEND_WAIT_SECONDS * 1000;
}

function useSecondsUntil(until: number | null): number {
  const [now, setNow] = useState<number | null>(null);

  useEffect(() => {
    if (until === null) return;
    const tick = () => setNow(Date.now());
    const first = window.setTimeout(tick, 0);
    const timer = window.setInterval(tick, 1000);
    return () => {
      window.clearTimeout(first);
      window.clearInterval(timer);
    };
  }, [until]);

  if (until === null) return 0;
  if (now === null) return RESEND_WAIT_SECONDS;
  return Math.min(RESEND_WAIT_SECONDS, Math.max(0, Math.ceil((until - now) / 1000)));
}

function useAnswerWait(checking: boolean) {
  const [wait, setWait] = useState<"short" | "slow" | "long">("short");
  const [wasChecking, setWasChecking] = useState(checking);
  if (checking !== wasChecking) {
    setWasChecking(checking);
    if (checking) setWait("short");
  }

  useEffect(() => {
    if (!checking) return;
    const slow = window.setTimeout(() => setWait("slow"), SLOW_ANSWER_MS);
    const long = window.setTimeout(() => setWait("long"), LONG_ANSWER_MS);
    return () => {
      window.clearTimeout(slow);
      window.clearTimeout(long);
    };
  }, [checking]);

  return wait;
}

export function CodeField<
  TFieldValues extends FieldValues,
  TName extends FieldPath<TFieldValues>,
  TTransformed = TFieldValues,
>({
  control,
  name,
  verb,
  onComplete,
  checking,
  wrongAttempts,
  resent,
  autoFocus = true,
}: {
  control: Control<TFieldValues, unknown, TTransformed>;
  name: TName;
  verb: string;
  onComplete: (code: string) => void;
  checking: boolean;
  wrongAttempts: number;
  resent: boolean;
  autoFocus?: boolean;
}) {
  const wait = useAnswerWait(checking);
  const stillChecking = checking && wait !== "short";

  return (
    <FormField
      control={control}
      name={name}
      label={CODE_LABEL}
      description={
        <>
          {stillChecking ? null : `Ao digitar o último número, ${verb} sozinhos.`}
          <span role="status">{stillChecking ? CODE_MESSAGES.checking : null}</span>
        </>
      }
      errorHint={(type) =>
        [
          wrongAttempts >= WRONG_ATTEMPTS_BEFORE_WARNING ? CODE_MESSAGES.manyWrong : "",
          type === INVALID_CODE && wait === "long" ? CODE_MESSAGES.slowRefusal : "",
        ]
          .filter(Boolean)
          .join(" ") || null
      }
      note={resent ? CODE_MESSAGES.hourlyLimit : undefined}
      render={({ field, controlProps }) => (
        <CodeInput
          {...controlProps}
          ref={field.ref}
          name={field.name}
          value={field.value}
          onChange={field.onChange}
          onBlur={field.onBlur}
          onComplete={onComplete}
          autoFocus={autoFocus}
        />
      )}
    />
  );
}

export function ResendCode({
  availableAt,
  onResend,
  pending,
}: {
  availableAt: number | null;
  onResend: () => void;
  pending: boolean;
}) {
  const remaining = useSecondsUntil(availableAt);
  const waiting = remaining > 0;
  const waitLine = useRef<HTMLParagraphElement>(null);
  const keepFocus = useRef(false);
  const step = Math.ceil(remaining / ACCESSIBLE_STEP_SECONDS) * ACCESSIBLE_STEP_SECONDS;

  useEffect(() => {
    if (!waiting || !keepFocus.current) return;
    keepFocus.current = false;
    waitLine.current?.focus();
  }, [waiting]);

  return (
    <div className="flex flex-col items-start">
      {waiting ? (
        <p
          ref={waitLine}
          tabIndex={-1}
          className="flex min-h-11 items-center text-sm text-muted-foreground outline-none md:min-h-6"
        >
          <span aria-hidden="true" className="tabular-nums">
            {CODE_MESSAGES.resend} em {formatWait(remaining)}
          </span>
          <span className="sr-only">
            {CODE_MESSAGES.resend} em {formatWait(step)}
          </span>
        </p>
      ) : (
        <Button
          type="button"
          variant="link"
          disabled={pending}
          onClick={() => {
            keepFocus.current = true;
            onResend();
          }}
          className="h-auto min-h-11 px-0 md:min-h-6"
        >
          {CODE_MESSAGES.resend}
        </Button>
      )}
      <p role="status" className="sr-only">
        {availableAt !== null && !waiting ? CODE_MESSAGES.canResend : ""}
      </p>
    </div>
  );
}
