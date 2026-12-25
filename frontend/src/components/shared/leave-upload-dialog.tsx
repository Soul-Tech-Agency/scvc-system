"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";
import { keptUntil, type UploadView } from "@/lib/upload-view";

export type LeavableUpload = { name: string; view: UploadView | null };

export function keptUploads(uploads: readonly LeavableUpload[]): { name: string; until: string }[] {
  return uploads.flatMap(({ name, view }) => {
    const until = view?.status === "interrupted" ? keptUntil(view) : null;
    return until ? [{ name, until }] : [];
  });
}

export function LeaveUploadDialog({
  open,
  onOpenChange,
  uploads,
  onLeave,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  uploads: readonly LeavableUpload[];
  onLeave: () => void;
}) {
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={UPLOAD_TEXTS.leaveTitle}
      description={keptUploads(uploads).map(({ name, until }, index) => (
        <span key={index} className="block wrap-anywhere">
          {UPLOAD_TEXTS.leaveBody(name, until)}
        </span>
      ))}
      confirmLabel={UPLOAD_TEXTS.leave}
      cancelLabel={UPLOAD_TEXTS.back}
      variant="default"
      onConfirm={onLeave}
    />
  );
}
