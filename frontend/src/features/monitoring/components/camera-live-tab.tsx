"use client";

import { EyeOff, KeyRound, TriangleAlert } from "lucide-react";
import { useRef, useState } from "react";

import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";

import { useCameraAccess } from "../api/access";
import type { Camera } from "../api/cameras";
import { cameraState, clockTime, codecLabel, detailStatus } from "../lib/status";
import { CameraNotices } from "./camera-notices";
import { FAILURES_BEFORE_ERROR } from "../lib/use-failure-streak";
import { LivePlayer, type PlayerConnectors } from "./live-player";
import { RotateKeyFlow } from "./rotate-key-dialog";

export const LIVE_TAB_TEXTS = {
  noWatch: "Você pode ver o status desta câmera, mas não pode assistir.",
  askOwner: "Peça a um dono da companhia para liberar «Assistir às câmeras ao vivo».",
  details: "Transmissão",
  status: "Status",
  codec: "Codec que chega",
  audio: "Áudio",
  lastConnection: "(última conexão)",
  noCodec: "nenhum ainda",
  microphone: "Microfone ligado",
  noAudio: "Sem áudio",
  rotate: "Gerar nova chave",
  retrying: "Não foi possível atualizar o status. Tentando de novo…",
  updatedAt: (time: string) => `Atualizado às ${time}`,
};

function NoWatchBox() {
  return (
    <div className="flex aspect-video w-full flex-col items-center justify-center gap-2 bg-muted p-4 text-center sm:rounded-lg">
      <EyeOff aria-hidden="true" className="size-8 text-muted-foreground" />
      <p className="font-medium">{LIVE_TAB_TEXTS.noWatch}</p>
      <p className="max-w-prose text-sm text-muted-foreground">{LIVE_TAB_TEXTS.askOwner}</p>
    </div>
  );
}

function CodecValue({ camera }: { camera: Camera }) {
  const codec = camera.status.codec;
  if (!codec) {
    return (
      <>
        <span aria-hidden="true">—</span>
        <span className="sr-only">{LIVE_TAB_TEXTS.noCodec}</span>
      </>
    );
  }
  return cameraState(camera.status) === "offline" ? `${codecLabel(codec)} ${LIVE_TAB_TEXTS.lastConnection}` : codecLabel(codec);
}

export function CameraLiveTab({
  camera,
  streak,
  updatedAt,
  onRemoved,
  onRefresh,
  connectors,
}: {
  camera: Camera;
  streak: number;
  updatedAt: number;
  onRemoved: () => void;
  onRefresh: () => void;
  connectors?: PlayerConnectors;
}) {
  const access = useCameraAccess();
  const [rotating, setRotating] = useState(false);
  const rotateButton = useRef<HTMLButtonElement>(null);
  const rotateAction = access.update ? (
    <Button ref={rotateButton} type="button" variant="outline" size="sm" className="text-foreground max-sm:h-11 max-sm:w-full" onClick={() => setRotating(true)}>
      <KeyRound aria-hidden="true" data-icon="inline-start" />
      {LIVE_TAB_TEXTS.rotate}
    </Button>
  ) : null;

  return (
    <div className="flex flex-col gap-6 lg:flex-row lg:items-start">
      <div className="flex min-w-0 flex-1 flex-col gap-4">
        <div className="max-sm:-mx-4">
          {access.watch ? (
            <LivePlayer cameraId={camera.id} cameraName={camera.name} status={camera.status} onRemoved={onRemoved} connectors={connectors} />
          ) : (
            <NoWatchBox />
          )}
        </div>
        {streak >= FAILURES_BEFORE_ERROR ? (
          <Alert variant="warning" role="status">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>{LIVE_TAB_TEXTS.retrying}</AlertDescription>
          </Alert>
        ) : null}
        <CameraNotices camera={camera} rotateAction={rotateAction} />
      </div>
      <section aria-labelledby="camera-details" className="flex flex-col gap-3 lg:w-64">
        <h2 id="camera-details" className="text-sm font-medium">
          {LIVE_TAB_TEXTS.details}
        </h2>
        <LabeledValueList className="md:grid md:grid-cols-2 lg:flex lg:flex-col">
          <LabeledValue
            className="sm:flex sm:flex-col sm:items-start sm:gap-1"
            label={LIVE_TAB_TEXTS.status}
            value={
              <span className="flex flex-col tabular-nums">
                <span>{detailStatus(camera.status)}</span>
                {streak > 0 ? <span className="text-sm text-muted-foreground">{LIVE_TAB_TEXTS.updatedAt(clockTime(updatedAt))}</span> : null}
              </span>
            }
          />
          <LabeledValue className="sm:flex sm:flex-col sm:items-start sm:gap-1" label={LIVE_TAB_TEXTS.codec} value={<CodecValue camera={camera} />} />
          <LabeledValue
            className="sm:flex sm:flex-col sm:items-start sm:gap-1"
            label={LIVE_TAB_TEXTS.audio}
            value={camera.audio_detected ? LIVE_TAB_TEXTS.microphone : LIVE_TAB_TEXTS.noAudio}
          />
        </LabeledValueList>
      </section>
      <RotateKeyFlow
        camera={camera}
        open={rotating}
        onOpenChange={setRotating}
        onRemoved={onRefresh}
        onRefresh={onRefresh}
        returnFocus={() => rotateButton.current}
      />
    </div>
  );
}
