import { noticeSource, type NoticeSource } from "@/components/shared/notice-source";
import { MY_TASKS_HREF } from "@/lib/navigation";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import { useTaskNoticeQuery } from "@/lib/records/task-notice";

const ID = "tasks-new";

export function useTaskNotices(): NoticeSource {
  const isSoundOn = useNoticeSoundOn();
  const notice = useTaskNoticeQuery(true, isSoundOn);
  return noticeSource(
    notice,
    true,
    ({ new: count }) =>
      count > 0
        ? [
            {
              id: ID,
              category: "tasks",
              title: count === 1 ? "Tarefa nova para você" : "Tarefas novas para você",
              detail: count === 1 ? "Abra a tarefa para ver o que fazer" : "Abra cada uma para ver o que fazer",
              count,
              href: MY_TASKS_HREF,
            },
          ]
        : [],
    ({ new: count }, readAt) => [{ id: ID, count, tone: "notice", readAt, toastFor: ID }],
  );
}
