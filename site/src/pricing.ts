export type PaidTierId = "plus" | "elisey_pro";
export type BillingPeriodId = "1m" | "3m" | "6m" | "1y";
export type PaymentMethodId = "sbp" | "crypto";

export const SUPPORT_TELEGRAM_HANDLE = "@dota2killer2007";
export const SUPPORT_TELEGRAM_URL = "https://t.me/dota2killer2007";
export const SITE_URL = "https://vesselmusic.fun";
export const LEGAL_EFFECTIVE_DATE_RU = "30 декабря 2026 года";
export const LEGAL_EFFECTIVE_DATE_EN = "December 30, 2026";

export interface BillingPeriodOption {
  id: BillingPeriodId;
  months: number;
  discountPercent: number;
  labelRu: string;
  labelEn: string;
  shortRu: string;
  shortEn: string;
}

export const BILLING_PERIODS: BillingPeriodOption[] = [
  { id: "1m", months: 1, discountPercent: 0, labelRu: "1 месяц", labelEn: "1 month", shortRu: "1 мес", shortEn: "1 mo" },
  { id: "3m", months: 3, discountPercent: 8, labelRu: "3 месяца", labelEn: "3 months", shortRu: "3 мес", shortEn: "3 mo" },
  { id: "6m", months: 6, discountPercent: 16, labelRu: "6 месяцев", labelEn: "6 months", shortRu: "6 мес", shortEn: "6 mo" },
  { id: "1y", months: 12, discountPercent: 25, labelRu: "1 год", labelEn: "1 year", shortRu: "1 год", shortEn: "1 yr" },
];

export interface TierPricing {
  id: PaidTierId;
  name: string;
  monthlyRub: number;
  pricesRub: Record<BillingPeriodId, number>;
  taglineRu: string;
  taglineEn: string;
  perksRu: string[];
  perksEn: string[];
}

export const PAID_TIERS: Record<PaidTierId, TierPricing> = {
  plus: {
    id: "plus",
    name: "Vessel+",
    monthlyRub: 150,
    pricesRub: {
      "1m": 150,
      "3m": 414,
      "6m": 756,
      "1y": 1350,
    },
    taglineRu: "Оформление, анимированный профиль и расширенные лимиты.",
    taglineEn: "Custom styling, animated profile, and expanded limits.",
    perksRu: [
      "Значок Vessel+ со свечением в профиле и комнатах",
      "Стиль профиля и ника: шрифт, цвет, свечение",
      "Анимированные аватар и баннер профиля",
      "Все авторские премиальные темы оформления",
      "Кастомный Discord RPC (свой вид и обложки)",
      "До 3 ссылок на соцсети и витрина до 10 слотов",
      "Совместные комнаты до 10 участников",
      "До 50 пресетов, 100 плейлистов и 10 000 лайков",
    ],
    perksEn: [
      "Glowing Vessel+ badge in profile and listening rooms",
      "Profile & nickname style: custom font, color, glow",
      "Animated avatar and profile banner",
      "All designer premium themes unlocked",
      "Custom Discord RPC appearance",
      "Up to 3 social links and 10 showcase slots",
      "Listening rooms up to 10 participants",
      "Up to 50 presets, 100 playlists, and 10,000 likes",
    ],
  },
  elisey_pro: {
    id: "elisey_pro",
    name: "Елисей Pro",
    monthlyRub: 500,
    pricesRub: {
      "1m": 500,
      "3m": 1380,
      "6m": 2520,
      "1y": 4500,
    },
    taglineRu: "Поддержка автора проекта + всё из Vessel+ и эксклюзивы.",
    taglineEn: "Direct support for the author + everything in Vessel+ and exclusives.",
    perksRu: [
      "Всё из подписки Vessel+",
      "Бейдж Елисей Pro с короной и переливом",
      "Совместные комнаты до 15 участников",
      "До 5 ссылок на соцсети в профиле",
      "Личная оценка твоих треков от @smokedope",
      "Фановые перки и прямая поддержка развития Vessel",
    ],
    perksEn: [
      "Everything included in Vessel+",
      "Shimmering crown badge for Елисей Pro",
      "Listening rooms up to 15 participants",
      "Up to 5 social links in your profile",
      "Personal track reviews from @smokedope",
      "Fun perks and direct support for Vessel development",
    ],
  },
};

export const FREE_PERKS = {
  ru: [
    "Вся музыка со всех 6 площадок без ограничений",
    "Синхронизированный текст песен и эквалайзер",
    "Скачивание треков для прослушивания офлайн",
    "Совместные комнаты до 2 участников",
    "50 плейлистов, 5 000 лайков, витрина 3 слота",
    "Примерка премиальных тем на 3 минуты",
  ],
  en: [
    "All music from all 6 services with zero paywalls",
    "Synced lyrics and parametric equalizer",
    "Offline track downloads",
    "Listening rooms up to 2 participants",
    "50 playlists, 5,000 likes, 3 showcase slots",
    "3-minute try-on for all premium themes",
  ],
};

export function formatRub(amount: number, lang: "ru" | "en"): string {
  return `${amount.toLocaleString(lang === "ru" ? "ru-RU" : "en-US")} ₽`;
}

export function pricePerMonthRub(tier: PaidTierId, period: BillingPeriodId): number {
  const total = PAID_TIERS[tier].pricesRub[period];
  const opt = BILLING_PERIODS.find((p) => p.id === period) ?? BILLING_PERIODS[0];
  return Math.round(total / opt.months);
}
