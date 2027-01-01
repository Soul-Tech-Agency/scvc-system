"use client";

import { TriangleAlert } from "lucide-react";
import { useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import type { LiveUploads } from "@/lib/api/upload-paths";
import { formatFileSize } from "@/lib/files";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";
import { isOverBudget } from "@/lib/upload-view";

import type { ChosenMedia } from "../lib/chosen-media";

const NOTHING_STOPPED = "Não há envio parado para cancelar. O espaço volta em alguns minutos.";

const ONE = {
  held: (count: number, size: string) => `${count} envio que não terminou ocupa ${size} dos seus 100 MB.`,
  cancel: "Cancelar o envio parado",
  question: "Cancelar o envio parado?",
  description:
    "O que já foi enviado dele será descartado e o arquivo não será anexado. Se ele estiver sendo enviado agora em outra aba ou em outro aparelho, também para.",
  confirm: "Cancelar o envio",
};

const MANY = {
  held: (count: number, size: string) => `${count} envios que não terminaram ocupam ${size} dos seus 100 MB.`,
  cancel: "Cancelar os envios parados",
  question: "Cancelar os envios parados?",
  description:
    "O que já foi enviado deles será descartado e os arquivos não serão anexados. Se algum estiver sendo enviado agora em outra aba ou em outro aparelho, também para.",
  confirm: "Cancelar os envios",
};

const textsFor = (count: number) => (count === 1 ? ONE : MANY);

function noticeOf({ data, meta }: LiveUploads, stopped: LiveUploads["data"], needed: number): string | null {
  if (data.length === 0 && meta.held_elsewhere_bytes === 0) return NOTHING_STOPPED;
  const bytes = stopped.reduce((sum, { size_bytes }) => sum + size_bytes, 0);
  const isEnough = meta.held_bytes + meta.held_elsewhere_bytes - bytes + needed <= meta.limit_bytes;
  return stopped.length > 0 && isEnough ? textsFor(stopped.length).held(stopped.length, formatFileSize(bytes)) : null;
}

export function StoppedUploads({
  items,
  live,
  onCancel,
  onCanceled,
}: {
  items: readonly ChosenMedia[];
  live: LiveUploads | null;
  onCancel: (ids: readonly string[]) => Promise<void>;
  onCanceled: () => void;
}) {
  const [asking, setAsking] = useState(false);
  const [toCancel, setToCancel] = useState<readonly string[]>([]);
  const [wasCanceled, setWasCanceled] = useState(false);
  const own = new Set(items.map(({ view }) => view.uploadId));
  const stopped = live?.data.filter(({ id, state }) => state !== "claimed" && !own.has(id)) ?? [];
  const refused = items.flatMap(({ view }) => (isOverBudget(view) ? [view.sizeBytes] : []));
  const notice = live && refused.length > 0 ? noticeOf(live, stopped, Math.min(...refused)) : null;
  const texts = textsFor(toCancel.length);

  return (
    <>
      {notice ? (
        <Alert variant="warning">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{notice}</p>
            {stopped.length > 0 ? (
              <Button
                type="button"
                variant="outline"
                size="sm"
                className="text-foreground max-md:h-11"
                onClick={() => {
                  setToCancel(stopped.map(({ id }) => id));
                  setWasCanceled(false);
                  setAsking(true);
                }}
              >
                {textsFor(stopped.length).cancel}
              </Button>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      <ConfirmDialog
        open={asking}
        onOpenChange={setAsking}
        title={texts.question}
        description={texts.description}
        confirmLabel={texts.confirm}
        pendingLabel={UPLOAD_TEXTS.canceling}
        cancelLabel={UPLOAD_TEXTS.back}
        onCloseAutoFocus={(event) => {
          if (!wasCanceled) return;
          event.preventDefault();
          onCanceled();
        }}
        onConfirm={async () => {
          await onCancel(toCancel);
          setWasCanceled(true);
        }}
      />
    </>
  );
}
