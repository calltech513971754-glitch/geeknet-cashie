// Quota resets a person can ask for (owner's request 2026-12-29). Only Codex lets another program use a reset that is
// saved in the account; Claude does it on Anthropic's own page; Google and Grok offer none. Texts in the three languages.
import { useContext } from "react";
import { call } from "./api";
import { LangCtx, type Lang } from "./i18n";

export type SavedReset = { id: string; expires_at: string | null };
export type SavedResets = { available: number; items: SavedReset[] };
export type ResetOutcome = "reset" | "nothing_to_reset" | "no_credit" | "other_account" | "unknown";
export type CodexAccountState = { state: string; detail?: string | null; at?: string | null; auto?: boolean };

export const CLAUDE_USAGE_URL = "https://claude.ai/settings/usage";
export const resetsApi = {
  use: (accountId: string | null, creditId: string | null) => call<ResetOutcome>("codex_use_reset", { accountId, creditId }),
  state: () => call<CodexAccountState>("codex_account_state"),
  refresh: () => call<CodexAccountState>("codex_account_refresh"),
  setAuto: (on: boolean) => call<void>("set_codex_account_auto", { on }),
};

/** The one that expires first is used first; one without a date comes last, an expired one never.
 *  null = the account has one but gave no details; undefined = there is none to use. */
export function usableReset(r: SavedResets | null | undefined, now = Date.now()): SavedReset | null | undefined {
  if (!r || r.available <= 0) return undefined;
  if (!r.items.length) return null;
  const end = (x: SavedReset) => (x.expires_at ? Date.parse(x.expires_at) : Infinity);
  return r.items.filter((x) => end(x) > now).sort((a, b) => end(a) - end(b))[0];
}

const he = {
  title: "איפוס המכסה של Codex",
  account: "חשבון", what: "הפעולה מאפסת עכשיו את מכסת Codex של החשבון הזה ומשתמשת באיפוס אחד ששמור בו.",
  noUndo: "אי אפשר לבטל את הפעולה או לקבל את האיפוס בחזרה.",
  expires: "האיפוס בתוקף עד", noDate: "מועד התפוגה לא ידוע",
  go: "שימוש באיפוס עכשיו", busy: "מאפס…", keep: "לא עכשיו", close: "סגירה",
  reset: "המכסה אופסה. האחוזים במסך מתעדכנים.",
  nothing_to_reset: "Codex ענה שאין מה לאפס כרגע. האיפוס לא נוצל ונשאר שמור. בדרך כלל אפשר להשתמש בו כשנשארו פחות מ־80% מהמכסה.",
  no_credit: "Codex ענה שאין בחשבון איפוס זמין. ייתכן שכבר נעשה בו שימוש או שהתוקף עבר.",
  other_account: "Codex מחובר עכשיו לחשבון אחר, ולכן לא בוצע כלום.",
  unknown: "לא התקבלה תשובה ברורה מ־Codex, ולא ידוע אם האיפוס בוצע. אפשר ללחוץ שוב: ניסיון חוזר לא ינצל איפוס נוסף.",
  failed: "האיפוס לא בוצע", use: "איפוס עכשיו",
};
type Words = typeof he;
const en: Words = {
  title: "Reset the Codex quota",
  account: "Account", what: "This resets the Codex quota of this account now and uses one reset saved in it.",
  noUndo: "It can't be undone, and the reset can't be returned.",
  expires: "The reset can be used until", noDate: "Expiry date unknown",
  go: "Use the reset now", busy: "Resetting…", keep: "Not now", close: "Close",
  reset: "The quota was reset. The percentages on screen are updating.",
  nothing_to_reset: "Codex says there is nothing to reset now. The reset was not used and stays saved. It can usually be used when less than 80% of the quota is left.",
  no_credit: "Codex says the account has no reset available. It may have been used already, or expired.",
  other_account: "Codex is now signed in to another account, so nothing was done.",
  unknown: "Codex gave no clear answer, and it is not known whether the reset was done. You can press again: another try does not use a second reset.",
  failed: "The reset was not done", use: "Reset now",
};
const ar: Words = {
  title: "إعادة ضبط حصة Codex",
  account: "الحساب", what: "يعيد هذا الإجراء ضبط حصة Codex لهذا الحساب الآن ويستخدم إعادة ضبط واحدة محفوظة فيه.",
  noUndo: "لا يمكن التراجع عن الإجراء ولا استرجاع إعادة الضبط.",
  expires: "إعادة الضبط صالحة حتى", noDate: "تاريخ الانتهاء غير معروف",
  go: "استخدام إعادة الضبط الآن", busy: "جارٍ إعادة الضبط…", keep: "ليس الآن", close: "إغلاق",
  reset: "أُعيد ضبط الحصة. النسب على الشاشة قيد التحديث.",
  nothing_to_reset: "أجاب Codex بأنه لا يوجد ما يُعاد ضبطه الآن. لم تُستخدم إعادة الضبط وبقيت محفوظة. يمكن استخدامها عادةً عندما يتبقى أقل من 80% من الحصة.",
  no_credit: "أجاب Codex بأنه لا توجد إعادة ضبط متاحة في الحساب. ربما استُخدمت أو انتهت صلاحيتها.",
  other_account: "Codex متصل الآن بحساب آخر، لذلك لم يُنفَّذ شيء.",
  unknown: "لم تصل إجابة واضحة من Codex، ولا يُعرف إن كانت إعادة الضبط قد تمت. يمكن الضغط مرة أخرى: المحاولة الثانية لا تستهلك إعادة ضبط إضافية.",
  failed: "لم تتم إعادة الضبط", use: "إعادة الضبط الآن",
};
export const resetWords: Record<Lang, Words> = { he, en, ar };
export const useResetWords = () => resetWords[useContext(LangCtx)];
