import { useEffect, useRef, useState, type Dispatch, type SetStateAction } from "react";
import { useNavigation } from "./storeContexts";

const saved = new Map<string, unknown>();

/** `useState`, который помнит значение для записи истории: «Назад» возвращает страницу с той же сортировкой. */
export function useEntryState<T>(name: string, initial: T): [T, Dispatch<SetStateAction<T>>] {
  const { entryId } = useNavigation();
  const key = useRef(`${entryId}:${name}`).current;
  const [value, setValue] = useState<T>(() => (saved.has(key) ? (saved.get(key) as T) : initial));
  useEffect(() => {
    if (saved.has(key) || value !== initial) saved.set(key, value);
  }, [key, value, initial]);
  return [value, setValue];
}
