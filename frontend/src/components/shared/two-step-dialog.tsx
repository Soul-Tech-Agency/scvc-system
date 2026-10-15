"use client";

import { useEffect, useRef, useState, type ReactNode } from "react";

import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useReturnFocus } from "@/lib/use-return-focus";
import { cn } from "@/lib/utils";

export type DialogStep = 1 | 2;

const FOCUSABLE =
  'input:not([disabled]), textarea:not([disabled]), select:not([disabled]), button:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])';

export function stepAnnouncement(step: DialogStep): string {
  return `Passo ${step} de 2`;
}

export type TwoStepDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  step: DialogStep;
  title: string;
  description: ReactNode;
  children: ReactNode;
  footer: ReactNode;
  className?: string;
};

export function TwoStepDialog({
  open,
  onOpenChange,
  step,
  title,
  description,
  children,
  footer,
  className,
}: TwoStepDialogProps) {
  const body = useRef<HTMLDivElement>(null);
  const returnFocus = useReturnFocus();
  const [announced, setAnnounced] = useState<{ step: DialogStep; text: string }>({
    step,
    text: "",
  });

  if (announced.step !== step) {
    setAnnounced({ step, text: stepAnnouncement(step) });
  }

  useEffect(() => {
    if (!announced.text) return;
    body.current?.querySelector<HTMLElement>(FOCUSABLE)?.focus();
  }, [announced]);

  const changeOpen = (next: boolean) => {
    if (!next) setAnnounced({ step, text: "" });
    onOpenChange(next);
  };

  return (
    <Dialog open={open} onOpenChange={changeOpen}>
      <DialogContent
        className={cn("sm:max-w-lg", className)}
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription className="max-w-prose">{description}</DialogDescription>
        </DialogHeader>
        <p aria-live="polite" className="sr-only">
          {announced.text}
        </p>
        <div ref={body} key={step} className="flex flex-col gap-4">
          {children}
        </div>
        <DialogFooter>{footer}</DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
