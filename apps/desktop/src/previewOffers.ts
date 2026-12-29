// Browser-preview answers for the offers commands: two invented offers, already answered, so the pop-up stays out of
// the way of the other previews. `localStorage.preview_offers = "new"` shows them as new.
import type { Offer, OfferAnswer, OffersState } from "./offers";

const day = 86400_000;
const t = (he: string, en: string, ar: string) => ({ he, en, ar });
const list: Omit<Offer, "answer" | "pending" | "ended">[] = [
  { id: "demo-double", maker: "Demo AI", provider: "anthropic", kind: "bonus", published_at: new Date(Date.now() - day).toISOString(), ends_at: new Date(Date.now() + 6 * day).toISOString(), ends_exact: true, confirmed: true, url: "https://example.com/double", host: "example.com",
    title: t("מכסה כפולה (הדגמה)", "Double quota (demo)", "حصة مضاعفة (تجريبي)"), what: t("כל שימוש נספר בחצי.", "Usage counts for half.", "يُحسب الاستخدام بالنصف."), who: t("מנויים בתשלום.", "Paid plans.", "الاشتراكات المدفوعة."), todo: t("אין צורך לעשות כלום.", "Nothing to do.", "لا حاجة لأي إجراء.") },
  { id: "demo-trial", maker: "Demo Code", provider: null, kind: "free", published_at: new Date(Date.now() - 2 * day).toISOString(), ends_at: null, ends_exact: true, confirmed: false, url: "https://example.org/trial", host: "example.org",
    title: t("חודש חינם (הדגמה)", "A free month (demo)", "شهر مجاني (تجريبي)"), what: t("חודש ניסיון.", "A trial month.", "شهر تجريبي."), who: t("משתמשים חדשים.", "New users.", "المستخدمون الجدد."), todo: t("להירשם באתר.", "Sign up on the site.", "التسجيل في الموقع.") },
  { id: "demo-saved-reset", maker: "OpenAI", provider: "openai", kind: "reset", published_at: new Date(Date.now() - 3 * day).toISOString(), ends_at: new Date(Date.now() + 4 * day).toISOString(), ends_exact: true, confirmed: true, url: "https://example.com/reset", host: "example.com",
    fit: "yes", fit_accounts: ["demo-c@example.com"], saved_reset: { account_id: "demo-account-c", credit_id: "demo-credit-soon" },
    title: t("איפוס שמור בחשבון (הדגמה)", "A reset saved in the account (demo)", "إعادة ضبط محفوظة في الحساب (تجريبي)"), what: t("איפוס אחד מחכה בחשבון.", "One reset waits in the account.", "إعادة ضبط واحدة بانتظارك في الحساب."), who: t("החשבון שמחובר כאן.", "The account signed in here.", "الحساب المتصل هنا."), todo: t("להשתמש בו מכאן, לפני שהתוקף עובר.", "Use it from here before it expires.", "استخدامها من هنا قبل انتهاء الصلاحية.") },
];
let answers: Record<string, OfferAnswer> | null = null;
let popup = true;

export function previewOffers(cmd: string, args: Record<string, unknown>): { hit: boolean; value?: unknown } {
  answers ??= localStorage.getItem("preview_offers") === "new" ? {} : Object.fromEntries(list.map((o) => [o.id, "seen" as const]));
  const a = answers;
  switch (cmd) {
    case "offers_state":
      return { hit: true, value: { offers: list.map((o) => ({ ...o, ended: false, answer: a[o.id] ?? null, pending: !a[o.id] })), updated_at: new Date().toISOString(), last_check: null, last_error: null, popup_on: popup } satisfies OffersState };
    case "answer_offers":
      for (const id of args.ids as string[]) a[id] = args.answer as OfferAnswer;
      return { hit: true, value: null };
    case "set_offers_popup": popup = Boolean(args.on); return { hit: true, value: null };
    case "offers_refresh": case "open_offer": return { hit: true, value: null };
    default: return { hit: false };
  }
}
/** Tests: back to the first state. */
export const resetPreviewOffers = () => { answers = null; popup = true; };
