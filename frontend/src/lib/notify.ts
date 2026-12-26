import { toast } from "sonner";

export const SUCCESS_TOAST_DURATION = 5_000;
export const LONG_TOAST_DURATION = 10_000;

export type NotifyAction = { label: string; onClick: () => void };

export const notify = {
  success(message: string, options: { duration?: number; action?: NotifyAction } = {}) {
    return toast.success(message, {
      duration: options.duration ?? SUCCESS_TOAST_DURATION,
      ...(options.action ? { action: options.action } : {}),
    });
  },
  info(message: string, options: { duration?: number } = {}) {
    return toast.info(message, { duration: options.duration ?? SUCCESS_TOAST_DURATION });
  },
  dismiss(id: string | number) {
    toast.dismiss(id);
  },
  error(message: string) {
    return toast.error(message, {
      duration: Number.POSITIVE_INFINITY,
      closeButton: true,
    });
  },
};
