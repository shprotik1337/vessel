import type { Lang } from "./copy";
import { PRIVACY_POLICY, TERMS_OF_SERVICE } from "./legal";
import { SUPPORT_TELEGRAM_HANDLE, SUPPORT_TELEGRAM_URL } from "./pricing";

interface LegalViewProps {
  doc: "privacy" | "terms";
  lang: Lang;
  onNavigateHome: () => void;
}

export function LegalView({ doc, lang, onNavigateHome }: LegalViewProps) {
  const ru = lang === "ru";
  const content = doc === "privacy" ? PRIVACY_POLICY : TERMS_OF_SERVICE;

  return (
    <section className="subpage legal-page">
      <div className="subpage-top">
        <button type="button" className="back-link" onClick={onNavigateHome}>
          ← {ru ? "На главную" : "Back to home"}
        </button>

        <div className="screens" role="navigation" aria-label={ru ? "Документы" : "Legal documents"}>
          <a href="#terms" className="screen-link" aria-current={doc === "terms" ? "page" : undefined}>
            {ru ? "Пользовательское соглашение" : "Terms of Service"}
          </a>
          <a href="#privacy" className="screen-link" aria-current={doc === "privacy" ? "page" : undefined}>
            {ru ? "Политика конфиденциальности" : "Privacy Policy"}
          </a>
        </div>
      </div>

      <article className="glass-card legal-card">
        <header className="legal-header">
          <h1>{content.title}</h1>
          <p className="legal-date">{ru ? "Редакция от" : "Effective"} {content.updatedAt}</p>
        </header>

        {content.lead && <p className="legal-lead">{content.lead}</p>}

        {content.sections.map((section) => (
          <div className="legal-sec" key={section.heading}>
            <h2>{section.heading}</h2>
            {section.paragraphs.map((item, idx) =>
              typeof item === "string" ? (
                <p key={idx}>{item}</p>
              ) : (
                <ul className="legal-list" key={idx}>
                  {item.list.map((li) => (
                    <li key={li}>{li}</li>
                  ))}
                </ul>
              ),
            )}
          </div>
        ))}

        {content.closing && <p className="legal-closing">{content.closing}</p>}

        <div className="legal-support">
          <span>{ru ? "Служба поддержки:" : "Support:"}</span>
          <a href={SUPPORT_TELEGRAM_URL} target="_blank" rel="noopener noreferrer">
            Telegram {SUPPORT_TELEGRAM_HANDLE}
          </a>
        </div>
      </article>
    </section>
  );
}
