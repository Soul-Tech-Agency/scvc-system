import { toast } from "sonner";

export const SUCCESS_TOAST_DURATION = 5_000;
export const LONG_TOAST_DURATION = 10_000;

export const notify = {
  success(message: string, options: { duration?: number } = {}) {
    return toast.success(message, { duration: options.duration ?? SUCCESS_TOAST_DURATION });
  },
  info(message: string, options: { duration?: number } = {}) {
    return toast.info(message, { duration: options.duration ?? SUCCESS_TOAST_DURATION });
  },
  error(message: string) {
    return toast.error(message, {
      duration: Number.POSITIVE_INFINITY,
      closeButton: true,
    });
  },
};
