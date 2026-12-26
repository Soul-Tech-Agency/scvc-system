"use client";

import { useQueryClient } from "@tanstack/react-query";
import type { Ref } from "react";

import { RecordFiles, type AddFiles } from "@/components/shared/record-files";

import { fetchTaskFile, refreshTaskFiles, rereadTaskFiles, sendTaskFile, useRemoveTaskFile, useTaskFiles } from "../api/files";
import { taskKeys } from "../api/keys";
import { personLabel } from "../lib/person-label";

export const TASK_FILES_LIMIT = 20;

const TEXTS = {
  full: "Esta tarefa já tem 20 arquivos.",
  alreadyThere: "Este arquivo já estava na tarefa.",
  leaving: "O envio para. Para continuar, abra esta tarefa de novo e escolha o mesmo arquivo.",
};

export function TaskFiles({ taskId, canWork, addRef }: { taskId: string; canWork: boolean; addRef?: Ref<AddFiles> }) {
  const queryClient = useQueryClient();
  const { data, isPending, error, refetch } = useTaskFiles(taskId);
  const removal = useRemoveTaskFile(taskId);
  return (
    <RecordFiles
      canWork={canWork}
      addRef={addRef}
      source={{
        purpose: "tasks_task_file",
        limit: TASK_FILES_LIMIT,
        texts: TEXTS,
        files: {
          data: data?.map((file) => ({ ...file, sentBy: personLabel(file.uploaded_by) })),
          isPending,
          error,
          refetch,
        },
        previewKey: (fileId) => taskKeys.filePreview(taskId, fileId),
        send: (file, options) => sendTaskFile(taskId, file, options),
        fetch: (fileId, options) => fetchTaskFile(taskId, fileId, options),
        remove: removal.mutateAsync,
        refresh: () => refreshTaskFiles(queryClient, taskId),
        reread: () => rereadTaskFiles(queryClient, taskId),
      }}
    />
  );
}
