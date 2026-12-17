"use client";

import { CircleAlert } from "lucide-react";
import type { ReactNode } from "react";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { FISCAL_PROFILE_PATH } from "@/lib/routes";

import {
  NUMBERING_TEXTS,
  nfeDataPendingLines,
  pointsToProfile,
  pointsToRules,
} from "../lib/numbering-texts";

export const NFE_DATA_PENDING = "nfe_data_pending";

export function NfeDataPendingNotice({
  message,
  renderLink,
  className,
}: {
  message: string;
  renderLink: (href: string, text: string) => ReactNode;
  className?: string;
}) {
  const isOwner = useIsOwner();
  const canReadRules = useCan("tax_rule:read");
  const lines = nfeDataPendingLines(message);
  const rules = lines.some(pointsToRules) && canReadRules;
  const profile = lines.some(pointsToProfile);
  return (
    <Alert variant="destructive" role="alert" className={className}>
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2">
        <ul className="flex list-disc flex-col gap-1 pl-5">
          {lines.map((line, index) => (
            <li key={index}>{line}</li>
          ))}
        </ul>
        {rules ? renderLink("/fiscal/regras", NUMBERING_TEXTS.openRules) : null}
        {profile ? (
          isOwner ? (
            renderLink(FISCAL_PROFILE_PATH, NUMBERING_TEXTS.openProfile)
          ) : (
            <p>{NUMBERING_TEXTS.askOwnerToFillProfile}</p>
          )
        ) : null}
      </AlertDescription>
    </Alert>
  );
}
