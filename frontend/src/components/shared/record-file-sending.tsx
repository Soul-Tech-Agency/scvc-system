"use client";

import { useEffect, useRef, useState } from "react";

import { UploadFileRow } from "@/components/shared/upload-file-row";
import { UploadQueueFooter } from "@/components/shared/upload-queue-parts";
import { errorMessage } from "@/lib/api/api-error";
import { isUploadError, type InPartsOptions } from "@/lib/api/chunked-upload";
import type { UploadPurpose } from "@/lib/api/upload-paths";
import { RECORD_FILE_KIND_LABELS, prepareRecordFile, recordFileKind } from "@/lib/record-file";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";
import { failedView, isMoving, mayBeStored, plainView, viewOfError, type UploadView } from "@/lib/upload-view";
import { useFileUpload } from "@/lib/use-file-upload";
import { useUploadComeback } from "@/lib/use-upload-session";


export function RecordFileSending({
  purpose,
  sendFile,
  file,
  turn,
  wasSaved,
  onMoving,
  onSent,
  onStopped,
  onLeft,
}: {
  purpose: UploadPurpose;
  sendFile: (file: File, options: InPartsOptions) => Promise<{ alreadyThere: boolean }>;
  file: File;
  turn: boolean;
  wasSaved: (sent: File) => Promise<boolean>;
  onMoving: (moving: boolean) => void;
  onSent: (alreadyThere: boolean) => void;
  onStopped: (error: unknown) => void;
  onLeft: (mayBeSaved: boolean) => void;
}) {
  const upload = useFileUpload(purpose);
  const [stopped, setStopped] = useState<UploadView | null>(null);
  const [asking, setAsking] = useState(false);
  const kind = recordFileKind(file);
  const view = stopped ?? upload.view ?? plainView("waiting", file.size);

  const moving = isMoving(view);
  const reportMoving = useRef(onMoving);
  useEffect(() => {
    reportMoving.current = onMoving;
  });
  useEffect(() => {
    if (!moving) return;
    reportMoving.current(true);
    return () => reportMoving.current(false);
  }, [moving]);

  const unfinished = useRef(false);
  const send = async () => {
    unfinished.current = true;
    setStopped(null);
    const { signal } = upload.start(file.size);
    const refuse = (error: unknown, next: UploadView) => {
      unfinished.current = false;
      upload.reset();
      setStopped(next);
      onStopped(error);
    };
    const prepared = await prepareRecordFile(file);
    if (signal.aborted) return;
    if (prepared.problem !== null) {
      refuse(null, plainView("refused", file.size, prepared.problem));
      return;
    }
    try {
      const { alreadyThere } = await sendFile(prepared.file, { signal, companyId: upload.companyId, onUpload: upload.onUpload });
      if (signal.aborted) return;
      unfinished.current = false;
      onSent(alreadyThere);
    } catch (error) {
      if (signal.aborted) return;
      const saved = (!isUploadError(error) || mayBeStored(viewOfError(error))) && (await wasSaved(prepared.file));
      if (signal.aborted) return;
      if (saved) {
        unfinished.current = false;
        onSent(false);
        return;
      }
      if (upload.stopped(error)) {
        unfinished.current = false;
        onStopped(error);
      } else refuse(error, failedView(file.size, errorMessage(error), false));
    }
  };

  const latest = useRef(send);
  useEffect(() => {
    latest.current = send;
  });
  useEffect(() => {
    if (!turn && !unfinished.current) return;
    const timer = window.setTimeout(() => void latest.current(), 0);
    return () => window.clearTimeout(timer);
  }, [turn]);
  useUploadComeback(view.status === "interrupted", () => void send(), asking);

  return (
    <UploadFileRow
      name={file.name}
      kindLabel={kind ? RECORD_FILE_KIND_LABELS[kind] : "Arquivo"}
      view={view}
      onRetry={() => void send()}
      onRestart={() => void send()}
      onCancel={async () => {
        await upload.cancel();
        onLeft(mayBeStored(view));
      }}
      onAsking={setAsking}
      onRemove={() => onLeft(false)}
    >
      {moving ? <p className="text-sm text-muted-foreground max-md:hidden">{UPLOAD_TEXTS.keepOpen}</p> : null}
      <UploadQueueFooter uploads={[{ key: "file", name: file.name, view }]} />
    </UploadFileRow>
  );
}
