import { VideoOff } from "lucide-react";
import Link from "next/link";

import { EmptyState, type HeadingLevel } from "@/components/shared/empty-state";
import { Button } from "@/components/ui/button";

export const UNAVAILABLE_TEXTS = {
  title: "As câmeras ainda não estão ligadas",
  description: "O servidor de vídeo deste sistema ainda não foi configurado. Avise quem cuida do sistema.",
  back: "Voltar ao início",
};

export function CamerasUnavailableState({ headingLevel = 1 }: { headingLevel?: HeadingLevel }) {
  return (
    <EmptyState
      icon={VideoOff}
      title={UNAVAILABLE_TEXTS.title}
      description={UNAVAILABLE_TEXTS.description}
      headingLevel={headingLevel}
      action={
        <Button asChild>
          <Link href="/">{UNAVAILABLE_TEXTS.back}</Link>
        </Button>
      }
    />
  );
}
