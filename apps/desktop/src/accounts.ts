// Accounts signed in on this computer: the notice when one is disconnected, the way back in, and several Claude
// accounts at the same time (owner's request 2026-12-29). Texts in the three languages.
import { useContext } from "react";
import { call, inTauri } from "./api";
import { LangCtx, type Lang } from "./i18n";

export type LostAccount = { key: string; provider: string; place: string; account_id: string | null; email: string | null; connected: boolean; lost_at: string | null; replaced_by: string | null; seen: boolean };
export type ClaudeAccount = { place: string; folder: string | null; usual: boolean; added: boolean; email: string | null; state: string };
export type SignInResult = { state: "ok" | "not_signed_in" | "waiting" | "other_account" | "already"; email?: string | null };

export const accountsApi = {
  lost: () => call<LostAccount[]>("lost_accounts"),
  seen: (key: string, forget: boolean) => call<void>("lost_account_seen", { key, forget }),
  connect: (provider: string, place: string | null, email: string | null) => call<SignInResult>("connect_account", { provider, place, email }),
  remove: (folder: string) => call<void>("remove_added_account", { folder }),
};

export async function onAccountsChanged(cb: () => void): Promise<() => void> {
  if (!inTauri) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  return listen("accounts-changed", cb);
}

/** The command that opens Claude Code with an account that has a folder of its own (PowerShell takes the curly quotes as `'` too; each is doubled). */
export const openWith = (folder: string) => `$env:CLAUDE_CONFIG_DIR='${folder.replace(/['\u2018\u2019\u201a\u201b]/g, "$&$&")}'; claude`;

const he = {
  title: "חשבון התנתק", titleMany: (n: number) => `${n} חשבונות התנתקו`,
  out: (tool: string) => `${tool} במחשב הזה כבר לא מחובר לחשבון הזה.`,
  replaced: (tool: string, by: string) => `${tool} במחשב הזה מחובר עכשיו לחשבון אחר: ${by}.`,
  effect: "עד שהוא יתחבר שוב, המכסות והאיפוסים שלו לא יתעדכנו כאן.",
  both: "אפשר לחבר את שניהם יחד: לחשבון הזה תיפתח תיקייה נפרדת, והחשבון השני נשאר מחובר.",
  swap: "חיבור מחדש יחליף את החשבון שמחובר עכשיו.",
  antigravity: "את החשבון הזה מחברים בתוך תוכנת Antigravity עצמה, ואז הנתונים כאן יתעדכנו לבד.",
  since: "התנתק", again: "חיבור מחדש", later: "לא עכשיו", noWait: "המשך בלי לחכות", stop: "לא לעקוב אחרי החשבון הזה",
  waiting: "נפתח חלון התחברות. אפשר לסיים בו או בדפדפן, והחלון הזה יתעדכן לבד.",
  ok: "החשבון מחובר.", not_signed_in: "ההתחברות לא הושלמה. אפשר לנסות שוב.", still: "ההתחברות נפתחה. כשהיא תסתיים, החשבון יתעדכן כאן לבד.",
  other_account: (e: string) => `ההתחברות הושלמה עם חשבון אחר: ${e}.`, already: (e: string) => `${e} כבר מחובר במחשב הזה, ולכן לא נוסף שוב. כדי להוסיף חשבון אחר, עוברים אליו קודם בדפדפן באתר Claude ולוחצים שוב.`, unknownAccount: "חשבון בלי כתובת ידועה", close: "סגירה",
  claude: "חשבונות Claude במחשב הזה", claudeWhy: "כל חשבון יושב בתיקייה נפרדת, ולכן אפשר לעבוד עם כמה חשבונות במקביל. כולם נבדקים יחד.",
  add: "הוספת חשבון Claude", usual: "התיקייה הרגילה", own: "תיקייה נפרדת", none: "לא נמצא חשבון Claude Code במחשב הזה.", checking: "בודק אילו חשבונות מחוברים במחשב הזה…", copy: "העתקת הפקודה לפתיחה", copied: "הפקודה הועתקה. מדביקים אותה ב־PowerShell, ו־Claude Code נפתח עם החשבון הזה.",
  noCopy: "ההעתקה לא הצליחה", remove: "ניתוק והסרה", removeAsk: "Claude Code ינותק מהחשבון הזה בתיקייה שלו. שאר החשבונות לא משתנים.", removeGo: "ניתוק", signIn: "התחברות",
  state: { ok: "מחובר ומתעדכן", login_needed: "לא מחובר", no_report: "מחובר, בלי נתוני מכסה", error: "הבדיקה נכשלה", charged: "הבדיקה נעצרה", not_found: "Claude Code לא נמצא" } as Record<string, string>,
};
export type AccountWords = typeof he;
const en: AccountWords = {
  title: "An account was disconnected", titleMany: (n) => `${n} accounts were disconnected`,
  out: (t) => `${t} on this computer is no longer signed in to this account.`,
  replaced: (t, by) => `${t} on this computer is now signed in to another account: ${by}.`,
  effect: "Until it is connected again, its quotas and resets are not updated here.",
  both: "Both can be connected together: this account gets a folder of its own, and the other one stays connected.",
  swap: "Connecting again replaces the account that is signed in now.",
  antigravity: "This account is connected inside Antigravity itself. The data here then updates by itself.",
  since: "Disconnected", again: "Connect again", later: "Not now", noWait: "Continue without waiting", stop: "Stop following this account",
  waiting: "A sign-in window was opened. Finish there or in the browser, and this window updates by itself.",
  ok: "The account is connected.", not_signed_in: "The sign-in was not completed. You can try again.", still: "The sign-in was opened. When it is finished, the account updates here by itself.",
  other_account: (e) => `The sign-in was completed with another account: ${e}.`, already: (e) => `${e} is already connected on this computer, so it was not added again. To add another account, first switch to it on Claude's site in the browser, then press again.`, unknownAccount: "Account with no known address", close: "Close",
  claude: "Claude accounts on this computer", claudeWhy: "Each account has a folder of its own, so several accounts can work at the same time. All of them are checked together.",
  add: "Add a Claude account", usual: "Usual folder", own: "Folder of its own", none: "No Claude Code account was found on this computer.", checking: "Checking which accounts are connected on this computer…", copy: "Copy the command that opens it", copied: "Copied. Paste it in PowerShell, and Claude Code opens with this account.",
  noCopy: "Copying failed", remove: "Disconnect and remove", removeAsk: "Claude Code will be signed out of this account in its own folder. The other accounts do not change.", removeGo: "Disconnect", signIn: "Sign in",
  state: { ok: "Connected and updating", login_needed: "Not signed in", no_report: "Connected, no quota data", error: "The check failed", charged: "The check was stopped", not_found: "Claude Code was not found" },
};
const ar: AccountWords = {
  title: "انقطع اتصال حساب", titleMany: (n) => `انقطع اتصال ${n} حسابات`,
  out: (t) => `${t} على هذا الحاسوب لم يعد متصلًا بهذا الحساب.`,
  replaced: (t, by) => `${t} على هذا الحاسوب متصل الآن بحساب آخر: ${by}.`,
  effect: "إلى أن يتصل من جديد، لن تتحدّث حصصه وإعادات ضبطه هنا.",
  both: "يمكن وصل الحسابين معًا: يُفتح لهذا الحساب مجلد خاص به، ويبقى الحساب الآخر متصلًا.",
  swap: "إعادة الاتصال تستبدل الحساب المتصل الآن.",
  antigravity: "يتم وصل هذا الحساب داخل برنامج Antigravity نفسه، ثم تتحدّث البيانات هنا وحدها.",
  since: "انقطع", again: "إعادة الاتصال", later: "ليس الآن", noWait: "المتابعة دون انتظار", stop: "عدم متابعة هذا الحساب",
  waiting: "فُتحت نافذة تسجيل الدخول. يمكن الإنهاء فيها أو في المتصفح، وهذه النافذة تتحدّث وحدها.",
  ok: "الحساب متصل.", not_signed_in: "لم يكتمل تسجيل الدخول. يمكن المحاولة مرة أخرى.", still: "فُتح تسجيل الدخول. عند انتهائه يتحدّث الحساب هنا وحده.",
  other_account: (e) => `اكتمل تسجيل الدخول بحساب آخر: ${e}.`, already: (e) => `${e} متصل بالفعل على هذا الحاسوب، لذلك لم يُضف مرة أخرى. لإضافة حساب آخر، انتقل إليه أولًا في المتصفح على موقع Claude ثم اضغط مرة أخرى.`, unknownAccount: "حساب بلا عنوان معروف", close: "إغلاق",
  claude: "حسابات Claude على هذا الحاسوب", claudeWhy: "لكل حساب مجلد خاص به، لذلك يمكن العمل بعدة حسابات في الوقت نفسه. تُفحص كلها معًا.",
  add: "إضافة حساب Claude", usual: "المجلد المعتاد", own: "مجلد خاص", none: "لم يُعثر على حساب Claude Code على هذا الحاسوب.", checking: "جارٍ التحقق من الحسابات المتصلة على هذا الحاسوب…", copy: "نسخ أمر الفتح", copied: "نُسخ الأمر. الصقه في PowerShell فيُفتح Claude Code بهذا الحساب.",
  noCopy: "لم ينجح النسخ", remove: "فصل وإزالة", removeAsk: "سيُسجَّل خروج Claude Code من هذا الحساب في مجلده. لا تتغيّر الحسابات الأخرى.", removeGo: "فصل", signIn: "تسجيل الدخول",
  state: { ok: "متصل ويتحدّث", login_needed: "غير متصل", no_report: "متصل، بلا بيانات حصة", error: "فشل الفحص", charged: "أُوقف الفحص", not_found: "لم يُعثر على Claude Code" },
};
const words: Record<Lang, AccountWords> = { he, en, ar };
export const useAccountWords = () => words[useContext(LangCtx)];

export function resultText(r: SignInResult, w: AccountWords): string {
  if (r.state === "waiting") return w.still;
  if (r.state === "other_account" || r.state === "already") return w[r.state](r.email ?? w.unknownAccount);
  return w[r.state];
}
