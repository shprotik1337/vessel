import { useCallback, useEffect, useRef, useState } from "react";
import type { ToastAction } from "./storeTypes";

export function useToastState() {
  const [toast, setToast] = useState<string | null>(null);
  const [toastError, setToastError] = useState(false);
  const [toastAction, setToastAction] = useState<ToastAction | null>(null);
  const timerRef = useRef<number | null>(null);

  const clearTimer = useCallback(() => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
  }, []);

  useEffect(() => clearTimer, [clearTimer]);

  const dismissToast = useCallback(() => {
    clearTimer();
    setToast(null);
    setToastAction(null);
  }, [clearTimer]);

  const showToast = useCallback(
    (message: string, error = false, durationMs = 3500, action?: ToastAction) => {
      setToast(message);
      setToastError(error);
      setToastAction(action ?? null);
      clearTimer();
      timerRef.current = window.setTimeout(() => {
        timerRef.current = null;
        setToast(null);
        setToastAction(null);
      }, durationMs);
    },
    [clearTimer],
  );

  return {
    toast,
    toastError,
    toastAction,
    showToast,
    dismissToast,
  };
}
