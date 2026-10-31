import { FileCheck2, FileX2 } from "lucide-react";

import { StatusBadge } from "@/components/shared/status-badge";

export const SIGNED_BADGE_TEXTS = {
  signed: "Assinado",
  signedTitle: "Há uma via assinada anexada. O sistema não confere a assinatura.",
  unsigned: "Sem via assinada",
  unsignedTitle: "Nenhuma via assinada anexada ainda.",
  goToCopies: "Assinado: ir para as vias assinadas",
} as const;

export const SIGNED_COPIES_ANCHOR = "vias-assinadas";

export function SignedBadge({ signed }: { signed: boolean }) {
  return signed ? (
    <StatusBadge
      variant="success"
      icon={FileCheck2}
      label={SIGNED_BADGE_TEXTS.signed}
      title={SIGNED_BADGE_TEXTS.signedTitle}
    />
  ) : (
    <StatusBadge
      variant="outline"
      icon={FileX2}
      label={SIGNED_BADGE_TEXTS.unsigned}
      title={SIGNED_BADGE_TEXTS.unsignedTitle}
    />
  );
}

export function SignedBadgeLink({ signed, onGo }: { signed: boolean; onGo: () => void }) {
  return (
    <a
      href={`#${SIGNED_COPIES_ANCHOR}`}
      aria-label={signed ? SIGNED_BADGE_TEXTS.goToCopies : `${SIGNED_BADGE_TEXTS.unsigned}: ir para as vias assinadas`}
      onClick={(event) => {
        event.preventDefault();
        onGo();
      }}
      className="rounded-md focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
    >
      <SignedBadge signed={signed} />
    </a>
  );
}
