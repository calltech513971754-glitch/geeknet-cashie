// News and offers of the AI makers: types, texts in the three languages, and the shared state of the tab and the pop-up.
import { useCallback, useContext, useEffect, useState } from "react";
import { call, inTauri } from "./api";
import { LangCtx, type Lang } from "./i18n";

export type OfferText = Record<Lang, string>;
export type OfferAnswer = "seen" | "dismissed";
export type Offer = {
  id: string; maker: string; provider: string | null; kind: "reset" | "bonus" | "free" | "discount" | "news";
  published_at: string; ends_at: string | null; ends_exact: boolean; confirmed: boolean; url: string; host: string;
  title: OfferText; what: OfferText; who: OfferText; todo: OfferText;
  /** does it concern an account signed in on this computer */
  fit?: "yes" | "unknown" | "no" | "not_here" | "other"; fit_accounts?: string[]; saved_reset?: { account_id: string | null; credit_id: string | null } | null;
  ended: boolean; answer: OfferAnswer | null; pending: boolean;
};
export type OffersState = { offers: Offer[]; updated_at: string; last_check: string | null; last_error: string | null; popup_on: boolean };

export const offersApi = {
  state: () => call<OffersState>("offers_state"),
  refresh: () => call<void>("offers_refresh"),
  answer: (ids: string[], answer: OfferAnswer) => call<void>("answer_offers", { ids, answer }),
  setPopup: (on: boolean) => call<void>("set_offers_popup", { on }),
  /** The app opens the link of this id from its own checked list. */
  open: (id: string) => call<void>("open_offer", { id }),
};

const he = {
  title: "חדשות ומבצעים", intro: "מבצעים, איפוסי מכסות וחדשות של חברות ה-AI. הרשימה מתעדכנת לבד כל חצי שעה.",
  newOffer: "מבצע חדש", of: "מתוך", prev: "הקודם", next: "הבא",
  what: "מה זה", who: "למי", until: "עד מתי", todo: "מה לעשות",
  confirmed: "אומת בדף של היצרן", unconfirmed: "לא אומת מול היצרן",
  openMaker: "פתיחת הדף של היצרן", openNews: "פתיחת אתר המקור",
  seen: "אישור צפייה", dismiss: "דחיית המבצע", seenAll: "אישור צפייה לכולם",
  stays: "החלון נשאר עד אישור או דחייה. המבצע נשמר במסך חדשות ומבצעים.",
  isNew: "חדש", wasSeen: "נצפה", wasDismissed: "נדחה", over: "הסתיים",
  noEnd: "לא פורסם מועד סיום", israel: "שעון ישראל", noHour: "השעה לא פורסמה", endsToday: "מסתיים היום", endsTomorrow: "מסתיים מחר", daysLeft: "נותרו {n} ימים",
  open: "פתוחים עכשיו", ended: "הסתיימו", empty: "אין כרגע מבצעים פתוחים. מבצע חדש יופיע כאן ובחלון קופץ.",
  check: "בדיקה עכשיו", checking: "בודק…", lastCheck: "נבדק", never: "עוד לא נבדק", updated: "הרשימה עודכנה",
  failed: "הבדיקה האחרונה לא הצליחה. מוצגת הרשימה האחרונה שהתקבלה, והבדיקה הבאה תרוץ לבד בעוד חצי שעה.",
  popup: "חלון קופץ לכל מבצע חדש במחשב הזה",
  fit: { yes: "מתאים למנוי שמחובר כאן", unknown: "לא ידוע אם המנוי שלך כלול", no: "לא למנוי שמחובר כאן", not_here: "הכלי הזה לא בשימוש במחשב הזה" },
  kind: { reset: "איפוס מכסה", bonus: "בונוס שימוש", free: "חינם", discount: "הנחה", news: "חדשות" },
};
type Words = typeof he;
const en: Words = {
  title: "News and offers", intro: "Offers, quota resets and news from the AI makers. The list updates by itself every half hour.",
  newOffer: "New offer", of: "of", prev: "Previous", next: "Next",
  what: "What it is", who: "For whom", until: "Until", todo: "What to do",
  confirmed: "Confirmed on the maker's page", unconfirmed: "Not confirmed by the maker",
  openMaker: "Open the maker's page", openNews: "Open the source site",
  seen: "Mark as seen", dismiss: "Dismiss offer", seenAll: "Mark all as seen",
  stays: "This window stays until you mark it as seen or dismiss it. The offer stays on the News and offers screen.",
  isNew: "New", wasSeen: "Seen", wasDismissed: "Dismissed", over: "Ended",
  noEnd: "No end date was published", israel: "Israel time", noHour: "time not published", endsToday: "Ends today", endsTomorrow: "Ends tomorrow", daysLeft: "{n} days left",
  open: "Open now", ended: "Ended", empty: "No open offers right now. A new one will appear here and in a pop-up.",
  check: "Check now", checking: "Checking…", lastCheck: "Checked", never: "Not checked yet", updated: "List updated",
  failed: "The last check failed. This is the last list received, and the next check runs by itself in half an hour.",
  popup: "Pop-up for every new offer on this computer",
  fit: { yes: "Fits the subscription signed in here", unknown: "Not known whether your subscription is included", no: "Not for the subscription signed in here", not_here: "This tool is not used on this computer" },
  kind: { reset: "Quota reset", bonus: "Bonus usage", free: "Free", discount: "Discount", news: "News" },
};
const ar: Words = {
  title: "أخبار وعروض", intro: "عروض وإعادة ضبط للحصص وأخبار شركات الذكاء الاصطناعي. تُحدَّث القائمة تلقائيًا كل نصف ساعة.",
  newOffer: "عرض جديد", of: "من", prev: "السابق", next: "التالي",
  what: "ما هو", who: "لمن", until: "حتى متى", todo: "ما المطلوب",
  confirmed: "تم التأكد في صفحة الشركة", unconfirmed: "لم يتم التأكد من الشركة",
  openMaker: "فتح صفحة الشركة", openNews: "فتح موقع المصدر",
  seen: "تأكيد المشاهدة", dismiss: "رفض العرض", seenAll: "تأكيد مشاهدة الكل",
  stays: "تبقى النافذة حتى التأكيد أو الرفض. يبقى العرض محفوظًا في شاشة أخبار وعروض.",
  isNew: "جديد", wasSeen: "تمت مشاهدته", wasDismissed: "مرفوض", over: "انتهى",
  noEnd: "لم يُنشر موعد انتهاء", israel: "بتوقيت إسرائيل", noHour: "لم تُنشر الساعة", endsToday: "ينتهي اليوم", endsTomorrow: "ينتهي غدًا", daysLeft: "الأيام المتبقية: {n}",
  open: "متاحة الآن", ended: "انتهت", empty: "لا توجد عروض متاحة حاليًا. سيظهر أي عرض جديد هنا وفي نافذة منبثقة.",
  check: "فحص الآن", checking: "جارٍ الفحص…", lastCheck: "آخر فحص", never: "لم يتم الفحص بعد", updated: "تم تحديث القائمة",
  failed: "لم ينجح الفحص الأخير. تُعرض آخر قائمة وصلت، والفحص التالي تلقائي بعد نصف ساعة.",
  popup: "نافذة منبثقة لكل عرض جديد على هذا الجهاز",
  fit: { yes: "يناسب الاشتراك المتصل هنا", unknown: "غير معروف إن كان اشتراكك مشمولًا", no: "ليس للاشتراك المتصل هنا", not_here: "هذه الأداة غير مستخدمة على هذا الجهاز" },
  kind: { reset: "إعادة ضبط الحصة", bonus: "استخدام إضافي", free: "مجاني", discount: "خصم", news: "أخبار" },
};
export const offerWords: Record<Lang, Words> = { he, en, ar };
export const useOfferWords = () => offerWords[useContext(LangCtx)];

const TZ = "Asia/Jerusalem";
const part = (iso: string | number, o: Intl.DateTimeFormatOptions) => new Intl.DateTimeFormat("en-GB", { timeZone: TZ, ...o }).format(new Date(iso));
/** 04.01.2027, always the day in Israel */
export const ilDate = (iso: string) => part(iso, { day: "2-digit", month: "2-digit", year: "numeric" }).replace(/\//g, ".");
export const ilTime = (iso: string) => part(iso, { hour: "2-digit", minute: "2-digit" });
const dayNo = (t: string | number) => Math.floor(Date.parse(`${new Intl.DateTimeFormat("en-CA", { timeZone: TZ }).format(new Date(t))}T00:00:00Z`) / 86400_000);

/** "Ends today / tomorrow / N days left", by the calendar in Israel. Null when over or without a date. */
export function leftText(o: Pick<Offer, "ends_at" | "ended">, w: Words, now = Date.now()): string | null {
  if (!o.ends_at || o.ended) return null;
  const d = dayNo(o.ends_at) - dayNo(now);
  return d <= 0 ? w.endsToday : d === 1 ? w.endsTomorrow : w.daysLeft.replace("{n}", String(d));
}

/** The offers, refreshed when the app says so and every minute (an offer ends by the clock). */
export function useOffers() {
  const [state, setState] = useState<OffersState | null>(null);
  const load = useCallback(() => offersApi.state().then(setState).catch(() => {}), []);
  useEffect(() => {
    void load();
    let un: (() => void) | undefined;
    let gone = false;
    if (inTauri) import("@tauri-apps/api/event").then(({ listen }) => listen("offers-changed", () => { void load(); })).then((u) => { if (gone) u(); else un = u; }).catch(() => {});
    const iv = window.setInterval(load, 60_000);
    return () => { gone = true; un?.(); window.clearInterval(iv); };
  }, [load]);
  const answer = useCallback(async (ids: string[], a: OfferAnswer) => { await offersApi.answer(ids, a); await load(); }, [load]);
  return { state, load, answer };
}
export type OffersHook = ReturnType<typeof useOffers>;
