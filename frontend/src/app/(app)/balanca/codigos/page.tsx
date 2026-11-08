import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { CodesRedirect } from "@/features/weighing/components/codes-redirect";

export const metadata: Metadata = { title: "Códigos da balança" };

export default function CodesRoute() {
  return (
    <FreshPage>
      <CodesRedirect />
    </FreshPage>
  );
}
