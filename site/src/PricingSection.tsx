import { useLayoutEffect, useRef, useState } from "react";
import type { Lang } from "./copy";
import { TierWordmark } from "./PlanBrand";
import {
  BILLING_PERIODS,
  FREE_PERKS,
  PAID_TIERS,
  SUPPORT_TELEGRAM_HANDLE,
  SUPPORT_TELEGRAM_URL,
  formatRub,
  pricePerMonthRub,
  type BillingPeriodId,
  type PaidTierId,
} from "./pricing";

interface PricingSectionProps {
  lang: Lang;
  onSelectPlan: (tier: PaidTierId, period: BillingPeriodId) => void;
}

function IconCheck() {
  return (
    <svg className="chk" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <polyline points="4 10.5 8 14.5 16 6" />
    </svg>
  );
}

export function PricingSection({ lang, onSelectPlan }: PricingSectionProps) {
  const [period, setPeriod] = useState<BillingPeriodId>("1m");
  const ru = lang === "ru";
  const periodOpt = BILLING_PERIODS.find((p) => p.id === period) ?? BILLING_PERIODS[0];

  const switchRef = useRef<HTMLDivElement>(null);
  const btnRefs = useRef<Record<string, HTMLButtonElement | null>>({});
  const [thumb, setThumb] = useState<{ x: number; w: number; ready: boolean }>({ x: 0, w: 0, ready: false });

  useLayoutEffect(() => {
    const measure = () => {
      const btn = btnRefs.current[period];
      if (!btn) return;
      setThumb({ x: btn.offsetLeft, w: btn.offsetWidth, ready: true });
    };
    measure();
    const wrap = switchRef.current;
    if (!wrap || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(measure);
    ro.observe(wrap);
    return () => ro.disconnect();
  }, [period, lang]);

  const renderPaidCard = (tierId: PaidTierId) => {
    const tier = PAID_TIERS[tierId];
    const total = tier.pricesRub[period];
    const perMonth = pricePerMonthRub(tierId, period);
    const perks = ru ? tier.perksRu : tier.perksEn;
    const isPlus = tierId === "plus";

    return (
      <article className={`plan-card plan-${tierId}`} key={tierId}>
        <div className="plan-top">
          <div className="plan-title-row">
            <h3><TierWordmark tier={tierId} withIcon iconSize={20} /></h3>
            <span className={`plan-tag ${isPlus ? "plan-tag-plus" : "plan-tag-pro"}`}>
              {isPlus ? (ru ? "Популярный" : "Popular") : (ru ? "Поддержка автора" : "Supporter")}
            </span>
          </div>
          <p className="plan-sub">{ru ? tier.taglineRu : tier.taglineEn}</p>
        </div>

        <div className="plan-price plan-price-anim" key={`${tierId}-${period}`}>
          <strong>{formatRub(total, lang)}</strong>
          <span>
            {period === "1m"
              ? (ru ? "/ месяц" : "/ month")
              : (ru
                ? `за ${periodOpt.labelRu} · ${formatRub(perMonth, lang)}/мес`
                : `for ${periodOpt.labelEn} · ${formatRub(perMonth, lang)}/mo`)}
          </span>
        </div>

        <ul className="plan-perks">
          {perks.map((item) => (
            <li key={item}><IconCheck /><span>{item}</span></li>
          ))}
        </ul>

        <button
          type="button"
          className="plan-cta plan-cta-primary"
          onClick={() => onSelectPlan(tierId, period)}
        >
          {ru ? `Оформить ${tier.name}` : `Get ${tier.name}`}
        </button>
      </article>
    );
  };

  return (
    <section className="pricing" id="pricing">
      <div className="pricing-head">
        <div className="head">
          <h2>{ru ? "Тарифы" : "Plans"}</h2>
          <p>
            {ru
              ? "Музыка всегда бесплатна. Подписка открывает оформление, анимированный профиль, премиальные темы и поддержку разработки."
              : "Music is always free. Subscriptions unlock profile styling, animated media, premium themes, and support development."}
          </p>
        </div>

        <div className="period-switch" ref={switchRef} role="group" aria-label={ru ? "Период подписки" : "Billing period"}>
          {thumb.ready && (
            <span
              className="period-thumb"
              aria-hidden="true"
              style={{ transform: `translate3d(${thumb.x}px, 0, 0)`, width: `${thumb.w}px` }}
            />
          )}
          {BILLING_PERIODS.map((p) => (
            <button
              key={p.id}
              ref={(el) => { btnRefs.current[p.id] = el; }}
              type="button"
              aria-pressed={p.id === period}
              onClick={() => setPeriod(p.id)}
            >
              <span>{ru ? p.shortRu : p.shortEn}</span>
              {p.discountPercent > 0 && <em className="disc">-{p.discountPercent}%</em>}
            </button>
          ))}
        </div>
      </div>

      <div className="plan-grid">
        <article className="plan-card plan-free">
          <div className="plan-top">
            <div className="plan-title-row">
              <h3>Free</h3>
              <span className="plan-tag">{ru ? "Навсегда" : "Forever"}</span>
            </div>
            <p className="plan-sub">
              {ru
                ? "Полный доступ к музыке со всех площадок без рекламы и подписок."
                : "Full access to music across all services with no ads or paywalls."}
            </p>
          </div>

          <div className="plan-price">
            <strong>{formatRub(0, lang)}</strong>
            <span>{ru ? "навсегда" : "forever"}</span>
          </div>

          <ul className="plan-perks">
            {(ru ? FREE_PERKS.ru : FREE_PERKS.en).map((item) => (
              <li key={item}><IconCheck /><span>{item}</span></li>
            ))}
          </ul>

          <a className="plan-cta" href="#download">
            {ru ? "Скачать бесплатно" : "Download free"}
          </a>
        </article>

        {renderPaidCard("plus")}
        {renderPaidCard("elisey_pro")}
      </div>

      <div className="pricing-foot">
        <p>
          {ru
            ? "Оплата через СБП (QR / банк) и криптовалюту. Комиссия платёжного шлюза отображается на странице оплаты до подтверждения."
            : "Payments via SBP (QR / bank app) and crypto. Any gateway fee is shown on the payment page before confirmation."}
        </p>
        <div className="pricing-links">
          <a href="#terms">{ru ? "Пользовательское соглашение" : "Terms of Service"}</a>
          <a href="#privacy">{ru ? "Политика конфиденциальности" : "Privacy Policy"}</a>
          <a href={SUPPORT_TELEGRAM_URL} target="_blank" rel="noopener noreferrer">
            {ru ? `Поддержка: ${SUPPORT_TELEGRAM_HANDLE}` : `Support: ${SUPPORT_TELEGRAM_HANDLE}`}
          </a>
        </div>
      </div>
    </section>
  );
}
