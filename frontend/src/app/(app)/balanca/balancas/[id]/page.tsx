import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { ScaleEditPage } from "@/features/weighing/components/scale-form";

export const metadata: Metadata = { title: "Balança" };

export default async function ScaleRoute({ params }: PageProps<"/balanca/balancas/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <ScaleEditPage id={id} />
    </FreshPage>
  );
}
