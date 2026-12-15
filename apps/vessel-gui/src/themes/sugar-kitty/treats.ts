/** Угощения из витрины. Порядок определяет, кому какое достанется. */
export const TREATS = ["cupcake", "berry", "macaron", "cherry", "milk", "candy", "flower", "star"] as const;

/** Одна и та же запись всегда получает одно и то же угощение. */
export function treatOf(id: string): (typeof TREATS)[number] {
  let h = 5381;
  for (let i = 0; i < id.length; i++) h = (Math.imul(h, 33) ^ id.charCodeAt(i)) >>> 0;
  return TREATS[(h ^ (h >>> 11)) % TREATS.length];
}
