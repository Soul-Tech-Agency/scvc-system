import { CircleHelp } from "lucide-react";
import type { ReactNode } from "react";

import type { LayoutCard } from "../api/types";
import { cardTitle } from "../lib/known-card";
import { CARD } from "../lib/texts";
import { CardFrame } from "./card-frame";

export function UnsupportedCard({
  card,
  menu,
  className,
}: {
  card: LayoutCard;
  menu: ReactNode;
  className?: string;
}) {
  return (
    <CardFrame id={card.id} title={cardTitle(card)} menu={menu} className={className}>
      <div className="flex items-start gap-2">
        <CircleHelp aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
        <p>{CARD.unsupported}</p>
      </div>
    </CardFrame>
  );
}
