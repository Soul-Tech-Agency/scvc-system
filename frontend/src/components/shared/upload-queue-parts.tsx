"use client";

import { TriangleAlert } from "lucide-react";

import { UploadAnnouncer, type AnnouncedUpload } from "@/components/shared/upload-announcer";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";
import { isMoving } from "@/lib/upload-view";

export function UploadQueueSummary({ uploads }: { uploads: AnnouncedUpload[] }) {
  const done = uploads.filter(({ view }) => view?.status === "done").length;
  const started = done > 0 || uploads.some(({ view }) => view !== null && isMoving(view));
  if (!started || uploads.length < 2) return null;
  return <p className="text-sm text-muted-foreground">{UPLOAD_TEXTS.summary(done, uploads.length)}</p>;
}

export function UploadsInterruptedAlert({ uploads }: { uploads: AnnouncedUpload[] }) {
  const count = uploads.filter(({ view }) => view?.status === "interrupted").length;
  if (count === 0) return null;
  return (
    <Alert variant="warning" role="group">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription>{UPLOAD_TEXTS.someInterrupted(count)}</AlertDescription>
    </Alert>
  );
}

export function UploadQueueFooter({ uploads }: { uploads: AnnouncedUpload[] }) {
  return (
    <>
      {uploads.some(({ view }) => view !== null && isMoving(view)) ? (
        <p className="text-sm text-muted-foreground md:hidden">{UPLOAD_TEXTS.keepOpen}</p>
      ) : null}
      <UploadAnnouncer uploads={uploads} />
    </>
  );
}
