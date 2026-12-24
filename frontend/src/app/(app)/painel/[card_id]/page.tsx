import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { CardEditor } from "@/features/dashboard/components/card-editor";

export const metadata: Metadata = { title: "Editar card" };

export default async function EditCardRoute({ params }: PageProps<"/painel/[card_id]">) {
  const { card_id: cardId } = await params;
  return (
    <FreshPage>
      <CardEditor cardId={cardId} />
    </FreshPage>
  );
}
