import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { ScaleCreatePage } from "@/features/weighing/components/scale-form";

export const metadata: Metadata = { title: "Nova balança" };

export default function ScaleCreateRoute() {
  return (
    <FreshPage>
      <ScaleCreatePage />
    </FreshPage>
  );
}
