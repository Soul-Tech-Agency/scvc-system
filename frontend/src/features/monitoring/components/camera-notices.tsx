"use client";

import { KeyRound, Mic, TriangleAlert, type LucideIcon } from "lucide-react";
import type { ReactNode } from "react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";

import type { Camera } from "../api/cameras";
import { codecLabel, rejectionTitle } from "../lib/status";

export const NOTICE_TEXTS = {
  codec: (codec: string) => `A câmera está enviando ${codec}. Configure o fluxo extra em H.264.`,
  key: "A câmera tentou enviar imagens com uma chave errada. Confira se a URL colada na câmera é a mais nova. Se você não tem mais a URL, gere uma nova chave.",
  other: "A câmera tentou enviar imagens e o envio foi recusado.",
  microphone: "Microfone ligado: o áudio é descartado; desligue o microfone na câmera.",
};

function Notice({ icon: Icon, title, text, action }: { icon: LucideIcon; title?: string; text: string; action?: ReactNode }) {
  return (
    <Alert variant="warning" role="status">
      <Icon aria-hidden="true" />
      {title ? <AlertTitle>{title}</AlertTitle> : null}
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{text}</p>
        {action}
      </AlertDescription>
    </Alert>
  );
}

export function CameraNotices({ camera, rotateAction }: { camera: Camera; rotateAction: ReactNode }) {
  const rejection = camera.last_rejection;
  return (
    <>
      {rejection ? (
        rejection.reason === "codec_not_supported" && rejection.codec ? (
          <Notice icon={TriangleAlert} title={rejectionTitle(rejection.occurred_at)} text={NOTICE_TEXTS.codec(codecLabel(rejection.codec))} />
        ) : rejection.reason === "invalid_credential" ? (
          <Notice icon={KeyRound} title={rejectionTitle(rejection.occurred_at)} text={NOTICE_TEXTS.key} action={rotateAction} />
        ) : (
          <Notice icon={TriangleAlert} title={rejectionTitle(rejection.occurred_at)} text={NOTICE_TEXTS.other} />
        )
      ) : null}
      {camera.audio_detected ? <Notice icon={Mic} text={NOTICE_TEXTS.microphone} /> : null}
    </>
  );
}
