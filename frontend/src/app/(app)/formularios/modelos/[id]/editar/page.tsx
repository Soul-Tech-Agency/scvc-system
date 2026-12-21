import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { DocumentEditorPage } from "@/features/printable_forms/components/workbench/document-editor-page";

export const metadata: Metadata = { title: "Editor de documento" };

export default async function DocumentEditorRoute({ params }: PageProps<"/formularios/modelos/[id]/editar">) {
  const { id } = await params;
  return (
    <FreshPage>
      <DocumentEditorPage id={id} />
    </FreshPage>
  );
}
