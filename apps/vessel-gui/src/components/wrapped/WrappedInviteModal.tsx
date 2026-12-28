import { createPortal } from "react-dom";
import { useSession } from "../../store";
import "./wrapped.css";

interface WrappedInviteModalProps {
  year: number;
  onOpenWrapped: () => void;
  onDismiss: () => void;
}

export function WrappedInviteModal({ year, onOpenWrapped, onDismiss }: WrappedInviteModalProps) {
  const { lang } = useSession();

  return createPortal(
    <div
      className="wrapped-invite-backdrop"
      role="dialog"
      aria-modal="true"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onDismiss();
      }}
    >
      <div className="wrapped-invite-card">
        <div className="wrapped-invite-glow" />
        <div style={{ position: "relative", zIndex: 2 }}>
          <div
            style={{
              display: "inline-block",
              padding: "5px 12px",
              borderRadius: 999,
              background: "rgba(255,255,255,0.1)",
              fontSize: 11.5,
              fontWeight: 800,
              letterSpacing: "0.08em",
              marginBottom: 16,
            }}
          >
            VESSEL · ИТОГИ {year}
          </div>
          <h2 style={{ fontSize: 28, fontWeight: 900, margin: "0 0 10px", letterSpacing: "-0.03em" }}>
            {lang === "ru"
              ? `Твой музыкальный ${year} готов`
              : `Your ${year} in Vessel is ready`}
          </h2>
          <p
            style={{
              fontSize: 14.5,
              lineHeight: 1.5,
              color: "rgba(255,255,255,0.74)",
              margin: "0 0 24px",
            }}
          >
            {lang === "ru"
              ? "Вспомни главные треки, исполнителей, жанры и минуты, которые звучали с тобой в этом году."
              : "Relive your top tracks, artists, genres, and minutes listened this year."}
          </p>
          <div style={{ display: "flex", gap: 10, justifyContent: "center" }}>
            <button type="button" className="wrapped-secondary-btn" onClick={onDismiss}>
              {lang === "ru" ? "Позже" : "Later"}
            </button>
            <button type="button" className="wrapped-primary-btn" onClick={onOpenWrapped}>
              {lang === "ru" ? "Смотреть итоги" : "Open Wrapped"}
            </button>
          </div>
        </div>
      </div>
    </div>,
    document.body,
  );
}
