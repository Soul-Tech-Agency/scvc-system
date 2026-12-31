import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { UndoEntryPage } from "@/features/weighing/components/undo-entry-page";

export const metadata: Metadata = { title: "Desfazer a entrada" };

export default async function UndoEntryRoute({ params }: PageProps<"/balanca/tickets/[id]/desfazer">) {
  const { id } = await params;
  return (
    <FreshPage>
      <UndoEntryPage id={id} />
    </FreshPage>
  );
}
