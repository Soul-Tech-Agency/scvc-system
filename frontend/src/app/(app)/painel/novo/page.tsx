import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { CardEditor } from "@/features/dashboard/components/card-editor";

export const metadata: Metadata = { title: "Novo card" };

export default function NewCardRoute() {
  return (
    <FreshPage>
      <CardEditor />
    </FreshPage>
  );
}
