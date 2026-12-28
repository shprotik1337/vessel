import type { ProfileLinkKind } from "../../../../lib/profileStyle";

export function ProfileLinkIcon({ kind, size = 14 }: { kind: string; size?: number }) {
  const k = kind as ProfileLinkKind;
  switch (k) {
    case "telegram":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
          <path d="M21 5 3 12l6.5 2.2L19 7.5l-7.5 8.2V20l3.3-3.1L19 19l2-14Z" />
        </svg>
      );
    case "discord":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
          <path d="M8.5 14.5a1 1 0 1 0 0-2 1 1 0 0 0 0 2Zm7 0a1 1 0 1 0 0-2 1 1 0 0 0 0 2Z" />
          <path d="M18.5 6.5A14 14 0 0 0 15 5l-.5 1.1a12 12 0 0 0-5 0L9 5a14 14 0 0 0-3.5 1.5C3.4 9.7 2.8 13 3.1 16.2A14 14 0 0 0 7.5 18.5l1-1.6a9 9 0 0 1-1.5-.7l.4-.3a10 10 0 0 0 9.2 0l.4.3c-.5.3-1 .5-1.5.7l1 1.6a14 14 0 0 0 4.4-2.3c.4-3.6-.5-6.9-2.4-9.7Z" />
        </svg>
      );
    case "vk":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
          <path d="M4 7.5c.3 5.7 3.2 9.5 8.3 9.5h.7v-3.4c1.8.2 3.1 1.5 3.7 3.4H20c-.8-2.6-2.5-4.1-3.8-4.7 1.3-.8 2.8-2.4 3.2-4.8h-2.9c-.6 2-2.2 3.9-3.5 4.1V7.5h-3v6.8C8.4 13.9 7 11.4 6.9 7.5H4Z" />
        </svg>
      );
    case "soundcloud":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
          <path d="M4 13v4M7 11v6M10 9v8M13 8.5a4.5 4.5 0 0 1 7.6 2.8A3 3 0 0 1 20 17h-7V8.5Z" />
        </svg>
      );
    case "youtube":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
          <rect x="3" y="6" width="18" height="12" rx="3.5" />
          <polygon points="10 9.5 15.5 12 10 14.5 10 9.5" fill="currentColor" stroke="none" />
        </svg>
      );
    case "github":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
          <path d="M9 19c-4 1.2-4-2-6-2.5M15 21v-3.4a3 3 0 0 0-.8-2.3c2.8-.3 5.8-1.4 5.8-6.2a4.8 4.8 0 0 0-1.3-3.3 4.5 4.5 0 0 0-.1-3.3s-1.1-.3-3.5 1.3a12 12 0 0 0-6.2 0C6.5 3.2 5.4 3.5 5.4 3.5a4.5 4.5 0 0 0-.1 3.3A4.8 4.8 0 0 0 4 10.1c0 4.8 3 5.9 5.8 6.2a3 3 0 0 0-.8 2.3V21" />
        </svg>
      );
    default:
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
          <path d="M10 13a5 5 0 0 0 7.1 0l2.8-2.8a5 5 0 0 0-7.1-7.1L11.2 4.7" />
          <path d="M14 11a5 5 0 0 0-7.1 0l-2.8 2.8a5 5 0 1 0 7.1 7.1l1.6-1.6" />
        </svg>
      );
  }
}
