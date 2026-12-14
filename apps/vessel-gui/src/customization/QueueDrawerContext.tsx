import { createContext, useCallback, useContext, useMemo, useState, type ReactNode } from "react";

interface QueueDrawerContextType {
  isQueueOpen: boolean;
  setIsQueueOpen: (open: boolean) => void;
  toggleQueue: () => void;
}

const QueueDrawerContext = createContext<QueueDrawerContextType | null>(null);

export function QueueDrawerProvider({ children }: { children: ReactNode }) {
  const [isQueueOpen, setIsQueueOpen] = useState(false);
  const toggleQueue = useCallback(() => {
    setIsQueueOpen((prev) => !prev);
  }, []);

  const value = useMemo<QueueDrawerContextType>(
    () => ({ isQueueOpen, setIsQueueOpen, toggleQueue }),
    [isQueueOpen, toggleQueue],
  );

  return <QueueDrawerContext.Provider value={value}>{children}</QueueDrawerContext.Provider>;
}

export function useQueueDrawer() {
  const ctx = useContext(QueueDrawerContext);
  if (!ctx) throw new Error("useQueueDrawer must be used inside QueueDrawerProvider");
  return ctx;
}
